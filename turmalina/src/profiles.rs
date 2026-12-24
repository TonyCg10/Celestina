//! Per-application profiles as the window reads them: the scope being
//! edited, which rows are "Propio", and the merge of one changed field into
//! an overlay.

use std::collections::BTreeMap;

use turmalina_core::{
    profile::{Field, Profile, ThumbWheelSettings, WheelSettings},
    AppId, Capability, ControlId, Device,
};

/// One device's application profiles.
pub type Profiles = BTreeMap<AppId, Profile>;

/// What the controls edit: the base ("Todas las aplicaciones") or one
/// application's overlay.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Scope {
    #[default]
    All,
    App(AppId),
}

impl Scope {
    /// The `app` argument of the bus calls: empty for the base.
    pub fn app(&self) -> &str {
        match self {
            Scope::All => "",
            Scope::App(app) => app.as_str(),
        }
    }

    /// The overlay under this scope, when it is an application's.
    pub fn overlay<'a>(&self, profiles: &'a Profiles) -> Option<&'a Profile> {
        match self {
            Scope::All => None,
            Scope::App(app) => profiles.get(app),
        }
    }
}

/// Which of the wheel's rows carry "Propio": the ones whose value differs
/// from the base inside an overlay that holds its own wheel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WheelOwn {
    pub auto_free_spin: bool,
    pub threshold: bool,
    pub smooth: bool,
    pub natural: bool,
}

pub fn wheel_own(base: &WheelSettings, overlay: &Field<WheelSettings>) -> WheelOwn {
    match overlay {
        Field::Inherit => WheelOwn::default(),
        Field::Own(own) => WheelOwn {
            auto_free_spin: own.auto_free_spin != base.auto_free_spin,
            threshold: own.threshold != base.threshold,
            smooth: own.smooth != base.smooth,
            natural: own.natural != base.natural,
        },
    }
}

/// The thumb wheel's rows that carry "Propio".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ThumbOwn {
    pub action: bool,
    pub speed: bool,
    pub inverted: bool,
}

pub fn thumb_own(base: &ThumbWheelSettings, overlay: &Field<ThumbWheelSettings>) -> ThumbOwn {
    match overlay {
        Field::Inherit => ThumbOwn::default(),
        Field::Own(own) => ThumbOwn {
            action: own.action != base.action,
            speed: own.speed != base.speed,
            inverted: own.inverted != base.inverted,
        },
    }
}

/// The wheel an overlay shows: its own, else the base.
pub fn wheel_shown(base: &WheelSettings, overlay: Option<&Profile>) -> WheelSettings {
    match overlay.map(|profile| &profile.wheel) {
        Some(Field::Own(own)) => own.clone(),
        _ => base.clone(),
    }
}

pub fn thumb_shown(base: &ThumbWheelSettings, overlay: Option<&Profile>) -> ThumbWheelSettings {
    match overlay.map(|profile| &profile.thumb_wheel) {
        Some(Field::Own(own)) => own.clone(),
        _ => base.clone(),
    }
}

/// The overlay's wheel after `change`; `None` when it then equals the base
/// (the field returns to "Como en todas").
pub fn wheel_after(
    base: &WheelSettings,
    overlay: Option<&Profile>,
    change: impl FnOnce(&mut WheelSettings),
) -> Option<WheelSettings> {
    let mut next = wheel_shown(base, overlay);
    change(&mut next);
    (next != *base).then_some(next)
}

pub fn thumb_after(
    base: &ThumbWheelSettings,
    overlay: Option<&Profile>,
    change: impl FnOnce(&mut ThumbWheelSettings),
) -> Option<ThumbWheelSettings> {
    let mut next = thumb_shown(base, overlay);
    change(&mut next);
    (next != *base).then_some(next)
}

/// The base values of a device, as its capabilities hold them.
pub fn base_wheel(device: &Device) -> Option<WheelSettings> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::Wheel {
                auto_free_spin,
                threshold,
                smooth,
                natural,
            } => Some(WheelSettings {
                auto_free_spin: *auto_free_spin,
                threshold: *threshold,
                smooth: *smooth,
                natural: *natural,
            }),
            _ => None,
        })
}

pub fn base_thumb(device: &Device) -> Option<ThumbWheelSettings> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::ThumbWheel {
                action,
                speed,
                inverted,
            } => Some(ThumbWheelSettings {
                action: action.clone(),
                speed: *speed,
                inverted: *inverted,
            }),
            _ => None,
        })
}

pub fn base_speed(device: &Device) -> Option<u16> {
    device
        .capabilities
        .iter()
        .find_map(|capability| match capability {
            Capability::PointerSpeed { value, .. } => Some(*value),
            _ => None,
        })
}

/// Whether the overlay binds `control` itself.
pub fn binding_own(overlay: Option<&Profile>, control: ControlId) -> bool {
    overlay.is_some_and(|profile| profile.bindings.contains_key(&control))
}
