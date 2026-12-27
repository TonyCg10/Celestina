//! Board 4: the keyboard's backlight, its top row as key caps, and its
//! hosts.

use celestina_app::{
    controls::{button, card, section_label, ButtonKind, Label, SliderSpec},
    ViewCx,
};
use celestina_app_pieces::tile_selected;
use celestina_paint::Role;
use celestina_tokens::generated::{border, icon};
use celestina_ui::{view, Key, View};
use taffy::FlexWrap;
use turmalina_core::{Capability, Control, Device, Host, SetValue};

use super::{
    buttons::{binding, controls},
    parts::{Node, Part, Slot},
    rows::{self, Row},
};
use crate::{action_menu, app::Edit, copy, look, page::Shown, profiles::binding_own};

/// The gap between key caps and the room around them. Token candidate.
const KEYS_GAP: f32 = 6.0;

/// The glyph of each of the preview's seventeen caps.
const CAP_ICONS: [&str; 17] = [
    "sun",
    "sun",
    "moon",
    "zap",
    "mic",
    "smile",
    "camera",
    "mic-off",
    "media-skip-back",
    "media-play",
    "media-skip-forward",
    "media-volume-muted",
    "media-volume",
    "media-volume",
    "calculator",
    "search",
    "lock",
];

/// The backlight as the daemon publishes it.
struct Backlight {
    on: bool,
    auto: bool,
    level: u8,
    levels: u8,
    timeout_s: Option<u16>,
}

fn backlight(device: &Device) -> Option<Backlight> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::Backlight {
                on,
                auto,
                level,
                levels,
                timeout_s,
            } => Some(Backlight {
                on: *on,
                auto: *auto,
                level: *level,
                levels: *levels,
                timeout_s: *timeout_s,
            }),
            _ => None,
        })
}

fn fn_inversion(device: &Device) -> Option<bool> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::FnInversion { on } => Some(*on),
            _ => None,
        })
}

fn hosts(device: &Device) -> Option<(&[Host], u8)> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::Hosts { slots, current } => Some((slots.as_slice(), *current)),
            _ => None,
        })
}

fn plain<'a>(part: Part, title: &'a str, detail: &'a str, size: f32) -> Row<'a> {
    Row {
        part,
        icon: None,
        title,
        detail,
        own: false,
        inset: None,
        title_size: size,
    }
}

/// The backlight plate: on, automatic, the level (dimmed while automatic)
/// and the idle timeout the daemon reports.
pub fn backlight_plate(device: &Device, key: Key, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.row_title;
    let mut rows_in = vec![section_label(
        Key::named("turmalina-label-backlight"),
        copy::GROUP_BACKLIGHT,
        cx,
    )];
    if let Some(light) = backlight(device) {
        rows_in.push(rows::toggle(
            &plain(Part::BacklightOn, copy::BACKLIGHT_ON, "", size),
            light.on,
            cx,
        ));
        rows_in.push(rows::toggle(
            &plain(
                Part::BacklightAuto,
                copy::BACKLIGHT_AUTO,
                copy::BACKLIGHT_AUTO_DETAIL,
                size,
            ),
            light.auto,
            cx,
        ));
        let spec = SliderSpec {
            level: light.level,
            max: light.levels.saturating_sub(1),
            mark: None,
            glyph: None,
            muted: None,
        };
        rows_in.push(rows::level(
            &plain(Part::BacklightLevel, copy::BACKLIGHT_LEVEL, "", size),
            &copy::backlight_level(light.level, light.levels),
            &spec,
            !light.auto,
            cx,
        ));
        if let Some(seconds) = light.timeout_s {
            let value = look::text(
                Key::named("turmalina-backlight-timeout-value"),
                &copy::after_seconds(seconds),
                cx.theme.type_scale.body,
                celestina_paint::Weight::Regular,
                Role::TextLo,
            );
            rows_in.push(look::static_row(
                "turmalina-backlight-timeout",
                0,
                copy::BACKLIGHT_TIMEOUT,
                "",
                Some(look::at_end(value)),
                cx,
            ));
        }
    }
    card(
        key,
        vec![look::column("turmalina-backlight-rows", rows_in, cx)],
        cx,
    )
}

/// The icon of the cap at `index`.
fn cap_icon(index: usize) -> &'static str {
    CAP_ICONS.get(index).copied().unwrap_or("keyboard")
}

/// The cap of the top row's key at `index`: its glyph, `name` as its label,
/// and the selected mark while its row is the one shown.
fn cap(index: u8, name: &str, selected: bool, cx: &ViewCx<'_>) -> View {
    let key = Part::Cap(index).key(Node::Main);
    let node = look::centred(
        view::col(key)
            .size(look::KEY_CAP, look::KEY_CAP)
            .radius(look::KEY_CAP_RADIUS)
            .fill(Role::ControlFill)
            .interactive()
            .focusable()
            .ring_outside(border::FOCUS)
            .label(Label::owned(name.to_owned()).label_text(true)),
    )
    .child(
        view::icon(
            Key::indexed("turmalina-cap-icon", u64::from(index)),
            cap_icon(usize::from(index)),
            icon::SM,
        )
        .tint(Role::TextHi),
    );
    if selected {
        tile_selected(node, cx.theme)
    } else {
        node
    }
}

fn cap_title<'a>(device: &'a Device, control: &'a Control, index: usize) -> &'a str {
    copy::top_key_name(index)
        .or(control.name.as_deref())
        .unwrap_or(device.name.as_str())
}

/// "Fila superior": the Fn inversion, one cap per control, and the row of
/// the chosen cap under them.
pub fn top_row_plate(device: &Device, shown: &Shown, key: Key, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.row_title;
    let mut rows_in = vec![section_label(
        Key::named("turmalina-label-top-row"),
        copy::GROUP_TOP_ROW,
        cx,
    )];
    if let Some(on) = fn_inversion(device) {
        rows_in.push(rows::toggle(
            &plain(
                Part::FnInversion,
                copy::FN_INVERSION,
                copy::FN_INVERSION_DETAIL,
                size,
            ),
            on,
            cx,
        ));
    }
    let all = controls(device);
    if !all.is_empty() {
        let mut caps = view::row(Key::named("turmalina-caps"))
            .gap(KEYS_GAP)
            .padding_xy(KEYS_GAP, KEYS_GAP);
        caps.style.flex_wrap = FlexWrap::Wrap;
        let chosen = shown.top_key.min(all.len() - 1);
        for (index, control) in all.iter().enumerate().take(usize::from(u8::MAX)) {
            if let Ok(at) = u8::try_from(index) {
                let name = cap_title(device, control, index);
                caps = caps.child(cap(at, name, index == chosen, cx));
            }
        }
        rows_in.push(caps);
        let control = &all[chosen];
        let action = binding(device, shown, control.id);
        let own = binding_own(shown.overlay(), control.id);
        let title = cap_title(device, control, chosen);
        let detail = copy::top_key_detail(chosen + 1);
        let row = Row {
            part: Part::Binding(control.id, Slot::Whole),
            icon: Some(cap_icon(chosen)),
            title,
            detail: &detail,
            own,
            inset: None,
            title_size: size,
        };
        rows_in.push(rows::dropdown(
            &row,
            &action_menu::name(&action, copy::natural_action(control.id.0)),
            cx,
        ));
    }
    card(
        key,
        vec![look::column("turmalina-top-row-rows", rows_in, cx)],
        cx,
    )
}

/// What a host slot is called: its name, "Este equipo" for the one in use
/// that has none, "Libre" for an empty one.
fn host_name(slot: &Host, in_use: bool) -> &str {
    match (&slot.name, slot.paired) {
        (Some(name), _) => name,
        (None, false) => copy::HOST_FREE,
        (None, true) if in_use => copy::HOST_THIS,
        (None, true) => copy::HOST_PAIRED,
    }
}

fn host_icon(slot: &Host) -> &'static str {
    match (slot.paired, slot.bus.as_deref()) {
        (false, _) => "circle",
        (true, Some("bluetooth")) => "bluetooth",
        (true, _) => "monitor",
    }
}

/// "Equipos": each slot, "En uso" on the current one and "Cambiar" on the
/// others (off on an empty slot).
pub fn hosts_plate(device: &Device, key: Key, cx: &ViewCx<'_>) -> View {
    let mut rows_in = vec![section_label(
        Key::named("turmalina-label-hosts"),
        copy::GROUP_HOSTS,
        cx,
    )];
    if let Some((slots, current)) = hosts(device) {
        for (at, slot) in slots.iter().enumerate().take(usize::from(u8::MAX)) {
            let Ok(index) = u8::try_from(at) else {
                continue;
            };
            let in_use = index == current;
            let end = if in_use {
                look::pill(
                    Key::indexed("turmalina-host-pill", at as u64),
                    copy::IN_USE,
                    cx,
                )
            } else {
                button(
                    Part::Host(index).key(Node::Main),
                    copy::CHANGE_HOST,
                    ButtonKind::Normal,
                    slot.paired,
                    cx,
                )
            };
            let detail = slot
                .bus
                .as_deref()
                .filter(|_| slot.paired)
                .map(copy::host_bus)
                .unwrap_or_default();
            rows_in.push(look::icon_row(
                "turmalina-host",
                at as u64,
                Some(host_icon(slot)),
                &copy::host_title(at + 1, host_name(slot, in_use)),
                &detail,
                Some(look::at_end(end)),
                cx,
            ));
        }
    }
    card(
        key,
        vec![look::column("turmalina-hosts-rows", rows_in, cx)],
        cx,
    )
}

/// The value `edit` of `part` sets on a keyboard, when it means one.
pub fn set(device: &Device, part: Part, edit: &Edit) -> Option<SetValue> {
    match (part, edit) {
        (Part::BacklightOn, Edit::Toggle) => Some(SetValue::BacklightOn(!backlight(device)?.on)),
        (Part::BacklightAuto, Edit::Toggle) => {
            Some(SetValue::BacklightAuto(!backlight(device)?.auto))
        }
        (Part::BacklightLevel, Edit::Level(level)) => {
            let light = backlight(device)?;
            Some(SetValue::BacklightLevel(
                (*level).min(light.levels.saturating_sub(1)),
            ))
        }
        (Part::FnInversion, Edit::Toggle) => Some(SetValue::FnInversion(!fn_inversion(device)?)),
        (Part::Host(at), Edit::Choose(_)) => {
            let (slots, _) = hosts(device)?;
            slots
                .get(usize::from(at))
                .filter(|slot| slot.paired)
                .map(|_| SetValue::Host(at))
        }
        _ => None,
    }
}
