//! The section label, the card and the row (the preview's `.lab`, `.card`
//! and `.row`). `celestina-app` re-exports them from `controls`.
#![forbid(unsafe_code)]

use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{border, control, opacity};
use celestina_ui::{view, Key, Plate, View};
use taffy::{AlignItems, LengthPercentage, LengthPercentageAuto};

use crate::ViewCx;

/// A small upper-case label over a group, in the faintest text, keyed
/// `key` by the app: two labels with the same text and distinct keys do
/// not collide. It starts where a row's text does and leaves a gap below.
pub fn section_label(key: Key, text: &str, cx: &ViewCx<'_>) -> View {
    let style = TextStyle {
        size: cx.theme.type_scale.mini,
        weight: Weight::Label,
        tabular: false,
        role: Role::TextFaint,
    };
    // The inset is a box's: a text paints from its node's edge.
    let mut label =
        view::row(key).child(view::text(part(key, "text"), &text.to_uppercase(), style));
    label.style.padding.left = LengthPercentage::length(control::SECTION_LABEL_INSET);
    label.style.padding.bottom = LengthPercentage::length(control::SECTION_LABEL_GAP_BELOW);
    label
}

/// A label above its `card`, `SECTION_GAP` below whatever precedes it in
/// the column. The page's first section uses [`first_section`].
pub fn section(key: Key, text: &str, card: View, cx: &ViewCx<'_>) -> View {
    let mut section = first_section(key, text, card, cx);
    section.style.margin.top = LengthPercentageAuto::length(control::SECTION_GAP);
    section
}

/// A [`section`] with nothing above it.
pub fn first_section(key: Key, text: &str, card: View, cx: &ViewCx<'_>) -> View {
    view::col(key)
        .child(section_label(part(key, "label"), text, cx))
        .child(card)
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
        .padding(cx.theme.metrics.plate_padding)
        .eases_height()
        .children(children)
}

/// What a row is to the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    /// A control: focusable, hoverable, activates.
    Control,
    /// Not a control, but its content may be live (a button inside it):
    /// full ink, no hover, not focusable.
    Static,
    /// A control that is off: dimmed, takes no input.
    Disabled,
}

/// A row with the style's highlight when it is a control. It is at least a
/// list row tall, and taller when its children are.
pub fn row(key: Key, children: Vec<View>, state: RowState, cx: &ViewCx<'_>) -> View {
    let mut row = view::row(key)
        .radius(cx.theme.radius_md)
        .padding_xy(cx.theme.spacing.sm, 0.0)
        .gap(cx.theme.spacing.md)
        .plate(Plate::Row)
        .ring_outside(border::FOCUS)
        .children(children);
    row.style.align_items = AlignItems::CENTER;
    row.style.min_size.height = LengthPercentageAuto::length(cx.theme.metrics.window_row);
    match state {
        RowState::Control => row.interactive().focusable(),
        RowState::Static => row,
        RowState::Disabled => row.opacity(opacity::DISABLED_CONTENT),
    }
}

/// A [`row`] for two lines of text: at least `large_row` tall, padded
/// `control.twoLineRowPadding` above and below so a tall lead (a cover) keeps
/// room.
pub fn tall_row(key: Key, children: Vec<View>, state: RowState, cx: &ViewCx<'_>) -> View {
    let mut node = row(key, children, state, cx)
        .padding_xy(cx.theme.spacing.sm, control::TWO_LINE_ROW_PADDING);
    node.style.min_size.height = LengthPercentageAuto::length(cx.theme.metrics.large_row);
    node
}

fn part(key: Key, name: &str) -> Key {
    Key::named(&format!("{key:?}/{name}"))
}
