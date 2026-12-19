//! The quick look of a text file: the first 128 KiB, lossily decoded, as
//! monospace lines beside their numbers. Read-only; `Editar` opens the file
//! in the embedded editor.

use std::{io::Read, path::Path};

use celestina_app::{
    controls::EDITOR_LINE_HEIGHT,
    list::{list, ListOutcome, ListState, Rows},
    Key, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{radius, spacing};
use celestina_ui::{view, KeyMods, ListKey, View};

/// How much of the file is read.
pub const SAMPLE_BYTES: u64 = 128 * 1024;
/// A line is cut here: one very long line must not be shaped whole (token
/// candidate).
const MAX_COLUMNS: usize = 400;
/// A monospace glyph's advance, in type sizes (token candidate).
const MONO_ADVANCE: f32 = 0.62;

pub fn list_key() -> Key {
    Key::named("sid-ql-text")
}

/// The first screenful or two of a regular file, decoded lossily; `None` for
/// a binary file (a NUL in the sample) or one that cannot be read. Blocking:
/// workers only. A FIFO is never opened.
pub fn read_sample(path: &Path) -> Option<String> {
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut sample = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(SAMPLE_BYTES)
        .read_to_end(&mut sample)
        .ok()?;
    if sample.contains(&0) {
        return None;
    }
    Some(String::from_utf8_lossy(&sample).into_owned())
}

/// The sample as lines, and where the person has scrolled.
#[derive(Debug, Default)]
pub struct Sample {
    lines: Vec<String>,
    pub list: ListState,
    /// The panel's text height and a line's, as the last frame drew them.
    shown: std::cell::Cell<(f32, f32)>,
}

impl Sample {
    pub fn new(text: &str) -> Sample {
        Sample {
            lines: text.lines().map(cut).collect(),
            list: ListState::new(),
            shown: std::cell::Cell::new((0.0, 1.0)),
        }
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// Home, End and the page keys scroll; the others are the sheet's.
    pub fn key(&mut self, key: ListKey, mods: KeyMods) -> bool {
        let (viewport, line_height) = self.shown.get();
        if !matches!(
            key,
            ListKey::Home | ListKey::End | ListKey::PageUp | ListKey::PageDown
        ) {
            return false;
        }
        let rows = Rows::Uniform {
            count: self.lines.len(),
            height: line_height,
        };
        self.list.key(key, mods, rows, viewport) == ListOutcome::Moved
    }

    /// The lines in a panel `size` (width, height): a gutter of right-aligned
    /// numbers, then the text.
    pub fn view(&self, size: (f32, f32), cx: &ViewCx<'_>) -> View {
        let px = cx.theme.type_scale.body;
        let line_height = px * EDITOR_LINE_HEIGHT;
        let digits = self.lines.len().max(1).to_string().len();
        let style = |role: Role| TextStyle {
            size: px,
            weight: Weight::Mono,
            tabular: true,
            role,
        };
        let inner = (
            (size.0 - 2.0 * spacing::MD).max(0.0),
            (size.1 - 2.0 * spacing::MD).max(0.0),
        );
        self.shown.set((inner.1, line_height));
        let gutter = digits as f32 * px * MONO_ADVANCE + spacing::MD;
        let body = list(
            list_key(),
            &self.list,
            Rows::Uniform {
                count: self.lines.len(),
                height: line_height,
            },
            inner.1,
            |at| {
                let number = format!("{:>digits$}", at + 1);
                view::row(Key::indexed("sid-ql-line", at as u64))
                    .height(line_height)
                    .children([
                        view::text(
                            Key::indexed("sid-ql-no", at as u64),
                            &number,
                            style(Role::TextLo),
                        )
                        .width(gutter),
                        view::text(
                            Key::indexed("sid-ql-code", at as u64),
                            &self.lines[at],
                            style(Role::TextHi),
                        ),
                    ])
            },
        );
        view::col(Key::named("sid-ql-sample"))
            .fill(Role::Card)
            .radius(radius::MD)
            .padding(spacing::MD)
            .size(size.0, size.1)
            .clip()
            .child(body)
    }
}

fn cut(line: &str) -> String {
    match line.char_indices().nth(MAX_COLUMNS) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line.to_owned(),
    }
}
