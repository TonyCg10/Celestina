//! The section label, the card and the row (the preview's `.lab`, `.card`
//! and `.row`).
#![forbid(unsafe_code)]

use std::hash::{DefaultHasher, Hash, Hasher};

use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{border, opacity, radius, spacing};
use celestina_ui::{view, Key, Plate, View};
use taffy::{AlignItems, LengthPercentage, LengthPercentageAuto};

use super::field::part;
use crate::ViewCx;

/// A key for a node the app does not name, derived from what it holds.
fn derived(part: &'static str, held: impl Hash) -> Key {
    let mut hasher = DefaultHasher::new();
    held.hash(&mut hasher);
    Key::indexed(part, hasher.finish())
}

/// A small upper-case label over a group, in the faintest text. Its key
/// comes from `text`: two labels in one parent with the same text would
/// share it.
///
/// The reference spaces the letters (`SECTION_LETTER_SPACING`); the text
/// style has no letter spacing, so they are set tight.
pub fn section_label(text: &str, cx: &ViewCx<'_>) -> View {
    let style = TextStyle {
        size: cx.theme.type_scale.mini,
        weight: Weight::Semibold,
        tabular: false,
        role: Role::TextFaint,
    };
    // The inset is a box's: a text paints from its node's edge.
    let key = derived("section-label", text);
    let mut label =
        view::row(key).child(view::text(part(key, "text"), &text.to_uppercase(), style));
    label.style.padding.left = LengthPercentage::length(spacing::LG);
    label
}

/// A level 1 surface with its hairline.
pub fn card(key: Key, children: Vec<View>, _cx: &ViewCx<'_>) -> View {
    view::col(key)
        .fill(Role::Card)
        .radius(radius::LG)
        .padding(spacing::CARD_INSET)
        .children(children)
}

/// A focusable, hoverable row with the style's highlight. It is at least a
/// list row tall, and taller when its children are.
pub fn row(key: Key, children: Vec<View>, enabled: bool, _cx: &ViewCx<'_>) -> View {
    let mut row = view::row(key)
        .radius(radius::MD)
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

#[cfg(test)]
mod tests;
