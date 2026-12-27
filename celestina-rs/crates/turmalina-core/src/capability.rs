//! Capability (closed enum with range and value) and SetValue (one variant per settable field).
use crate::action::Action;
use crate::bounded::{self, NAME_MAX};
use crate::id::ControlId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CellName {
    Main,
    Left,
    Right,
    Case,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cell {
    pub name: CellName,
    pub percent: u8,
    pub charging: bool,
}

pub type Battery = Vec<Cell>;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Control {
    pub id: ControlId,
    pub name: Option<String>,
    /// Takes raw XY, so it can carry gestures.
    pub gestures: bool,
    pub binding: Action,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Host {
    pub name: Option<String>,
    pub bus: Option<String>,
    pub paired: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoiseMode {
    Off,
    Anc,
    Ambient,
    Adaptive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EqPreset {
    Normal,
    BassBoost,
    Soft,
    Dynamic,
    Clear,
    TrebleBoost,
}

/// What a pinch on a bud does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PinchAction {
    NoiseControl,
    Assistant,
    Volume,
    Spotify,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EarGestures {
    pub pinch_left: PinchAction,
    pub pinch_right: PinchAction,
    pub volume_swipe: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Brightness {
    Bright,
    Medium,
    Dim,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Resistance {
    None,
    Soft,
    Medium,
    Strong,
}

/// What Xbox mode is doing, as the daemon publishes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XboxState {
    Off,
    On,
    PausedForSteam,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "capability", rename_all = "snake_case")]
pub enum Capability {
    Battery {
        cells: Vec<Cell>,
    },
    Controls {
        controls: Vec<Control>,
    },
    /// dpi
    PointerSpeed {
        min: u16,
        max: u16,
        step: u16,
        value: u16,
    },
    Wheel {
        auto_free_spin: bool,
        threshold: u8,
        smooth: bool,
        natural: bool,
    },
    /// `action` is `Action::Default` when the wheel does what the device does.
    ThumbWheel {
        action: Action,
        speed: u8,
        inverted: bool,
    },
    /// `levels` is the number of steps; `level` counts from 0.
    Backlight {
        on: bool,
        auto: bool,
        level: u8,
        levels: u8,
        timeout_s: Option<u16>,
    },
    FnInversion {
        on: bool,
    },
    Hosts {
        slots: Vec<Host>,
        current: u8,
    },
    NoiseControl {
        modes: Vec<NoiseMode>,
        mode: NoiseMode,
        ambient_level: u8,
        ambient_max: u8,
        conversation_detect: Option<bool>,
    },
    Equaliser {
        presets: Vec<EqPreset>,
        current: EqPreset,
    },
    EarGestures(EarGestures),
    WearPause {
        on: bool,
    },
    Find {
        on: bool,
    },
    Light {
        rgb: Rgb,
        brightness: Brightness,
    },
    /// 0 is off, 1..=4 lights that many.
    PlayerNumber {
        value: u8,
    },
    MicLight {
        on: bool,
    },
    TriggerResistance {
        preset: Resistance,
    },
    /// percent
    Vibration {
        strength: u8,
    },
    Info {
        maker: Option<String>,
        detail: Option<String>,
    },
    /// The pad presented to games as an Xbox 360 one.
    XboxMode {
        state: XboxState,
    },
}

impl Capability {
    /// Cuts every text in the capability to `NAME_MAX`.
    pub fn clamp_text(&mut self) {
        let cut = |o: &mut Option<String>| {
            if let Some(s) = o {
                *s = bounded::text(s, NAME_MAX);
            }
        };
        match self {
            Capability::Controls { controls } => controls.iter_mut().for_each(|c| cut(&mut c.name)),
            Capability::Hosts { slots, .. } => slots.iter_mut().for_each(|h| {
                cut(&mut h.name);
                cut(&mut h.bus);
            }),
            Capability::Info { maker, detail } => {
                cut(maker);
                cut(detail);
            }
            _ => {}
        }
    }

    /// Applies a set the device accepted to this capability; false when it is not this one's field.
    pub fn apply(&mut self, set: &SetValue) -> bool {
        use SetValue as S;
        match (self, set) {
            (Capability::PointerSpeed { value, .. }, S::PointerSpeed(v)) => *value = *v,
            (Capability::Wheel { auto_free_spin, .. }, S::FreeSpinAuto(v)) => *auto_free_spin = *v,
            (Capability::Wheel { threshold, .. }, S::FreeSpinThreshold(v)) => *threshold = *v,
            (Capability::Wheel { smooth, .. }, S::SmoothScroll(v)) => *smooth = *v,
            (Capability::Wheel { natural, .. }, S::NaturalScroll(v)) => *natural = *v,
            (Capability::ThumbWheel { action, .. }, S::ThumbWheelAction(v)) => *action = v.clone(),
            (Capability::ThumbWheel { speed, .. }, S::ThumbWheelSpeed(v)) => *speed = *v,
            (Capability::ThumbWheel { inverted, .. }, S::ThumbWheelInverted(v)) => *inverted = *v,
            (Capability::Backlight { on, .. }, S::BacklightOn(v)) => *on = *v,
            (Capability::Backlight { auto, .. }, S::BacklightAuto(v)) => *auto = *v,
            (Capability::Backlight { level, .. }, S::BacklightLevel(v)) => *level = *v,
            (Capability::FnInversion { on }, S::FnInversion(v)) => *on = *v,
            (Capability::Hosts { current, .. }, S::Host(v)) => *current = *v,
            (Capability::NoiseControl { mode, .. }, S::NoiseMode(v)) => *mode = *v,
            (Capability::NoiseControl { ambient_level, .. }, S::AmbientLevel(v)) => {
                *ambient_level = *v
            }
            (
                Capability::NoiseControl {
                    conversation_detect,
                    ..
                },
                S::ConversationDetect(v),
            ) => *conversation_detect = Some(*v),
            (Capability::Equaliser { current, .. }, S::Equaliser(v)) => *current = *v,
            (Capability::EarGestures(g), S::PinchLeft(v)) => g.pinch_left = *v,
            (Capability::EarGestures(g), S::PinchRight(v)) => g.pinch_right = *v,
            (Capability::EarGestures(g), S::VolumeSwipe(v)) => g.volume_swipe = *v,
            (Capability::WearPause { on }, S::WearPause(v)) => *on = *v,
            (Capability::Find { on }, S::Find(v)) => *on = *v,
            (Capability::Light { rgb, .. }, S::LightColour(v)) => *rgb = *v,
            (Capability::Light { brightness, .. }, S::LightBrightness(v)) => *brightness = *v,
            (Capability::PlayerNumber { value }, S::PlayerNumber(v)) => *value = *v,
            (Capability::MicLight { on }, S::MicLight(v)) => *on = *v,
            (Capability::TriggerResistance { preset }, S::TriggerResistance(v)) => *preset = *v,
            (Capability::Vibration { strength }, S::Vibration(v)) => *strength = *v,
            // The daemon overwrites this with what really happened.
            (Capability::XboxMode { state }, S::XboxMode(v)) => {
                *state = if *v { XboxState::On } else { XboxState::Off };
            }
            (Capability::Controls { controls }, S::Binding { control, action }) => {
                match controls.iter_mut().find(|c| c.id == *control) {
                    Some(c) => c.binding = action.clone(),
                    None => return false,
                }
            }
            _ => return false,
        }
        true
    }
}

/// One settable field with its new value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "field", content = "value", rename_all = "snake_case")]
pub enum SetValue {
    PointerSpeed(u16),
    FreeSpinAuto(bool),
    FreeSpinThreshold(u8),
    SmoothScroll(bool),
    NaturalScroll(bool),
    ThumbWheelAction(Action),
    ThumbWheelSpeed(u8),
    ThumbWheelInverted(bool),
    BacklightOn(bool),
    BacklightAuto(bool),
    BacklightLevel(u8),
    FnInversion(bool),
    Host(u8),
    NoiseMode(NoiseMode),
    AmbientLevel(u8),
    ConversationDetect(bool),
    Equaliser(EqPreset),
    PinchLeft(PinchAction),
    PinchRight(PinchAction),
    VolumeSwipe(bool),
    WearPause(bool),
    Find(bool),
    LightColour(Rgb),
    LightBrightness(Brightness),
    PlayerNumber(u8),
    MicLight(bool),
    TriggerResistance(Resistance),
    Vibration(u8),
    XboxMode(bool),
    /// A control's binding; `field()` is the same for every control, so stored bindings
    /// live in a profile, not in the stored values.
    Binding {
        control: ControlId,
        action: Action,
    },
}

impl SetValue {
    /// The field's stable name (the same token the JSON tag uses).
    pub fn field(&self) -> &'static str {
        match self {
            SetValue::PointerSpeed(_) => "pointer_speed",
            SetValue::FreeSpinAuto(_) => "free_spin_auto",
            SetValue::FreeSpinThreshold(_) => "free_spin_threshold",
            SetValue::SmoothScroll(_) => "smooth_scroll",
            SetValue::NaturalScroll(_) => "natural_scroll",
            SetValue::ThumbWheelAction(_) => "thumb_wheel_action",
            SetValue::ThumbWheelSpeed(_) => "thumb_wheel_speed",
            SetValue::ThumbWheelInverted(_) => "thumb_wheel_inverted",
            SetValue::BacklightOn(_) => "backlight_on",
            SetValue::BacklightAuto(_) => "backlight_auto",
            SetValue::BacklightLevel(_) => "backlight_level",
            SetValue::FnInversion(_) => "fn_inversion",
            SetValue::Host(_) => "host",
            SetValue::NoiseMode(_) => "noise_mode",
            SetValue::AmbientLevel(_) => "ambient_level",
            SetValue::ConversationDetect(_) => "conversation_detect",
            SetValue::Equaliser(_) => "equaliser",
            SetValue::PinchLeft(_) => "pinch_left",
            SetValue::PinchRight(_) => "pinch_right",
            SetValue::VolumeSwipe(_) => "volume_swipe",
            SetValue::WearPause(_) => "wear_pause",
            SetValue::Find(_) => "find",
            SetValue::LightColour(_) => "light_colour",
            SetValue::LightBrightness(_) => "light_brightness",
            SetValue::PlayerNumber(_) => "player_number",
            SetValue::MicLight(_) => "mic_light",
            SetValue::TriggerResistance(_) => "trigger_resistance",
            SetValue::Vibration(_) => "vibration",
            SetValue::XboxMode(_) => "xbox_mode",
            SetValue::Binding { .. } => "binding",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples() -> Vec<Capability> {
        vec![
            Capability::Battery {
                cells: vec![
                    Cell {
                        name: CellName::Left,
                        percent: 80,
                        charging: false,
                    },
                    Cell {
                        name: CellName::Case,
                        percent: 20,
                        charging: true,
                    },
                ],
            },
            Capability::Controls {
                controls: vec![Control {
                    id: ControlId(0xc3),
                    name: Some("Gesture button".into()),
                    gestures: true,
                    binding: Action::Gestures(Default::default()),
                }],
            },
            Capability::PointerSpeed {
                min: 200,
                max: 8000,
                step: 50,
                value: 1000,
            },
            Capability::Wheel {
                auto_free_spin: true,
                threshold: 20,
                smooth: false,
                natural: true,
            },
            Capability::ThumbWheel {
                action: Action::Default,
                speed: 3,
                inverted: false,
            },
            Capability::Backlight {
                on: true,
                auto: true,
                level: 2,
                levels: 5,
                timeout_s: Some(30),
            },
            Capability::FnInversion { on: true },
            Capability::Hosts {
                slots: vec![Host {
                    name: Some("Desk".into()),
                    bus: Some("bolt".into()),
                    paired: true,
                }],
                current: 0,
            },
            Capability::NoiseControl {
                modes: vec![
                    NoiseMode::Off,
                    NoiseMode::Anc,
                    NoiseMode::Ambient,
                    NoiseMode::Adaptive,
                ],
                mode: NoiseMode::Anc,
                ambient_level: 2,
                ambient_max: 3,
                conversation_detect: Some(false),
            },
            Capability::Equaliser {
                presets: vec![EqPreset::Normal, EqPreset::BassBoost],
                current: EqPreset::Normal,
            },
            Capability::EarGestures(EarGestures {
                pinch_left: PinchAction::NoiseControl,
                pinch_right: PinchAction::Assistant,
                volume_swipe: true,
            }),
            Capability::WearPause { on: true },
            Capability::Find { on: false },
            Capability::Light {
                rgb: Rgb { r: 1, g: 2, b: 3 },
                brightness: Brightness::Dim,
            },
            Capability::PlayerNumber { value: 2 },
            Capability::MicLight { on: true },
            Capability::TriggerResistance {
                preset: Resistance::Strong,
            },
            Capability::Vibration { strength: 70 },
            Capability::Info {
                maker: Some("Logitech".into()),
                detail: None,
            },
            Capability::XboxMode {
                state: XboxState::PausedForSteam,
            },
        ]
    }

    #[test]
    fn capability_round_trips_through_serde() {
        for c in samples() {
            let json = serde_json::to_string(&c).unwrap();
            let back: Capability = serde_json::from_str(&json).unwrap();
            assert_eq!(back, c, "{json}");
        }
        let json = serde_json::to_value(&samples()[2]).unwrap();
        assert_eq!(json["capability"], "pointer_speed");
        assert_eq!(json["value"], 1000);
    }

    #[test]
    fn set_value_names_one_field() {
        let all = vec![
            SetValue::PointerSpeed(1),
            SetValue::FreeSpinAuto(true),
            SetValue::FreeSpinThreshold(1),
            SetValue::SmoothScroll(true),
            SetValue::NaturalScroll(true),
            SetValue::ThumbWheelAction(Action::Nothing),
            SetValue::ThumbWheelSpeed(1),
            SetValue::ThumbWheelInverted(true),
            SetValue::BacklightOn(true),
            SetValue::BacklightAuto(true),
            SetValue::BacklightLevel(1),
            SetValue::FnInversion(true),
            SetValue::Host(1),
            SetValue::NoiseMode(NoiseMode::Off),
            SetValue::AmbientLevel(1),
            SetValue::ConversationDetect(true),
            SetValue::Equaliser(EqPreset::Soft),
            SetValue::PinchLeft(PinchAction::Volume),
            SetValue::PinchRight(PinchAction::Volume),
            SetValue::VolumeSwipe(true),
            SetValue::WearPause(true),
            SetValue::Find(true),
            SetValue::LightColour(Rgb { r: 0, g: 0, b: 0 }),
            SetValue::LightBrightness(Brightness::Bright),
            SetValue::PlayerNumber(1),
            SetValue::MicLight(true),
            SetValue::TriggerResistance(Resistance::Soft),
            SetValue::Vibration(1),
            SetValue::XboxMode(true),
            SetValue::Binding {
                control: ControlId(1),
                action: Action::Nothing,
            },
        ];
        let mut seen = std::collections::BTreeSet::new();
        for s in &all {
            assert!(seen.insert(s.field()), "duplicate {}", s.field());
            let json = serde_json::to_value(s).unwrap();
            assert_eq!(json["field"], s.field());
            let back: SetValue = serde_json::from_value(json).unwrap();
            assert_eq!(&back, s);
        }
    }

    #[test]
    fn apply_updates_matching_field_only() {
        let mut c = Capability::PointerSpeed {
            min: 200,
            max: 8000,
            step: 50,
            value: 1000,
        };
        assert!(c.apply(&SetValue::PointerSpeed(1600)));
        assert!(matches!(c, Capability::PointerSpeed { value: 1600, .. }));
        assert!(!c.apply(&SetValue::Vibration(5)));
    }
}
