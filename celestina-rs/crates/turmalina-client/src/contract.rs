//! Bus contract: names, bounds, the snapshot and pairing-state JSON, and the
//! argument codecs both ends share.
use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use turmalina_core::bounded::{self, NAME_MAX};

use turmalina_core::profile::{AppId, Profile, ThumbWheelSettings, WheelSettings};
use turmalina_core::{Action, ControlId, Device, DeviceId, Kind, SetValue};

pub const BUS_NAME: &str = "org.celestina.Turmalina.Daemon";
pub const OBJECT_PATH: &str = "/org/celestina/Peripherals";
pub const INTERFACE: &str = "org.celestina.Peripherals1";

/// The snapshot's `version` field.
pub const SNAPSHOT_VERSION: u32 = 1;
/// Longest device id argument, in bytes.
pub const MAX_DEVICE_ID: usize = 64;
/// Longest JSON argument (a set value, an action, a profile field), in bytes.
pub const MAX_JSON: usize = 16 * 1024;
/// Longest other string argument, in bytes.
pub const MAX_STRING: usize = 4 * 1024;
/// Longest snapshot a client decodes, in bytes.
pub const MAX_SNAPSHOT: usize = 1024 * 1024;
/// Longest pairing-state text a client decodes, in bytes.
const MAX_PAIRING: usize = 64 * 1024;
/// Longest candidate address, in hex digits.
const MAX_ADDRESS: usize = 64;

/// Why a bus value is refused.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ContractError {
    /// `what` is longer than `max` bytes.
    TooLong { what: &'static str, max: usize },
    /// Not valid JSON for the type.
    Json(String),
    /// A snapshot of a version this build does not read.
    Version(u64),
    /// A device id that does not parse.
    BadId(String),
    /// A candidate address that is not hex.
    BadAddress,
}

impl fmt::Display for ContractError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong { what, max } => write!(f, "{what} is longer than {max} bytes"),
            Self::Json(detail) => write!(f, "bad JSON: {detail}"),
            Self::Version(v) => write!(f, "unknown snapshot version {v}"),
            Self::BadId(detail) => write!(f, "bad device id: {detail}"),
            Self::BadAddress => f.write_str("a candidate address is not hex"),
        }
    }
}

impl std::error::Error for ContractError {}

fn json_error(error: &serde_json::Error) -> ContractError {
    ContractError::Json(bounded::text(&error.to_string(), NAME_MAX * 2))
}

/// Refuses `text` longer than `max` bytes.
///
/// # Errors
///
/// [`ContractError::TooLong`] with `what` naming the argument.
pub fn check_bounded(text: &str, max: usize, what: &'static str) -> Result<(), ContractError> {
    if text.len() > max {
        return Err(ContractError::TooLong { what, max });
    }
    Ok(())
}

/// A device id argument: at most [`MAX_DEVICE_ID`] bytes and a valid id.
///
/// # Errors
///
/// [`ContractError::TooLong`] or [`ContractError::BadId`].
pub fn check_device(text: &str) -> Result<DeviceId, ContractError> {
    check_bounded(text, MAX_DEVICE_ID, "device id")?;
    DeviceId::parse(text).map_err(|error| ContractError::BadId(error.to_string()))
}

/// What `Snapshot()` answers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub version: u32,
    pub devices: Vec<Device>,
}

impl Snapshot {
    #[must_use]
    pub fn new(devices: Vec<Device>) -> Self {
        Self {
            version: SNAPSHOT_VERSION,
            devices,
        }
    }

    /// The JSON text.
    ///
    /// # Errors
    ///
    /// [`ContractError::Json`] if serialisation fails.
    pub fn encode(&self) -> Result<String, ContractError> {
        serde_json::to_string(self).map_err(|error| json_error(&error))
    }

    /// Reads a snapshot of at most [`MAX_SNAPSHOT`] bytes; the version is
    /// checked before the devices are, and every device text is clamped.
    ///
    /// # Errors
    ///
    /// [`ContractError::TooLong`], [`ContractError::Version`] or [`ContractError::Json`].
    pub fn decode(text: &str) -> Result<Self, ContractError> {
        check_bounded(text, MAX_SNAPSHOT, "snapshot")?;
        let value: Value = serde_json::from_str(text).map_err(|error| json_error(&error))?;
        let version = value.get("version").and_then(Value::as_u64).unwrap_or(0);
        if version != u64::from(SNAPSHOT_VERSION) {
            return Err(ContractError::Version(version));
        }
        let mut snapshot: Self =
            serde_json::from_value(value).map_err(|error| json_error(&error))?;
        snapshot.devices.iter_mut().for_each(Device::clamp_text);
        Ok(snapshot)
    }
}

/// A bud-side of a passkey click sequence.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    Right,
}

/// A device a pairing search found.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    pub name: String,
    pub kind: Kind,
    /// What `PairChoose` takes back: hex digits.
    pub address: String,
}

/// The receiver's pairing, as `PairStart()` and `Pairing` carry it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PairingState {
    Idle,
    Searching,
    Found {
        devices: Vec<Candidate>,
    },
    /// Digits to type on the new keyboard, or left/right clicks on a mouse.
    Passkey {
        digits: Option<String>,
        clicks: Option<Vec<Side>>,
    },
    Done {
        slot: u8,
    },
    Failed {
        reason: String,
    },
}

impl PairingState {
    /// The JSON text.
    ///
    /// # Errors
    ///
    /// [`ContractError::Json`] if serialisation fails.
    pub fn encode(&self) -> Result<String, ContractError> {
        serde_json::to_string(self).map_err(|error| json_error(&error))
    }

    /// Reads a state; candidate names are clamped, addresses must be hex.
    ///
    /// # Errors
    ///
    /// [`ContractError::TooLong`], [`ContractError::Json`] or [`ContractError::BadAddress`].
    pub fn decode(text: &str) -> Result<Self, ContractError> {
        check_bounded(text, MAX_PAIRING, "pairing state")?;
        let mut state: Self = serde_json::from_str(text).map_err(|error| json_error(&error))?;
        match &mut state {
            Self::Found { devices } => {
                for candidate in devices {
                    candidate.name = bounded::text(&candidate.name, NAME_MAX);
                    let hex = !candidate.address.is_empty()
                        && candidate.address.len() <= MAX_ADDRESS
                        && candidate
                            .address
                            .bytes()
                            .all(|byte| byte.is_ascii_hexdigit());
                    if !hex {
                        return Err(ContractError::BadAddress);
                    }
                }
            }
            Self::Failed { reason } => *reason = bounded::text(reason, MAX_STRING),
            _ => {}
        }
        Ok(state)
    }
}

/// The `Set` value argument.
///
/// # Errors
///
/// [`ContractError::Json`] if serialisation fails.
pub fn encode_set(value: &SetValue) -> Result<String, ContractError> {
    serde_json::to_string(value).map_err(|error| json_error(&error))
}

/// Reads a `Set` value argument of at most [`MAX_JSON`] bytes.
///
/// # Errors
///
/// [`ContractError::TooLong`] or [`ContractError::Json`].
pub fn decode_set(text: &str) -> Result<SetValue, ContractError> {
    check_bounded(text, MAX_JSON, "value")?;
    serde_json::from_str(text).map_err(|error| json_error(&error))
}

/// The `SetBinding` action argument.
///
/// # Errors
///
/// [`ContractError::Json`] if serialisation fails.
pub fn encode_action(action: &Action) -> Result<String, ContractError> {
    serde_json::to_string(action).map_err(|error| json_error(&error))
}

/// Reads a `SetBinding` action argument of at most [`MAX_JSON`] bytes.
///
/// # Errors
///
/// [`ContractError::TooLong`] or [`ContractError::Json`].
pub fn decode_action(text: &str) -> Result<Action, ContractError> {
    check_bounded(text, MAX_JSON, "action")?;
    serde_json::from_str(text).map_err(|error| json_error(&error))
}

/// One field of an application's profile; `None` returns it to the base
/// ("Como en todas").
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "field", content = "value", rename_all = "snake_case")]
pub enum ProfileField {
    PointerSpeed(Option<u16>),
    Wheel(Option<WheelSettings>),
    ThumbWheel(Option<ThumbWheelSettings>),
    Binding {
        control: ControlId,
        action: Option<Action>,
    },
}

/// The `SetProfileField` field argument.
///
/// # Errors
///
/// [`ContractError::Json`] if serialisation fails.
pub fn encode_profile_field(field: &ProfileField) -> Result<String, ContractError> {
    serde_json::to_string(field).map_err(|error| json_error(&error))
}

/// A device's application profiles, the `Profiles` reply.
///
/// # Errors
///
/// [`ContractError`] when serialisation fails.
pub fn encode_profiles(profiles: &BTreeMap<AppId, Profile>) -> Result<String, ContractError> {
    serde_json::to_string(profiles).map_err(|error| json_error(&error))
}

/// Reads a `Profiles` reply of at most [`MAX_SNAPSHOT`] bytes.
///
/// # Errors
///
/// [`ContractError`] when it is too long or not a profile map.
pub fn decode_profiles(text: &str) -> Result<BTreeMap<AppId, Profile>, ContractError> {
    check_bounded(text, MAX_SNAPSHOT, "profiles")?;
    serde_json::from_str(text).map_err(|error| json_error(&error))
}

/// Reads a `SetProfileField` field argument of at most [`MAX_JSON`] bytes.
///
/// # Errors
///
/// [`ContractError::TooLong`] or [`ContractError::Json`].
pub fn decode_profile_field(text: &str) -> Result<ProfileField, ContractError> {
    check_bounded(text, MAX_JSON, "field")?;
    serde_json::from_str(text).map_err(|error| json_error(&error))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_round_trip() {
        let mut profiles = BTreeMap::new();
        let mut blender = Profile::default();
        blender.bindings.insert(ControlId(0xc3), Action::Nothing);
        if let Ok(app) = AppId::new("blender") {
            profiles.insert(app, blender);
        }
        let text = encode_profiles(&profiles).unwrap_or_default();
        assert_eq!(decode_profiles(&text), Ok(profiles));
    }

    #[test]
    fn a_profile_field_round_trips() {
        let field = ProfileField::Binding {
            control: ControlId(0xc3),
            action: None,
        };
        let text = encode_profile_field(&field).unwrap_or_default();
        assert_eq!(decode_profile_field(&text), Ok(field));
        assert_eq!(
            decode_profile_field(r#"{"field":"pointer_speed","value":null}"#),
            Ok(ProfileField::PointerSpeed(None))
        );
    }

    #[test]
    fn unknown_version_is_an_error() {
        let text = r#"{"version":2,"devices":[]}"#;
        assert_eq!(Snapshot::decode(text), Err(ContractError::Version(2)));
        assert_eq!(Snapshot::decode("{}"), Err(ContractError::Version(0)));
    }

    #[test]
    fn bounds_are_checked() {
        let long = "a".repeat(MAX_DEVICE_ID + 1);
        assert!(check_device(&long).is_err());
        assert!(decode_set(&" ".repeat(MAX_JSON + 1)).is_err());
        assert!(Snapshot::decode(&" ".repeat(MAX_SNAPSHOT + 1)).is_err());
    }

    #[test]
    fn pairing_states_round_trip() {
        let states = [
            PairingState::Idle,
            PairingState::Searching,
            PairingState::Found {
                devices: vec![Candidate {
                    name: "MX Anywhere 3S".to_owned(),
                    kind: Kind::Mouse,
                    address: "00ff12ab".to_owned(),
                }],
            },
            PairingState::Passkey {
                digits: Some("123456".to_owned()),
                clicks: None,
            },
            PairingState::Passkey {
                digits: None,
                clicks: Some(vec![Side::Left, Side::Right]),
            },
            PairingState::Done { slot: 2 },
            PairingState::Failed {
                reason: "timeout".to_owned(),
            },
        ];
        for state in states {
            let text = state.encode().expect("encode");
            assert_eq!(
                PairingState::decode(&text).expect("decode"),
                state,
                "{text}"
            );
        }
        let bad = r#"{"state":"found","devices":[{"name":"x","kind":"mouse","address":"zz"}]}"#;
        assert_eq!(PairingState::decode(bad), Err(ContractError::BadAddress));
    }
}
