//! The side list: connected devices, then the ones without a connection,
//! each with its glyph, name and battery, and the add-device row at the
//! foot. Its own view: `nav::side_list` rows have no trailing value.

use celestina_app::{controls::section_label, ViewCx};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{border, icon, size, spacing};
use celestina_ui::{view, Key, Plate, View};
use taffy::{LengthPercentageAuto, Position};
use turmalina_core::{Device, DeviceId};

use crate::{
    copy,
    look::{self, LOW_BATTERY, SIDE_WIDTH},
};

/// The prefix of this window's keys.
const PREFIX: &str = "turmalina";

/// The key of `id`'s row.
pub fn row_key(id: &DeviceId) -> Key {
    Key::named(&format!("{PREFIX}-side-{id}"))
}

/// The key of `id`'s battery value.
pub fn battery_key(id: &DeviceId) -> Key {
    Key::named(&format!("{PREFIX}-side-battery-{id}"))
}

/// The key of the foot row.
pub fn add_key() -> Key {
    Key::named("turmalina-side-add")
}

/// The device whose row is keyed `key`.
pub fn device_of(devices: &[Device], key: Key) -> Option<&Device> {
    devices.iter().find(|device| row_key(&device.id) == key)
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

/// The list's plate for a body `height` tall, with `selected` lit.
pub fn view(
    devices: &[Device],
    selected: Option<&DeviceId>,
    adding: bool,
    height: f32,
    cx: &ViewCx<'_>,
) -> View {
    let ordered = order(devices);
    let mut plate = view::col(Key::named("turmalina-side-plate"))
        .width(SIDE_WIDTH - size::WINDOW_MARGIN)
        .fill(Role::Card)
        .stroke(Role::HairlineCard)
        .glass_plate()
        .radius(cx.theme.radius_lg)
        .gap(2.0)
        .padding_sides(spacing::XS, spacing::SM, spacing::XS)
        .grow();
    plate.style.margin.left = LengthPercentageAuto::length(size::WINDOW_MARGIN);
    plate.style.margin.bottom = LengthPercentageAuto::length(size::WINDOW_MARGIN);
    let mut label_index = 0;
    let mut previous: Option<bool> = None;
    for device in &ordered {
        if previous != Some(device.connected) {
            let words = if device.connected {
                copy::CONNECTED
            } else {
                copy::OFFLINE
            };
            plate = plate.child(label(label_index, words, previous.is_some(), cx));
            label_index += 1;
            previous = Some(device.connected);
        }
        plate = plate.child(device_row(device, selected == Some(&device.id), cx));
    }
    plate = plate.child(view::col(Key::named("turmalina-side-space")).grow());
    plate = plate.child(foot_row(adding, cx));
    view::col(Key::named("turmalina-side"))
        .size(SIDE_WIDTH, height)
        .child(plate)
}

fn label(index: u64, words: &str, gap_above: bool, cx: &ViewCx<'_>) -> View {
    let mut label = section_label(Key::indexed("turmalina-side-label", index), words, cx);
    if gap_above {
        label.style.margin.top = LengthPercentageAuto::length(spacing::SM);
    }
    label
}

/// What a row's name may take: the plate less its insets, the row's padding,
/// the glyph, the gaps and the battery value.
fn name_room() -> f32 {
    SIDE_WIDTH
        - size::WINDOW_MARGIN
        - 2.0 * spacing::SM
        - 2.0 * spacing::MD
        - icon::MD
        - 2.0 * spacing::MD
        - BATTERY_ROOM
}

/// What the battery text at the row's end takes ("100 %" at 12 px).
const BATTERY_ROOM: f32 = 36.0;

/// The size `look::ellipsize` estimates a name's glyphs at: Geist's names at
/// the row's 15 px average about 8 px a character, which is 0.6 of this.
const NAME_ESTIMATE: f32 = 13.5;

fn row_frame(key: Key, glyph: &'static str, selected: bool, cx: &ViewCx<'_>) -> View {
    let tint = if selected {
        Role::AccentLink
    } else {
        Role::TextLo
    };
    let mut row = view::row(key)
        .height(spacing::ROW_HEIGHT)
        .radius(cx.theme.radius_md)
        .padding_xy(spacing::MD, 0.0)
        .gap(spacing::MD)
        .plate(Plate::Piece)
        .ring_outside(border::FOCUS)
        .interactive()
        .focusable()
        .child(view::icon(Key::indexed(&format!("{key:?}"), 0), glyph, icon::MD).tint(tint));
    if selected {
        row = row.fill(Role::SurfaceSelected);
    }
    row.style.position = Position::Relative;
    look::middle(row)
}

fn device_row(device: &Device, selected: bool, cx: &ViewCx<'_>) -> View {
    let key = row_key(&device.id);
    let body = cx.theme.type_scale.row_title;
    let weight = if selected {
        Weight::Semibold
    } else {
        Weight::Regular
    };
    let mut row = row_frame(key, look::glyph(device), selected, cx).child(look::text(
        Key::indexed(&format!("{key:?}"), 1),
        &look::ellipsize(&device.name, name_room(), NAME_ESTIMATE),
        body,
        weight,
        Role::TextHi,
    ));
    if let Some(percent) = battery_percent(device) {
        let role = if is_low(percent) {
            Role::Warning
        } else {
            Role::TextLo
        };
        row = row.child(look::at_end(look::text(
            battery_key(&device.id),
            &copy::percent(percent),
            cx.theme.type_scale.row_secondary,
            Weight::Regular,
            role,
        )));
    }
    if device.connected {
        row
    } else {
        look::dimmed(row)
    }
}

fn foot_row(selected: bool, cx: &ViewCx<'_>) -> View {
    let body = cx.theme.type_scale.row_title;
    row_frame(add_key(), "plus", selected, cx).child(look::text(
        Key::named("turmalina-side-add-text"),
        copy::ADD_DEVICE,
        body,
        Weight::Regular,
        Role::TextHi,
    ))
}
