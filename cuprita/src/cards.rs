//! The pieces the grouped-card pages of the sections share (the preview's
//! `.sect`, `.card`, `.row`, `.line` and `.line.err`): a label over a card, a
//! row that holds controls, a line of words or a spinner, the hairline between
//! rows and the error state of a service that cannot be reached.

use celestina_app::{
    controls::{button, card, section as controls_section, spinner, ButtonKind},
    Key, View, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{border, icon, size, spacing};
use celestina_ui::{view, DrawPart, DrawShape, Ink};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto, Position};

/// A regular text style of `size` in `role`.
pub fn text_style(size: f32, role: Role, tabular: bool) -> TextStyle {
    TextStyle {
        size,
        weight: Weight::Regular,
        tabular,
        role,
    }
}

/// The style of a row's title.
pub fn title_style(cx: &ViewCx<'_>) -> TextStyle {
    text_style(cx.theme.type_scale.row_title, Role::TextHi, false)
}

/// The style of a row's second line.
pub fn secondary_style(cx: &ViewCx<'_>) -> TextStyle {
    text_style(cx.theme.type_scale.row_secondary, Role::TextLo, false)
}

/// A row that holds controls and takes no pointer itself (the preview's
/// `hv:false` row), at least a list row tall; `separated` draws the divider
/// over it.
pub fn plain_row(key: Key, separated: bool, children: Vec<View>, cx: &ViewCx<'_>) -> View {
    let mut node = view::row(key)
        .radius(cx.theme.radius_md)
        .padding_xy(spacing::SM, 0.0)
        .gap(spacing::MD)
        .children(children);
    node.style.align_items = AlignItems::CENTER;
    node.style.min_size.height = LengthPercentageAuto::length(spacing::ROW_HEIGHT);
    if separated {
        // The divider is placed against this row's edges.
        node.style.position = Position::Relative;
        node = node.child(divider(key));
    }
    node
}

/// The hairline over a row's top edge, inside its side padding.
pub fn divider(of: Key) -> View {
    let mut line = view::draw(
        Key::indexed("cuprita-divider", hash_of(of)),
        vec![DrawPart {
            shape: DrawShape::Plate { radius: 0.0 },
            ink: Ink::of(Role::Divider),
        }],
    )
    .height(border::HAIRLINE)
    .still();
    line.style.position = Position::Absolute;
    line.style.inset.left = LengthPercentageAuto::length(spacing::SM);
    line.style.inset.right = LengthPercentageAuto::length(spacing::SM);
    line.style.inset.top = LengthPercentageAuto::length(0.0);
    line
}

/// A number that tells keys apart: `key`'s hash.
pub fn hash_of(key: Key) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

/// A label over a card: the preview's `.sect`.
pub fn section(index: u64, title: &str, rows: Vec<View>, cx: &ViewCx<'_>) -> View {
    controls_section(
        Key::indexed("cuprita-section", index),
        title,
        card(Key::indexed("cuprita-section-card", index), rows, cx),
        cx,
    )
}

/// `sections` (each a [`section`]'s view, or one of the section copies of the
/// pages) as the page's cards: one column or two by the window's width.
pub fn page(sections: Vec<View>, cx: &ViewCx<'_>) -> View {
    let width = content_width(cx.size.0);
    let counted = sections
        .into_iter()
        .map(|section| {
            let rows = section
                .children
                .get(1)
                .map_or(1, |card| card.children.len());
            (section, rows)
        })
        .collect();
    celestina_app::page::cards("cuprita", width, counted)
}

/// The room a page has right of its left edge in a window `window_width`
/// wide, less the window margin on the right.
pub fn content_width(window_width: f32) -> f32 {
    (window_width - celestina_app::page::content_start(window_width) - size::WINDOW_MARGIN).max(0.0)
}

/// A line inside a card: a spinner and its words, or just words.
pub fn line(key: Key, spin: bool, text: &str, cx: &ViewCx<'_>) -> View {
    let mut node = view::row(key).gap(spacing::SM);
    node.style.align_items = AlignItems::CENTER;
    node.style.min_size.height = LengthPercentageAuto::length(spacing::ROW_HEIGHT);
    node.style.justify_content = if spin {
        JustifyContent::CENTER
    } else {
        JustifyContent::FLEX_START
    };
    if !spin {
        node = node.padding_xy(spacing::SM, 0.0);
    }
    if spin {
        node = node.child(spinner(Key::indexed("cuprita-spinner", hash_of(key)), cx).fades_in());
    }
    node.child(view::text(
        Key::indexed("cuprita-line-text", hash_of(key)),
        text,
        text_style(cx.theme.type_scale.row_title, Role::TextLo, false),
    ))
}

/// The card of a service that cannot be reached: what it is, and a button to
/// try again (the preview's `.line.err`).
pub fn failure_card(
    title: &str,
    detail: &str,
    card_title: &str,
    retry: (Key, &str),
    cx: &ViewCx<'_>,
) -> View {
    let mut text = view::col(Key::named("cuprita-error-text")).grow();
    text = text
        .child(view::text(
            Key::named("cuprita-error-title"),
            title,
            title_style(cx),
        ))
        .child(view::text(
            Key::named("cuprita-error-detail"),
            detail,
            secondary_style(cx),
        ));
    let mut node = view::row(Key::named("cuprita-error"))
        .gap(spacing::MD)
        .padding_xy(spacing::SM, 0.0)
        .children(vec![
            view::icon(Key::named("cuprita-error-icon"), "circle-alert", icon::MD)
                .tint(Role::Danger),
            text,
            button(retry.0, retry.1, ButtonKind::Normal, true, cx),
        ]);
    node.style.align_items = AlignItems::CENTER;
    node.style.min_size.height = LengthPercentageAuto::length(spacing::ROW_HEIGHT);
    section(0, card_title, vec![node], cx)
}
