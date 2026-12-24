//! The Galaxy Buds driver: an RFCOMM socket BlueZ hands over through a
//! registered `org.bluez.Profile1` (client role), status frames that build
//! the capabilities, and sets refused until the first status arrives.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use turmalina_buds::status::{self, Extended, Short, Touch};
use turmalina_buds::{set, Decoder};
use turmalina_core::{
    Capability, Cell, CellName, Connection as Link, Device, DeviceId, EarGestures, EqPreset, Kind,
    NoiseMode, PinchAction, SetValue,
};
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::discover::bluez::BtDevice;
use crate::discover::hidraw::Node;
use crate::driver::{Driver, Found, NOT_HERE};
use crate::generic;
use crate::lock::LockOk;
use crate::log::log;
use crate::registry::{Command, Handle, Registry, Request};

/// Samsung's Bluetooth company id, as BlueZ's modalias carries it.
const SAMSUNG: u16 = 0x0075;
/// Fact: GalaxyBudsClient, `Model/Constants.cs` `Uuids.SppNew` (the Buds4 Pro's
/// `ServiceUuid` in `Buds4ProDeviceSpec.cs`) and `Uuids.SppStandard`.
const VENDOR_UUID: &str = "2e73a4ad-332d-41fc-90e2-16bef06523f2";
const SERIAL_UUID: &str = "00001101-0000-1000-8000-00805f9b34fb";
const VENDOR_PATH: &str = "/org/celestina/Turmalina/buds/vendor";
const SERIAL_PATH: &str = "/org/celestina/Turmalina/buds/serial";
const RETRY: Duration = Duration::from_secs(30);
const READ_MAX: usize = 2048;
const TURN: Timespec = Timespec {
    tv_sec: 0,
    tv_nsec: 200_000_000,
};
const NO_STATUS: &str = "no status yet";

/// What the earbuds last reported, and the frames that change it.
#[derive(Default)]
pub(crate) struct State {
    decoder: Decoder,
    extended: Option<Extended>,
    touch: Option<Touch>,
    find: bool,
}

const MODES: [NoiseMode; 4] = [
    NoiseMode::Off,
    NoiseMode::Anc,
    NoiseMode::Ambient,
    NoiseMode::Adaptive,
];
/// Wire byte = index: 0 is the equaliser off ("Normal").
const PRESETS: [EqPreset; 6] = [
    EqPreset::Normal,
    EqPreset::BassBoost,
    EqPreset::Soft,
    EqPreset::Dynamic,
    EqPreset::Clear,
    EqPreset::TrebleBoost,
];

fn mode_from(m: status::NoiseMode) -> NoiseMode {
    match m {
        status::NoiseMode::Off => NoiseMode::Off,
        status::NoiseMode::Anc => NoiseMode::Anc,
        status::NoiseMode::Ambient => NoiseMode::Ambient,
        status::NoiseMode::Adaptive => NoiseMode::Adaptive,
    }
}

fn mode_to(m: NoiseMode) -> status::NoiseMode {
    match m {
        NoiseMode::Off => status::NoiseMode::Off,
        NoiseMode::Anc => status::NoiseMode::Anc,
        NoiseMode::Ambient => status::NoiseMode::Ambient,
        NoiseMode::Adaptive => status::NoiseMode::Adaptive,
    }
}

fn cells(
    left: (u8, Option<bool>),
    right: (u8, Option<bool>),
    case: (Option<u8>, Option<bool>),
) -> Capability {
    let cell = |name, percent: u8, charging: Option<bool>| Cell {
        name,
        percent: percent.min(100),
        charging: charging.unwrap_or(false),
    };
    let mut out = vec![
        cell(CellName::Left, left.0, left.1),
        cell(CellName::Right, right.0, right.1),
    ];
    if let Some(p) = case.0 {
        out.push(cell(CellName::Case, p, case.1));
    }
    Capability::Battery { cells: out }
}

impl State {
    /// Feeds received bytes; returns the capabilities when a status frame
    /// changed them.
    pub(crate) fn on_bytes(&mut self, bytes: &[u8]) -> Option<Vec<Capability>> {
        let mut changed = false;
        for frame in self.decoder.push(bytes) {
            match frame.id {
                status::EXTENDED => {
                    if let Some(e) = Extended::parse(&frame.payload) {
                        self.touch = e.touch.or(self.touch);
                        self.extended = Some(e);
                        changed = true;
                    }
                }
                status::SHORT => {
                    if let (Some(s), Some(e)) = (Short::parse(&frame.payload), &mut self.extended) {
                        e.left = s.left;
                        e.right = s.right;
                        e.case = s.case.or(e.case);
                        e.charging_left = s.charging_left;
                        e.charging_right = s.charging_right;
                        e.charging_case = s.charging_case;
                        changed = true;
                    }
                }
                _ => {}
            }
        }
        changed.then(|| self.capabilities())
    }

    pub(crate) fn capabilities(&self) -> Vec<Capability> {
        let Some(e) = &self.extended else {
            return Vec::new();
        };
        let mut out = vec![cells(
            (e.left, e.charging_left),
            (e.right, e.charging_right),
            (e.case, e.charging_case),
        )];
        out.push(Capability::NoiseControl {
            modes: MODES.to_vec(),
            mode: e.noise_mode.map_or(NoiseMode::Off, mode_from),
            ambient_level: e.ambient_level.unwrap_or(0).min(set::MAX_AMBIENT_LEVEL),
            ambient_max: set::MAX_AMBIENT_LEVEL,
            conversation_detect: None,
        });
        if let Some(eq) = e.equaliser {
            out.push(Capability::Equaliser {
                presets: PRESETS.to_vec(),
                current: PRESETS
                    .get(usize::from(eq))
                    .copied()
                    .unwrap_or(EqPreset::Normal),
            });
        }
        if let Some(t) = &self.touch {
            out.push(Capability::EarGestures(EarGestures {
                pinch_left: PinchAction::NoiseControl,
                pinch_right: PinchAction::NoiseControl,
                volume_swipe: t.volume_swipe,
            }));
        }
        if let Some(on) = e.wear_pause {
            out.push(Capability::WearPause { on });
        }
        out.push(Capability::Find { on: self.find });
        out
    }

    /// The frame that sets `value`; refused before the first status.
    pub(crate) fn frame(&self, value: &SetValue) -> Result<Vec<u8>, String> {
        if self.extended.is_none() {
            return Err(NO_STATUS.to_owned());
        }
        Ok(match value {
            SetValue::NoiseMode(m) => set::noise(mode_to(*m)),
            SetValue::AmbientLevel(l) => set::ambient_level(*l),
            SetValue::Equaliser(p) => {
                let index = PRESETS.iter().position(|x| x == p).unwrap_or(0);
                set::equaliser(index.checked_sub(1).and_then(|i| u8::try_from(i).ok()))
            }
            SetValue::VolumeSwipe(on) => set::volume_swipe(&self.touch.ok_or(NO_STATUS)?, *on),
            SetValue::WearPause(on) => set::wear_pause(*on),
            SetValue::Find(on) => set::find(*on),
            // The pinch's action is not in the status the earbuds send.
            _ => return Err(NOT_HERE.to_owned()),
        })
    }

    /// Records a value the earbuds were sent.
    pub(crate) fn sent(&mut self, value: &SetValue) {
        let Some(e) = &mut self.extended else {
            return;
        };
        match value {
            SetValue::NoiseMode(m) => e.noise_mode = Some(mode_to(*m)),
            SetValue::AmbientLevel(l) => e.ambient_level = Some((*l).min(set::MAX_AMBIENT_LEVEL)),
            SetValue::Equaliser(p) => {
                e.equaliser = PRESETS
                    .iter()
                    .position(|x| x == p)
                    .and_then(|i| u8::try_from(i).ok());
            }
            SetValue::VolumeSwipe(on) => {
                if let Some(t) = &mut self.touch {
                    t.volume_swipe = *on;
                }
            }
            SetValue::WearPause(on) => e.wear_pause = Some(*on),
            SetValue::Find(on) => self.find = *on,
            _ => {}
        }
    }
}

/// One linked pair of earbuds: the socket, its requests and its state.
fn serve(
    mut socket: File,
    requests: Receiver<Request>,
    id: DeviceId,
    registry: Registry,
    stop: &AtomicBool,
) {
    let mut state = State::default();
    let mut buf = [0u8; READ_MAX];
    while !stop.load(Ordering::Relaxed) {
        let mut fds = [PollFd::new(&socket, PollFlags::IN)];
        let ready = poll(&mut fds, Some(&TURN)).unwrap_or(0) > 0;
        if ready {
            match socket.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if let Some(caps) = state.on_bytes(&buf[..n]) {
                        registry.update(&id, |d| d.capabilities = caps);
                    }
                }
            }
        }
        while let Ok(request) = requests.try_recv() {
            let value = match request.command {
                Command::Set(v) => Ok(v),
                Command::Find(on) => Ok(SetValue::Find(on)),
                _ => Err(NOT_HERE.to_owned()),
            };
            let result = value.and_then(|v| {
                let frame = state.frame(&v)?;
                socket.write_all(&frame).map_err(|e| e.to_string())?;
                state.sent(&v);
                let caps = state.capabilities();
                registry.update(&id, |d| d.capabilities = caps);
                Ok(())
            });
            if let Some(reply) = request.reply {
                let _ = reply.try_send(result);
            }
        }
    }
    log("buds", &format!("{id}: link closed"));
}

/// Our `Profile1` objects: BlueZ calls `NewConnection` with the socket. Calls
/// from any peer but the current owner of `org.bluez` are refused.
struct Profile {
    bluez: Arc<Mutex<String>>,
    incoming: SyncSender<(String, OwnedFd)>,
}

#[zbus::interface(name = "org.bluez.Profile1")]
impl Profile {
    fn release(&self) {}

    fn new_connection(
        &self,
        #[zbus(header)] header: zbus::message::Header<'_>,
        device: OwnedObjectPath,
        fd: zbus::zvariant::OwnedFd,
        _properties: HashMap<String, OwnedValue>,
    ) -> zbus::fdo::Result<()> {
        let owner = self.bluez.lock_ok().clone();
        if owner.is_empty() || header.sender().map(|s| s.as_str()) != Some(owner.as_str()) {
            return Err(zbus::fdo::Error::AccessDenied("not BlueZ".to_owned()));
        }
        let _ = self
            .incoming
            .try_send((device.as_str().to_owned(), OwnedFd::from(fd)));
        Ok(())
    }

    fn request_disconnection(&self, _device: OwnedObjectPath) {}
}

/// The unique name owning `org.bluez` now; `None` while BlueZ is not running.
fn bluez_owner(system: &Connection) -> Option<String> {
    let bus = zbus::blocking::fdo::DBusProxy::new(system).ok()?;
    let name = zbus::names::BusName::try_from("org.bluez").ok()?;
    bus.get_name_owner(name).ok().map(|o| o.as_str().to_owned())
}

/// Registering again is due when BlueZ runs under another name than the
/// one our profiles were registered with (started late, or restarted: it
/// forgets every profile).
fn needs_register(registered: &str, owner: Option<&str>) -> bool {
    owner.is_some_and(|o| o != registered)
}

/// Puts our objects on the bus (once) and registers both profiles with the
/// BlueZ now running as `owner`.
fn register(
    system: &Connection,
    owner: &str,
    shared: &Arc<Mutex<String>>,
    tx: &SyncSender<(String, OwnedFd)>,
) -> Result<(), String> {
    let manager = zbus::blocking::Proxy::new(
        system,
        "org.bluez",
        "/org/bluez",
        "org.bluez.ProfileManager1",
    )
    .map_err(|e| e.to_string())?;
    // BlueZ may call NewConnection before RegisterProfile returns: the
    // objects must already accept the new owner.
    *shared.lock_ok() = owner.to_owned();
    let mut registered = 0;
    for (path, uuid) in [(VENDOR_PATH, VENDOR_UUID), (SERIAL_PATH, SERIAL_UUID)] {
        let profile = Profile {
            bluez: Arc::clone(shared),
            incoming: tx.clone(),
        };
        // `false` when the object is there from an earlier registration.
        system
            .object_server()
            .at(path, profile)
            .map_err(|e| e.to_string())?;
        let mut options: HashMap<&str, Value> = HashMap::new();
        options.insert("Role", Value::from("client"));
        options.insert("Service", Value::from(uuid));
        options.insert("Name", Value::from("Turmalina"));
        let object = zbus::zvariant::ObjectPath::try_from(path).map_err(|e| e.to_string())?;
        match manager.call::<_, _, ()>("RegisterProfile", &(object, uuid, options)) {
            Ok(()) => registered += 1,
            Err(e) => log("buds", &format!("profile {uuid}: {e}")),
        }
    }
    if registered == 0 {
        // Not registered: the next check tries again.
        shared.lock_ok().clear();
        return Err("BlueZ refused both profiles".to_owned());
    }
    Ok(())
}

/// Asks BlueZ for the vendor service, then the standard serial one.
fn connect(system: &Connection, device: &str) -> Result<(), String> {
    let proxy = zbus::blocking::Proxy::new(system, "org.bluez", device, "org.bluez.Device1")
        .map_err(|e| e.to_string())?;
    match proxy.call::<_, _, ()>("ConnectProfile", &(VENDOR_UUID,)) {
        Ok(()) => Ok(()),
        Err(first) => proxy
            .call::<_, _, ()>("ConnectProfile", &(SERIAL_UUID,))
            .map_err(|second| format!("{first}; {second}")),
    }
}

struct Linked {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl Drop for Linked {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub(crate) struct Buds {
    registry: Registry,
    system: Option<Connection>,
    incoming: Receiver<(String, OwnedFd)>,
    tx: SyncSender<(String, OwnedFd)>,
    /// The BlueZ name our profiles are registered with; empty while none.
    bluez: Arc<Mutex<String>>,
    checked: Option<Instant>,
    linked: BTreeMap<DeviceId, Linked>,
    tried: BTreeMap<DeviceId, Instant>,
}

impl Buds {
    pub(crate) fn new(registry: Registry, system: Option<Connection>) -> Buds {
        let (tx, incoming) = mpsc::sync_channel(4);
        let mut buds = Buds {
            registry,
            system,
            incoming,
            tx,
            bluez: Arc::default(),
            checked: None,
            linked: BTreeMap::new(),
            tried: BTreeMap::new(),
        };
        buds.keep_registered();
        buds
    }

    /// Checks BlueZ's owner at most every [`RETRY`] and registers again
    /// when it changed.
    fn keep_registered(&mut self) {
        if self.checked.is_some_and(|t| t.elapsed() < RETRY) {
            return;
        }
        self.checked = Some(Instant::now());
        let Some(system) = &self.system else {
            return;
        };
        let owner = bluez_owner(system);
        let registered = self.bluez.lock_ok().clone();
        if owner.is_none() && !registered.is_empty() {
            self.bluez.lock_ok().clear();
            log("buds", "BlueZ is gone");
        }
        let Some(owner) = owner.filter(|o| needs_register(&registered, Some(o))) else {
            return;
        };
        match register(system, &owner, &self.bluez, &self.tx) {
            Ok(()) => log("buds", &format!("profiles registered with BlueZ ({owner})")),
            Err(e) => log("buds", &format!("no BlueZ profile: {e}")),
        }
    }

    fn registered(&self) -> bool {
        !self.bluez.lock_ok().is_empty()
    }

    fn link(&mut self, bt: &BtDevice, id: DeviceId, fd: OwnedFd) {
        let (handle, requests) = Handle::new();
        let mut row = row(bt, id.clone());
        row.capabilities.clear();
        self.registry.upsert(row, Some(handle));
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let registry = self.registry.clone();
        let who = id.clone();
        let join = thread::Builder::new()
            .name("turmalina-buds".into())
            .spawn(move || serve(File::from(fd), requests, who, registry, &flag))
            .map_err(|e| log("buds", &format!("no device thread: {e}")))
            .ok();
        log("buds", &format!("{id}: linked"));
        self.linked.insert(id, Linked { stop, join });
    }
}

fn claimed(bt: &BtDevice) -> bool {
    bt.vendor() == Some(SAMSUNG) && bt.kind() == Kind::Earbuds
}

/// The row BlueZ alone gives: name, connection and its battery.
fn row(bt: &BtDevice, id: DeviceId) -> Device {
    let mut d = Device::new(id, &bt.name, Kind::Earbuds, Link::Bluetooth);
    d.connected = bt.connected;
    if let Some(p) = bt.battery.filter(|_| bt.connected) {
        d.capabilities.push(generic::battery(p, false));
    }
    d
}

impl Driver for Buds {
    fn claims_node(&self, _: &Node) -> bool {
        false
    }

    fn claims_bluetooth(&self, device: &BtDevice) -> bool {
        claimed(device)
    }

    fn update(&mut self, found: &Found) {
        self.linked
            .retain(|_, l| l.join.as_ref().is_some_and(|j| !j.is_finished()));
        self.keep_registered();
        let incoming: Vec<(String, OwnedFd)> = self.incoming.try_iter().collect();
        for (path, fd) in incoming {
            let bt = found
                .bluetooth
                .iter()
                .find(|b| b.path == path && claimed(b));
            match bt.and_then(|b| DeviceId::bluetooth(&b.address).ok().map(|id| (b, id))) {
                Some((b, id)) => self.link(b, id, fd),
                None => log("buds", &format!("{path}: a socket for no earbuds; closed")),
            }
        }
        for bt in found.bluetooth.iter().filter(|b| claimed(b)) {
            let Ok(id) = DeviceId::bluetooth(&bt.address) else {
                continue;
            };
            if self.linked.contains_key(&id) {
                let connected = bt.connected;
                self.registry.update(&id, |d| d.connected = connected);
                continue;
            }
            self.registry.upsert(row(bt, id.clone()), None);
            let due = self.tried.get(&id).is_none_or(|t| t.elapsed() >= RETRY);
            if !(bt.connected && due && self.registered()) {
                continue;
            }
            let Some(system) = self.system.clone() else {
                continue;
            };
            self.tried.insert(id.clone(), Instant::now());
            let path = bt.path.clone();
            // The socket arrives through `NewConnection`, picked up next pass.
            let spawned = thread::Builder::new()
                .name("turmalina-buds-connect".into())
                .spawn(move || {
                    if let Err(e) = connect(&system, &path) {
                        log("buds", &format!("{id}: no serial link: {e}"));
                    }
                });
            if let Err(e) = spawned {
                log("buds", &format!("no connect thread: {e}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use turmalina_buds::frame::encode;

    /// An extended status: revision 4, left 80 %, right 70 %, case 55 %,
    /// ambient mode level 2, equaliser preset "Soft", volume swipe on, wear pause on.
    fn extended() -> Vec<u8> {
        let mut p = vec![0u8; 62];
        p[0] = 4;
        p[2] = 80;
        p[3] = 70;
        p[7] = 55;
        p[9] = 2;
        p[10] = 1 << 6;
        p[12] = 2;
        p[23] = 2;
        p[46] = 1;
        encode(status::EXTENDED, &p)
    }

    #[test]
    fn profiles_register_again_when_bluez_restarts() {
        assert!(needs_register("", Some(":1.4")));
        assert!(!needs_register(":1.4", Some(":1.4")));
        assert!(needs_register(":1.4", Some(":1.90")));
        assert!(!needs_register("", None));
    }

    #[test]
    fn no_set_without_status() {
        let state = State::default();
        assert_eq!(
            state.frame(&SetValue::NoiseMode(NoiseMode::Off)),
            Err(NO_STATUS.to_owned())
        );
        assert!(state.capabilities().is_empty());
    }

    #[test]
    fn status_frame_builds_the_capabilities() {
        let mut state = State::default();
        let bytes = extended();
        // Split across two reads, as a socket may deliver it.
        assert_eq!(state.on_bytes(&bytes[..5]), None);
        let caps = state.on_bytes(&bytes[5..]).unwrap_or_default();
        let battery: Vec<(CellName, u8)> = caps
            .iter()
            .find_map(|c| match c {
                Capability::Battery { cells } => {
                    Some(cells.iter().map(|c| (c.name, c.percent)).collect())
                }
                _ => None,
            })
            .unwrap_or_default();
        assert_eq!(
            battery,
            vec![
                (CellName::Left, 80),
                (CellName::Right, 70),
                (CellName::Case, 55)
            ]
        );
        assert!(caps.iter().any(|c| matches!(
            c,
            Capability::NoiseControl {
                mode: NoiseMode::Ambient,
                ambient_level: 2,
                ..
            }
        )));
        assert!(caps.iter().any(|c| matches!(
            c,
            Capability::Equaliser {
                current: EqPreset::Soft,
                ..
            }
        )));
        assert!(caps.contains(&Capability::WearPause { on: true }));
        // Now a set goes out as one frame, and its value is kept.
        let off = SetValue::NoiseMode(NoiseMode::Off);
        assert_eq!(state.frame(&off), Ok(set::noise(status::NoiseMode::Off)));
        state.sent(&off);
        assert!(state.capabilities().iter().any(|c| matches!(
            c,
            Capability::NoiseControl {
                mode: NoiseMode::Off,
                ..
            }
        )));
    }
}
