//! A `text/uri-list` dropped on the window: what it comes to, and the rim and
//! capsule shown while a drag hovers.

use std::path::{Path, PathBuf};

use celestina_app::ViewCx;
use celestina_core::file_uri;
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::radius;
use celestina_ui::{view, Key, View};
use fluorita_core::{MediaKind, SourceId};
use taffy::{AlignItems, JustifyContent};

use crate::copy;

/// The rim round the window while files hover. Token candidate.
const RIM: f32 = 2.0;
/// The glyph in the capsule. Token candidate.
const GLYPH: f32 = 16.0;

pub fn hover_key() -> Key {
    Key::named("fluorita-drop")
}

/// The nodes a drag may land on: the library's page and the stage.
pub fn accepts(key: Key) -> bool {
    key == Key::named("fluorita-root") || key == crate::stage::stage_key()
}

/// The rim, the wash and the capsule over the whole window.
pub fn hover_view(cx: &ViewCx<'_>) -> View {
    let style = TextStyle {
        size: cx.theme.type_scale.row_secondary,
        weight: Weight::Semibold,
        tabular: false,
        role: Role::TextHi,
    };
    let mut capsule = view::row(Key::named("fluorita-drop-capsule"))
        .fill(Role::Card)
        .radius(radius::PILL)
        .padding_xy(cx.theme.spacing.lg, cx.theme.spacing.sm)
        .gap(cx.theme.spacing.sm)
        // A plate over the window's content.
        .frosted()
        .child(view::icon(Key::named("fluorita-drop-glyph"), "files", GLYPH).tint(Role::Accent))
        .child(view::text(
            Key::named("fluorita-drop-text"),
            copy::DROP_TO_OPEN,
            style,
        ));
    capsule.style.align_items = AlignItems::CENTER;
    let mut wash = view::col(hover_key())
        .size(cx.size.0, cx.size.1)
        .fill(Role::AccentSoft)
        .stroke(Role::Accent)
        .stroke_width(RIM)
        .child(capsule)
        .absolute(0.0, 0.0);
    wash.style.align_items = AlignItems::CENTER;
    wash.style.justify_content = JustifyContent::CENTER;
    wash
}

/// What a drop held.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Dropped {
    pub paths: Vec<PathBuf>,
    /// Entries that are not local files.
    pub refused: usize,
}

/// Reads a dropped list; `#` lines are comments (RFC 2483).
pub fn read(bytes: &[u8]) -> Dropped {
    let mut dropped = Dropped::default();
    for line in bytes.split(|byte| *byte == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() || line.starts_with(b"#") {
            continue;
        }
        match std::str::from_utf8(line).ok().map(file_uri::to_path) {
            Some(Ok(path)) => dropped.paths.push(path),
            _ => dropped.refused += 1,
        }
    }
    dropped
}

/// What a drop's local entries come to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// The first media file plays (an image opens in the viewer).
    Open(PathBuf),
    /// A folder the library maps: select it.
    Select(SourceId),
    /// Any other folder: offer it to the folder chooser.
    Offer(PathBuf),
    /// Nothing to act on.
    Nothing,
}

/// The first entry that can be acted on wins; the others have no queue to
/// join. `is_folder` and `source_of` ask the world.
pub fn decide(
    paths: &[PathBuf],
    is_folder: &dyn Fn(&Path) -> bool,
    source_of: &dyn Fn(&Path) -> Option<SourceId>,
) -> Action {
    for path in paths {
        if is_folder(path) {
            return match source_of(path) {
                Some(id) => Action::Select(id),
                None => Action::Offer(path.clone()),
            };
        }
        if MediaKind::classify_path(path).is_some() {
            return Action::Open(path.clone());
        }
    }
    Action::Nothing
}
