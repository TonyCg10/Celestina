//! The controls of the device pages, named: what each row edits and how its
//! keys are told apart from the others'.

use celestina_app::controls::segment_key;
use celestina_ui::Key;
use turmalina_core::{Capability, ControlId, Device, Kind};

/// One of a gesture button's five gestures, in the order of its rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Press,
    Up,
    Down,
    Left,
    Right,
}

impl Gesture {
    pub const ALL: [Gesture; 5] = [
        Gesture::Press,
        Gesture::Up,
        Gesture::Down,
        Gesture::Left,
        Gesture::Right,
    ];
}

/// A control's own action, one of its gestures, or its second quick press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Whole,
    Gesture(Gesture),
    Double,
}

/// A thing a row of the device pages edits or presses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Binding(ControlId, Slot),
    Speed,
    AutoSpin,
    Threshold,
    Smooth,
    Natural,
    ThumbAction,
    ThumbSpeed,
    ThumbInvert,
    BacklightOn,
    BacklightAuto,
    BacklightLevel,
    FnInversion,
    /// The key cap at this place in the top row.
    Cap(u8),
    /// "Cambiar" of this host slot.
    Host(u8),
    NoiseMode,
    AmbientLevel,
    Conversation,
    Equaliser,
    VolumeSwipe,
    WearPause,
    Find,
    /// This swatch of the light's colours.
    Swatch(u8),
    /// The "+" after the swatches.
    Custom,
    Brightness,
    PlayerNumber,
    MicLight,
    /// Xbox mode's switch, and its retry while it failed.
    XboxMode,
    XboxRetry,
    Trigger,
    Strength,
    Vibrate,
}

/// How many swatches the light row draws: the six presets and the current
/// colour when it is none of them.
pub const SWATCHES: u8 = 7;

/// Which node of a row a key is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Node {
    /// The drop-down, the slider or the row that toggles.
    Main,
    /// "Volver a como en todas".
    Reset,
}

impl Part {
    pub fn code(self) -> u64 {
        match self {
            Part::Binding(control, slot) => {
                let slot = match slot {
                    Slot::Whole => 0,
                    Slot::Gesture(gesture) => 1 + gesture as u64,
                    Slot::Double => 6,
                };
                (u64::from(control.0) << 8) | slot
            }
            Part::Speed => 0x1_0000,
            Part::AutoSpin => 0x1_0001,
            Part::Threshold => 0x1_0002,
            Part::Smooth => 0x1_0003,
            Part::Natural => 0x1_0004,
            Part::ThumbAction => 0x1_0005,
            Part::ThumbSpeed => 0x1_0006,
            Part::ThumbInvert => 0x1_0007,
            Part::BacklightOn => 0x2_0000,
            Part::BacklightAuto => 0x2_0001,
            Part::BacklightLevel => 0x2_0002,
            Part::FnInversion => 0x2_0003,
            Part::NoiseMode => 0x2_0004,
            Part::AmbientLevel => 0x2_0005,
            Part::Conversation => 0x2_0006,
            Part::Equaliser => 0x2_0007,
            Part::VolumeSwipe => 0x2_0008,
            Part::WearPause => 0x2_0009,
            Part::Find => 0x2_000a,
            Part::Custom => 0x2_000b,
            Part::Brightness => 0x2_000c,
            Part::PlayerNumber => 0x2_000d,
            Part::MicLight => 0x2_000e,
            Part::Trigger => 0x2_000f,
            Part::Strength => 0x2_0010,
            Part::Vibrate => 0x2_0011,
            Part::XboxMode => 0x2_0012,
            Part::XboxRetry => 0x2_0013,
            Part::Cap(at) => 0x3_0000 | u64::from(at),
            Part::Host(at) => 0x3_0100 | u64::from(at),
            Part::Swatch(at) => 0x3_0200 | u64::from(at),
        }
    }

    /// Whether this part is a segmented control: its segments are the keys.
    pub const fn segmented(self) -> bool {
        matches!(self, Part::NoiseMode | Part::Brightness | Part::Trigger)
    }

    /// The key of `node` of this part's row.
    pub fn key(self, node: Node) -> Key {
        let name = match node {
            Node::Main => "turmalina-part",
            Node::Reset => "turmalina-part-reset",
        };
        Key::indexed(name, self.code())
    }
}

/// Every part `device` has a row for.
pub fn parts(device: &Device) -> Vec<Part> {
    let mut parts = Vec::new();
    for capability in &device.capabilities {
        match capability {
            Capability::Controls { controls } => {
                if device.kind == Kind::Keyboard {
                    let caps = controls.len().min(usize::from(u8::MAX));
                    parts.extend((0..caps).filter_map(|at| u8::try_from(at).ok().map(Part::Cap)));
                }
                for control in controls {
                    parts.push(Part::Binding(control.id, Slot::Whole));
                    parts.extend(
                        Gesture::ALL
                            .map(|gesture| Part::Binding(control.id, Slot::Gesture(gesture))),
                    );
                    parts.push(Part::Binding(control.id, Slot::Double));
                }
            }
            Capability::PointerSpeed { .. } => parts.push(Part::Speed),
            Capability::Wheel { .. } => {
                parts.extend([Part::AutoSpin, Part::Threshold, Part::Smooth, Part::Natural])
            }
            Capability::ThumbWheel { .. } => {
                parts.extend([Part::ThumbAction, Part::ThumbSpeed, Part::ThumbInvert]);
            }
            Capability::Backlight { .. } => {
                parts.extend([Part::BacklightOn, Part::BacklightAuto, Part::BacklightLevel])
            }
            Capability::FnInversion { .. } => parts.push(Part::FnInversion),
            Capability::Hosts { slots, .. } => {
                let slots = slots.len().min(usize::from(u8::MAX));
                parts.extend((0..slots).filter_map(|at| u8::try_from(at).ok().map(Part::Host)));
            }
            Capability::NoiseControl { .. } => {
                parts.extend([Part::NoiseMode, Part::AmbientLevel, Part::Conversation]);
            }
            Capability::Equaliser { .. } => parts.push(Part::Equaliser),
            Capability::EarGestures(_) => parts.push(Part::VolumeSwipe),
            Capability::WearPause { .. } => parts.push(Part::WearPause),
            Capability::Find { .. } => parts.push(Part::Find),
            Capability::Light { .. } => {
                parts.extend((0..SWATCHES).map(Part::Swatch));
                parts.extend([Part::Custom, Part::Brightness]);
            }
            Capability::PlayerNumber { .. } => parts.push(Part::PlayerNumber),
            Capability::MicLight { .. } => parts.push(Part::MicLight),
            Capability::TriggerResistance { .. } => parts.push(Part::Trigger),
            Capability::Vibration { .. } => parts.extend([Part::Strength, Part::Vibrate]),
            Capability::XboxMode { .. } => parts.extend([Part::XboxMode, Part::XboxRetry]),
            _ => {}
        }
    }
    parts
}

/// The segmented part and segment `key` is of in `device`'s page.
pub fn segment_of(device: &Device, key: Key) -> Option<(Part, usize)> {
    parts(device)
        .into_iter()
        .filter(|part| part.segmented())
        .find_map(|part| {
            (0..8)
                .find(|at| segment_key(&part.key(Node::Main), *at) == key)
                .map(|at| (part, at))
        })
}

/// The part and node `key` is of in `device`'s page.
pub fn part_of(device: &Device, key: Key) -> Option<(Part, Node)> {
    parts(device).into_iter().find_map(|part| {
        [Node::Main, Node::Reset]
            .into_iter()
            .find(|node| part.key(*node) == key)
            .map(|node| (part, node))
    })
}
