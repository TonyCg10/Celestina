//! The daemon's device registry: every listed device with its capabilities,
//! the handle of the driver thread that owns it, and the `Changed` signal,
//! sent coalesced from one owned thread.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use turmalina_core::{Device, DeviceId, SetValue};

use crate::lock::LockOk;

/// The shortest gap between two emissions: a burst of reports (a battery
/// tick on every device at once) is one `Changed` per device.
const COALESCE: Duration = Duration::from_millis(100);
/// Requests queued for one device thread; a full queue answers "busy" instead
/// of blocking the bus.
const QUEUE: usize = 8;
/// How long a bus call waits for its device thread: a request has its own
/// 1.5 s timeout, plus a read-back.
pub(crate) const ANSWER_TIMEOUT: Duration = Duration::from_secs(4);

/// What a bus call asks of a device's driver thread.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Command {
    Set(SetValue),
    /// Re-evaluate the busy rules (Solaar, another process on the node).
    Recheck,
    TestVibration,
    Find(bool),
    /// A lease on Xbox mode changed: the pad goes to its effective mode.
    XboxLease,
}

pub(crate) struct Request {
    pub(crate) command: Command,
    pub(crate) reply: Option<SyncSender<Result<(), String>>>,
}

/// The sending end of a driver thread's queue.
#[derive(Clone)]
pub(crate) struct Handle {
    tx: SyncSender<Request>,
}

impl Handle {
    pub(crate) fn new() -> (Handle, Receiver<Request>) {
        let (tx, rx) = mpsc::sync_channel(QUEUE);
        (Handle { tx }, rx)
    }

    /// Sends `command` and waits for the thread's answer.
    pub(crate) fn call(&self, command: Command) -> Result<(), String> {
        let (reply, answer) = mpsc::sync_channel(1);
        self.tx
            .try_send(Request {
                command,
                reply: Some(reply),
            })
            .map_err(|error| match error {
                TrySendError::Full(_) => "the device is busy".to_owned(),
                TrySendError::Disconnected(_) => "the device is gone".to_owned(),
            })?;
        answer
            .recv_timeout(ANSWER_TIMEOUT)
            .map_err(|_| "the device did not answer in time".to_owned())?
    }

    /// Sends `command` without waiting; a full queue drops it (the thread
    /// already has work that will read the same state).
    pub(crate) fn notify(&self, command: Command) {
        let _ = self.tx.try_send(Request {
            command,
            reply: None,
        });
    }
}

/// Who put a device in the registry; a scan replaces only its own rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Generic,
    Driver,
}

struct Entry {
    device: Device,
    source: Source,
    handle: Option<Handle>,
}

#[derive(Default)]
struct Inner {
    devices: BTreeMap<DeviceId, Entry>,
    hidden: BTreeSet<DeviceId>,
}

#[derive(Clone)]
pub(crate) struct Registry {
    inner: Arc<Mutex<Inner>>,
    changed: Arc<Changed>,
}

impl Registry {
    pub(crate) fn new(changed: Changed) -> Registry {
        Registry {
            inner: Arc::default(),
            changed: Arc::new(changed),
        }
    }

    /// Every listed device, hidden ones left out, in id order.
    pub(crate) fn snapshot(&self) -> Vec<Device> {
        let inner = self.inner.lock_ok();
        inner
            .devices
            .iter()
            .filter(|(id, _)| !inner.hidden.contains(id))
            .map(|(_, entry)| entry.device.clone())
            .collect()
    }

    pub(crate) fn device(&self, id: &DeviceId) -> Option<Device> {
        self.inner
            .lock_ok()
            .devices
            .get(id)
            .map(|e| e.device.clone())
    }

    pub(crate) fn handle(&self, id: &DeviceId) -> Option<Handle> {
        self.inner
            .lock_ok()
            .devices
            .get(id)
            .and_then(|e| e.handle.clone())
    }

    /// Every driver handle, for a command that concerns all devices.
    pub(crate) fn handles(&self) -> Vec<Handle> {
        let inner = self.inner.lock_ok();
        inner
            .devices
            .values()
            .filter_map(|e| e.handle.clone())
            .collect()
    }

    pub(crate) fn set_hidden(&self, hidden: BTreeSet<DeviceId>) {
        let ids: Vec<DeviceId> = {
            let mut inner = self.inner.lock_ok();
            let ids = inner
                .hidden
                .symmetric_difference(&hidden)
                .cloned()
                .collect();
            inner.hidden = hidden;
            ids
        };
        for id in &ids {
            self.changed.raise(id);
        }
    }

    /// Puts a driver's device in, replacing a generic row of the same id.
    pub(crate) fn upsert(&self, mut device: Device, handle: Option<Handle>) {
        device.clamp_text();
        let id = device.id.clone();
        let changed = {
            let mut inner = self.inner.lock_ok();
            let entry = Entry {
                device,
                source: Source::Driver,
                handle,
            };
            let same = inner
                .devices
                .get(&id)
                .is_some_and(|old| old.device == entry.device && old.source == Source::Driver);
            inner.devices.insert(id.clone(), entry);
            !same
        };
        if changed {
            self.changed.raise(&id);
        }
    }

    /// Edits a device in place; `Changed` only if the edit changed it.
    pub(crate) fn update(&self, id: &DeviceId, edit: impl FnOnce(&mut Device)) {
        let changed = {
            let mut inner = self.inner.lock_ok();
            match inner.devices.get_mut(id) {
                Some(entry) => {
                    let before = entry.device.clone();
                    edit(&mut entry.device);
                    entry.device.clamp_text();
                    entry.device != before
                }
                None => false,
            }
        };
        if changed {
            self.changed.raise(id);
        }
    }

    /// Replaces every row `source` put in with `devices`; a driver's row of
    /// the same id wins over a generic one.
    pub(crate) fn replace(&self, source: Source, devices: Vec<Device>) {
        let mut raised = Vec::new();
        {
            let mut inner = self.inner.lock_ok();
            let wanted: BTreeSet<DeviceId> = devices.iter().map(|d| d.id.clone()).collect();
            let stale: Vec<DeviceId> = inner
                .devices
                .iter()
                .filter(|(id, e)| e.source == source && !wanted.contains(*id))
                .map(|(id, _)| id.clone())
                .collect();
            for id in stale {
                inner.devices.remove(&id);
                raised.push(id);
            }
            for mut device in devices {
                device.clamp_text();
                let id = device.id.clone();
                match inner.devices.get_mut(&id) {
                    Some(entry) if entry.source != source => {}
                    Some(entry) => {
                        if entry.device != device {
                            entry.device = device;
                            raised.push(id);
                        }
                    }
                    None => {
                        inner.devices.insert(
                            id.clone(),
                            Entry {
                                device,
                                source,
                                handle: None,
                            },
                        );
                        raised.push(id);
                    }
                }
            }
        }
        for id in &raised {
            self.changed.raise(id);
        }
    }
}

#[derive(Default)]
struct Pending {
    ids: BTreeSet<DeviceId>,
    stopping: bool,
}

type Shared = Arc<(Mutex<Pending>, Condvar)>;

/// `Changed(device)`, emitted from a thread of its own so raising never
/// blocks on the bus.
/// What `Changed` calls with each raised device, off the raising thread.
pub(crate) type Emit = Box<dyn Fn(&DeviceId) + Send>;

pub(crate) struct Changed {
    shared: Shared,
    join: Option<JoinHandle<()>>,
}

impl Changed {
    /// Emits through `emit`; with `None`, raising is a no-op.
    pub(crate) fn spawn(emit: Option<Emit>) -> Changed {
        let shared: Shared = Arc::default();
        let join = emit.and_then(|emit| {
            let worker = Arc::clone(&shared);
            thread::Builder::new()
                .name("turmalina-changed".into())
                .spawn(move || run(&worker, emit))
                .ok()
        });
        Changed { shared, join }
    }

    fn raise(&self, id: &DeviceId) {
        if self.join.is_none() {
            return;
        }
        let (pending, wake) = &*self.shared;
        pending.lock_ok().ids.insert(id.clone());
        wake.notify_one();
    }
}

fn run(shared: &Shared, emit: Box<dyn Fn(&DeviceId) + Send>) {
    let (pending, wake) = &**shared;
    loop {
        let ids = {
            let mut state = pending.lock_ok();
            while state.ids.is_empty() && !state.stopping {
                state = wake.wait(state).unwrap_or_else(|e| e.into_inner());
            }
            if state.ids.is_empty() {
                return;
            }
            std::mem::take(&mut state.ids)
        };
        for id in &ids {
            emit(id);
        }
        thread::sleep(COALESCE);
    }
}

impl Drop for Changed {
    /// Sends what is pending, then joins the thread.
    fn drop(&mut self) {
        let (pending, wake) = &*self.shared;
        pending.lock_ok().stopping = true;
        wake.notify_one();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use turmalina_core::{Connection, Kind};

    fn device(id: &str, name: &str) -> Device {
        Device::new(
            DeviceId::parse(id).unwrap_or_else(|_| DeviceId::usb(1, 2, None)),
            name,
            Kind::Other,
            Connection::Usb,
        )
    }

    #[test]
    fn a_burst_is_coalesced_per_device() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&seen);
        let changed = Changed::spawn(Some(Box::new(move |id: &DeviceId| {
            record.lock_ok().push(id.as_str().to_owned());
        })));
        let registry = Registry::new(changed);
        for n in 0..50 {
            registry.replace(
                Source::Generic,
                vec![device("usb:0001:0002", &format!("d{n}"))],
            );
        }
        drop(registry);
        let seen = seen.lock_ok();
        assert!((1..=3).contains(&seen.len()), "{} emissions", seen.len());
    }

    #[test]
    fn a_driver_row_wins_over_a_generic_scan() {
        let registry = Registry::new(Changed::spawn(None));
        registry.upsert(device("usb:0001:0002", "driver"), None);
        registry.replace(Source::Generic, vec![device("usb:0001:0002", "generic")]);
        assert_eq!(registry.snapshot()[0].name, "driver");
        registry.replace(Source::Generic, Vec::new());
        assert_eq!(registry.snapshot().len(), 1);
    }
}
