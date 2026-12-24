//! Profiles: a device's base values, per-application overlays, resolve and diff.
use crate::action::Action;
use crate::capability::SetValue;
pub use crate::id::ControlId;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::fmt;

pub const APP_ID_MAX: usize = 128;

/// A niri `app_id`: 1..=128 bytes, no control characters.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AppId(String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppIdError;

impl fmt::Display for AppIdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "application id must be 1..={APP_ID_MAX} bytes without control characters"
        )
    }
}

impl std::error::Error for AppIdError {}

impl AppId {
    pub fn new(s: &str) -> Result<AppId, AppIdError> {
        if s.is_empty() || s.len() > APP_ID_MAX || s.chars().any(char::is_control) {
            return Err(AppIdError);
        }
        Ok(AppId(s.to_string()))
    }

    /// For text from the compositor: cut at the bound, `None` when nothing usable is left.
    pub fn from_untrusted(s: &str) -> Option<AppId> {
        let cut = crate::bounded::text(s, APP_ID_MAX);
        AppId::new(&cut).ok()
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Serialize for AppId {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for AppId {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        AppId::new(&String::deserialize(d)?).map_err(serde::de::Error::custom)
    }
}

/// An overlay's value: its own, or the base's.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Field<T> {
    #[default]
    Inherit,
    Own(T),
}

impl<T> Field<T> {
    pub fn is_inherit(&self) -> bool {
        matches!(self, Field::Inherit)
    }

    fn pick<'a>(&'a self, base: &'a Option<T>) -> Option<&'a T> {
        match self {
            Field::Own(v) => Some(v),
            Field::Inherit => base.as_ref(),
        }
    }
}

// `Inherit` is skipped on write (`skip_serializing_if`) and absent on read.
impl<T: Serialize> Serialize for Field<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Field::Own(v) => v.serialize(s),
            Field::Inherit => s.serialize_none(),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Field<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        T::deserialize(d).map(Field::Own)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WheelSettings {
    pub auto_free_spin: bool,
    pub threshold: u8,
    pub smooth: bool,
    pub natural: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThumbWheelSettings {
    pub action: Action,
    pub speed: u8,
    pub inverted: bool,
}

/// "Todas las aplicaciones": plain values; a missing one is left as the device has it.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Base {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bindings: BTreeMap<ControlId, Action>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pointer_speed: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wheel: Option<WheelSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumb_wheel: Option<ThumbWheelSettings>,
}

/// One application's overlay: what it changes is `Own`; a binding that is present is `Own`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub bindings: BTreeMap<ControlId, Action>,
    #[serde(default, skip_serializing_if = "Field::is_inherit")]
    pub pointer_speed: Field<u16>,
    #[serde(default, skip_serializing_if = "Field::is_inherit")]
    pub wheel: Field<WheelSettings>,
    #[serde(default, skip_serializing_if = "Field::is_inherit")]
    pub thumb_wheel: Field<ThumbWheelSettings>,
}

/// What the device should have: the base with the overlay on top.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Effective {
    pub bindings: BTreeMap<ControlId, Action>,
    pub pointer_speed: Option<u16>,
    pub wheel: Option<WheelSettings>,
    pub thumb_wheel: Option<ThumbWheelSettings>,
}

pub fn resolve(base: &Base, overlay: &Profile) -> Effective {
    let mut bindings = base.bindings.clone();
    bindings.extend(overlay.bindings.iter().map(|(k, v)| (*k, v.clone())));
    Effective {
        bindings,
        pointer_speed: overlay.pointer_speed.pick(&base.pointer_speed).copied(),
        wheel: overlay.wheel.pick(&base.wheel).cloned(),
        thumb_wheel: overlay.thumb_wheel.pick(&base.thumb_wheel).cloned(),
    }
}

/// What to send to move a device from `applied` to `wanted`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Diff {
    pub sets: Vec<SetValue>,
    /// Control bindings; one that `wanted` lacks goes back to `Action::Default`.
    pub bindings: Vec<(ControlId, Action)>,
}

impl Diff {
    pub fn is_empty(&self) -> bool {
        self.sets.is_empty() && self.bindings.is_empty()
    }
}

pub fn diff(applied: &Effective, wanted: &Effective) -> Diff {
    let mut d = Diff::default();
    let default = Action::Default;
    let ids: std::collections::BTreeSet<ControlId> = applied
        .bindings
        .keys()
        .chain(wanted.bindings.keys())
        .copied()
        .collect();
    for id in ids {
        let have = applied.bindings.get(&id).unwrap_or(&default);
        let want = wanted.bindings.get(&id).unwrap_or(&default);
        if have != want {
            d.bindings.push((id, want.clone()));
        }
    }
    if let Some(v) = wanted.pointer_speed {
        if applied.pointer_speed != Some(v) {
            d.sets.push(SetValue::PointerSpeed(v));
        }
    }
    if let Some(w) = &wanted.wheel {
        let a = applied.wheel.as_ref();
        if a.map(|a| a.auto_free_spin) != Some(w.auto_free_spin) {
            d.sets.push(SetValue::FreeSpinAuto(w.auto_free_spin));
        }
        if a.map(|a| a.threshold) != Some(w.threshold) {
            d.sets.push(SetValue::FreeSpinThreshold(w.threshold));
        }
        if a.map(|a| a.smooth) != Some(w.smooth) {
            d.sets.push(SetValue::SmoothScroll(w.smooth));
        }
        if a.map(|a| a.natural) != Some(w.natural) {
            d.sets.push(SetValue::NaturalScroll(w.natural));
        }
    }
    if let Some(t) = &wanted.thumb_wheel {
        let a = applied.thumb_wheel.as_ref();
        if a.map(|a| &a.action) != Some(&t.action) {
            d.sets.push(SetValue::ThumbWheelAction(t.action.clone()));
        }
        if a.map(|a| a.speed) != Some(t.speed) {
            d.sets.push(SetValue::ThumbWheelSpeed(t.speed));
        }
        if a.map(|a| a.inverted) != Some(t.inverted) {
            d.sets.push(SetValue::ThumbWheelInverted(t.inverted));
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::{MouseButton, NiriAction};

    fn wheel(threshold: u8) -> WheelSettings {
        WheelSettings {
            auto_free_spin: true,
            threshold,
            smooth: false,
            natural: false,
        }
    }

    #[test]
    fn resolve_prefers_own() {
        let mut base = Base {
            pointer_speed: Some(1000),
            wheel: Some(wheel(10)),
            ..Base::default()
        };
        base.bindings
            .insert(ControlId(0xc3), Action::Niri(NiriAction::ToggleOverview));
        base.bindings.insert(ControlId(0x56), Action::Nothing);
        let mut overlay = Profile::default();
        let inherited = resolve(&base, &overlay);
        assert_eq!(inherited.pointer_speed, Some(1000));
        assert_eq!(inherited.bindings.len(), 2);
        overlay.pointer_speed = Field::Own(400);
        overlay
            .bindings
            .insert(ControlId(0xc3), Action::MouseButton(MouseButton::Middle));
        overlay.thumb_wheel = Field::Own(ThumbWheelSettings {
            action: Action::Nothing,
            speed: 2,
            inverted: true,
        });
        let e = resolve(&base, &overlay);
        assert_eq!(e.pointer_speed, Some(400));
        assert_eq!(
            e.bindings[&ControlId(0xc3)],
            Action::MouseButton(MouseButton::Middle)
        );
        assert_eq!(e.bindings[&ControlId(0x56)], Action::Nothing);
        assert_eq!(e.wheel, Some(wheel(10)));
        assert_eq!(e.thumb_wheel.map(|t| t.speed), Some(2));
    }

    #[test]
    fn diff_is_empty_when_equal() {
        let mut e = Effective {
            pointer_speed: Some(800),
            wheel: Some(wheel(5)),
            ..Effective::default()
        };
        e.bindings.insert(ControlId(1), Action::Nothing);
        assert!(diff(&e, &e.clone()).is_empty());
        // a missing binding equals Default
        let mut w = e.clone();
        w.bindings.insert(ControlId(2), Action::Default);
        assert!(diff(&e, &w).is_empty());
    }

    #[test]
    fn diff_lists_only_differences() {
        let applied = Effective {
            pointer_speed: Some(800),
            wheel: Some(wheel(5)),
            ..Effective::default()
        };
        let mut wanted = applied.clone();
        wanted.wheel = Some(wheel(9));
        wanted.pointer_speed = Some(1600);
        wanted.bindings.insert(ControlId(7), Action::Nothing);
        let d = diff(&applied, &wanted);
        assert_eq!(
            d.sets,
            vec![SetValue::PointerSpeed(1600), SetValue::FreeSpinThreshold(9)]
        );
        assert_eq!(d.bindings, vec![(ControlId(7), Action::Nothing)]);
        let back = diff(&wanted, &applied);
        assert_eq!(back.bindings, vec![(ControlId(7), Action::Default)]);
    }

    #[test]
    fn app_id_is_bounded() {
        assert!(AppId::new("").is_err());
        assert!(AppId::new("a\nb").is_err());
        assert!(AppId::new(&"a".repeat(129)).is_err());
        assert_eq!(
            AppId::from_untrusted(&"a".repeat(300)).map(|a| a.as_str().len()),
            Some(128)
        );
        assert_eq!(ControlId(0xc3).to_string(), "0x00c3");
    }
}
