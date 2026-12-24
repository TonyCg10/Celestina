//! Where the window's data comes from: `turmalinad` over the bus, or the
//! preview's devices under `TURMALINA_FAKE=1`. Every method blocks: call it
//! on a worker.

use std::{
    collections::BTreeMap,
    process::Command,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use celestina_app::mode::Mode;
use celestina_core::activation::{self, CUPRITA};
use turmalina_client::{
    contract::{Candidate, PairingState, ProfileField},
    fake, Client,
};
use turmalina_core::profile::AppId;
use turmalina_core::{
    profile::{Field, Profile, ThumbWheelSettings, WheelSettings},
    Action, ControlId, Device, DeviceId, SetValue,
};

/// The environment variable that selects [`Fake`].
pub const VARIABLE: &str = "TURMALINA_FAKE";

/// How long handing the raise to a running Cuprita may take.
const HAND_OFF: Duration = Duration::from_secs(3);

/// What the window knows of the daemon.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Link {
    /// No answer yet.
    #[default]
    Waiting,
    /// The last read failed: the daemon is not there.
    Down(String),
    /// The devices the daemon lists, connected or not.
    Up(Vec<Device>),
}

/// One read of the devices, numbered when it started.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub seq: u64,
    pub devices: Result<Vec<Device>, String>,
}

/// The daemon's reads and the one thing the window asks outside it.
pub trait Source: Send + Sync + 'static {
    /// Every device the daemon lists.
    fn devices(&self) -> Result<Vec<Device>, String>;

    /// One device as the daemon holds it now; `None` when it is gone.
    fn device(&self, id: &DeviceId) -> Result<Option<Device>, String> {
        Ok(self.devices()?.into_iter().find(|device| &device.id == id))
    }

    /// Calls `on_change` with the id of each device whose state changed,
    /// until the signals end. Blocks.
    fn watch(&self, on_change: Box<dyn Fn(DeviceId) + Send>) -> Result<(), String>;

    /// Raises Cuprita, where Bluetooth is paired; starts it when it is not
    /// running.
    fn open_cuprita(&self) -> Result<(), String>;

    /// Sets one field of a device.
    fn set(&self, id: &DeviceId, value: &SetValue) -> Result<(), String>;

    /// Binds a control; an empty `app` is the base profile.
    fn set_binding(
        &self,
        id: &DeviceId,
        app: &str,
        control: ControlId,
        action: &Action,
    ) -> Result<(), String>;

    /// Sets (`Some`) or returns to the base (`None`) one field of an
    /// application's profile.
    fn set_profile_field(
        &self,
        id: &DeviceId,
        app: &str,
        field: &ProfileField,
    ) -> Result<(), String>;

    /// Adds an empty profile for `app`.
    fn add_profile(&self, id: &DeviceId, app: &str) -> Result<(), String>;

    /// Removes the profile of `app`.
    fn remove_profile(&self, id: &DeviceId, app: &str) -> Result<(), String>;

    /// The app ids of the open windows.
    fn open_apps(&self) -> Result<Vec<String>, String>;

    /// The application profiles the daemon stores for a device.
    fn profiles(&self, id: &DeviceId) -> Result<Vec<(AppId, Profile)>, String>;

    /// Asks the daemon to look again for the program that holds the buttons.
    fn recheck(&self) -> Result<(), String>;

    /// Runs the vibration test of a gamepad.
    fn test_vibration(&self, id: &DeviceId) -> Result<(), String>;

    /// Starts or stops "find my earbuds".
    fn find(&self, id: &DeviceId, on: bool) -> Result<(), String>;

    /// Starts the receiver's pairing search; the first state.
    fn pair_start(&self) -> Result<PairingState, String>;

    /// Chooses a found candidate by its address.
    fn pair_choose(&self, address: &str) -> Result<(), String>;

    /// Stops the pairing.
    fn pair_cancel(&self) -> Result<(), String>;

    /// Calls `on_state` with each pairing state the daemon signals, until
    /// the signals end. Blocks.
    fn watch_pairing(&self, on_state: Box<dyn Fn(PairingState) + Send>) -> Result<(), String>;
}

fn text<T>(result: Result<T, turmalina_client::ClientError>) -> Result<T, String> {
    result.map_err(|error| error.to_string())
}

/// The daemon on the session bus, through `turmalina-client`.
#[derive(Clone, Copy, Debug)]
pub struct Bus;

impl Source for Bus {
    fn devices(&self) -> Result<Vec<Device>, String> {
        Client::session()
            .and_then(|client| client.snapshot())
            .map_err(|error| error.to_string())
    }

    fn watch(&self, on_change: Box<dyn Fn(DeviceId) + Send>) -> Result<(), String> {
        let client = Client::session().map_err(|error| error.to_string())?;
        let signals = client
            .changed_signals()
            .map_err(|error| error.to_string())?;
        signals.for_each(on_change);
        Ok(())
    }

    fn open_cuprita(&self) -> Result<(), String> {
        open_cuprita()
    }

    fn set(&self, id: &DeviceId, value: &SetValue) -> Result<(), String> {
        text(Client::session().and_then(|client| client.set(id, value)))
    }

    fn set_binding(
        &self,
        id: &DeviceId,
        app: &str,
        control: ControlId,
        action: &Action,
    ) -> Result<(), String> {
        text(Client::session().and_then(|client| client.set_binding(id, app, control, action)))
    }

    fn set_profile_field(
        &self,
        id: &DeviceId,
        app: &str,
        field: &ProfileField,
    ) -> Result<(), String> {
        text(Client::session().and_then(|client| client.set_profile_field(id, app, field)))
    }

    fn add_profile(&self, id: &DeviceId, app: &str) -> Result<(), String> {
        text(Client::session().and_then(|client| client.add_profile(id, app)))
    }

    fn remove_profile(&self, id: &DeviceId, app: &str) -> Result<(), String> {
        text(Client::session().and_then(|client| client.remove_profile(id, app)))
    }

    fn open_apps(&self) -> Result<Vec<String>, String> {
        text(Client::session().and_then(|client| client.open_apps()))
    }

    fn profiles(&self, id: &DeviceId) -> Result<Vec<(AppId, Profile)>, String> {
        text(Client::session().and_then(|client| client.profiles(id)))
            .map(|profiles| profiles.into_iter().collect())
    }

    fn recheck(&self) -> Result<(), String> {
        text(Client::session().and_then(|client| client.recheck()))
    }

    fn test_vibration(&self, id: &DeviceId) -> Result<(), String> {
        text(Client::session().and_then(|client| client.test_vibration(id)))
    }

    fn find(&self, id: &DeviceId, on: bool) -> Result<(), String> {
        text(Client::session().and_then(|client| client.find(id, on)))
    }

    fn pair_start(&self) -> Result<PairingState, String> {
        text(Client::session().and_then(|client| client.pair_start()))
    }

    fn pair_choose(&self, address: &str) -> Result<(), String> {
        text(Client::session().and_then(|client| client.pair_choose(address)))
    }

    fn pair_cancel(&self) -> Result<(), String> {
        text(Client::session().and_then(|client| client.pair_cancel()))
    }

    fn watch_pairing(&self, on_state: Box<dyn Fn(PairingState) + Send>) -> Result<(), String> {
        let client = Client::session().map_err(|error| error.to_string())?;
        let signals = client
            .pairing_signals()
            .map_err(|error| error.to_string())?;
        signals.for_each(on_state);
        Ok(())
    }
}

/// What a fake pairing signals, kept to call from the choose.
type Listener = Box<dyn Fn(PairingState) + Send>;

/// The preview's devices in memory: a set changes them and nothing leaves
/// the process; Cuprita is not touched.
#[derive(Default)]
pub struct Fake {
    devices: Mutex<Option<Vec<Device>>>,
    profiles: Mutex<BTreeMap<(DeviceId, AppId), Profile>>,
    /// Every write answers this error while it is set (the tests').
    refuse: Mutex<Option<String>>,
    /// The calls that change no device, in order.
    calls: Mutex<Vec<String>>,
    /// Where the fake's pairing signals go, once a watch started.
    listener: Mutex<Option<Listener>>,
}

impl std::fmt::Debug for Fake {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Fake")
    }
}

impl Fake {
    pub fn new() -> Fake {
        Fake::default()
    }

    /// Makes every later write fail with `error`.
    pub fn refuse_with(&self, error: &str) {
        *self.refuse.lock().unwrap_or_else(PoisonError::into_inner) = Some(error.to_owned());
    }

    /// The calls that change no device (a recheck, a vibration test, the
    /// pairing's), each as a word.
    pub fn calls(&self) -> Vec<String> {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn record(&self, call: &str) -> Result<(), String> {
        self.check()?;
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(call.to_owned());
        Ok(())
    }

    fn signal(&self, state: PairingState) {
        let guard = self.listener.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(listener) = &*guard {
            listener(state);
        }
    }

    fn check(&self) -> Result<(), String> {
        match &*self.refuse.lock().unwrap_or_else(PoisonError::into_inner) {
            Some(error) => Err(error.clone()),
            None => Ok(()),
        }
    }

    fn with_devices<T>(&self, work: impl FnOnce(&mut Vec<Device>) -> T) -> T {
        let mut guard = self.devices.lock().unwrap_or_else(PoisonError::into_inner);
        work(guard.get_or_insert_with(fake::devices))
    }

    fn app(app: &str) -> Result<AppId, String> {
        AppId::new(app).map_err(|error| error.to_string())
    }

    fn with_profile(
        &self,
        id: &DeviceId,
        app: &str,
        work: impl FnOnce(&mut Profile),
    ) -> Result<(), String> {
        let app = Fake::app(app)?;
        let mut guard = self.profiles.lock().unwrap_or_else(PoisonError::into_inner);
        work(guard.entry((id.clone(), app)).or_default());
        Ok(())
    }
}

impl Source for Fake {
    fn devices(&self) -> Result<Vec<Device>, String> {
        Ok(self.with_devices(|devices| devices.clone()))
    }

    fn watch(&self, _on_change: Box<dyn Fn(DeviceId) + Send>) -> Result<(), String> {
        Ok(())
    }

    fn open_cuprita(&self) -> Result<(), String> {
        Ok(())
    }

    fn set(&self, id: &DeviceId, value: &SetValue) -> Result<(), String> {
        self.check()?;
        self.with_devices(|devices| {
            let device = devices.iter_mut().find(|device| &device.id == id);
            let done = device.is_some_and(|device| {
                device
                    .capabilities
                    .iter_mut()
                    .any(|capability| capability.apply(value))
            });
            if done {
                Ok(())
            } else {
                Err("the device has no such field".to_owned())
            }
        })
    }

    fn set_binding(
        &self,
        id: &DeviceId,
        app: &str,
        control: ControlId,
        action: &Action,
    ) -> Result<(), String> {
        self.check()?;
        if app.is_empty() {
            return self.set(
                id,
                &SetValue::Binding {
                    control,
                    action: action.clone(),
                },
            );
        }
        self.with_profile(id, app, |profile| {
            profile.bindings.insert(control, action.clone());
        })
    }

    fn set_profile_field(
        &self,
        id: &DeviceId,
        app: &str,
        field: &ProfileField,
    ) -> Result<(), String> {
        self.check()?;
        self.with_profile(id, app, |profile| match field {
            ProfileField::PointerSpeed(value) => profile.pointer_speed = own(*value),
            ProfileField::Wheel(value) => profile.wheel = own::<WheelSettings>(value.clone()),
            ProfileField::ThumbWheel(value) => {
                profile.thumb_wheel = own::<ThumbWheelSettings>(value.clone());
            }
            ProfileField::Binding { control, action } => match action {
                Some(action) => {
                    profile.bindings.insert(*control, action.clone());
                }
                None => {
                    profile.bindings.remove(control);
                }
            },
        })
    }

    fn add_profile(&self, id: &DeviceId, app: &str) -> Result<(), String> {
        self.check()?;
        self.with_profile(id, app, |_| {})
    }

    fn remove_profile(&self, id: &DeviceId, app: &str) -> Result<(), String> {
        self.check()?;
        let app = Fake::app(app)?;
        self.profiles
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&(id.clone(), app));
        Ok(())
    }

    fn open_apps(&self) -> Result<Vec<String>, String> {
        Ok(vec!["blender".to_owned(), "zen".to_owned()])
    }

    fn profiles(&self, id: &DeviceId) -> Result<Vec<(AppId, Profile)>, String> {
        let guard = self.profiles.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(guard
            .iter()
            .filter(|((device, _), _)| device == id)
            .map(|((_, app), profile)| (app.clone(), profile.clone()))
            .collect())
    }

    fn recheck(&self) -> Result<(), String> {
        self.record("recheck")
    }

    fn test_vibration(&self, _id: &DeviceId) -> Result<(), String> {
        self.record("test_vibration")
    }

    fn find(&self, id: &DeviceId, on: bool) -> Result<(), String> {
        self.record("find")?;
        self.set(id, &SetValue::Find(on))
    }

    /// The preview's pairing skips the search: a keyboard is found at once.
    fn pair_start(&self) -> Result<PairingState, String> {
        self.record("pair_start")?;
        Ok(PairingState::Found {
            devices: vec![Candidate {
                name: "MX Keys Mini".to_owned(),
                kind: turmalina_core::Kind::Keyboard,
                address: "aabbccddeeff".to_owned(),
            }],
        })
    }

    /// Choosing signals the slot it took.
    fn pair_choose(&self, _address: &str) -> Result<(), String> {
        self.record("pair_choose")?;
        self.signal(PairingState::Done { slot: 2 });
        Ok(())
    }

    fn pair_cancel(&self) -> Result<(), String> {
        self.record("pair_cancel")
    }

    fn watch_pairing(&self, on_state: Box<dyn Fn(PairingState) + Send>) -> Result<(), String> {
        *self.listener.lock().unwrap_or_else(PoisonError::into_inner) = Some(on_state);
        Ok(())
    }
}

fn own<T>(value: Option<T>) -> Field<T> {
    match value {
        Some(value) => Field::Own(value),
        None => Field::Inherit,
    }
}

/// The source `mode` asks for.
pub fn source_of(mode: Mode) -> Arc<dyn Source> {
    match mode {
        Mode::Real => Arc::new(Bus),
        Mode::Fake => Arc::new(Fake::new()),
    }
}

/// Content activation of Cuprita; a launch of its own when nobody owns the
/// name. A child that was started is waited for on a thread, so no zombie
/// is left per click.
fn open_cuprita() -> Result<(), String> {
    match activation::open_in(CUPRITA, &[], HAND_OFF) {
        Ok(true) => Ok(()),
        Ok(false) => {
            let mut child = Command::new("cuprita")
                .spawn()
                .map_err(|error| format!("cuprita: {error}"))?;
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(())
        }
        Err(error) => Err(error.to_string()),
    }
}
