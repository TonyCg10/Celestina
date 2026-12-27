//! Turmalina's pure model: device identity and kind, capabilities and their
//! values, actions, the gesture recogniser, profiles and the settings file.
#![forbid(unsafe_code)]

pub mod action;
pub mod bounded;
pub mod capability;
pub mod device;
pub mod gesture;
pub mod id;
pub mod keys;
pub mod kind;
pub mod profile;
pub mod settings;
pub mod xbox;

pub use action::{
    Action, Argv, ArgvError, Chord, ChordError, DesktopId, DesktopIdError, DoublePress, Gestures,
    MediaKey, MouseButton, NiriAction, PlainAction,
};
pub use bounded::NAME_MAX;
pub use capability::{
    Battery, Brightness, Capability, Cell, CellName, Control, EarGestures, EqPreset, Host,
    NoiseMode, PinchAction, Resistance, Rgb, SetValue, XboxState,
};
pub use device::{Connection, Device, Note};
pub use gesture::{Direction, Press, Recogniser};
pub use id::{ControlId, ControlIdError, DeviceId, IdError};
pub use keys::KeyName;
pub use kind::Kind;
pub use profile::{
    diff, resolve, AppId, AppIdError, Base, Diff, Effective, Field, Profile, ThumbWheelSettings,
    WheelSettings,
};
pub use settings::{DeviceSettings, Settings, SettingsError};
