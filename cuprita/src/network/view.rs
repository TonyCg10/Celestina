//! The Red page as the approved preview draws it: the connection in use, the
//! Wi-Fi and airplane switches, the networks with signal bars and join,
//! leave and forget, and a switch per VPN.

use celestina_app::controls::RowState;
use celestina_app::{
    controls::{
        button, check_capsule, icon_button, icon_toggle, spinner, tall_row, ButtonKind, Label,
        ToggleGlyph,
    },
    Glide, Key, View, ViewCx,
};
use std::time::Duration;

use celestina_paint::Role;
use celestina_tokens::generated::{control, icon, opacity};
use celestina_ui::{view, DrawPart, DrawShape, Ink};
use cuprita_core::{
    model::{Network as Row, NetworkKind, NetworkState, Security},
    order::signal_bars,
};
use taffy::{AlignItems, JustifyContent, LengthPercentage, LengthPercentageAuto};

use super::{
    airplane_key, disconnect_key, forget_key, join_key, retry_key, row_key, vpn_key, wifi_key,
    State,
};
use crate::{
    cards::{failure_card, hash_of, line, plain_row, secondary_style, section, title_style},
    copy,
};

/// The bars of a Wi-Fi signal: the preview's four, 2 px wide, 3.75 px taller
/// each. Token candidates: none names them.
const BAR_WIDTH: f32 = 2.0;
const BAR_STEP: f32 = 3.75;
/// The glyph box's own spacing between bars.
const BAR_GAP: f32 = 4.0;
const BARS: u8 = 4;
/// A bar lights and dims over this long.
const BAR_GLIDE: Duration = Duration::from_millis(200);
/// The bars sit this far above the glyph box's lower edge (the preview's
/// 2.5 px).
const BARS_LIFT: f32 = 2.5;

/// The glyph a row starts with: signal bars for Wi-Fi, a link for the rest.
fn leading(row: &Row, cx: &ViewCx<'_>) -> View {
    let id = hash_of(row_key(&row.id));
    match (row.kind, row.signal) {
        (NetworkKind::Wifi, signal) => bars(id, signal_bars(signal.unwrap_or(0)), cx),
        _ => view::icon(Key::indexed("cuprita-network-glyph", id), "link", icon::MD)
            .tint(Role::TextHi),
    }
}

/// `lit` of four bars drawn in a glyph-sized box.
fn bars(id: u64, lit: u8, cx: &ViewCx<'_>) -> View {
    let mut node = view::row(Key::indexed("cuprita-network-bars", id))
        .size(icon::MD, icon::MD)
        .gap(BAR_GAP);
    node.style.align_items = AlignItems::FLEX_END;
    node.style.justify_content = JustifyContent::CENTER;
    node.style.flex_shrink = 0.0;
    node.style.padding.bottom = LengthPercentage::length(BARS_LIFT);
    for i in 0..BARS {
        let key = Key::indexed("cuprita-network-bar", id.wrapping_add(u64::from(i)));
        let on = cx.glide(
            key,
            0,
            if i < lit { 1.0 } else { 0.0 },
            Glide::linear(BAR_GLIDE),
        );
        node = node.child(
            view::draw(
                key,
                vec![DrawPart {
                    shape: DrawShape::Plate { radius: 0.0 },
                    ink: Ink::of(Role::TextLo).alpha(
                        opacity::UNAVAILABLE_CONTENT + (1.0 - opacity::UNAVAILABLE_CONTENT) * on,
                    ),
                }],
            )
            .size(BAR_WIDTH, BAR_STEP * f32::from(i + 1)),
        );
    }
    node
}

/// A title over a second line, taking the room the row leaves.
fn words(key: Key, title: &str, second: &str, second_role: Role, cx: &ViewCx<'_>) -> View {
    let id = hash_of(key);
    let mut second_style = secondary_style(cx);
    second_style.role = second_role;
    let mut node = view::col(key).grow().child(
        view::text(
            Key::indexed("cuprita-network-title", id),
            title,
            title_style(cx),
        )
        .elide(),
    );
    node = node.child(
        view::text(
            Key::indexed("cuprita-network-second", id),
            second,
            second_style,
        )
        .elide(),
    );
    node.style.min_size.width = LengthPercentageAuto::length(0.0);
    node
}

/// The second line of a network row (the preview's `SEC` and `NST`).
fn second_line(row: &Row) -> String {
    let security = copy::security_label(row.security);
    match (row.kind, row.state) {
        (NetworkKind::Wifi, NetworkState::Disconnected) => security.to_owned(),
        (NetworkKind::Wifi, state) => {
            format!("{} · {security}", copy::state_label(state))
        }
        (_, state) => copy::state_label(state).to_owned(),
    }
}

fn network_row(row_data: &Row, cx: &ViewCx<'_>) -> View {
    let id = hash_of(row_key(&row_data.id));
    let failed = row_data.state == NetworkState::Failed;
    let mut acts = view::row(Key::indexed("cuprita-network-acts", id)).gap(cx.theme.spacing.xs);
    acts.style.align_items = AlignItems::CENTER;
    if row_data.state == NetworkState::Connecting {
        acts = acts.child(spinner(Key::indexed("cuprita-network-spin", id), cx).fades_in());
    }
    let leave = row_data.state == NetworkState::Connected;
    acts = acts.child(icon_button(
        join_key(&row_data.id),
        if leave { "unlink" } else { "link" },
        Label::new(if leave {
            copy::labels::DISCONNECT
        } else {
            copy::labels::CONNECT
        })
        .off_because(copy::labels::WEP_UNSUPPORTED),
        row_data.security != Security::Wep,
        cx,
    ));
    if row_data.known && row_data.kind == NetworkKind::Wifi {
        acts = acts.child(icon_button(
            forget_key(&row_data.id),
            "user-trash",
            Label::new(copy::labels::FORGET_NETWORK),
            true,
            cx,
        ));
    }
    tall_row(
        row_key(&row_data.id),
        vec![
            leading(row_data, cx),
            words(
                Key::indexed("cuprita-network-words", id),
                &row_data.name,
                &second_line(row_data),
                if failed { Role::Danger } else { Role::TextLo },
                cx,
            ),
            acts,
        ],
        RowState::Control,
        cx,
    )
}

/// The connection in use: its glyph, kind and address, and the button that
/// leaves it.
fn connection_row(row_data: &Row, cx: &ViewCx<'_>) -> View {
    let kind = match row_data.kind {
        NetworkKind::Wifi => copy::KIND_WIFI,
        _ => copy::KIND_WIRED,
    };
    let second = match &row_data.address {
        Some(address) => format!("{kind} · {address}"),
        None => kind.to_owned(),
    };
    let glyph = match row_data.kind {
        NetworkKind::Wifi => "wifi",
        _ => "link",
    };
    let mut node = plain_row(
        Key::named("cuprita-network-connection"),
        false,
        vec![
            view::icon(
                Key::named("cuprita-network-connection-glyph"),
                glyph,
                icon::LG,
            )
            .tint(Role::Accent),
            words(
                Key::named("cuprita-network-connection-words"),
                &row_data.name,
                &second,
                Role::TextLo,
                cx,
            ),
            button(
                disconnect_key(),
                copy::DISCONNECT,
                ButtonKind::Normal,
                true,
                cx,
            ),
        ],
        cx,
    );
    node.style.min_size.height = LengthPercentageAuto::length(cx.theme.metrics.large_row);
    node = node.padding_xy(cx.theme.spacing.sm, control::TWO_LINE_ROW_PADDING);
    node
}

fn connection_section(state: &State, cx: &ViewCx<'_>) -> View {
    let rows = match state.connection() {
        Some(row_data) => vec![connection_row(&row_data, cx)],
        None => vec![line(
            Key::named("cuprita-network-no-connection"),
            false,
            copy::NO_CONNECTION,
            cx,
        )],
    };
    section(0, copy::CONNECTION, rows, cx)
}

/// A row with a title and one control at its end.
fn switch_row(key: Key, separated: bool, title: &str, control: View, cx: &ViewCx<'_>) -> View {
    plain_row(
        key,
        separated,
        vec![
            view::text(
                Key::indexed("cuprita-network-switch-title", hash_of(key)),
                title,
                title_style(cx),
            )
            .grow(),
            control,
        ],
        cx,
    )
}

fn wifi_section(state: &State, cx: &ViewCx<'_>) -> View {
    let wifi = icon_toggle(
        wifi_key(),
        ToggleGlyph::Wifi,
        Label::new(if state.radio_on() {
            copy::labels::WIFI_OFF
        } else {
            copy::labels::WIFI_ON
        })
        .off_because(copy::labels::WIFI_AIRPLANE),
        state.radio_on(),
        !state.airplane_on(),
        cx,
    );
    let airplane = check_capsule(airplane_key(), state.airplane_on(), true, cx);
    section(
        1,
        copy::WIFI,
        vec![
            switch_row(
                Key::named("cuprita-network-wifi-row"),
                false,
                copy::WIFI,
                wifi,
                cx,
            ),
            switch_row(
                Key::named("cuprita-network-airplane-row"),
                true,
                copy::AIRPLANE,
                airplane,
                cx,
            ),
        ],
        cx,
    )
}

fn networks_section(state: &State, cx: &ViewCx<'_>) -> View {
    let others = state.others();
    let rows = if others.is_empty() {
        vec![line(
            Key::named("cuprita-network-none"),
            false,
            copy::NO_NETWORKS,
            cx,
        )]
    } else {
        others.iter().map(|r| network_row(r, cx)).collect()
    };
    section(2, copy::NETWORKS, rows, cx)
}

fn vpn_section(state: &State, cx: &ViewCx<'_>) -> Option<View> {
    let vpns = state.vpns();
    if vpns.is_empty() {
        return None;
    }
    let rows = vpns
        .iter()
        .enumerate()
        .map(|(i, vpn)| {
            let on = vpn.state == NetworkState::Connected;
            switch_row(
                Key::indexed("cuprita-network-vpn-row", hash_of(vpn_key(&vpn.id))),
                i > 0,
                &vpn.name,
                check_capsule(vpn_key(&vpn.id), on, true, cx),
                cx,
            )
        })
        .collect();
    Some(section(3, copy::VPN, rows, cx))
}

/// The page while nothing has been read: each card says so.
fn loading_page(cx: &ViewCx<'_>) -> Vec<View> {
    [(0, copy::CONNECTION), (2, copy::NETWORKS)]
        .into_iter()
        .map(|(index, title)| {
            section(
                index,
                title,
                vec![line(
                    Key::indexed("cuprita-network-loading", index),
                    true,
                    copy::READING_NETWORKS,
                    cx,
                )],
                cx,
            )
        })
        .collect()
}

/// The whole page for `state`.
pub fn page(state: &State, cx: &ViewCx<'_>) -> View {
    let sections = if let Some(error) = state.error() {
        let (title, detail) = copy::network_failure(error);
        vec![failure_card(
            &title,
            &detail,
            copy::NETWORK,
            (retry_key(), copy::RETRY),
            cx,
        )]
    } else if state.loading() {
        loading_page(cx)
    } else {
        let mut sections = vec![
            connection_section(state, cx),
            wifi_section(state, cx),
            networks_section(state, cx),
        ];
        sections.extend(vpn_section(state, cx));
        sections
    };
    crate::cards::page(sections, cx)
}
