//! The DualSense driver (`054c:0ce6`, Edge `0df2`): light, player lights,
//! mic light, trigger resistance and a test rumble through output reports,
//! never while another program holds the node. Xbox mode reads the pad's evdev
//! node instead and does not depend on that rule.

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use turmalina_core::{
    Brightness, Capability, Connection, Device, DeviceId, Kind, Note, Resistance, Rgb, SetValue,
    XboxState,
};
use turmalina_dualsense::{busy, report, Level, Output};

use crate::discover::bluez::BtDevice;
use crate::discover::hidraw::{Bus, Node};
use crate::discover::power::Owner;
use crate::driver::{Driver, Found, NOT_HERE};
use crate::generic;
use crate::log::log;
use crate::registry::{Command, Handle, Registry, Request};
use crate::store::Store;
use crate::xbox::Hub;

const VENDOR: u16 = 0x054c;
const PRODUCTS: [u16; 2] = [0x0ce6, 0x0df2];
const RUMBLE: Duration = Duration::from_millis(400);
const TURN: Duration = Duration::from_millis(200);
const BUSY: &str = "another program is using the gamepad";

/// Shown until a value is stored: the console's blue, player 1.
const LIGHT_DEFAULT: Rgb = Rgb { r: 0, g: 0, b: 255 };
const VIBRATION_DEFAULT: u8 = 100;

fn is_pad(node: &Node) -> bool {
    node.vendor == VENDOR && PRODUCTS.contains(&node.product)
}

struct Pad {
    id: DeviceId,
    /// The HID device behind the path: a new one under an old name is another pad.
    hid: String,
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl Drop for Pad {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub(crate) struct Gamepad {
    registry: Registry,
    store: Arc<Store>,
    proc_root: PathBuf,
    pads: BTreeMap<PathBuf, Pad>,
    /// Outside `Pad`, so Xbox mode outlives a disconnection.
    xbox: Arc<Hub>,
}

impl Gamepad {
    pub(crate) fn new(
        registry: Registry,
        store: Arc<Store>,
        proc_root: PathBuf,
        xbox: Arc<Hub>,
    ) -> Gamepad {
        Gamepad {
            registry,
            store,
            proc_root,
            pads: BTreeMap::new(),
            xbox,
        }
    }
}

/// One pad's output side; the device thread owns it.
pub(crate) struct Writer {
    pub(crate) node: PathBuf,
    pub(crate) id: DeviceId,
    pub(crate) bluetooth: bool,
    pub(crate) seq: u8,
    pub(crate) proc_root: PathBuf,
    pub(crate) registry: Registry,
    pub(crate) store: Arc<Store>,
    pub(crate) xbox: Arc<Hub>,
}

impl Writer {
    fn busy(&self) -> bool {
        !busy::holders(&self.proc_root, &self.node, std::process::id()).is_empty()
    }

    fn send(&mut self, out: &Output) -> Result<(), String> {
        let bytes: Vec<u8> = if self.bluetooth {
            self.seq = self.seq.wrapping_add(1);
            report::bluetooth(out, self.seq).to_vec()
        } else {
            report::usb(out).to_vec()
        };
        OpenOptions::new()
            .append(true)
            .open(&self.node)
            .and_then(|mut f| f.write_all(&bytes))
            .map_err(|e| format!("{}: {e}", self.node.display()))
    }

    fn note(&self, busy: bool) {
        self.registry.update(&self.id, |d| {
            d.note = busy.then_some(Note::BusyElsewhere);
        });
    }

    /// Writes one value; refused while another program holds the node.
    pub(crate) fn set(&mut self, value: &SetValue) -> Result<(), String> {
        // Not an output report: another holder of the node does not matter.
        if let SetValue::XboxMode(on) = value {
            // While leased the value is only stored; it applies on release.
            if self.xbox.leased(&self.id) {
                return Ok(());
            }
            return self.xbox.set(&self.id, *on, &self.node);
        }
        let busy = self.busy();
        self.note(busy);
        if busy {
            return Err(BUSY.to_owned());
        }
        let mut out = Output::default();
        if !fill(&mut out, value) {
            return Err(NOT_HERE.to_owned());
        }
        // The strength is the daemon's: it only shapes the test rumble.
        if !matches!(value, SetValue::Vibration(_)) {
            self.send(&out)?;
        }
        self.registry.update(&self.id, |d| {
            for c in &mut d.capabilities {
                c.apply(value);
            }
        });
        Ok(())
    }

    /// The stored values, in one report, unless the node is held.
    pub(crate) fn reapply(&mut self) {
        let busy = self.busy();
        self.note(busy);
        if busy {
            return;
        }
        let values = self
            .store
            .read(|s| s.devices.get(&self.id).map(|d| d.values.clone()))
            .unwrap_or_default();
        let mut out = Output::default();
        for value in &values {
            fill(&mut out, value);
        }
        if out != Output::default() {
            if let Err(e) = self.send(&out) {
                log("gamepad", &e);
            }
        }
    }

    fn rumble(&mut self) -> Result<(), String> {
        let strength = self
            .registry
            .device(&self.id)
            .and_then(|d| {
                d.capabilities.iter().find_map(|c| match c {
                    Capability::Vibration { strength } => Some(*strength),
                    _ => None,
                })
            })
            .unwrap_or(VIBRATION_DEFAULT);
        if self.busy() {
            self.note(true);
            return Err(BUSY.to_owned());
        }
        self.send(&Output {
            rumble: Some(strength),
            ..Output::default()
        })?;
        thread::sleep(RUMBLE);
        self.send(&Output {
            rumble: Some(0),
            ..Output::default()
        })
    }

    fn command(&mut self, command: Command) -> Result<(), String> {
        match command {
            Command::Set(value) => self.set(&value),
            Command::Recheck => {
                self.reapply();
                self.xbox.retry(&self.id);
                Ok(())
            }
            Command::TestVibration => self.rumble(),
            Command::Find(_) => Err(NOT_HERE.to_owned()),
            Command::XboxLease => {
                let stored = xbox_stored(&self.store, &self.id);
                let on = self.xbox.effective(&self.id, stored);
                self.xbox.set(&self.id, on, &self.node)
            }
        }
    }
}

/// Whether the stored settings ask `id` for Xbox mode.
pub(crate) fn xbox_stored(store: &Store, id: &DeviceId) -> bool {
    store.read(|s| {
        s.devices
            .get(id)
            .is_some_and(|d| d.values.contains(&SetValue::XboxMode(true)))
    })
}

/// Puts a pad's value into a report; false for values a pad does not take.
fn fill(out: &mut Output, value: &SetValue) -> bool {
    match value {
        SetValue::LightColour(c) => {
            out.light = Some(turmalina_dualsense::Rgb {
                r: c.r,
                g: c.g,
                b: c.b,
            });
        }
        SetValue::LightBrightness(b) => {
            out.brightness = Some(match b {
                Brightness::Bright => Level::High,
                Brightness::Medium => Level::Medium,
                Brightness::Dim => Level::Low,
            });
        }
        SetValue::PlayerNumber(n) => out.player = Some(*n),
        SetValue::MicLight(on) => out.mic_light = Some(*on),
        SetValue::TriggerResistance(r) => {
            out.triggers = Some(match r {
                Resistance::None => turmalina_dualsense::Resistance::None,
                Resistance::Soft => turmalina_dualsense::Resistance::Soft,
                Resistance::Medium => turmalina_dualsense::Resistance::Medium,
                Resistance::Strong => turmalina_dualsense::Resistance::Strong,
            });
        }
        SetValue::Vibration(_) => {}
        _ => return false,
    }
    true
}

/// The pad's row: what the window shows, from the stored values.
fn row(node: &Node, found: &Found, values: &[SetValue]) -> Device {
    let id = DeviceId::usb(node.vendor, node.product, node.uniq.as_deref());
    let connection = match node.bus {
        Bus::Bluetooth => Connection::Bluetooth,
        _ => Connection::Usb,
    };
    let name = if node.product == PRODUCTS[1] {
        "DualSense Edge"
    } else {
        "DualSense"
    };
    let mut d = Device::new(id, name, Kind::Gamepad, connection);
    let supply = found.supplies.iter().find(|s| {
        s.owner == Owner::Hid(node.hid.clone())
            || node
                .uniq
                .as_ref()
                .is_some_and(|u| s.owner == Owner::Address(u.to_ascii_lowercase()))
    });
    if let Some(s) = supply {
        d.capabilities.push(generic::battery(s.percent, s.charging));
    }
    d.capabilities.extend([
        Capability::Light {
            rgb: LIGHT_DEFAULT,
            brightness: Brightness::Bright,
        },
        Capability::PlayerNumber { value: 1 },
        Capability::MicLight { on: false },
        Capability::TriggerResistance {
            preset: Resistance::None,
        },
        Capability::Vibration {
            strength: VIBRATION_DEFAULT,
        },
        Capability::XboxMode {
            state: XboxState::Off,
        },
    ]);
    for value in values {
        for c in &mut d.capabilities {
            c.apply(value);
        }
    }
    d
}

fn serve(mut writer: Writer, requests: Receiver<Request>, stop: &AtomicBool) {
    while !stop.load(Ordering::Relaxed) {
        match requests.recv_timeout(TURN) {
            Ok(request) => {
                let result = writer.command(request.command);
                if let Some(reply) = request.reply {
                    let _ = reply.try_send(result);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

impl Driver for Gamepad {
    fn claims_node(&self, node: &Node) -> bool {
        is_pad(node)
    }

    fn claims_bluetooth(&self, device: &BtDevice) -> bool {
        device.modalias.as_deref().is_some_and(|m| {
            PRODUCTS
                .iter()
                .any(|p| m.to_ascii_lowercase().contains(&format!("v054cp{p:04x}")))
        })
    }

    fn update(&mut self, found: &Found) {
        let present: Vec<&Node> = found.nodes.iter().filter(|n| is_pad(n)).collect();
        let gone: Vec<PathBuf> = self
            .pads
            .iter()
            .filter(|(path, pad)| !present.iter().any(|n| &n.path == *path && n.hid == pad.hid))
            .map(|(path, _)| path.clone())
            .collect();
        for path in gone {
            if let Some(pad) = self.pads.remove(&path) {
                self.xbox.unplugged(&pad.id);
                self.registry.update(&pad.id, |d| d.connected = false);
            }
        }
        for node in present {
            let values = |id: &DeviceId| {
                self.store
                    .read(|s| s.devices.get(id).map(|d| d.values.clone()))
                    .unwrap_or_default()
            };
            let probe = DeviceId::usb(node.vendor, node.product, node.uniq.as_deref());
            let device = row(node, found, &values(&probe));
            if let Some(pad) = self.pads.get(&node.path) {
                // The same pad over another node left: this one takes over.
                if self.xbox.waits_for(&pad.id) {
                    if let Err(e) = self.xbox.set(&pad.id, true, &node.path) {
                        log("xbox", &e);
                    }
                }
                // Battery from the last scan; the rest is the thread's.
                let battery = device.capabilities.first().cloned();
                self.registry.update(&pad.id, |d| {
                    d.connected = true;
                    if let (Some(fresh @ Capability::Battery { .. }), Some(c)) = (
                        battery.clone(),
                        d.capability_mut(|c| matches!(c, Capability::Battery { .. })),
                    ) {
                        *c = fresh;
                    }
                });
                continue;
            }
            let (handle, requests) = Handle::new();
            let id = device.id.clone();
            self.registry.upsert(device, Some(handle));
            // Asked after the handle is in place, so a release reaches it.
            let wanted = self.xbox.effective(&id, xbox_stored(&self.store, &id));
            // The row carries the stored wish; the hub publishes what happens.
            if let Err(e) = self.xbox.set(&id, wanted, &node.path) {
                log("xbox", &e);
            }
            let mut writer = Writer {
                node: node.path.clone(),
                id: id.clone(),
                bluetooth: node.bus == Bus::Bluetooth,
                seq: 0,
                proc_root: self.proc_root.clone(),
                registry: self.registry.clone(),
                store: Arc::clone(&self.store),
                xbox: Arc::clone(&self.xbox),
            };
            writer.reapply();
            let stop = Arc::new(AtomicBool::new(false));
            let flag = Arc::clone(&stop);
            let join = thread::Builder::new()
                .name("turmalina-gamepad".into())
                .spawn(move || serve(writer, requests, &flag))
                .map_err(|e| log("gamepad", &format!("no device thread: {e}")))
                .ok();
            let hid = node.hid.clone();
            self.pads.insert(
                node.path.clone(),
                Pad {
                    id,
                    hid,
                    stop,
                    join,
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::Backend;
    use crate::daemon::Daemon;
    use crate::discover::hidraw::tests::Tree;
    use crate::focus::{Focus, Profiles};
    use crate::logitech::solaar::tests::proc_holding;
    use crate::registry::Changed;
    use std::path::Path;

    fn pad(tree: &Tree) -> Node {
        let path = tree.0.join("hidraw5");
        let _ = std::fs::write(&path, b"");
        Node {
            path,
            vendor: VENDOR,
            product: 0x0ce6,
            name: "Sony Interactive Entertainment DualSense Wireless Controller".into(),
            uniq: None,
            descriptor_has_report_11: false,
            bus: Bus::Usb,
            removable: Some("removable".into()),
            hid: "0003:054C:0CE6.0009".into(),
        }
    }

    fn hub(registry: &Registry, tree: &Tree) -> Arc<Hub> {
        Arc::new(Hub::new(
            registry.clone(),
            Arc::new(crate::xbox::tests::Fake::default()),
            tree.0.join("sys"),
            tree.0.join("proc"),
        ))
    }

    fn xbox_state(registry: &Registry, id: &DeviceId) -> Option<XboxState> {
        registry.device(id).and_then(|d| {
            d.capabilities.iter().find_map(|c| match c {
                Capability::XboxMode { state } => Some(*state),
                _ => None,
            })
        })
    }

    #[test]
    fn xbox_mode_sets_while_the_node_is_held() {
        let tree = Tree::new("pad-xbox-busy");
        let node = pad(&tree);
        let proc_root = proc_holding(&tree.0, 4300, "steam", &node.path);
        let registry = Registry::new(Changed::spawn(None));
        let id = DeviceId::usb(VENDOR, 0x0ce6, None);
        let mut writer = Writer {
            node: node.path.clone(),
            id: id.clone(),
            bluetooth: false,
            seq: 0,
            proc_root,
            registry: registry.clone(),
            store: Arc::new(Store::load(&tree.0.join("devices.toml"))),
            xbox: hub(&registry, &tree),
        };
        registry.upsert(row(&node, &Found::default(), &[]), None);
        assert_eq!(writer.set(&SetValue::XboxMode(true)), Ok(()));
        assert_eq!(xbox_state(&registry, &id), Some(XboxState::On));
        assert_eq!(writer.set(&SetValue::XboxMode(false)), Ok(()));
        assert_eq!(xbox_state(&registry, &id), Some(XboxState::Off));
        assert!(written(&node.path).is_empty());
    }

    #[test]
    fn stored_mode_waits_for_a_pad() {
        let tree = Tree::new("pad-xbox-stored");
        let first = pad(&tree);
        let second = Node {
            path: tree.0.join("hidraw6"),
            product: 0x0df2,
            ..first.clone()
        };
        let _ = std::fs::write(&second.path, b"");
        let registry = Registry::new(Changed::spawn(None));
        let store = Arc::new(Store::load(&tree.0.join("devices.toml")));
        let ids = [0x0ce6, 0x0df2].map(|p| DeviceId::usb(VENDOR, p, None));
        store
            .edit(|s| {
                for id in &ids {
                    let d = s.devices.entry(id.clone()).or_default();
                    d.store(SetValue::XboxMode(true));
                }
            })
            .unwrap_or_else(|e| panic!("{e}"));
        let xbox = hub(&registry, &tree);
        let mut driver = Gamepad::new(
            registry.clone(),
            store,
            tree.0.join("proc"),
            Arc::clone(&xbox),
        );
        driver.update(&Found::default());
        assert_eq!(xbox.owner(), None);
        driver.update(&Found {
            nodes: vec![first, second.clone()],
            ..Found::default()
        });
        assert_eq!(xbox.owner(), Some(ids[0].clone()));
        assert_eq!(xbox_state(&registry, &ids[1]), Some(XboxState::Off));
        // The virtual pad stays while the pad is away.
        driver.update(&Found::default());
        assert_eq!(xbox.owner(), Some(ids[0].clone()));
        // An absent owner gives way to a pad that is here.
        driver.update(&Found {
            nodes: vec![second],
            ..Found::default()
        });
        assert_eq!(xbox.owner(), Some(ids[1].clone()));
        assert_eq!(xbox_state(&registry, &ids[0]), Some(XboxState::Off));
    }

    #[test]
    fn one_pad_on_two_nodes_keeps_the_mode_when_one_leaves() {
        let tree = Tree::new("pad-xbox-two-nodes");
        let first = pad(&tree);
        let again = Node {
            path: tree.0.join("hidraw6"),
            ..first.clone()
        };
        let _ = std::fs::write(&again.path, b"");
        let registry = Registry::new(Changed::spawn(None));
        let store = Arc::new(Store::load(&tree.0.join("devices.toml")));
        let id = DeviceId::usb(VENDOR, 0x0ce6, None);
        store
            .edit(|s| {
                let d = s.devices.entry(id.clone()).or_default();
                d.store(SetValue::XboxMode(true));
            })
            .unwrap_or_else(|e| panic!("{e}"));
        let xbox = hub(&registry, &tree);
        let mut driver = Gamepad::new(
            registry.clone(),
            store,
            tree.0.join("proc"),
            Arc::clone(&xbox),
        );
        for nodes in [vec![first.clone()], vec![first.clone(), again], vec![first]] {
            driver.update(&Found {
                nodes,
                ..Found::default()
            });
        }
        assert_eq!(xbox.owner(), Some(id.clone()));
        assert!(!xbox.waits_for(&id));
    }

    #[test]
    fn a_lease_wins_until_it_is_released_or_its_holder_leaves() {
        let tree = Tree::new("pad-xbox-lease");
        let node = pad(&tree);
        let registry = Registry::new(Changed::spawn(None));
        let store = Arc::new(Store::load(&tree.0.join("devices.toml")));
        let xbox = hub(&registry, &tree);
        let mut driver = Gamepad::new(
            registry.clone(),
            Arc::clone(&store),
            tree.0.join("proc"),
            Arc::clone(&xbox),
        );
        let again = node.clone();
        driver.update(&Found {
            nodes: vec![node],
            ..Found::default()
        });
        let daemon = Daemon {
            registry: registry.clone(),
            store: Arc::clone(&store),
            profiles: Arc::new(Profiles {
                registry: registry.clone(),
                store: Arc::clone(&store),
                focus: Focus::default(),
            }),
            xbox: Arc::clone(&xbox),
        };
        let id = DeviceId::usb(VENDOR, 0x0ce6, None);
        let state = || xbox_state(&registry, &id);
        assert_eq!(daemon.lease_xbox(&id, ":1.1", true), Ok(()));
        assert_eq!(state(), Some(XboxState::On));
        assert!(!xbox_stored(&store, &id), "a lease is never written");
        assert_eq!(daemon.lease_xbox(&id, ":1.2", false), Ok(()));
        assert_eq!(state(), Some(XboxState::Off));
        daemon.holder_gone(":1.2");
        assert_eq!(state(), Some(XboxState::On));
        // A value set by hand is stored and waits for the lease to end.
        assert_eq!(daemon.set(&id, SetValue::XboxMode(false)), Ok(()));
        assert_eq!(state(), Some(XboxState::On));
        daemon.release_xbox(&id, ":1.1");
        assert_eq!(state(), Some(XboxState::Off));
        // A pad that left still lets go of the virtual pad on release.
        assert_eq!(daemon.lease_xbox(&id, ":1.1", true), Ok(()));
        driver.update(&Found::default());
        assert_eq!(xbox.owner(), Some(id.clone()));
        daemon.release_xbox(&id, ":1.1");
        assert_eq!(xbox.owner(), None);
        assert_eq!(state(), Some(XboxState::Off));
        assert!(daemon.lease_xbox(&id, ":1.1", true).is_err());
        // A release that cannot reach the pad's thread still lets go.
        driver.update(&Found {
            nodes: vec![again],
            ..Found::default()
        });
        assert_eq!(daemon.lease_xbox(&id, ":1.1", true), Ok(()));
        let device = registry.device(&id).unwrap_or_else(|| panic!("no pad row"));
        registry.upsert(device, Some(Handle::new().0));
        daemon.release_xbox(&id, ":1.1");
        assert_eq!(xbox.owner(), None);
        assert_eq!(state(), Some(XboxState::Off));
    }

    fn written(path: &Path) -> Vec<u8> {
        std::fs::read(path).unwrap_or_default()
    }

    #[test]
    fn busy_gamepad_gets_no_report() {
        let tree = Tree::new("pad-busy");
        let node = pad(&tree);
        let proc_root = proc_holding(&tree.0, 4300, "steam", &node.path);
        let registry = Registry::new(Changed::spawn(None));
        let store = Arc::new(Store::load(&tree.0.join("devices.toml")));
        let mut writer = Writer {
            node: node.path.clone(),
            id: DeviceId::usb(VENDOR, 0x0ce6, None),
            bluetooth: false,
            seq: 0,
            proc_root,
            registry: registry.clone(),
            store,
            xbox: hub(&registry, &tree),
        };
        registry.upsert(row(&node, &Found::default(), &[]), None);
        let green = SetValue::LightColour(Rgb { r: 0, g: 255, b: 0 });
        assert_eq!(writer.set(&green), Err(BUSY.to_owned()));
        assert!(written(&node.path).is_empty());
        let shown = registry.device(&writer.id).map(|d| d.note);
        assert_eq!(shown, Some(Some(Note::BusyElsewhere)));
    }

    #[test]
    fn gamepad_settings_reapply_on_connect() {
        let tree = Tree::new("pad-reapply");
        let node = pad(&tree);
        let registry = Registry::new(Changed::spawn(None));
        let store = Arc::new(Store::load(&tree.0.join("devices.toml")));
        let id = DeviceId::usb(VENDOR, 0x0ce6, None);
        let green = Rgb { r: 0, g: 255, b: 0 };
        store
            .edit(|s| {
                let d = s.devices.entry(id.clone()).or_default();
                d.store(SetValue::LightColour(green));
                d.store(SetValue::PlayerNumber(2));
            })
            .unwrap_or_else(|e| panic!("{e}"));
        let mut driver = Gamepad::new(
            registry.clone(),
            store,
            tree.0.join("proc"),
            hub(&registry, &tree),
        );
        driver.update(&Found {
            nodes: vec![node.clone()],
            ..Found::default()
        });
        let expected = report::usb(&Output {
            light: Some(turmalina_dualsense::Rgb { r: 0, g: 255, b: 0 }),
            player: Some(2),
            ..Output::default()
        });
        assert_eq!(written(&node.path), expected.to_vec());
        let light = registry.device(&id).and_then(|d| {
            d.capabilities.iter().find_map(|c| match c {
                Capability::Light { rgb, .. } => Some(*rgb),
                _ => None,
            })
        });
        assert_eq!(light, Some(green));
    }
}
