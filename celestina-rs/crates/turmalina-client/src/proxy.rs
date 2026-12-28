//! Blocking client of `org.celestina.Peripherals1`: typed wrappers over the
//! generated proxy, plus the two signal streams.
use std::fmt;

use turmalina_core::{Action, ControlId, Device, DeviceId, SetValue};
use zbus::blocking::Connection;

use crate::contract::{
    self, check_bounded, encode_profile_field, ContractError, PairingState, ProfileField, Snapshot,
    MAX_JSON, MAX_STRING,
};

/// The interface as zbus generates its blocking proxy.
mod bus {
    #[zbus::proxy(
        interface = "org.celestina.Peripherals1",
        default_service = "org.celestina.Turmalina.Daemon",
        default_path = "/org/celestina/Peripherals",
        gen_async = false
    )]
    pub trait Peripherals {
        fn snapshot(&self) -> zbus::Result<String>;
        fn set(&self, device: &str, value: &str) -> zbus::Result<()>;
        fn set_binding(
            &self,
            device: &str,
            app: &str,
            control: &str,
            action: &str,
        ) -> zbus::Result<()>;
        fn set_profile_field(&self, device: &str, app: &str, field: &str) -> zbus::Result<()>;
        fn add_profile(&self, device: &str, app: &str) -> zbus::Result<()>;
        fn remove_profile(&self, device: &str, app: &str) -> zbus::Result<()>;
        fn open_apps(&self) -> zbus::Result<Vec<String>>;
        fn profiles(&self, device: &str) -> zbus::Result<String>;
        fn hide(&self, device: &str, hidden: bool) -> zbus::Result<()>;
        fn recheck(&self) -> zbus::Result<()>;
        fn pair_start(&self) -> zbus::Result<String>;
        fn pair_choose(&self, address: &str) -> zbus::Result<()>;
        fn pair_cancel(&self) -> zbus::Result<()>;
        fn test_vibration(&self, device: &str) -> zbus::Result<()>;
        fn find(&self, device: &str, on: bool) -> zbus::Result<()>;
        fn lease_xbox(&self, device: &str, on: bool) -> zbus::Result<()>;
        fn release_xbox(&self, device: &str) -> zbus::Result<()>;

        #[zbus(signal)]
        fn changed(&self, device: &str) -> zbus::Result<()>;
        #[zbus(signal)]
        fn pairing(&self, state: &str) -> zbus::Result<()>;
    }
}

/// Why a call failed.
#[derive(Debug)]
pub enum ClientError {
    /// The bus or the daemon failed or refused.
    Bus(zbus::Error),
    /// An argument or an answer broke the contract.
    Contract(ContractError),
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bus(error) => write!(f, "bus: {error}"),
            Self::Contract(error) => write!(f, "contract: {error}"),
        }
    }
}

impl std::error::Error for ClientError {}

impl From<zbus::Error> for ClientError {
    fn from(error: zbus::Error) -> Self {
        Self::Bus(error)
    }
}

impl From<ContractError> for ClientError {
    fn from(error: ContractError) -> Self {
        Self::Contract(error)
    }
}

/// Call from a worker thread, never from a UI thread: every call blocks.
pub struct Client {
    proxy: bus::PeripheralsProxy<'static>,
}

impl Client {
    /// Connects to the session bus.
    ///
    /// # Errors
    ///
    /// [`ClientError::Bus`] when there is no session bus.
    pub fn session() -> Result<Self, ClientError> {
        Self::on(&Connection::session()?)
    }

    /// A client over `connection` (a test passes one end of a p2p pair).
    ///
    /// # Errors
    ///
    /// [`ClientError::Bus`] when the proxy cannot be built.
    pub fn on(connection: &Connection) -> Result<Self, ClientError> {
        let proxy = bus::PeripheralsProxy::builder(connection)
            .cache_properties(zbus::proxy::CacheProperties::No)
            .build()?;
        Ok(Self { proxy })
    }

    /// The current device list.
    ///
    /// # Errors
    ///
    /// [`ClientError`] from the call or from an answer that is not a version-1 snapshot.
    pub fn snapshot(&self) -> Result<Vec<Device>, ClientError> {
        Ok(Snapshot::decode(&self.proxy.snapshot()?)?.devices)
    }

    /// Sets one field of a device.
    ///
    /// # Errors
    ///
    /// [`ClientError`] from encoding or the call.
    pub fn set(&self, device: &DeviceId, value: &SetValue) -> Result<(), ClientError> {
        let json = contract::encode_set(value)?;
        check_bounded(&json, MAX_JSON, "value")?;
        Ok(self.proxy.set(device.as_str(), &json)?)
    }

    /// Binds a control; an empty `app` is the base profile.
    ///
    /// # Errors
    ///
    /// [`ClientError`] from encoding, a bound or the call.
    pub fn set_binding(
        &self,
        device: &DeviceId,
        app: &str,
        control: ControlId,
        action: &Action,
    ) -> Result<(), ClientError> {
        check_bounded(app, MAX_STRING, "app")?;
        let json = contract::encode_action(action)?;
        Ok(self
            .proxy
            .set_binding(device.as_str(), app, &control.to_string(), &json)?)
    }

    /// Sets one profile field; `field` is the profile field's JSON.
    ///
    /// # Errors
    ///
    /// [`ClientError`] from a bound or the call.
    pub fn set_profile_field(
        &self,
        device: &DeviceId,
        app: &str,
        field: &ProfileField,
    ) -> Result<(), ClientError> {
        check_bounded(app, MAX_STRING, "app")?;
        let field = encode_profile_field(field)?;
        Ok(self.proxy.set_profile_field(device.as_str(), app, &field)?)
    }

    /// Adds an empty profile for `app`.
    ///
    /// # Errors
    ///
    /// [`ClientError`] from a bound or the call.
    pub fn add_profile(&self, device: &DeviceId, app: &str) -> Result<(), ClientError> {
        check_bounded(app, MAX_STRING, "app")?;
        Ok(self.proxy.add_profile(device.as_str(), app)?)
    }

    /// Removes the profile of `app`.
    ///
    /// # Errors
    ///
    /// [`ClientError`] from a bound or the call.
    pub fn remove_profile(&self, device: &DeviceId, app: &str) -> Result<(), ClientError> {
        check_bounded(app, MAX_STRING, "app")?;
        Ok(self.proxy.remove_profile(device.as_str(), app)?)
    }

    /// App ids of the open windows.
    ///
    /// # Errors
    ///
    /// [`ClientError::Bus`] from the call.
    pub fn open_apps(&self) -> Result<Vec<String>, ClientError> {
        Ok(self.proxy.open_apps()?)
    }

    /// The application profiles stored for a device.
    ///
    /// # Errors
    ///
    /// [`ClientError`] from the call or a reply that does not decode.
    pub fn profiles(
        &self,
        device: &DeviceId,
    ) -> Result<
        std::collections::BTreeMap<
            turmalina_core::profile::AppId,
            turmalina_core::profile::Profile,
        >,
        ClientError,
    > {
        Ok(contract::decode_profiles(
            &self.proxy.profiles(device.as_str())?,
        )?)
    }

    /// Hides or shows a device in the list.
    ///
    /// # Errors
    ///
    /// [`ClientError::Bus`] from the call.
    pub fn hide(&self, device: &DeviceId, hidden: bool) -> Result<(), ClientError> {
        Ok(self.proxy.hide(device.as_str(), hidden)?)
    }

    /// Asks the daemon to look again (Solaar closed, a device plugged).
    ///
    /// # Errors
    ///
    /// [`ClientError::Bus`] from the call.
    pub fn recheck(&self) -> Result<(), ClientError> {
        Ok(self.proxy.recheck()?)
    }

    /// Starts a pairing search; the answer is the first state.
    ///
    /// # Errors
    ///
    /// [`ClientError`] from the call or an answer that breaks the contract.
    pub fn pair_start(&self) -> Result<PairingState, ClientError> {
        Ok(PairingState::decode(&self.proxy.pair_start()?)?)
    }

    /// Chooses a found candidate by its hex address.
    ///
    /// # Errors
    ///
    /// [`ClientError`] from a bound or the call.
    pub fn pair_choose(&self, address: &str) -> Result<(), ClientError> {
        check_bounded(address, MAX_STRING, "address")?;
        Ok(self.proxy.pair_choose(address)?)
    }

    /// Cancels the pairing.
    ///
    /// # Errors
    ///
    /// [`ClientError::Bus`] from the call.
    pub fn pair_cancel(&self) -> Result<(), ClientError> {
        Ok(self.proxy.pair_cancel()?)
    }

    /// Runs the vibration test on a gamepad.
    ///
    /// # Errors
    ///
    /// [`ClientError::Bus`] from the call.
    pub fn test_vibration(&self, device: &DeviceId) -> Result<(), ClientError> {
        Ok(self.proxy.test_vibration(device.as_str())?)
    }

    /// Starts or stops "find my earbuds".
    ///
    /// # Errors
    ///
    /// [`ClientError::Bus`] from the call.
    pub fn find(&self, device: &DeviceId, on: bool) -> Result<(), ClientError> {
        Ok(self.proxy.find(device.as_str(), on)?)
    }

    /// Holds a gamepad's Xbox mode on or off, over the stored value, until
    /// [`Client::release_xbox`] or until this connection leaves the bus.
    ///
    /// # Errors
    ///
    /// [`ClientError::Bus`] from the call.
    pub fn lease_xbox(&self, device: &DeviceId, on: bool) -> Result<(), ClientError> {
        Ok(self.proxy.lease_xbox(device.as_str(), on)?)
    }

    /// Ends this connection's lease on a gamepad.
    ///
    /// # Errors
    ///
    /// [`ClientError::Bus`] from the call.
    pub fn release_xbox(&self, device: &DeviceId) -> Result<(), ClientError> {
        Ok(self.proxy.release_xbox(device.as_str())?)
    }

    /// The `Changed` signals: the id of each device whose state changed.
    ///
    /// # Errors
    ///
    /// [`ClientError::Bus`] when the subscription fails.
    pub fn changed_signals(&self) -> Result<ChangedSignals, ClientError> {
        Ok(ChangedSignals(self.proxy.receive_changed()?))
    }

    /// The `Pairing` signals: each new pairing state.
    ///
    /// # Errors
    ///
    /// [`ClientError::Bus`] when the subscription fails.
    pub fn pairing_signals(&self) -> Result<PairingSignals, ClientError> {
        Ok(PairingSignals(self.proxy.receive_pairing()?))
    }
}

/// Device ids from `Changed`; a signal with an invalid id is skipped.
pub struct ChangedSignals(bus::ChangedIterator);

impl Iterator for ChangedSignals {
    type Item = DeviceId;

    fn next(&mut self) -> Option<DeviceId> {
        loop {
            let signal = self.0.next()?;
            let id = signal
                .args()
                .ok()
                .and_then(|args| contract::check_device(args.device).ok());
            if id.is_some() {
                return id;
            }
        }
    }
}

/// States from `Pairing`; a signal that breaks the contract is skipped.
pub struct PairingSignals(bus::PairingIterator);

impl Iterator for PairingSignals {
    type Item = PairingState;

    fn next(&mut self) -> Option<PairingState> {
        loop {
            let signal = self.0.next()?;
            let state = signal
                .args()
                .ok()
                .and_then(|args| PairingState::decode(args.state).ok());
            if state.is_some() {
                return state;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use turmalina_core::NoiseMode;
    use zbus::blocking::connection::Builder;
    use zbus::connection::socket::Channel;

    use super::*;

    type Calls = Arc<Mutex<Vec<(String, String)>>>;

    struct Stub {
        snapshot: String,
        calls: Calls,
    }

    #[zbus::interface(name = "org.celestina.Peripherals1")]
    impl Stub {
        fn snapshot(&self) -> String {
            self.snapshot.clone()
        }

        fn set(&self, device: String, value: String) {
            if let Ok(mut calls) = self.calls.lock() {
                calls.push((device, value));
            }
        }
    }

    fn pair(snapshot: String) -> Result<(Client, Calls, Connection), Box<dyn std::error::Error>> {
        let calls = Calls::default();
        let stub = Stub {
            snapshot,
            calls: calls.clone(),
        };
        let (to_server, to_client) = Channel::pair();
        let guid = zbus::Guid::generate();
        let served = guid.clone();
        let server = std::thread::spawn(move || -> zbus::Result<Connection> {
            Builder::authenticated_socket(to_server, served)?
                .p2p()
                .serve_at(contract::OBJECT_PATH, stub)?
                .build()
        });
        let connection = Builder::authenticated_socket(to_client, guid)?
            .p2p()
            .build()?;
        let server = server.join().map_err(|_| "server thread panicked")??;
        Ok((Client::on(&connection)?, calls, server))
    }

    #[test]
    fn snapshot_decodes() -> Result<(), Box<dyn std::error::Error>> {
        let devices = crate::fake::devices();
        let text = Snapshot::new(devices.clone()).encode()?;
        let (client, _calls, _server) = pair(text)?;
        assert_eq!(client.snapshot()?, devices);
        Ok(())
    }

    #[test]
    fn set_carries_the_typed_value() -> Result<(), Box<dyn std::error::Error>> {
        let (client, calls, _server) = pair(String::new())?;
        let device = DeviceId::parse("bt:aa:bb:cc:dd:ee:01")?;
        client.set(&device, &SetValue::NoiseMode(NoiseMode::Ambient))?;
        let seen = calls.lock().map_err(|_| "poisoned")?.clone();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].0, "bt:aa:bb:cc:dd:ee:01");
        assert_eq!(
            contract::decode_set(&seen[0].1)?,
            SetValue::NoiseMode(NoiseMode::Ambient)
        );
        Ok(())
    }

    #[test]
    fn unknown_version_is_an_error() -> Result<(), Box<dyn std::error::Error>> {
        let (client, _calls, _server) = pair(r#"{"version":2,"devices":[]}"#.to_owned())?;
        assert!(matches!(
            client.snapshot(),
            Err(ClientError::Contract(ContractError::Version(2)))
        ));
        Ok(())
    }
}
