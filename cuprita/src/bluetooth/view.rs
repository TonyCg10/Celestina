//! The Bluetooth page as the approved preview draws it: a card with the
//! adapter's switch and the search, and a card with a row per device (its
//! icon, name, state, battery, and the buttons that pair, connect or
//! disconnect and open its menu).

use celestina_app::{
    controls::{
        button, card, icon_button, icon_toggle, row, section_label, spinner, ButtonKind, Label,
        ToggleGlyph,
    },
    Key, View, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{border, icon, spacing};
use celestina_ui::{view, DrawPart, DrawShape, Ink};
use cuprita_core::{
    error::BluetoothError,
    model::{BluetoothDevice, DeviceKind},
};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto, Position};

use super::{action_key, devices_key, more_key, power_key, retry_key, row_key, search_key, State};
use crate::copy;

fn text_style(size: f32, role: Role, tabular: bool) -> TextStyle {
    TextStyle {
        size,
        weight: Weight::Regular,
        tabular,
        role,
    }
}

fn title_style(cx: &ViewCx<'_>) -> TextStyle {
    text_style(cx.theme.type_scale.row_title, Role::TextHi, false)
}

fn hash_of(key: Key) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    hasher.finish()
}

/// The hairline over a row's top edge, inside its side padding.
fn divider(of: Key) -> View {
    let mut line = view::draw(
        Key::indexed("cuprita-bt-divider", hash_of(of)),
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

/// A row that holds controls and takes no pointer itself, at least a list
/// row tall; `separated` draws the divider over it.
fn plain_row(key: Key, separated: bool, children: Vec<View>, cx: &ViewCx<'_>) -> View {
    let mut node = view::row(key)
        .radius(cx.theme.radius_md)
        .padding_xy(spacing::SM, 0.0)
        .gap(spacing::MD)
        .children(children);
    node.style.align_items = AlignItems::CENTER;
    node.style.min_size.height = LengthPercentageAuto::length(spacing::ROW_HEIGHT);
    if separated {
        node.style.position = Position::Relative;
        node = node.child(divider(key));
    }
    node
}

/// A label over a card: the preview's `.sect`.
fn section(index: u64, title: &str, rows: Vec<View>, cx: &ViewCx<'_>) -> View {
    let card_key = if index == 1 {
        devices_key()
    } else {
        Key::indexed("cuprita-bt-card", index)
    };
    view::col(Key::indexed("cuprita-bt-section", index))
        .gap(spacing::SM)
        .child(section_label(
            Key::indexed("cuprita-bt-label", index),
            title,
            cx,
        ))
        .child(card(card_key, rows, cx))
}

/// A line inside a card: a spinner and its words, or just words.
fn line(key: Key, spin: bool, text: &str, cx: &ViewCx<'_>) -> View {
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
        node = node.child(spinner(Key::indexed("cuprita-bt-spinner", hash_of(key)), cx).fades_in());
    }
    node.child(view::text(
        Key::indexed("cuprita-bt-line-text", hash_of(key)),
        text,
        text_style(cx.theme.type_scale.row_title, Role::TextLo, false),
    ))
}

/// The suite's icon for a kind of device (the preview's).
fn kind_icon(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Audio => "media-volume",
        DeviceKind::Input => "gamepad-2",
        DeviceKind::Phone => "phone",
        DeviceKind::Computer => "monitor",
        DeviceKind::Other => "bluetooth",
    }
}

/// What a device row says under its name.
fn device_state(device: &BluetoothDevice, pairing: bool) -> &'static str {
    if pairing {
        copy::PAIRING
    } else if device.connected {
        copy::CONNECTED
    } else if device.paired {
        copy::PAIRED
    } else {
        copy::NOT_PAIRED
    }
}

fn device_row(state: &State, device: &BluetoothDevice, cx: &ViewCx<'_>) -> View {
    let address = device.address.as_str();
    let id = hash_of(row_key(address));
    let pairing = state.pairing() == Some(address);
    let busy = state.busy(address);
    let text = view::col(Key::indexed("cuprita-bt-device-text", id))
        .child(view::text(
            Key::indexed("cuprita-bt-device-name", id),
            &device.name,
            title_style(cx),
        ))
        .child(view::text(
            Key::indexed("cuprita-bt-device-state", id),
            device_state(device, pairing),
            text_style(cx.theme.type_scale.row_secondary, Role::TextLo, false),
        ))
        .grow();
    let mut children = vec![
        view::icon(
            Key::indexed("cuprita-bt-device-icon", id),
            kind_icon(device.kind),
            icon::MD,
        )
        .tint(Role::TextHi),
        text,
    ];
    if let Some(battery) = device.battery {
        children.push(view::text(
            Key::indexed("cuprita-bt-device-battery", id),
            &copy::percent_label(battery),
            text_style(cx.theme.type_scale.row_secondary, Role::TextLo, true),
        ));
    }
    if pairing {
        children.push(spinner(Key::indexed("cuprita-bt-device-spinner", id), cx).fades_in());
    }
    let (glyph, name) = if !device.paired {
        ("plus", copy::labels::PAIR)
    } else if device.connected {
        ("unlink", copy::labels::DISCONNECT)
    } else {
        ("link", copy::labels::CONNECT)
    };
    children.push(icon_button(
        action_key(address),
        glyph,
        Label::new(name).off_because(copy::labels::WAIT_FOR_IT),
        !busy,
        cx,
    ));
    if device.paired {
        children.push(icon_button(
            more_key(address),
            "chevron-down",
            Label::new(copy::labels::MORE_OPTIONS),
            true,
            cx,
        ));
    }
    row(row_key(address), children, true, cx)
}

/// The card with the adapter's switch and the search.
fn adapter_section(state: &State, cx: &ViewCx<'_>) -> View {
    let powered = state.powered();
    let switch = plain_row(
        Key::named("cuprita-bt-power-row"),
        false,
        vec![
            view::text(
                Key::named("cuprita-bt-power-title"),
                copy::BLUETOOTH,
                title_style(cx),
            )
            .grow(),
            icon_toggle(
                power_key(),
                ToggleGlyph::Bluetooth,
                Label::new(if powered {
                    copy::labels::BLUETOOTH_OFF
                } else {
                    copy::labels::BLUETOOTH_ON
                }),
                powered,
                true,
                cx,
            ),
        ],
        cx,
    );
    let searching = powered && state.discovering();
    let mut search_children = vec![view::text(
        Key::named("cuprita-bt-search-title"),
        if searching {
            copy::SEARCHING
        } else {
            copy::NEARBY_DEVICES
        },
        title_style(cx),
    )
    .grow()];
    if searching {
        search_children.push(spinner(Key::named("cuprita-bt-search-spinner"), cx).fades_in());
    }
    search_children.push(button(
        search_key(),
        if searching {
            copy::STOP_SEARCH
        } else {
            copy::SEARCH
        },
        ButtonKind::Normal,
        powered,
        cx,
    ));
    let search = plain_row(
        Key::named("cuprita-bt-search-row"),
        true,
        search_children,
        cx,
    );
    section(0, copy::BLUETOOTH, vec![switch, search], cx)
}

/// The card with a row per device.
fn devices_section(state: &State, cx: &ViewCx<'_>) -> View {
    let devices = state.devices();
    let rows = if state.loading() {
        vec![line(
            Key::named("cuprita-bt-loading"),
            true,
            copy::SEARCHING,
            cx,
        )]
    } else if devices.is_empty() {
        vec![line(
            Key::named("cuprita-bt-no-devices"),
            false,
            copy::NO_DEVICES,
            cx,
        )]
    } else {
        devices.iter().map(|d| device_row(state, d, cx)).collect()
    };
    section(1, copy::DEVICES, rows, cx)
}

/// The page when the service cannot be reached: what it is, and a button to
/// try again.
fn error_page(error: &BluetoothError, cx: &ViewCx<'_>) -> Vec<View> {
    let (title, detail) = copy::bluetooth_failure(error);
    let text = view::col(Key::named("cuprita-bt-error-text"))
        .child(view::text(
            Key::named("cuprita-bt-error-title"),
            &title,
            title_style(cx),
        ))
        .child(view::text(
            Key::named("cuprita-bt-error-detail"),
            &detail,
            text_style(cx.theme.type_scale.row_secondary, Role::TextLo, false),
        ))
        .grow();
    let mut line = view::row(Key::named("cuprita-bt-error"))
        .gap(spacing::MD)
        .padding_xy(spacing::SM, 0.0)
        .children(vec![
            view::icon(
                Key::named("cuprita-bt-error-icon"),
                "circle-alert",
                icon::MD,
            )
            .tint(Role::Danger),
            text,
            button(retry_key(), copy::RETRY, ButtonKind::Normal, true, cx),
        ]);
    line.style.align_items = AlignItems::CENTER;
    line.style.min_size.height = LengthPercentageAuto::length(spacing::ROW_HEIGHT);
    vec![section(0, copy::BLUETOOTH, vec![line], cx)]
}

/// The whole page for `state`.
pub fn page(state: &State, cx: &ViewCx<'_>) -> View {
    let sections = if let Some(error) = state.error() {
        error_page(error, cx)
    } else {
        vec![adapter_section(state, cx), devices_section(state, cx)]
    };
    view::col(Key::named("cuprita-bt"))
        .gap(spacing::CARD_GAP)
        .children(sections)
}
