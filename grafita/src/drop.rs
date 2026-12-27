//! A `text/uri-list` dropped on the window: local files open as tabs, the
//! rest (web addresses, unreadable names) only count toward a notice; while
//! one hovers, the window wears the accent rim and wash.

use std::path::PathBuf;

use celestina_app::ViewCx;
use celestina_core::file_uri;
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::radius;
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, JustifyContent};

use crate::copy;

/// The rim round the window while files hover. Token candidate.
const RIM: f32 = 2.0;
/// The glyph in the capsule. Token candidate.
const ICON: f32 = 16.0;

pub fn hover_key() -> Key {
    Key::named("grafita-drop")
}

/// The rim, the wash and the capsule over the whole window.
pub fn hover_view(cx: &ViewCx<'_>) -> View {
    let style = TextStyle {
        size: cx.theme.type_scale.row_secondary,
        weight: Weight::Semibold,
        tabular: false,
        role: Role::TextHi,
    };
    let mut capsule = view::row(Key::named("grafita-drop-capsule"))
        .fill(Role::Card)
        .radius(radius::PILL)
        .padding_xy(cx.theme.spacing.lg, cx.theme.spacing.sm)
        .gap(cx.theme.spacing.sm)
        // A plate over the window's content.
        .frosted()
        .child(view::icon(Key::named("icon"), "files", ICON).tint(Role::Accent))
        .child(view::text(Key::named("text"), copy::DROP_TO_OPEN, style));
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

#[cfg(test)]
mod tests {
    use celestina_ui::UiEvent;

    use super::*;
    use crate::{app::Grafita, tabs::tab_key, window_tests};

    fn hovering(app: &Grafita) -> bool {
        let view = window_tests::window(app, window_tests::WIDE);
        window_tests::find(&view, hover_key()).is_some()
    }

    #[test]
    fn files_over_the_window_show_the_rim_until_they_leave_or_land() {
        let mut app = Grafita::new(Vec::new());
        let page = Key::named("grafita-page");
        app.react_event(&UiEvent::DropHover { key: Some(page) });
        assert!(hovering(&app));
        let words = {
            let view = window_tests::window(&app, window_tests::WIDE);
            window_tests::words(&view)
        };
        assert!(words.contains(&copy::DROP_TO_OPEN.to_owned()));
        app.react_event(&UiEvent::DropHover { key: None });
        assert!(!hovering(&app));
        app.react_event(&UiEvent::DropHover { key: Some(page) });
        app.react_event(&UiEvent::Dropped {
            key: page,
            bytes: Vec::new(),
        });
        assert!(!hovering(&app));
    }

    #[test]
    fn a_dragged_tab_shows_no_rim() {
        let mut app = Grafita::new(vec![PathBuf::from("/tmp/a"), PathBuf::from("/tmp/b")]);
        let first = app.tabs().first().map_or(0, |tab| tab.id);
        app.react_event(&UiEvent::DragStart(tab_key(first)));
        app.react_event(&UiEvent::DropHover {
            key: Some(tab_key(first)),
        });
        assert!(!hovering(&app));
    }

    #[test]
    fn local_files_open_and_the_rest_are_counted() {
        let dropped =
            read(b"# comment\r\nfile:///tmp/a%20b.txt\r\nhttps://example.org/x\r\n\xff\n");
        assert_eq!(dropped.paths, vec![PathBuf::from("/tmp/a b.txt")]);
        assert_eq!(dropped.refused, 2);
    }
}
