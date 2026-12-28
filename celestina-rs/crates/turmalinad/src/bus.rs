//! `org.celestina.Peripherals1` served from the registry: every argument is
//! bounded and parsed here, and every call that touches a device runs off
//! zbus's executor on the backend.

use std::collections::BTreeMap;
use std::sync::Arc;

use futures_lite::{future, StreamExt};
use turmalina_client::contract::{
    check_bounded, check_device, decode_action, decode_profile_field, decode_set, encode_profiles,
    PairingState, ProfileField, Snapshot, MAX_STRING,
};
use turmalina_core::profile::Profile;
use turmalina_core::{Action, AppId, ControlId, DeviceId, SetValue};
use zbus::blocking::Connection;
use zbus::fdo;
use zbus::message::Header;

use crate::log::log;
use crate::registry::Registry;

/// What the bus asks of the daemon beyond the snapshot. Every method may
/// block on a device; the server calls them off its executor.
pub(crate) trait Backend: Send + Sync + 'static {
    fn set(&self, device: &DeviceId, value: SetValue) -> Result<(), String>;
    fn set_binding(
        &self,
        device: &DeviceId,
        app: Option<AppId>,
        control: ControlId,
        action: Action,
    ) -> Result<(), String>;
    /// `field` is the JSON of one overlay field: its own value or inherit.
    fn set_profile_field(
        &self,
        device: &DeviceId,
        app: AppId,
        field: ProfileField,
    ) -> Result<(), String>;
    fn add_profile(&self, device: &DeviceId, app: AppId) -> Result<(), String>;
    fn remove_profile(&self, device: &DeviceId, app: AppId) -> Result<(), String>;
    fn open_apps(&self) -> Vec<String>;
    fn profiles(&self, device: &DeviceId) -> BTreeMap<AppId, Profile>;
    fn hide(&self, device: &DeviceId, hidden: bool) -> Result<(), String>;
    fn recheck(&self);
    fn pair_start(&self) -> Result<PairingState, String>;
    fn pair_choose(&self, address: &str) -> Result<(), String>;
    fn pair_cancel(&self);
    fn test_vibration(&self, device: &DeviceId) -> Result<(), String>;
    fn find(&self, device: &DeviceId, on: bool) -> Result<(), String>;
    /// Holds Xbox mode on or off for `holder` until it releases or leaves.
    fn lease_xbox(&self, device: &DeviceId, holder: &str, on: bool) -> Result<(), String>;
    fn release_xbox(&self, device: &DeviceId, holder: &str);
    /// `holder` left the bus: every lease it had ends.
    fn holder_gone(&self, holder: &str);
}

pub(crate) struct Peripherals {
    registry: Registry,
    backend: Arc<dyn Backend>,
}

impl Peripherals {
    pub(crate) fn new(registry: Registry, backend: Arc<dyn Backend>) -> Peripherals {
        Peripherals { registry, backend }
    }

    async fn run<R: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn Backend) -> R + Send + 'static,
    ) -> R {
        let backend = Arc::clone(&self.backend);
        blocking::unblock(move || work(backend.as_ref())).await
    }
}

fn bad(error: impl std::fmt::Display) -> fdo::Error {
    fdo::Error::InvalidArgs(error.to_string())
}

fn failed(error: String) -> fdo::Error {
    fdo::Error::Failed(error)
}

/// A lease's holder is the caller's unique bus name.
fn holder(header: &Header<'_>) -> fdo::Result<String> {
    header
        .sender()
        .map(ToString::to_string)
        .ok_or_else(|| bad("the caller has no bus name"))
}

/// Releases the leases of every name that leaves the bus, until the returned
/// task is dropped. Subscribed before this returns.
pub(crate) fn watch_holders(
    connection: &Connection,
    backend: Arc<dyn Backend>,
) -> zbus::Result<zbus::Task<()>> {
    let inner = connection.inner();
    let mut changes = future::block_on(async {
        fdo::DBusProxy::new(inner)
            .await?
            .receive_name_owner_changed()
            .await
    })?;
    Ok(inner.executor().spawn(
        async move {
            while let Some(change) = changes.next().await {
                let gone = match change.args() {
                    Ok(args) if args.new_owner().is_none() => args.name().to_string(),
                    Ok(_) => continue,
                    Err(error) => {
                        log("dbus", &format!("bad NameOwnerChanged: {error}"));
                        continue;
                    }
                };
                if gone.starts_with(':') {
                    let backend = Arc::clone(&backend);
                    blocking::unblock(move || backend.holder_gone(&gone)).await;
                }
            }
        },
        "turmalina-leases",
    ))
}

/// The base profile is the empty app id; anything else names an overlay.
fn app(text: &str) -> fdo::Result<Option<AppId>> {
    if text.is_empty() {
        return Ok(None);
    }
    AppId::new(text).map(Some).map_err(bad)
}

fn overlay(text: &str) -> fdo::Result<AppId> {
    app(text)?.ok_or_else(|| bad("an application id is required"))
}

/// Whether `name` is on the bus; a bus that cannot say counts as yes.
async fn is_present(connection: &zbus::Connection, name: &str) -> bool {
    let Ok(name) = zbus::names::BusName::try_from(name) else {
        return true;
    };
    match fdo::DBusProxy::new(connection).await {
        Ok(dbus) => dbus.name_has_owner(name).await.unwrap_or(true),
        Err(_) => true,
    }
}

#[zbus::interface(name = "org.celestina.Peripherals1")]
impl Peripherals {
    fn snapshot(&self) -> fdo::Result<String> {
        Snapshot::new(self.registry.snapshot())
            .encode()
            .map_err(|e| failed(e.to_string()))
    }

    async fn set(&self, device: &str, value: &str) -> fdo::Result<()> {
        let device = check_device(device).map_err(bad)?;
        let value = decode_set(value).map_err(bad)?;
        self.run(move |b| b.set(&device, value))
            .await
            .map_err(failed)
    }

    async fn set_binding(
        &self,
        device: &str,
        app: &str,
        control: &str,
        action: &str,
    ) -> fdo::Result<()> {
        let device = check_device(device).map_err(bad)?;
        let app = self::app(app)?;
        check_bounded(control, 16, "control").map_err(bad)?;
        let control: ControlId = control.parse().map_err(|_| bad("bad control id"))?;
        let action = decode_action(action).map_err(bad)?;
        self.run(move |b| b.set_binding(&device, app, control, action))
            .await
            .map_err(failed)
    }

    async fn set_profile_field(&self, device: &str, app: &str, field: &str) -> fdo::Result<()> {
        let device = check_device(device).map_err(bad)?;
        let app = overlay(app)?;
        let field = decode_profile_field(field).map_err(bad)?;
        self.run(move |b| b.set_profile_field(&device, app, field))
            .await
            .map_err(failed)
    }

    async fn add_profile(&self, device: &str, app: &str) -> fdo::Result<()> {
        let device = check_device(device).map_err(bad)?;
        let app = overlay(app)?;
        self.run(move |b| b.add_profile(&device, app))
            .await
            .map_err(failed)
    }

    async fn remove_profile(&self, device: &str, app: &str) -> fdo::Result<()> {
        let device = check_device(device).map_err(bad)?;
        let app = overlay(app)?;
        self.run(move |b| b.remove_profile(&device, app))
            .await
            .map_err(failed)
    }

    async fn open_apps(&self) -> Vec<String> {
        self.run(|b| b.open_apps()).await
    }

    async fn profiles(&self, device: &str) -> fdo::Result<String> {
        let device = check_device(device).map_err(bad)?;
        let profiles = self.run(move |b| b.profiles(&device)).await;
        encode_profiles(&profiles).map_err(|e| failed(e.to_string()))
    }

    async fn hide(&self, device: &str, hidden: bool) -> fdo::Result<()> {
        let device = check_device(device).map_err(bad)?;
        self.run(move |b| b.hide(&device, hidden))
            .await
            .map_err(failed)
    }

    async fn recheck(&self) {
        self.run(|b| b.recheck()).await;
    }

    async fn pair_start(&self) -> fdo::Result<String> {
        let state = self.run(|b| b.pair_start()).await.map_err(failed)?;
        state.encode().map_err(|e| failed(e.to_string()))
    }

    async fn pair_choose(&self, address: &str) -> fdo::Result<()> {
        check_bounded(address, MAX_STRING, "address").map_err(bad)?;
        let address = address.to_owned();
        self.run(move |b| b.pair_choose(&address))
            .await
            .map_err(failed)
    }

    async fn pair_cancel(&self) {
        self.run(|b| b.pair_cancel()).await;
    }

    async fn test_vibration(&self, device: &str) -> fdo::Result<()> {
        let device = check_device(device).map_err(bad)?;
        self.run(move |b| b.test_vibration(&device))
            .await
            .map_err(failed)
    }

    async fn find(&self, device: &str, on: bool) -> fdo::Result<()> {
        let device = check_device(device).map_err(bad)?;
        self.run(move |b| b.find(&device, on)).await.map_err(failed)
    }

    async fn lease_xbox(
        &self,
        device: &str,
        on: bool,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> fdo::Result<()> {
        let device = check_device(device).map_err(bad)?;
        let holder = holder(&header)?;
        let (leased, name) = (device.clone(), holder.clone());
        self.run(move |b| b.lease_xbox(&leased, &name, on))
            .await
            .map_err(failed)?;
        // A caller that left while the lease was applied was already missed
        // by the watcher.
        if connection.is_bus() && !is_present(connection, &holder).await {
            self.run(move |b| b.holder_gone(&holder)).await;
        }
        Ok(())
    }

    async fn release_xbox(
        &self,
        device: &str,
        #[zbus(header)] header: Header<'_>,
    ) -> fdo::Result<()> {
        let device = check_device(device).map_err(bad)?;
        let holder = holder(&header)?;
        self.run(move |b| b.release_xbox(&device, &holder)).await;
        Ok(())
    }

    #[zbus(signal)]
    async fn changed(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        device: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn pairing(
        emitter: &zbus::object_server::SignalEmitter<'_>,
        state: &str,
    ) -> zbus::Result<()>;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::registry::{Changed, Source};
    use crate::testbus;
    use std::sync::Mutex;
    use turmalina_client::{contract::OBJECT_PATH, Client};
    use turmalina_core::{Connection, Device, Kind};

    /// Records what reached it and answers every call with success.
    #[derive(Default)]
    pub(crate) struct Recorder {
        pub(crate) calls: Mutex<Vec<String>>,
    }

    impl Backend for Recorder {
        fn set(&self, device: &DeviceId, value: SetValue) -> Result<(), String> {
            self.push(format!("set {device} {}", value.field()))
        }
        fn set_binding(
            &self,
            device: &DeviceId,
            _: Option<AppId>,
            c: ControlId,
            _: Action,
        ) -> Result<(), String> {
            self.push(format!("binding {device} {c}"))
        }
        fn set_profile_field(&self, _: &DeviceId, _: AppId, _: ProfileField) -> Result<(), String> {
            Ok(())
        }
        fn add_profile(&self, _: &DeviceId, _: AppId) -> Result<(), String> {
            Ok(())
        }
        fn remove_profile(&self, _: &DeviceId, _: AppId) -> Result<(), String> {
            Ok(())
        }
        fn open_apps(&self) -> Vec<String> {
            vec!["org.example.App".into()]
        }
        fn profiles(&self, _: &DeviceId) -> BTreeMap<AppId, Profile> {
            BTreeMap::new()
        }
        fn hide(&self, _: &DeviceId, _: bool) -> Result<(), String> {
            Ok(())
        }
        fn recheck(&self) {}
        fn pair_start(&self) -> Result<PairingState, String> {
            Ok(PairingState::Searching)
        }
        fn pair_choose(&self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn pair_cancel(&self) {}
        fn test_vibration(&self, _: &DeviceId) -> Result<(), String> {
            Ok(())
        }
        fn find(&self, _: &DeviceId, _: bool) -> Result<(), String> {
            Ok(())
        }
        fn lease_xbox(&self, device: &DeviceId, holder: &str, on: bool) -> Result<(), String> {
            self.push(format!("lease {device} {holder} {on}"))
        }
        fn release_xbox(&self, device: &DeviceId, holder: &str) {
            let _ = self.push(format!("release {device} {holder}"));
        }
        fn holder_gone(&self, holder: &str) {
            let _ = self.push(format!("gone {holder}"));
        }
    }

    impl Recorder {
        fn push(&self, line: String) -> Result<(), String> {
            if let Ok(mut calls) = self.calls.lock() {
                calls.push(line);
            }
            Ok(())
        }
    }

    #[test]
    fn snapshot_over_the_bus_lists_the_registry() -> Result<(), Box<dyn std::error::Error>> {
        let registry = Registry::new(Changed::spawn(None));
        let device = Device::new(
            DeviceId::usb(0x2972, 0x0149, None),
            "FIIO",
            Kind::Other,
            Connection::Usb,
        );
        registry.replace(Source::Generic, vec![device.clone()]);
        let recorder = Arc::new(Recorder::default());
        let served = Peripherals::new(registry.clone(), recorder.clone());
        let (client, _server) = testbus::pair(move |b| b.serve_at(OBJECT_PATH, served))?;
        let client = Client::on(&client)?;
        assert_eq!(client.snapshot()?, vec![device.clone()]);
        client.set(&device.id, &SetValue::PointerSpeed(1600))?;
        assert_eq!(client.open_apps()?, vec!["org.example.App".to_owned()]);
        assert_eq!(
            recorder.calls.lock().map(|c| c.clone()).unwrap_or_default(),
            vec![format!("set {} pointer_speed", device.id)]
        );
        Ok(())
    }

    #[test]
    fn a_lease_over_the_bus_names_its_caller() -> Result<(), Box<dyn std::error::Error>> {
        let recorder = Arc::new(Recorder::default());
        let served = Peripherals::new(Registry::new(Changed::spawn(None)), recorder.clone());
        let (client, _server) = testbus::pair(move |b| b.serve_at(OBJECT_PATH, served))?;
        let client = Client::on(&client)?;
        let pad = DeviceId::usb(0x054c, 0x0ce6, None);
        client.lease_xbox(&pad, true)?;
        client.release_xbox(&pad)?;
        assert_eq!(
            recorder.calls.lock().map(|c| c.clone()).unwrap_or_default(),
            vec![
                format!("lease {pad} :1.7 true"),
                format!("release {pad} :1.7")
            ]
        );
        Ok(())
    }
}
