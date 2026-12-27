//! The Bluetooth page as the approved preview draws it: a card with the
//! adapter's switch and the search, and a card with a row per device (its
//! icon, name, state, battery, and the buttons that pair, connect or
//! disconnect and open its menu).

use celestina_app::controls::RowState;
use celestina_app::{
    controls::{
        button, card, icon_button, icon_toggle, section as controls_section, spinner, tall_row,
        ButtonKind, Label, ToggleGlyph,
    },
    Key, View, ViewCx,
};
use celestina_paint::Role;
use celestina_tokens::generated::icon;
use celestina_ui::view;
use cuprita_core::model::{BluetoothDevice, DeviceKind};

use super::{action_key, devices_key, more_key, power_key, retry_key, row_key, search_key, State};
use crate::{
    cards::{control_row, failure_card, hash_of, line, secondary_style, text_style, title_style},
    copy,
};

/// A label over a card, the device card keyed for the focus scope.
fn bt_section(index: u64, title: &str, rows: Vec<View>, cx: &ViewCx<'_>) -> View {
    let card_key = if index == 1 {
        devices_key()
    } else {
        Key::indexed("cuprita-bt-card", index)
    };
    controls_section(
        Key::indexed("cuprita-bt-section", index),
        title,
        card(card_key, rows, cx),
        cx,
    )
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
        .child(
            view::text(
                Key::indexed("cuprita-bt-device-name", id),
                &device.name,
                title_style(cx),
            )
            .elide(),
        )
        .child(view::text(
            Key::indexed("cuprita-bt-device-state", id),
            device_state(device, pairing),
            secondary_style(cx),
        ))
        .grow()
        .min_width(0.0);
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
    tall_row(row_key(address), children, RowState::Control, cx)
}

/// The card with the adapter's switch and the search.
fn adapter_section(state: &State, cx: &ViewCx<'_>) -> View {
    let powered = state.powered();
    let toggle = icon_toggle(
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
    );
    let switch = control_row(
        Key::named("cuprita-bt-power-row"),
        false,
        copy::BLUETOOTH,
        None,
        vec![toggle],
        cx,
    );
    let searching = powered && state.discovering();
    let mut controls = Vec::new();
    if searching {
        controls.push(spinner(Key::named("cuprita-bt-search-spinner"), cx).fades_in());
    }
    controls.push(button(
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
    let search = control_row(
        Key::named("cuprita-bt-search-row"),
        true,
        if searching {
            copy::SEARCHING
        } else {
            copy::NEARBY_DEVICES
        },
        None,
        controls,
        cx,
    );
    bt_section(0, copy::BLUETOOTH, vec![switch, search], cx)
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
    bt_section(1, copy::DEVICES, rows, cx)
}

/// The whole page for `state`.
pub fn page(state: &State, cx: &ViewCx<'_>) -> View {
    let sections = if let Some(error) = state.error() {
        let (title, detail) = copy::bluetooth_failure(error);
        vec![failure_card(
            &title,
            &detail,
            copy::BLUETOOTH,
            (retry_key(), copy::RETRY),
            cx,
        )]
    } else {
        vec![adapter_section(state, cx), devices_section(state, cx)]
    };
    crate::cards::page(sections, cx)
}
