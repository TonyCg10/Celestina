//! Asking to open a document: the request, the PDF filter of the file
//! chooser, and a `text/uri-list` dropped on the window with its hover rim.

use std::path::{Path, PathBuf};

use celestina_app::{FileFilter, ViewCx};
use celestina_core::file_uri;
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::radius;
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, JustifyContent};

use crate::{canvas, copy};

/// The tag of the chooser the open verbs ask for.
pub const OPEN_TAG: u32 = 1;
/// The patterns the chooser passes, with [`copy::PDF_FILTER_NAME`].
pub const PDF_PATTERNS: [&str; 2] = ["*.pdf", "*.PDF"];
/// The rim round the window while files hover. Token candidate.
const RIM: f32 = 2.0;
/// The glyph in the capsule. Token candidate.
const ICON: f32 = 16.0;

/// A document asked for; windows for them come with the document windows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenRequest {
    pub path: PathBuf,
    /// The 1-based page to open at; `None` leaves it to the stored reading.
    pub page: Option<usize>,
}

impl OpenRequest {
    pub fn at(path: PathBuf) -> OpenRequest {
        OpenRequest { path, page: None }
    }
}

/// The filter the chooser carries: its name and patterns. [`pdfs`] still
/// sorts the answer, since a portal may offer "all files" too.
pub fn pdf_filter() -> (&'static str, [&'static str; 2]) {
    (copy::PDF_FILTER_NAME, PDF_PATTERNS)
}

pub fn pdf_file_filter() -> FileFilter {
    let (name, globs) = pdf_filter();
    FileFilter {
        name: name.to_owned(),
        globs: globs.iter().map(|g| (*g).to_owned()).collect(),
    }
}

/// `path` ends in `.pdf`, in any case.
pub fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
}

/// What a set of paths holds.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Sorted {
    pub pdfs: Vec<PathBuf>,
    /// Entries that are not PDF documents.
    pub refused: usize,
}

/// `paths` split by the chooser's filter.
pub fn pdfs(paths: Vec<PathBuf>) -> Sorted {
    let mut sorted = Sorted::default();
    for path in paths {
        if is_pdf(&path) {
            sorted.pdfs.push(path);
        } else {
            sorted.refused += 1;
        }
    }
    sorted
}

/// Reads a dropped `text/uri-list`: `#` lines are comments (RFC 2483); an
/// entry that is no local file counts as refused.
pub fn read_drop(bytes: &[u8]) -> Sorted {
    let mut paths = Vec::new();
    let mut unreadable = 0;
    for line in bytes.split(|byte| *byte == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() || line.starts_with(b"#") {
            continue;
        }
        match std::str::from_utf8(line).ok().map(file_uri::to_path) {
            Some(Ok(path)) => paths.push(path),
            _ => unreadable += 1,
        }
    }
    let mut sorted = pdfs(paths);
    sorted.refused += unreadable;
    sorted
}

pub fn hover_key() -> Key {
    Key::named("calcita-drop")
}

/// The rim, the wash and the capsule over the whole window.
pub fn hover_view(cx: &ViewCx<'_>) -> View {
    let style = TextStyle {
        size: cx.theme.type_scale.row_secondary,
        weight: Weight::Semibold,
        tabular: false,
        role: Role::TextHi,
    };
    let mut capsule = view::row(Key::named("calcita-drop-capsule"))
        .radius(radius::PILL)
        .padding_xy(cx.theme.spacing.lg, cx.theme.spacing.sm)
        .gap(cx.theme.spacing.sm)
        .child(view::icon(Key::named("icon"), "files", ICON).tint(Role::Accent))
        .child(view::text(Key::named("text"), copy::DROP_TO_OPEN, style));
    capsule = canvas::opaque(capsule);
    capsule.style.align_items = AlignItems::CENTER;
    let mut wash = view::col(hover_key())
        .size(cx.size.0, cx.size.1)
        .fill(Role::AccentSoft)
        .stroke(Role::Accent)
        .stroke_width(RIM)
        .child(capsule)
        .absolute(0.0, 0.0)
        .fades_in();
    wash.style.align_items = AlignItems::CENTER;
    wash.style.justify_content = JustifyContent::CENTER;
    wash
}
