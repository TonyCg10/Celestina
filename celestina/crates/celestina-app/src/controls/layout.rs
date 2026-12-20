//! The section label, the card and the row (the preview's `.lab`, `.card`
//! and `.row`).
#![forbid(unsafe_code)]

use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{border, opacity, spacing};
use celestina_ui::{fit_end, view, Key, Plate, View};
use taffy::{AlignItems, LengthPercentage, LengthPercentageAuto};

use super::field::part;
use crate::ViewCx;

/// A small upper-case label over a group, in the faintest text, keyed
/// `key` by the app: two labels with the same text and distinct keys do
/// not collide.
///
/// The reference spaces the letters (`SECTION_LETTER_SPACING`); the text
/// style has no letter spacing, so they are set tight.
pub fn section_label(key: Key, text: &str, cx: &ViewCx<'_>) -> View {
    let style = TextStyle {
        size: cx.theme.type_scale.mini,
        weight: Weight::Semibold,
        tabular: false,
        role: Role::TextFaint,
    };
    // The inset is a box's: a text paints from its node's edge.
    let mut label =
        view::row(key).child(view::text(part(key, "text"), &text.to_uppercase(), style));
    label.style.padding.left = LengthPercentage::length(spacing::LG);
    label
}

/// A plate of the window, with its hairline: the compositor blurs behind it
/// strongly (`View::glass_plate`); without that it is the card's fill. When
/// it shrinks, a list in it lost rows: it is drawn shrinking with the rows
/// that slide up.
pub fn card(key: Key, children: Vec<View>, cx: &ViewCx<'_>) -> View {
    view::col(key)
        .fill(Role::Card)
        .glass_plate()
        .radius(cx.theme.radius_lg)
        .padding(spacing::CARD_INSET)
        .eases_height()
        .children(children)
}

/// A focusable, hoverable row with the style's highlight. It is at least a
/// list row tall, and taller when its children are.
pub fn row(key: Key, children: Vec<View>, enabled: bool, cx: &ViewCx<'_>) -> View {
    let mut row = view::row(key)
        .radius(cx.theme.radius_md)
        .padding_xy(spacing::SM, 0.0)
        .gap(spacing::MD)
        .plate(Plate::Row)
        .ring_outside(border::FOCUS)
        .children(children);
    row.style.align_items = AlignItems::CENTER;
    row.style.min_size.height = LengthPercentageAuto::length(spacing::ROW_HEIGHT);
    if enabled {
        row.interactive().focusable()
    } else {
        row.opacity(opacity::DISABLED_CONTENT)
    }
}

/// `text` cut with an ellipsis to fit `room` logical px at type size `size`.
/// A view has no text measure: the cut assumes each glyph as wide as the
/// type is tall, which is more than any glyph is.
pub(crate) fn cut_to_fit(text: &str, room: f32, size: f32) -> String {
    fit_end(text, room, |shown| shown.chars().count() as f32 * size)
}

#[cfg(test)]
mod tests;
