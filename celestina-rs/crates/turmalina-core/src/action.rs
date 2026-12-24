//! Action a control performs: key chords, niri actions, media keys, gestures, commands.
use crate::keys::KeyName;
use serde::{Deserialize, Deserializer, Serialize};
use std::fmt;

/// Most keys in a chord.
pub const CHORD_MAX: usize = 4;
pub const DESKTOP_ID_MAX: usize = 128;
pub const ARGV_MAX_ARGS: usize = 32;
pub const ARGV_MAX_ARG_BYTES: usize = 256;
pub const ARGV_MAX_TOTAL: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Middle,
    Back,
    Forward,
}

impl MouseButton {
    /// BTN_MIDDLE, BTN_SIDE (back), BTN_EXTRA (forward) from input-event-codes.h.
    pub fn code(self) -> u16 {
        match self {
            MouseButton::Middle => 0x112,
            MouseButton::Back => 0x113,
            MouseButton::Forward => 0x114,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKey {
    PlayPause,
    Next,
    Previous,
    Mute,
    VolumeUp,
    VolumeDown,
}

impl MediaKey {
    pub fn key(self) -> KeyName {
        match self {
            MediaKey::PlayPause => KeyName::PlayPause,
            MediaKey::Next => KeyName::NextTrack,
            MediaKey::Previous => KeyName::PreviousTrack,
            MediaKey::Mute => KeyName::Mute,
            MediaKey::VolumeUp => KeyName::VolumeUp,
            MediaKey::VolumeDown => KeyName::VolumeDown,
        }
    }

    pub fn code(self) -> u16 {
        self.key().code()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NiriAction {
    ToggleOverview,
    FocusWorkspaceUp,
    FocusWorkspaceDown,
    FocusColumnLeft,
    FocusColumnRight,
    MoveColumnLeft,
    MoveColumnRight,
    CloseWindow,
    MaximizeColumn,
    FullscreenWindow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChordError {
    Empty,
    TooLong,
}

impl fmt::Display for ChordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ChordError::Empty => write!(f, "a chord needs at least one key"),
            ChordError::TooLong => write!(f, "a chord holds at most {CHORD_MAX} keys"),
        }
    }
}

impl std::error::Error for ChordError {}

/// One to four keys pressed together, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Chord(Vec<KeyName>);

impl Chord {
    pub fn new(keys: Vec<KeyName>) -> Result<Chord, ChordError> {
        match keys.len() {
            0 => Err(ChordError::Empty),
            n if n > CHORD_MAX => Err(ChordError::TooLong),
            _ => Ok(Chord(keys)),
        }
    }

    pub fn keys(&self) -> &[KeyName] {
        &self.0
    }
}

impl<'de> Deserialize<'de> for Chord {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Chord::new(Vec::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopIdError;

impl fmt::Display for DesktopIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "desktop id must be 1..={DESKTOP_ID_MAX} bytes of [A-Za-z0-9._+-]"
        )
    }
}

impl std::error::Error for DesktopIdError {}

/// An application's desktop file id, as content activation takes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DesktopId(String);

impl DesktopId {
    pub fn new(s: &str) -> Result<DesktopId, DesktopIdError> {
        let ok = !s.is_empty()
            && s.len() <= DESKTOP_ID_MAX
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'));
        if ok {
            Ok(DesktopId(s.to_string()))
        } else {
            Err(DesktopIdError)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<'de> Deserialize<'de> for DesktopId {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        DesktopId::new(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgvError {
    Empty,
    TooManyArgs,
    ArgTooLong,
    TooLong,
}

impl fmt::Display for ArgvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ArgvError::Empty => write!(f, "a command needs a program"),
            ArgvError::TooManyArgs => write!(f, "a command has at most {ARGV_MAX_ARGS} arguments"),
            ArgvError::ArgTooLong => {
                write!(f, "an argument is longer than {ARGV_MAX_ARG_BYTES} bytes")
            }
            ArgvError::TooLong => write!(f, "a command is longer than {ARGV_MAX_TOTAL} bytes"),
        }
    }
}

impl std::error::Error for ArgvError {}

/// A program and its arguments, never a shell line. At most 32 arguments, 256 bytes each,
/// 4 KiB in all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Argv(Vec<String>);

impl Argv {
    pub fn new(args: Vec<String>) -> Result<Argv, ArgvError> {
        if args.is_empty() || args[0].is_empty() {
            return Err(ArgvError::Empty);
        }
        if args.len() > ARGV_MAX_ARGS {
            return Err(ArgvError::TooManyArgs);
        }
        if args.iter().any(|a| a.len() > ARGV_MAX_ARG_BYTES) {
            return Err(ArgvError::ArgTooLong);
        }
        if args.iter().map(String::len).sum::<usize>() > ARGV_MAX_TOTAL {
            return Err(ArgvError::TooLong);
        }
        Ok(Argv(args))
    }

    pub fn args(&self) -> &[String] {
        &self.0
    }
}

impl<'de> Deserialize<'de> for Argv {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Argv::new(Vec::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

/// Every action except `Gestures`; what one gesture direction may do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum PlainAction {
    Default,
    MouseButton(MouseButton),
    Niri(NiriAction),
    Keys(Chord),
    Media(MediaKey),
    OpenApp(DesktopId),
    Command(Argv),
    PointerSpeedCycle,
    WheelModeToggle,
    Nothing,
}

/// Five actions of a gesture button. Nothing in here can be `Gestures` (type-enforced).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gestures {
    pub press: PlainAction,
    pub up: PlainAction,
    pub down: PlainAction,
    pub left: PlainAction,
    pub right: PlainAction,
}

impl Default for Gestures {
    /// "My calls": up/down move between workspaces, left/right between columns, press opens
    /// the overview.
    fn default() -> Gestures {
        Gestures {
            press: PlainAction::Niri(NiriAction::ToggleOverview),
            up: PlainAction::Niri(NiriAction::FocusWorkspaceUp),
            down: PlainAction::Niri(NiriAction::FocusWorkspaceDown),
            left: PlainAction::Niri(NiriAction::FocusColumnLeft),
            right: PlainAction::Niri(NiriAction::FocusColumnRight),
        }
    }
}

/// A control's action on a press, and another on a second press soon after.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DoublePress {
    pub single: PlainAction,
    pub double: PlainAction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Action {
    /// Not diverted: the device does what it does.
    Default,
    MouseButton(MouseButton),
    Gestures(Gestures),
    Niri(NiriAction),
    Keys(Chord),
    Media(MediaKey),
    OpenApp(DesktopId),
    Command(Argv),
    PointerSpeedCycle,
    WheelModeToggle,
    Nothing,
    DoublePress(DoublePress),
}

impl Action {
    /// What one press runs.
    pub fn single(&self) -> Action {
        match self {
            Action::DoublePress(d) => d.single.clone().into(),
            other => other.clone(),
        }
    }

    /// What a second press soon after runs, when there is something.
    pub fn double(&self) -> Option<&PlainAction> {
        match self {
            Action::DoublePress(d) => Some(&d.double),
            _ => None,
        }
    }

    /// This action with `double` on a second press; `Nothing` or `Default`
    /// takes it off. `None` for an action that cannot carry one: the
    /// device's own (not diverted) and gestures (the press is taken).
    pub fn with_double(&self, double: PlainAction) -> Option<Action> {
        let single = PlainAction::from_action(&self.single())?;
        if single == PlainAction::Default {
            return None;
        }
        Some(match double {
            PlainAction::Nothing | PlainAction::Default => single.into(),
            double => Action::DoublePress(DoublePress { single, double }),
        })
    }

    /// `first` as the press action, keeping this action's second press
    /// when `first` can carry it.
    pub fn with_single(&self, first: Action) -> Action {
        match self.double() {
            Some(double) => first.with_double(double.clone()).unwrap_or(first),
            None => first,
        }
    }
}

impl PlainAction {
    /// `action` as one that runs on a single press; `None` for gestures
    /// and a double press.
    pub fn from_action(action: &Action) -> Option<PlainAction> {
        Some(match action {
            Action::Default => PlainAction::Default,
            Action::MouseButton(b) => PlainAction::MouseButton(*b),
            Action::Niri(n) => PlainAction::Niri(*n),
            Action::Keys(c) => PlainAction::Keys(c.clone()),
            Action::Media(m) => PlainAction::Media(*m),
            Action::OpenApp(d) => PlainAction::OpenApp(d.clone()),
            Action::Command(a) => PlainAction::Command(a.clone()),
            Action::PointerSpeedCycle => PlainAction::PointerSpeedCycle,
            Action::WheelModeToggle => PlainAction::WheelModeToggle,
            Action::Nothing => PlainAction::Nothing,
            Action::Gestures(_) | Action::DoublePress(_) => return None,
        })
    }
}

impl From<PlainAction> for Action {
    fn from(a: PlainAction) -> Action {
        match a {
            PlainAction::Default => Action::Default,
            PlainAction::MouseButton(b) => Action::MouseButton(b),
            PlainAction::Niri(n) => Action::Niri(n),
            PlainAction::Keys(c) => Action::Keys(c),
            PlainAction::Media(m) => Action::Media(m),
            PlainAction::OpenApp(d) => Action::OpenApp(d),
            PlainAction::Command(a) => Action::Command(a),
            PlainAction::PointerSpeedCycle => Action::PointerSpeedCycle,
            PlainAction::WheelModeToggle => Action::WheelModeToggle,
            PlainAction::Nothing => Action::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gestures_cannot_nest() {
        let nested = r#"{"type":"gestures","value":{
            "press":{"type":"gestures","value":{}},
            "up":{"type":"nothing"},"down":{"type":"nothing"},
            "left":{"type":"nothing"},"right":{"type":"nothing"}}}"#;
        assert!(serde_json::from_str::<Action>(nested).is_err());
        let flat = serde_json::to_string(&Action::Gestures(Gestures::default())).unwrap();
        assert_eq!(
            serde_json::from_str::<Action>(&flat).unwrap(),
            Action::Gestures(Gestures::default())
        );
    }

    #[test]
    fn a_double_press_rides_on_a_plain_action() {
        let overview = PlainAction::Niri(NiriAction::ToggleOverview);
        let super_key = Action::Keys(Chord::new(vec![KeyName::SuperLeft]).unwrap());
        let both = super_key.with_double(overview.clone()).unwrap();
        assert_eq!(both.single(), super_key);
        assert_eq!(both.double(), Some(&overview));
        assert_eq!(super_key.single(), super_key);
        assert_eq!(super_key.double(), None);
        // "Nothing" takes it off; Default and Gestures cannot carry one.
        assert_eq!(
            both.with_double(PlainAction::Nothing),
            Some(super_key.clone())
        );
        assert_eq!(Action::Default.with_double(overview.clone()), None);
        assert_eq!(
            Action::Gestures(Gestures::default()).with_double(overview.clone()),
            None
        );
        // A new first action keeps the second, unless it cannot carry one.
        let middle = Action::MouseButton(MouseButton::Middle);
        assert_eq!(
            both.with_single(middle.clone()),
            middle.with_double(overview.clone()).unwrap()
        );
        assert_eq!(both.with_single(Action::Default), Action::Default);
        let json = serde_json::to_string(&both).unwrap();
        assert!(json.contains("double_press"));
        assert_eq!(serde_json::from_str::<Action>(&json).unwrap(), both);
    }

    #[test]
    fn chord_over_four_keys_is_refused() {
        let k = KeyName::A;
        assert_eq!(Chord::new(vec![k; 5]), Err(ChordError::TooLong));
        assert_eq!(Chord::new(vec![]), Err(ChordError::Empty));
        assert!(Chord::new(vec![k; 4]).is_ok());
        let five = r#"{"type":"keys","value":["a","a","a","a","a"]}"#;
        assert!(serde_json::from_str::<Action>(five).is_err());
    }

    #[test]
    fn command_bounds() {
        let s = |n: usize| "x".repeat(n);
        assert_eq!(Argv::new(vec![]), Err(ArgvError::Empty));
        assert_eq!(Argv::new(vec![String::new()]), Err(ArgvError::Empty));
        assert_eq!(Argv::new(vec![s(1); 33]), Err(ArgvError::TooManyArgs));
        assert_eq!(Argv::new(vec![s(257)]), Err(ArgvError::ArgTooLong));
        assert_eq!(Argv::new(vec![s(256); 17]), Err(ArgvError::TooLong));
        assert!(Argv::new(vec![s(256); 16]).is_ok());
        assert!(DesktopId::new("org.example.App").is_ok());
        assert!(DesktopId::new("a b").is_err());
        assert!(DesktopId::new(&s(129)).is_err());
    }

    #[test]
    fn button_and_media_codes() {
        assert_eq!(MouseButton::Back.code(), 0x113);
        assert_eq!(MediaKey::Next.code(), 163);
        assert_eq!(MediaKey::VolumeUp.code(), 115);
    }
}
