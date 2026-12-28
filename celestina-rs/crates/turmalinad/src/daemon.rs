//! The daemon's state behind the bus: the registry, the settings store and
//! the routes from a bus call to a device's driver thread.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use turmalina_client::contract::{PairingState, ProfileField};
use turmalina_core::profile::{Base, Field, Profile, ThumbWheelSettings, WheelSettings};
use turmalina_core::{Action, AppId, Capability, ControlId, DeviceId, DeviceSettings, SetValue};

use crate::bus::Backend;
use crate::focus::Profiles;
use crate::gamepad;
use crate::log::log;
use crate::registry::{Command, Registry};
use crate::store::Store;
use crate::xbox::Hub;

/// Roots the daemon reads devices from: `/sys`, `/dev`, `/proc` in
/// production, a temporary tree in tests.
#[derive(Clone, Debug)]
pub(crate) struct Roots {
    pub(crate) sys: PathBuf,
    pub(crate) dev: PathBuf,
    pub(crate) proc: PathBuf,
}

impl Roots {
    pub(crate) fn system() -> Roots {
        Roots {
            sys: PathBuf::from("/sys"),
            dev: PathBuf::from("/dev"),
            proc: PathBuf::from("/proc"),
        }
    }
}

pub(crate) struct Daemon {
    pub(crate) registry: Registry,
    pub(crate) store: Arc<Store>,
    pub(crate) profiles: Arc<Profiles>,
    pub(crate) xbox: Arc<Hub>,
}

const NOT_YET: &str = "not available for this device";

impl Daemon {
    fn command(&self, device: &DeviceId, command: Command) -> Result<(), String> {
        self.registry
            .handle(device)
            .ok_or_else(|| NOT_YET.to_owned())?
            .call(command)
    }

    /// Brings a pad to its effective Xbox mode. When its thread cannot be
    /// asked, the hub at least lets go of a virtual pad no one wants.
    fn settle_xbox(&self, device: &DeviceId) {
        if let Err(error) = self.command(device, Command::XboxLease) {
            log("xbox", &format!("{device}: {error}"));
            let stored = gamepad::xbox_stored(&self.store, device);
            self.xbox.drop_unwanted(device, stored);
        }
    }

    /// Edits a device's settings and sends the device what its effective
    /// profile gained or lost.
    fn edit_profile(
        &self,
        device: &DeviceId,
        edit: impl FnOnce(&mut DeviceSettings) -> Result<(), String>,
    ) -> Result<(), String> {
        let before = self.profiles.effective(device);
        self.store
            .edit(|s| edit(s.devices.entry(device.clone()).or_default()))??;
        self.profiles.push(device, &before)
    }

    /// Keeps a value the device took: profiled fields in the base ("Todas las
    /// aplicaciones"), the others with the stored values.
    fn keep(&self, device: &DeviceId, value: SetValue) -> Result<(), String> {
        let caps = self.caps(device);
        let (wheel, thumb) = (wheel_of(&caps), thumb_of(&caps));
        use SetValue as S;
        self.store.edit(|s| {
            let d = s.devices.entry(device.clone()).or_default();
            match value {
                S::PointerSpeed(v) => d.base.pointer_speed = Some(v),
                S::FreeSpinAuto(_)
                | S::FreeSpinThreshold(_)
                | S::SmoothScroll(_)
                | S::NaturalScroll(_) => d.base.wheel = wheel,
                S::ThumbWheelAction(_) | S::ThumbWheelSpeed(_) | S::ThumbWheelInverted(_) => {
                    d.base.thumb_wheel = thumb
                }
                S::Binding { control, action } => {
                    d.base.bindings.insert(control, action);
                }
                other => d.store(other),
            }
        })
    }
}

impl Daemon {
    fn caps(&self, device: &DeviceId) -> Vec<Capability> {
        self.registry
            .device(device)
            .map(|d| d.capabilities)
            .unwrap_or_default()
    }
}

fn wheel_of(caps: &[Capability]) -> Option<WheelSettings> {
    caps.iter().find_map(|c| match c {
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

fn thumb_of(caps: &[Capability]) -> Option<ThumbWheelSettings> {
    caps.iter().find_map(|c| match c {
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

/// An overlay field over an unset base: the base takes the device's value
/// now, so leaving the application has something to go back to.
fn fill_base(base: &mut Base, field: &ProfileField, caps: &[Capability]) {
    match field {
        ProfileField::PointerSpeed(Some(_)) if base.pointer_speed.is_none() => {
            base.pointer_speed = caps.iter().find_map(|c| match c {
                Capability::PointerSpeed { value, .. } => Some(*value),
                _ => None,
            });
        }
        ProfileField::Wheel(Some(_)) if base.wheel.is_none() => base.wheel = wheel_of(caps),
        ProfileField::ThumbWheel(Some(_)) if base.thumb_wheel.is_none() => {
            base.thumb_wheel = thumb_of(caps);
        }
        _ => {}
    }
}

impl Backend for Daemon {
    fn set(&self, device: &DeviceId, value: SetValue) -> Result<(), String> {
        self.command(device, Command::Set(value.clone()))?;
        let xbox = matches!(value, SetValue::XboxMode(_));
        self.keep(device, value)?;
        // A lease released before the value was stored settled on the old one.
        if xbox {
            self.settle_xbox(device);
        }
        Ok(())
    }

    fn set_binding(
        &self,
        device: &DeviceId,
        app: Option<AppId>,
        control: ControlId,
        action: Action,
    ) -> Result<(), String> {
        self.edit_profile(device, |d| {
            match app {
                // The base has no entry for a control left to the device.
                None if action == Action::Default => {
                    d.base.bindings.remove(&control);
                }
                None => {
                    d.base.bindings.insert(control, action);
                }
                // In a profile, `Default` is its own value over the base's.
                Some(app) => {
                    d.apps
                        .entry(app)
                        .or_default()
                        .bindings
                        .insert(control, action);
                }
            }
            Ok(())
        })
    }

    fn set_profile_field(
        &self,
        device: &DeviceId,
        app: AppId,
        field: ProfileField,
    ) -> Result<(), String> {
        fn own<T>(v: Option<T>) -> Field<T> {
            v.map_or(Field::Inherit, Field::Own)
        }
        let caps = self.caps(device);
        self.edit_profile(device, |d| {
            fill_base(&mut d.base, &field, &caps);
            let p = d
                .apps
                .get_mut(&app)
                .ok_or("no profile for this application")?;
            match field {
                ProfileField::PointerSpeed(v) => p.pointer_speed = own(v),
                ProfileField::Wheel(v) => p.wheel = own(v),
                ProfileField::ThumbWheel(v) => p.thumb_wheel = own(v),
                ProfileField::Binding { control, action } => match action {
                    Some(a) => {
                        p.bindings.insert(control, a);
                    }
                    None => {
                        p.bindings.remove(&control);
                    }
                },
            }
            Ok(())
        })
    }

    fn add_profile(&self, device: &DeviceId, app: AppId) -> Result<(), String> {
        self.edit_profile(device, |d| {
            d.apps.entry(app).or_default();
            Ok(())
        })
    }

    fn remove_profile(&self, device: &DeviceId, app: AppId) -> Result<(), String> {
        self.edit_profile(device, |d| {
            d.apps.remove(&app);
            Ok(())
        })
    }

    fn open_apps(&self) -> Vec<String> {
        self.profiles.focus.windows()
    }

    fn profiles(&self, device: &DeviceId) -> BTreeMap<AppId, Profile> {
        self.store
            .read(|s| s.devices.get(device).map(|d| d.apps.clone()))
            .unwrap_or_default()
    }

    fn hide(&self, device: &DeviceId, hidden: bool) -> Result<(), String> {
        let set = self.store.edit(|s| {
            if hidden {
                s.hidden.insert(device.clone());
            } else {
                s.hidden.remove(device);
            }
            s.hidden.clone()
        });
        let set = match set {
            Ok(set) => set,
            // The edit stands in memory even when the file could not be written.
            Err(error) => {
                self.registry
                    .set_hidden(self.store.read(|s| s.hidden.clone()));
                return Err(error);
            }
        };
        self.registry.set_hidden(set);
        Ok(())
    }

    fn recheck(&self) {
        for handle in self.registry.handles() {
            handle.notify(Command::Recheck);
        }
    }

    fn pair_start(&self) -> Result<PairingState, String> {
        Err(NOT_YET.to_owned())
    }

    fn pair_choose(&self, _: &str) -> Result<(), String> {
        Err(NOT_YET.to_owned())
    }

    fn pair_cancel(&self) {}

    fn test_vibration(&self, device: &DeviceId) -> Result<(), String> {
        self.command(device, Command::TestVibration)
    }

    fn find(&self, device: &DeviceId, on: bool) -> Result<(), String> {
        self.command(device, Command::Find(on))
    }

    fn lease_xbox(&self, device: &DeviceId, holder: &str, on: bool) -> Result<(), String> {
        let present = self.registry.device(device).is_some_and(|d| {
            d.connected
                && d.capabilities
                    .iter()
                    .any(|c| matches!(c, Capability::XboxMode { .. }))
        });
        if !present {
            return Err(NOT_YET.to_owned());
        }
        self.xbox.lease(device, holder, on)?;
        if let Err(error) = self.command(device, Command::XboxLease) {
            self.xbox.release(device, holder);
            self.settle_xbox(device);
            return Err(error);
        }
        Ok(())
    }

    fn release_xbox(&self, device: &DeviceId, holder: &str) {
        if self.xbox.release(device, holder) {
            self.settle_xbox(device);
        }
    }

    fn holder_gone(&self, holder: &str) {
        for device in self.xbox.drop_holder(holder) {
            self.settle_xbox(&device);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_overlay_over_an_unset_base_keeps_the_device_value() {
        let caps = vec![Capability::PointerSpeed {
            min: 200,
            max: 8000,
            step: 50,
            value: 1000,
        }];
        let mut base = Base::default();
        fill_base(&mut base, &ProfileField::PointerSpeed(Some(3200)), &caps);
        assert_eq!(base.pointer_speed, Some(1000));
        // A base the author set stays.
        base.pointer_speed = Some(800);
        fill_base(&mut base, &ProfileField::PointerSpeed(Some(3200)), &caps);
        assert_eq!(base.pointer_speed, Some(800));
    }
}
