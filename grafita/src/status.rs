//! The status line under the text: the caret, what the window is doing, the
//! container caption of an imported document (spec "Window") and the text
//! size as a percentage (zoom).

use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_ui::{view, Key, View};
use taffy::AlignItems;

use crate::copy;

/// The height of the line. Token candidate: none names it.
pub const HEIGHT: f32 = 28.0;
/// The icon before the container caption. Token candidate.
const CAPTION_ICON: f32 = 13.0;

/// What the line says after the caret.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Text {
    #[default]
    Idle,
    Busy,
    Info(String),
    Error(String),
}

/// The status line of the active tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    /// 1-based.
    pub line: usize,
    /// 1-based, in characters.
    pub column: usize,
    pub text: Text,
    /// What an imported document sits in («PDF», «EPUB»…), as the core names it.
    pub container: Option<String>,
}

impl Default for Status {
    fn default() -> Status {
        Status {
            line: 1,
            column: 1,
            text: Text::Idle,
            container: None,
        }
    }
}

impl Status {
    /// The caret of an editor at `(line, byte)` (0-based) of its text.
    pub fn set_caret(&mut self, line: usize, text_of_line: &str, byte: usize) {
        let before = text_of_line.get(..byte).unwrap_or(text_of_line);
        self.line = line + 1;
        self.column = before.chars().count() + 1;
    }
}

fn caption(role: Role, theme: &Theme, mono: bool) -> TextStyle {
    TextStyle {
        size: theme.type_scale.caption,
        weight: if mono { Weight::Mono } else { Weight::Regular },
        tabular: mono,
        role,
    }
}

/// `font_size` against `grafita-core`'s default, rounded to a whole percent.
fn zoom_percent(font_size: u32) -> u32 {
    let default = grafita_core::preferences::DEFAULT_FONT_SIZE;
    (font_size * 100 + default / 2) / default
}

/// The line, as wide as its parent, for text `font_size` points large.
pub fn view(theme: &Theme, status: &Status, font_size: u32) -> View {
    // The line sits on the window's bottom edge: its text lifts as the corner rounds.
    let inset = celestina_app_kit::size::corner_inset(theme.metrics.radius.window);
    let mut row = view::row(Key::named("grafita-status"))
        .height(HEIGHT)
        .padding_sides(
            0.0,
            inset,
            inset - celestina_app_kit::size::corner_inset(0.0),
        )
        .gap(theme.spacing.md)
        .child(
            view::text(
                Key::named("grafita-status-caret"),
                &copy::caret(status.line, status.column),
                caption(Role::TextLo, theme, true),
            )
            .shrink(0.0),
        );
    row.style.align_items = AlignItems::CENTER;
    let (words, role) = match &status.text {
        Text::Idle => (None, Role::TextLo),
        Text::Busy => (Some(copy::BUSY), Role::TextLo),
        Text::Info(text) => (Some(text.as_str()), Role::TextLo),
        Text::Error(text) => (Some(text.as_str()), Role::Danger),
    };
    if let Some(words) = words {
        row = row.child(
            view::text(
                Key::named("grafita-status-text"),
                words,
                caption(role, theme, false),
            )
            .elide()
            .min_width(0.0),
        );
    }
    if let Some(container) = &status.container {
        let mut end = view::row(Key::named("grafita-status-container"))
            .gap(theme.spacing.xs)
            .child(view::icon(Key::named("icon"), "file-text", CAPTION_ICON).tint(Role::TextLo))
            .child(view::text(
                Key::named("text"),
                container,
                caption(Role::TextLo, theme, false),
            ));
        end.style.align_items = AlignItems::CENTER;
        // The caption and the zoom sit at the line's far end.
        end.style.margin.left = taffy::LengthPercentageAuto::auto();
        row = row.child(end);
    }
    let mut zoom = view::text(
        zoom_key(),
        &copy::zoom(zoom_percent(font_size)),
        caption(Role::TextLo, theme, true),
    );
    // A long message gives way, never the percentage.
    zoom.style.flex_shrink = 0.0;
    if status.container.is_none() {
        zoom.style.margin.left = taffy::LengthPercentageAuto::auto();
    }
    row.child(zoom)
}

fn zoom_key() -> Key {
    Key::named("grafita-status-zoom")
}

#[cfg(test)]
mod tests {
    use celestina_app::controls::testing::{laid_out, rect_of};
    use celestina_paint::Theme;
    use celestina_ui::View;
    use grafita_core::preferences::DEFAULT_FONT_SIZE;

    use super::{view, zoom_key, Status};
    use crate::window_tests;

    fn line(status: &Status, size: u32) -> View {
        window_tests::surface_view(window_tests::WIDE, |_| view(&Theme::dark(), status, size))
    }

    #[test]
    fn the_line_ends_with_the_text_size_against_the_default() {
        let status = Status::default();
        for (size, words) in [
            (DEFAULT_FONT_SIZE, "100\u{a0}%"),
            (14, "127\u{a0}%"),
            (9, "82\u{a0}%"),
        ] {
            assert!(
                window_tests::words(&line(&status, size))
                    .iter()
                    .any(|w| w == words),
                "{size}"
            );
        }
        let tree = laid_out(line(&status, 14), window_tests::WIDE);
        let row = rect_of(&tree, celestina_ui::Key::named("grafita-status"));
        let zoom = rect_of(&tree, zoom_key());
        assert!(
            row.x + row.w - zoom.x - zoom.w
                <= celestina_app_kit::size::corner_inset(Theme::dark().metrics.radius.window) + 0.5,
            "{zoom:?} at the end of {row:?}"
        );
        let imported = Status {
            container: Some("PDF".into()),
            ..Status::default()
        };
        let tree = laid_out(line(&imported, 14), window_tests::WIDE);
        let caption = rect_of(&tree, celestina_ui::Key::named("grafita-status-container"));
        assert!(
            caption.x + caption.w <= rect_of(&tree, zoom_key()).x,
            "the container first"
        );
    }
}
