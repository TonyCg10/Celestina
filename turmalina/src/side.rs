//! The side list: connected devices, then the ones without a connection,
//! on the shared `nav` list; each row has its glyph, name and battery, and
//! the add-device button is the card's footer.

use celestina_app::{
    controls::{button_within, icon_button, ButtonKind, Label},
    nav::{self, Detail, NavEntry, NavMode},
    ViewCx,
};
use celestina_ui::{Key, View};
use turmalina_core::{Device, DeviceId};

use crate::{
    copy,
    look::{self, LOW_BATTERY},
};

/// The prefix of this window's keys.
pub const PREFIX: &str = "turmalina";

/// The key of the foot row.
pub fn add_key() -> Key {
    Key::named("turmalina-side-add")
}

/// The key of `id`'s row, if the list shows it.
pub fn row_key(devices: &[Device], id: &DeviceId) -> Option<Key> {
    let at = order(devices).iter().position(|device| &device.id == id)?;
    Some(nav::item_key_at(PREFIX, at))
}

/// The key of `id`'s battery value, if the list shows it.
pub fn battery_key(devices: &[Device], id: &DeviceId) -> Option<Key> {
    let at = order(devices).iter().position(|device| &device.id == id)?;
    Some(nav::detail_key_at(PREFIX, at))
}

/// The device whose row is keyed `key`.
pub fn device_of(devices: &[Device], key: Key) -> Option<&Device> {
    order(devices)
        .into_iter()
        .enumerate()
        .find_map(|(at, device)| (nav::item_key_at(PREFIX, at) == key).then_some(device))
}

/// The devices as the list shows them: connected first, then the rest, each
/// group in the daemon's order.
pub fn order(devices: &[Device]) -> Vec<&Device> {
    let (connected, offline): (Vec<&Device>, Vec<&Device>) =
        devices.iter().partition(|device| device.connected);
    connected.into_iter().chain(offline).collect()
}

/// The lowest battery level of `device`, the earbuds' case not counted.
pub fn battery_percent(device: &Device) -> Option<u8> {
    device.lowest_cell()
}

/// Whether `percent` is low enough to warn.
pub const fn is_low(percent: u8) -> bool {
    percent <= LOW_BATTERY
}

/// The list for `devices`, `selected` lit, in a window `window_width` wide.
pub fn view(
    devices: &[Device],
    selected: Option<&DeviceId>,
    window_width: f32,
    cx: &ViewCx<'_>,
) -> View {
    let ordered = order(devices);
    // Entries borrow their battery words, so those live for the build.
    let details: Vec<Option<String>> = ordered
        .iter()
        .map(|device| battery_percent(device).map(copy::percent))
        .collect();
    let mut entries = Vec::with_capacity(ordered.len() + 2);
    let mut previous: Option<bool> = None;
    for (device, detail) in ordered.iter().zip(&details) {
        if previous != Some(device.connected) {
            entries.push(NavEntry::Group(if device.connected {
                copy::CONNECTED
            } else {
                copy::OFFLINE
            }));
            previous = Some(device.connected);
        }
        entries.push(NavEntry::Status {
            icon: look::glyph(device),
            title: &device.name,
            detail: detail.as_deref().map(|text| Detail {
                text,
                warning: battery_percent(device).is_some_and(is_low),
            }),
            muted: !device.connected,
        });
    }
    let at = selected
        .and_then(|id| ordered.iter().position(|device| &device.id == id))
        .unwrap_or(usize::MAX);
    nav::side_list_entries(
        cx.theme,
        PREFIX,
        &entries,
        at,
        window_width,
        Some(footer(window_width, cx)),
    )
}

/// The add-device button: a capsule in the list, an icon button on the rail.
fn footer(window_width: f32, cx: &ViewCx<'_>) -> View {
    if nav::mode(window_width) == NavMode::Rail {
        icon_button(add_key(), "plus", Label::new(copy::ADD_DEVICE), true, cx)
    } else {
        button_within(
            add_key(),
            Some("plus"),
            copy::ADD_DEVICE,
            ButtonKind::Normal,
            true,
            celestina_app::nav::footer_room(cx.theme),
            cx,
        )
    }
}
