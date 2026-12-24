//! Board 5: the earbuds' noise control, equaliser, ear gestures and the
//! rest. A row whose capability the daemon did not publish is absent.

use celestina_app::{
    controls::{button, card, section_label, segmented, ButtonKind, SliderSpec},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key, View};
use turmalina_core::{Capability, Device, EarGestures, EqPreset, NoiseMode, SetValue};

use super::{
    parts::{Node, Part},
    rows::{self, Row},
};
use crate::{app::Edit, copy, look};

/// The noise control as the daemon publishes it.
pub struct Noise<'a> {
    pub modes: &'a [NoiseMode],
    pub mode: NoiseMode,
    pub ambient_level: u8,
    pub ambient_max: u8,
    pub conversation_detect: Option<bool>,
}

pub fn noise(device: &Device) -> Option<Noise<'_>> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::NoiseControl {
                modes,
                mode,
                ambient_level,
                ambient_max,
                conversation_detect,
            } => Some(Noise {
                modes,
                mode: *mode,
                ambient_level: *ambient_level,
                ambient_max: *ambient_max,
                conversation_detect: *conversation_detect,
            }),
            _ => None,
        })
}

fn equaliser(device: &Device) -> Option<(&[EqPreset], EqPreset)> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::Equaliser { presets, current } => Some((presets.as_slice(), *current)),
            _ => None,
        })
}

/// The equaliser's presets, in the daemon's order.
pub fn presets(device: &Device) -> &[EqPreset] {
    equaliser(device).map_or(&[], |(presets, _)| presets)
}

/// The preset in use.
pub fn preset(device: &Device) -> Option<EqPreset> {
    equaliser(device).map(|(_, current)| current)
}

fn gestures(device: &Device) -> Option<EarGestures> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::EarGestures(gestures) => Some(*gestures),
            _ => None,
        })
}

fn wear_pause(device: &Device) -> Option<bool> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::WearPause { on } => Some(*on),
            _ => None,
        })
}

/// Whether the earbuds are sounding for "find my earbuds"; `None` when the
/// daemon does not publish it.
pub fn find_on(device: &Device) -> Option<bool> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::Find { on } => Some(*on),
            _ => None,
        })
}

fn plain<'a>(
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

fn column(name: &str, rows_in: Vec<View>) -> View {
    view::col(Key::named(name))
        .gap(spacing::XS)
        .children(rows_in)
}

/// "Control de ruido": the modes as one segment, the ambient level (dimmed
/// unless ambient is chosen) and conversation detection.
pub fn noise_plate(device: &Device, key: Key, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.row_title;
    let mut rows_in = vec![section_label(
        Key::named("turmalina-label-noise"),
        copy::GROUP_NOISE,
        cx,
    )];
    if let Some(noise) = noise(device) {
        let names: Vec<&str> = noise
            .modes
            .iter()
            .map(|mode| copy::noise_mode(*mode))
            .collect();
        let chosen = noise
            .modes
            .iter()
            .position(|mode| *mode == noise.mode)
            .unwrap_or(names.len());
        let control = look::stretched(segmented(
            Part::NoiseMode.key(Node::Main),
            &names,
            chosen,
            cx,
        ));
        rows_in.push(
            look::middle(
                view::row(Key::named("turmalina-noise-row")).padding_xy(spacing::SM, spacing::XS),
            )
            .child(control),
        );
        if noise.modes.contains(&NoiseMode::Ambient) {
            let spec = SliderSpec {
                level: noise.ambient_level.min(noise.ambient_max),
                max: noise.ambient_max,
                mark: None,
                glyph: None,
                muted: None,
            };
            rows_in.push(rows::level(
                &plain(Part::AmbientLevel, None, copy::AMBIENT_LEVEL, "", size),
                copy::ambient_name(noise.ambient_level, noise.ambient_max),
                &spec,
                noise.mode == NoiseMode::Ambient,
                cx,
            ));
        }
        if let Some(on) = noise.conversation_detect {
            rows_in.push(rows::toggle(
                &plain(
                    Part::Conversation,
                    None,
                    copy::CONVERSATION,
                    copy::CONVERSATION_DETAIL,
                    size,
                ),
                on,
                cx,
            ));
        }
    }
    card(key, vec![column("turmalina-noise-rows", rows_in)], cx)
}

/// "Sonido": the equaliser's preset.
pub fn sound_plate(device: &Device, key: Key, cx: &ViewCx<'_>) -> View {
    let mut rows_in = vec![section_label(
        Key::named("turmalina-label-sound"),
        copy::GROUP_SOUND,
        cx,
    )];
    if let Some(current) = preset(device) {
        rows_in.push(rows::dropdown(
            &plain(
                Part::Equaliser,
                Some("music"),
                copy::EQUALISER,
                "",
                cx.theme.type_scale.row_title,
            ),
            copy::eq_preset(current),
            cx,
        ));
    }
    card(key, vec![column("turmalina-sound-rows", rows_in)], cx)
}

/// "Gestos en los auriculares": the pinches as read-only values (the daemon
/// refuses to set them) and the volume swipe.
pub fn gestures_plate(device: &Device, key: Key, cx: &ViewCx<'_>) -> View {
    let mut rows_in = vec![section_label(
        Key::named("turmalina-label-ear-gestures"),
        copy::GROUP_EAR_GESTURES,
        cx,
    )];
    if let Some(gestures) = gestures(device) {
        let value = |at: u64, words: &str| {
            look::at_end(look::text(
                Key::indexed("turmalina-pinch-value", at),
                words,
                cx.theme.type_scale.body,
                Weight::Regular,
                Role::TextLo,
            ))
        };
        for (at, (title, action)) in [
            (copy::PINCH_LEFT, gestures.pinch_left),
            (copy::PINCH_RIGHT, gestures.pinch_right),
        ]
        .into_iter()
        .enumerate()
        {
            rows_in.push(look::static_row(
                "turmalina-pinch",
                at as u64,
                title,
                "",
                Some(value(at as u64, copy::pinch(action))),
                cx,
            ));
        }
        rows_in.push(rows::toggle(
            &plain(
                Part::VolumeSwipe,
                None,
                copy::VOLUME_SWIPE,
                "",
                cx.theme.type_scale.row_title,
            ),
            gestures.volume_swipe,
            cx,
        ));
    }
    card(
        key,
        vec![column("turmalina-ear-gestures-rows", rows_in)],
        cx,
    )
}

/// "Otros": pause on removal and "find my earbuds".
pub fn other_plate(device: &Device, key: Key, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.row_title;
    let mut rows_in = vec![section_label(
        Key::named("turmalina-label-other"),
        copy::GROUP_OTHER,
        cx,
    )];
    if let Some(on) = wear_pause(device) {
        rows_in.push(rows::toggle(
            &plain(Part::WearPause, None, copy::WEAR_PAUSE, "", size),
            on,
            cx,
        ));
    }
    if let Some(sounding) = find_on(device) {
        let label = if sounding {
            copy::FIND_STOP
        } else {
            copy::FIND_START
        };
        let end = button(
            Part::Find.key(Node::Main),
            label,
            ButtonKind::Normal,
            true,
            cx,
        );
        rows_in.push(rows::with_end(
            &plain(
                Part::Find,
                Some("search"),
                copy::FIND,
                copy::FIND_DETAIL,
                size,
            ),
            vec![end],
            cx,
        ));
    }
    card(key, vec![column("turmalina-other-rows", rows_in)], cx)
}

/// The value `edit` of `part` sets on earbuds, when it means one.
pub fn set(device: &Device, part: Part, edit: &Edit) -> Option<SetValue> {
    match (part, edit) {
        (Part::NoiseMode, Edit::Choose(at)) => noise(device)?
            .modes
            .get(*at)
            .copied()
            .map(SetValue::NoiseMode),
        (Part::AmbientLevel, Edit::Level(level)) => {
            let noise = noise(device)?;
            Some(SetValue::AmbientLevel((*level).min(noise.ambient_max)))
        }
        (Part::Conversation, Edit::Toggle) => Some(SetValue::ConversationDetect(
            !noise(device)?.conversation_detect?,
        )),
        (Part::Equaliser, Edit::Choose(at)) => {
            presets(device).get(*at).copied().map(SetValue::Equaliser)
        }
        (Part::VolumeSwipe, Edit::Toggle) => {
            Some(SetValue::VolumeSwipe(!gestures(device)?.volume_swipe))
        }
        (Part::WearPause, Edit::Toggle) => Some(SetValue::WearPause(!wear_pause(device)?)),
        _ => None,
    }
}
