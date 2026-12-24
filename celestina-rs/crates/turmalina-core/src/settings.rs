//! Settings file shape (`devices.toml`): hidden devices, per-device base, overlays and stored values.
use crate::capability::SetValue;
use crate::id::DeviceId;
use crate::profile::{AppId, Base, Profile};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Largest settings text `parse` accepts.
pub const SETTINGS_MAX: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq)]
pub enum SettingsError {
    TooLarge,
    Parse(String),
    Write(String),
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SettingsError::TooLarge => {
                write!(f, "settings file is larger than {SETTINGS_MAX} bytes")
            }
            SettingsError::Parse(e) => write!(f, "settings file does not parse: {e}"),
            SettingsError::Write(e) => write!(f, "settings could not be written: {e}"),
        }
    }
}

impl std::error::Error for SettingsError {}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DeviceSettings {
    #[serde(default)]
    pub base: Base,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub apps: BTreeMap<AppId, Profile>,
    /// Last value set per field (one entry per `SetValue::field()`), so the daemon can say
    /// the device differs from what was stored.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<SetValue>,
    /// Keys this version does not know, kept for the next one.
    #[serde(flatten)]
    pub unknown: BTreeMap<String, toml::Value>,
}

impl DeviceSettings {
    pub fn stored(&self, field: &str) -> Option<&SetValue> {
        self.values.iter().find(|v| v.field() == field)
    }

    /// Replaces the stored value of the same field.
    pub fn store(&mut self, value: SetValue) {
        match self.values.iter_mut().find(|v| v.field() == value.field()) {
            Some(slot) => *slot = value,
            None => self.values.push(value),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden: BTreeSet<DeviceId>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub devices: BTreeMap<DeviceId, DeviceSettings>,
    #[serde(flatten)]
    pub unknown: BTreeMap<String, toml::Value>,
}

impl Settings {
    pub fn parse(text: &str) -> Result<Settings, SettingsError> {
        if text.len() > SETTINGS_MAX {
            return Err(SettingsError::TooLarge);
        }
        toml::from_str(text).map_err(|e| SettingsError::Parse(e.to_string()))
    }

    /// TOML text for the file, with unknown keys put back.
    pub fn to_toml(&self) -> Result<String, SettingsError> {
        // Through `toml::Value` so plain values come before tables, as TOML needs.
        let value = toml::Value::try_from(self).map_err(|e| SettingsError::Write(e.to_string()))?;
        toml::to_string(&value).map_err(|e| SettingsError::Write(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{Action, MediaKey};
    use crate::capability::NoiseMode;
    use crate::id::ControlId;
    use crate::profile::Field;

    const FILE: &str = r#"
future = "kept"
hidden = ["bt:aa:bb:cc:dd:ee:ff"]

[extra_table]
n = 3

[devices."logi:0000b034:00000001"]
note = "mine"

[devices."logi:0000b034:00000001".base]
pointer_speed = 1200

[devices."logi:0000b034:00000001".base.bindings.0x00c3]
type = "media"
value = "mute"

[devices."logi:0000b034:00000001".apps.firefox]
pointer_speed = 600

[[devices."logi:0000b034:00000001".values]]
field = "smooth_scroll"
value = true
"#;

    #[test]
    fn settings_round_trip_keeps_unknown_keys() {
        let s = Settings::parse(FILE).unwrap();
        assert_eq!(s.unknown["future"].as_str(), Some("kept"));
        let id = DeviceId::parse("logi:0000b034:00000001").unwrap();
        let d = &s.devices[&id];
        assert_eq!(d.unknown["note"].as_str(), Some("mine"));
        assert_eq!(d.base.pointer_speed, Some(1200));
        assert_eq!(
            d.base.bindings[&ControlId(0xc3)],
            Action::Media(MediaKey::Mute)
        );
        let app = AppId::new("firefox").unwrap();
        assert_eq!(d.apps[&app].pointer_speed, Field::Own(600));
        assert!(d.apps[&app].wheel.is_inherit());
        assert_eq!(
            d.stored("smooth_scroll"),
            Some(&SetValue::SmoothScroll(true))
        );

        let text = s.to_toml().unwrap();
        assert!(text.contains("future"), "{text}");
        assert!(text.contains("extra_table"), "{text}");
        assert!(text.contains("note"), "{text}");
        assert_eq!(Settings::parse(&text).unwrap(), s);
    }

    #[test]
    fn settings_limits_and_store() {
        assert_eq!(
            Settings::parse(&" ".repeat(SETTINGS_MAX + 1)),
            Err(SettingsError::TooLarge)
        );
        assert!(matches!(
            Settings::parse("hidden = [\"BAD\"]"),
            Err(SettingsError::Parse(_))
        ));
        assert_eq!(Settings::parse("").unwrap(), Settings::default());
        let mut d = DeviceSettings::default();
        d.store(SetValue::NoiseMode(NoiseMode::Anc));
        d.store(SetValue::NoiseMode(NoiseMode::Off));
        assert_eq!(d.values, vec![SetValue::NoiseMode(NoiseMode::Off)]);
    }
}
