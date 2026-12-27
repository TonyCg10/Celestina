//! Board 6: the gamepad's Xbox mode, light, triggers and vibration. While
//! another program holds the pad, the plates that write to it are dimmed (see `page`).

use celestina_app::{
    controls::{
        button, button_with_icon, card, icon_button, section_label, segmented, ButtonKind, Label,
        SliderSpec,
    },
    ViewCx,
};
use celestina_tokens::generated::border;
use celestina_ui::{view, Key, View};
use turmalina_core::{Brightness, Capability, Device, Resistance, Rgb, SetValue, XboxState};

use super::{
    parts::{Node, Part, SWATCHES},
    rows::{self, Row},
};
use crate::{app::Edit, copy, look};

/// The light's preset colours, as the preview draws them.
pub const PRESETS: [Rgb; 6] = [
    Rgb {
        r: 0x3e,
        g: 0x91,
        b: 0xff,
    },
    Rgb {
        r: 0x8e,
        g: 0xe0,
        b: 0xb4,
    },
    Rgb {
        r: 0xf7,
        g: 0xb2,
        b: 0x7f,
    },
    Rgb {
        r: 0xff,
        g: 0x74,
        b: 0x6d,
    },
    Rgb {
        r: 0xc9,
        g: 0x8f,
        b: 0xd0,
    },
    Rgb {
        r: 0xf7,
        g: 0xf8,
        b: 0xfc,
    },
];

const BRIGHTNESS: [Brightness; 3] = [Brightness::Dim, Brightness::Medium, Brightness::Bright];
const RESISTANCE: [Resistance; 4] = [
    Resistance::None,
    Resistance::Soft,
    Resistance::Medium,
    Resistance::Strong,
];

/// The most players the pad's lights show.
pub const PLAYERS: u8 = 4;

/// The vibration slider's steps: tenths of the strength.
const STRENGTH_STEPS: u8 = 10;

/// The light: its colour and brightness.
pub fn light(device: &Device) -> Option<(Rgb, Brightness)> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::Light { rgb, brightness } => Some((*rgb, *brightness)),
            _ => None,
        })
}

fn player(device: &Device) -> Option<u8> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::PlayerNumber { value } => Some(*value),
            _ => None,
        })
}

fn mic(device: &Device) -> Option<bool> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::MicLight { on } => Some(*on),
            _ => None,
        })
}

fn trigger(device: &Device) -> Option<Resistance> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::TriggerResistance { preset } => Some(*preset),
            _ => None,
        })
}

fn strength(device: &Device) -> Option<u8> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::Vibration { strength } => Some(*strength),
            _ => None,
        })
}

fn xbox(device: &Device) -> Option<XboxState> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::XboxMode { state } => Some(*state),
            _ => None,
        })
}

fn row<'a>(
    part: Part,
    icon: Option<&'static str>,
    title: &'a str,
    detail: &'a str,
    size: f32,
) -> Row<'a> {
    Row {
        part,
        icon,
        title,
        detail,
        own: false,
        inset: None,
        title_size: size,
    }
}

/// The swatches: the presets, then the current colour when it is none of
/// them, each pressable.
fn swatches(rgb: Rgb) -> Vec<View> {
    let custom = !PRESETS.contains(&rgb);
    let mut shown: Vec<(u8, Rgb, bool)> = PRESETS
        .iter()
        .enumerate()
        .filter_map(|(at, preset)| Some((u8::try_from(at).ok()?, *preset, *preset == rgb)))
        .collect();
    if custom {
        shown.push((SWATCHES - 1, rgb, true));
    }
    shown
        .into_iter()
        .map(|(at, colour, chosen)| {
            look::swatch(Part::Swatch(at).key(Node::Main), colour, chosen)
                .interactive()
                .focusable()
                .ring_outside(border::FOCUS)
        })
        .collect()
}

/// "Juegos": the pad presented to games as an Xbox 360 one. Never dimmed: it
/// does not write to the pad's `hidraw` node.
pub fn games_plate(device: &Device, key: Key, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.row_title;
    let mut rows_in = vec![section_label(
        Key::named("turmalina-label-games"),
        copy::GROUP_GAMES,
        cx,
    )];
    let mode = |detail| {
        row(
            Part::XboxMode,
            Some("gamepad-2"),
            copy::XBOX_MODE,
            detail,
            size,
        )
    };
    match xbox(device) {
        Some(XboxState::Off) => {
            rows_in.push(rows::toggle(&mode(copy::XBOX_OFF), false, cx));
        }
        Some(XboxState::On) => {
            rows_in.push(rows::toggle(&mode(copy::XBOX_ON), true, cx));
        }
        Some(XboxState::PausedForSteam) => {
            rows_in.push(rows::warned_toggle(&mode(copy::XBOX_PAUSED), true, cx));
        }
        Some(XboxState::Failed) => {
            let retry = button(
                Part::XboxRetry.key(Node::Main),
                copy::RECHECK,
                ButtonKind::Normal,
                true,
                cx,
            );
            rows_in.push(rows::warned_with_end(
                &row(
                    Part::XboxRetry,
                    Some("circle-alert"),
                    copy::XBOX_MODE,
                    copy::XBOX_FAILED,
                    size,
                ),
                vec![retry],
                cx,
            ));
        }
        None => {}
    }
    card(
        key,
        vec![look::column("turmalina-games-rows", rows_in, cx)],
        cx,
    )
}

/// "Luz": colour, brightness, player number and the microphone's light.
pub fn light_plate(device: &Device, key: Key, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.row_title;
    let mut rows_in = vec![section_label(
        Key::named("turmalina-label-light"),
        copy::GROUP_LIGHT,
        cx,
    )];
    if let Some((rgb, brightness)) = light(device) {
        let mut end = swatches(rgb);
        end.push(icon_button(
            Part::Custom.key(Node::Main),
            "plus",
            Label::new(copy::COLOUR_TITLE),
            true,
            cx,
        ));
        let swatch_row = view::row(Key::named("turmalina-swatches"))
            .gap(cx.theme.spacing.sm)
            .children(end);
        rows_in.push(rows::with_end(
            &row(Part::Custom, None, copy::LIGHT_COLOUR, "", size),
            vec![look::middle(swatch_row)],
            cx,
        ));
        let names: Vec<&str> = BRIGHTNESS
            .iter()
            .map(|level| copy::brightness(*level))
            .collect();
        let chosen = BRIGHTNESS
            .iter()
            .position(|level| *level == brightness)
            .unwrap_or(names.len());
        rows_in.push(rows::with_end(
            &row(Part::Brightness, None, copy::LIGHT_BRIGHTNESS, "", size),
            vec![segmented(
                Part::Brightness.key(Node::Main),
                &names,
                chosen,
                cx,
            )],
            cx,
        ));
    }
    if let Some(number) = player(device) {
        rows_in.push(rows::dropdown(
            &row(Part::PlayerNumber, None, copy::PLAYER_NUMBER, "", size),
            &player_name(number),
            cx,
        ));
    }
    if let Some(on) = mic(device) {
        rows_in.push(rows::toggle(
            &row(Part::MicLight, Some("mic"), copy::MIC_LIGHT, "", size),
            on,
            cx,
        ));
    }
    card(
        key,
        vec![look::column("turmalina-light-rows", rows_in, cx)],
        cx,
    )
}

/// What the player number's drop-down shows: its digit, or "Apagado".
pub fn player_name(number: u8) -> String {
    if number == 0 {
        copy::PLAYER_OFF.to_owned()
    } else {
        number.to_string()
    }
}

/// The player number in use.
pub fn player_number(device: &Device) -> Option<u8> {
    player(device)
}

/// "Gatillos": the resistance preset.
pub fn triggers_plate(device: &Device, key: Key, cx: &ViewCx<'_>) -> View {
    let mut rows_in = vec![section_label(
        Key::named("turmalina-label-triggers"),
        copy::GROUP_TRIGGERS,
        cx,
    )];
    if let Some(preset) = trigger(device) {
        let names: Vec<&str> = RESISTANCE
            .iter()
            .map(|level| copy::resistance(*level))
            .collect();
        let chosen = RESISTANCE
            .iter()
            .position(|level| *level == preset)
            .unwrap_or(names.len());
        rows_in.push(rows::with_end(
            &row(
                Part::Trigger,
                None,
                copy::TRIGGER_RESISTANCE,
                copy::TRIGGER_DETAIL,
                cx.theme.type_scale.row_title,
            ),
            vec![segmented(Part::Trigger.key(Node::Main), &names, chosen, cx)],
            cx,
        ));
    }
    card(
        key,
        vec![look::column("turmalina-triggers-rows", rows_in, cx)],
        cx,
    )
}

/// The vibration plate: the strength and the test.
pub fn vibration_plate(device: &Device, key: Key, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.row_title;
    let mut rows_in = vec![section_label(
        Key::named("turmalina-label-vibration"),
        copy::GROUP_VIBRATION,
        cx,
    )];
    if let Some(percent) = strength(device) {
        let spec = SliderSpec {
            level: percent.min(100) / STRENGTH_STEPS,
            max: STRENGTH_STEPS,
            mark: None,
            glyph: None,
            muted: None,
        };
        rows_in.push(rows::level(
            &row(Part::Strength, None, copy::VIBRATION_STRENGTH, "", size),
            copy::strength_name(percent),
            &spec,
            true,
            cx,
        ));
        rows_in.push(rows::with_end(
            &row(Part::Vibrate, None, copy::VIBRATION_TEST, "", size),
            vec![button_with_icon(
                Part::Vibrate.key(Node::Main),
                "zap",
                copy::VIBRATE,
                ButtonKind::Normal,
                true,
                cx,
            )],
            cx,
        ));
    }
    card(
        key,
        vec![look::column("turmalina-vibration-rows", rows_in, cx)],
        cx,
    )
}

/// The value `edit` of `part` sets on a gamepad, when it means one.
pub fn set(device: &Device, part: Part, edit: &Edit) -> Option<SetValue> {
    match (part, edit) {
        // Paused and failed keep the mode wanted, so they read as on.
        (Part::XboxMode, Edit::Toggle) => Some(SetValue::XboxMode(xbox(device)? == XboxState::Off)),
        (Part::Swatch(at), Edit::Choose(_)) => PRESETS
            .get(usize::from(at))
            .copied()
            .map(SetValue::LightColour),
        (Part::Custom, Edit::Colour(rgb)) => Some(SetValue::LightColour(*rgb)),
        (Part::Brightness, Edit::Choose(at)) => {
            light(device)?;
            BRIGHTNESS.get(*at).copied().map(SetValue::LightBrightness)
        }
        (Part::PlayerNumber, Edit::Choose(at)) => {
            player(device)?;
            u8::try_from(*at)
                .ok()
                .filter(|number| *number <= PLAYERS)
                .map(SetValue::PlayerNumber)
        }
        (Part::MicLight, Edit::Toggle) => Some(SetValue::MicLight(!mic(device)?)),
        (Part::Trigger, Edit::Choose(at)) => {
            trigger(device)?;
            RESISTANCE
                .get(*at)
                .copied()
                .map(SetValue::TriggerResistance)
        }
        (Part::Strength, Edit::Level(level)) => {
            strength(device)?;
            Some(SetValue::Vibration(
                level.min(&STRENGTH_STEPS).saturating_mul(STRENGTH_STEPS),
            ))
        }
        _ => None,
    }
}
