//! The status line under the text: the caret, what the window is doing, and
//! the container caption of an imported document (spec "Window").

use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_tokens::generated::spacing;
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

/// The line, as wide as its parent.
pub fn view(theme: &Theme, status: &Status) -> View {
    let mut row = view::row(Key::named("grafita-status"))
        .height(HEIGHT)
        .padding_xy(spacing::MD, 0.0)
        .gap(spacing::MD)
        .child(view::text(
            Key::named("grafita-status-caret"),
            &copy::caret(status.line, status.column),
            caption(Role::TextLo, theme, true),
        ));
    row.style.align_items = AlignItems::CENTER;
    let (words, role) = match &status.text {
        Text::Idle => (None, Role::TextLo),
        Text::Busy => (Some(copy::BUSY), Role::TextLo),
        Text::Info(text) => (Some(text.as_str()), Role::TextLo),
        Text::Error(text) => (Some(text.as_str()), Role::Danger),
    };
    if let Some(words) = words {
        row = row.child(view::text(
            Key::named("grafita-status-text"),
            words,
            caption(role, theme, false),
        ));
    }
    if let Some(container) = &status.container {
        let mut end = view::row(Key::named("grafita-status-container"))
            .gap(spacing::XS)
            .child(view::icon(Key::named("icon"), "file-text", CAPTION_ICON).tint(Role::TextLo))
            .child(view::text(
                Key::named("text"),
                container,
                caption(Role::TextLo, theme, false),
            ));
        end.style.align_items = AlignItems::CENTER;
        // The caption sits at the line's far end.
        end.style.margin.left = taffy::LengthPercentageAuto::auto();
        row = row.child(end);
    }
    row
}
