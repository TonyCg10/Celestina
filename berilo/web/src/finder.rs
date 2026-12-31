//! The finder's card: the field and its rows over the page, and the scrim that takes the presses
//! around it. The page under it is sunk by [`crate::behind`], not here.

use berilo_settings_ui::current;
use celestina_app::ViewCx;
use celestina_paint::{Role, Weight};
use celestina_ui::{view, Key, View};

use crate::{
    kit::{centred, display_host, floating_card, glyph, line},
    layer, stack,
    suggestions::{k_suggestion, Suggestion},
};

const WIDTH: f32 = 896.0;
/// The room left at each side of a narrower page.
const BESIDE: f32 = 24.0;
/// How far down the card starts, in a window this tall or taller.
const TOP: f32 = 260.0;
const TOP_WINDOW: f32 = 900.0;
const PADDING: f32 = 10.0;
const HEAD: f32 = 48.0;
const ROW: f32 = 46.0;
const BADGE: f32 = 28.0;
const BADGE_RADIUS: f32 = 8.0;
const INSET: f32 = 10.0;
const GAP: f32 = 12.0;

pub fn k_card() -> Key {
    Key::named("finder")
}

pub fn k_scrim() -> Key {
    Key::named("finder-scrim")
}

/// The finder in a page area `page` px wide.
pub fn view(
    field: View,
    items: &[Suggestion],
    selected: usize,
    page: f32,
    cx: &ViewCx<'_>,
) -> View {
    let width = WIDTH.min((page - 2.0 * BESIDE).max(0.0));
    let head = centred(view::row(Key::named("finder-head")))
        .height(HEAD)
        .padding_xy(INSET, 0.0)
        .gap(14.0) // style: allow off the spacing ladder
        .child(glyph(
            Key::named("finder-lead"),
            "search",
            18.0,
            Role::TextLo,
        ))
        .child(field);
    let mut rule = view::row(Key::named("finder-divider"))
        .height(1.0)
        .fill(Role::Divider);
    rule.style.margin.bottom = taffy::LengthPercentageAuto::length(INSET);
    let mut card = floating_card(view::col(k_card()), cx)
        .padding(PADDING)
        .width(width)
        .fades_in()
        .child(head);
    if !items.is_empty() {
        card = card.child(rule);
    }
    // What the padding, the badge and the two gaps of a row leave its texts.
    let room = (width - 2.0 * (PADDING + INSET) - BADGE - 2.0 * GAP).max(0.0);
    for (i, item) in items.iter().enumerate() {
        card = card.child(row(i, item, i == selected, room, cx));
    }
    let mut column = centred(view::col(Key::named("finder-column"))).child(card);
    let top = TOP * (cx.size.1 / TOP_WINDOW).min(1.0);
    column.style.padding.top = taffy::LengthPercentage::length(top);
    stack(Key::named("finder-over"))
        .grow()
        .child(layer(view::row(k_scrim())).at_once().interactive())
        .child(layer(column))
}

fn row(i: usize, item: &Suggestion, selected: bool, room: f32, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.row_secondary;
    let lead = match item {
        Suggestion::History { url, .. }
        | Suggestion::Bookmark { url, .. }
        | Suggestion::Tab { url, .. } => {
            let host = display_host(url);
            let letter: String = host.chars().take(1).flat_map(char::to_uppercase).collect();
            view::text(
                Key::named("finder-letter"),
                &letter,
                crate::kit::text_style(size, Weight::Semibold, Role::TextHi),
            )
        }
        Suggestion::Search { .. } | Suggestion::Engine { .. } => {
            glyph(Key::named("finder-glyph"), item.icon(), 16.0, Role::TextHi)
        }
    };
    let mut badge = centred(view::row(Key::named("finder-badge")))
        .size(BADGE, BADGE)
        .radius(BADGE_RADIUS)
        .fill(Role::ControlPressed)
        .child(lead);
    badge.style.justify_content = taffy::JustifyContent::CENTER;
    badge.style.flex_shrink = 0.0;
    let mut row = centred(view::row(k_suggestion(i)))
        .height(ROW)
        .radius(cx.theme.radius_button)
        .padding_xy(INSET, 0.0)
        .gap(GAP)
        .interactive()
        .child(badge)
        .child(line(
            Key::named("finder-title"),
            item.title(),
            room * 0.6,
            size,
            Weight::Regular,
            Role::TextHi,
        ));
    let sub = item.subtitle();
    // A site with no title in the history is named by its host already.
    if sub != item.title() {
        row = row.child(line(
            Key::named("finder-sub"),
            &format!("— {sub}"),
            room * 0.4,
            size,
            Weight::Regular,
            Role::TextLo,
        ));
    }
    if selected {
        row = current(row, cx.theme.radius_button);
    }
    row
}
