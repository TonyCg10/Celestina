//! The pieces the grouped-card pages of the sections share (the preview's
//! `.sect`, `.card`, `.row`, `.line` and `.line.err`): a label over a card, a
//! row that holds controls, a line of words or a spinner, the hairline between
//! rows and the error state of a service that cannot be reached.

use celestina_app::{
    controls::{button, card, section as controls_section, spinner, ButtonKind},
    Key, View, ViewCx,
};
use celestina_app_pieces::{self as pieces, Cut, Lead, RowSpec, State};
use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_tokens::generated::{border, icon};
use celestina_ui::{view, DrawPart, DrawShape, Ink};
use taffy::{AlignItems, FlexWrap, JustifyContent, LengthPercentageAuto, Position};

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
        .padding_xy(cx.theme.spacing.sm, 0.0)
        .gap(cx.theme.spacing.md)
        .children(children);
    node.style.align_items = AlignItems::CENTER;
    node.style.min_size.height = LengthPercentageAuto::length(cx.theme.metrics.window_row);
    if separated {
        // The divider is placed against this row's edges.
        node.style.position = Position::Relative;
        node = node.child(divider(key, cx));
    }
    node
}

/// The suite's list row holding controls, with no pointer of its own: a title,
/// an optional detail under it and the controls at the end, which go below
/// when the card is too narrow; `separated` draws the divider over it.
pub fn control_row(
    key: Key,
    separated: bool,
    title: &str,
    detail: Option<&str>,
    controls: Vec<View>,
    cx: &ViewCx<'_>,
) -> View {
    let spec = RowSpec {
        lead: Lead::None,
        title,
        detail,
        detail_cut: Cut::Wrap,
        selected: false,
        enabled: true,
        trailing: controls,
    };
    let mut node = pieces::row(key, spec, cx);
    node.interactive = false;
    node.focusable = false;
    node.style.flex_wrap = FlexWrap::Wrap;
    if separated {
        node = node.child(divider(key, cx));
    }
    node
}

/// A failure inside a card: its icon, what failed, what it was about (a path,
/// cut in the middle) and a button to try again.
pub fn failure_row(
    key: Key,
    title: &str,
    path: Option<&str>,
    retry: (Key, &str),
    cx: &ViewCx<'_>,
) -> View {
    let glyph = view::icon(
        Key::indexed("cuprita-failure-icon", hash_of(key)),
        "circle-alert",
        icon::MD,
    )
    .tint(Role::Danger);
    let spec = RowSpec {
        lead: Lead::View(glyph),
        title,
        detail: path,
        detail_cut: Cut::Middle,
        selected: false,
        enabled: true,
        trailing: vec![button(retry.0, retry.1, ButtonKind::Normal, true, cx)],
    };
    let mut node = pieces::row(key, spec, cx);
    node.interactive = false;
    node.focusable = false;
    node
}

/// The hairline over a row's top edge, inside its side padding.
pub fn divider(of: Key, cx: &ViewCx<'_>) -> View {
    let mut line = view::draw(
        Key::indexed("cuprita-divider", hash_of(of)),
        vec![DrawPart {
            shape: DrawShape::Plate { radius: 0.0 },
            ink: Ink::of(Role::Divider),
        }],
    )
    .height(border::HAIRLINE);
    line.style.position = Position::Absolute;
    line.style.inset.left = LengthPercentageAuto::length(cx.theme.spacing.sm);
    line.style.inset.right = LengthPercentageAuto::length(cx.theme.spacing.sm);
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
    let width = content_width(cx.theme, cx.size.0);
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

/// The room the page frame gives a page in a window `window_width` wide: from
/// the title's line to the window margin.
pub fn content_width(theme: &Theme, window_width: f32) -> f32 {
    let start = celestina_app::page::content_start(theme, window_width);
    (window_width - start - theme.metrics.window_margin).max(0.0)
}

/// A line inside a card: a spinner and its words, or just words.
pub fn line(key: Key, spin: bool, text: &str, cx: &ViewCx<'_>) -> View {
    let mut node = view::row(key).gap(cx.theme.spacing.sm);
    node.style.align_items = AlignItems::CENTER;
    node.style.min_size.height = LengthPercentageAuto::length(cx.theme.metrics.window_row);
    node.style.justify_content = if spin {
        JustifyContent::CENTER
    } else {
        JustifyContent::FLEX_START
    };
    if !spin {
        node = node.padding_xy(cx.theme.spacing.sm, 0.0);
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

/// The card of a section that cannot work: what it is, and a button to try
/// again.
pub fn failure_card(
    title: &str,
    detail: &str,
    card_title: &str,
    retry: (Key, &str),
    cx: &ViewCx<'_>,
) -> View {
    let spec = State {
        icon: "circle-alert",
        busy: false,
        phrase: title,
        explanation: Some(detail),
        action: Some(button(retry.0, retry.1, ButtonKind::Normal, true, cx)),
    };
    section(0, card_title, vec![pieces::state("cuprita", spec, cx)], cx)
}
