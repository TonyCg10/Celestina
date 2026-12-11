//! The content column: at most 720 px wide, centred in the room the content
//! area has (the approved preview's column, `contentColumnMax`).

use celestina_tokens::generated::{control, size, spacing};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, Dimension, LengthPercentage, LengthPercentageAuto};

/// The key of the column that holds a page's content.
pub fn key() -> Key {
    Key::named("cuprita-column")
}

/// The key of the area the column is centred in.
pub fn wrap_key() -> Key {
    Key::named("cuprita-column-wrap")
}

/// `content` in the column, centred in an area `available` px wide (what the
/// window leaves beside the list) with the window margin on its right and
/// bottom and the preview's smaller margin on its left, where the list ends.
///
/// The width is stated because `scroll_area` lays its content out against the
/// root's width, not its parent's (a trait of the toolkit): without it the
/// area would be as wide as the whole window.
pub fn view(content: Vec<View>, available: f32) -> View {
    let mut column = view::col(key()).gap(spacing::CARD_GAP).children(content);
    column.style.size.width = Dimension::percent(1.0);
    column.style.max_size.width = LengthPercentageAuto::length(control::CONTENT_COLUMN_MAX);
    let mut wrap = view::col(wrap_key())
        .width(available)
        .padding_sides(0.0, size::WINDOW_MARGIN, size::WINDOW_MARGIN)
        .child(column);
    wrap.style.padding.left = LengthPercentage::length(spacing::SM);
    wrap.style.align_items = AlignItems::CENTER;
    wrap
}
