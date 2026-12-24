//! The Logitech driver on the HID++ emulator: reconnection, Solaar, sets,
//! a silent slot and battery events. No real node is opened.

use std::sync::Arc;
use std::time::Duration;

use turmalina_core::{Action, Capability, ControlId, Device, DeviceId, Gestures, Note, SetValue};
use turmalina_hidpp::receiver::ReceiverKind;
use turmalina_hidpp::testing::{Emu, KEYBOARD, MOUSE};
use turmalina_hidpp::Link;

use super::receiver::{Context, Ignore, Session, Shape};
use super::solaar::tests::proc_holding;
use crate::discover::hidraw::tests::Tree;
use crate::registry::{Changed, Command, Registry};
use crate::store::Store;

const MOUSE_SLOT: u8 = 2;
const KEYBOARD_SLOT: u8 = 1;
const GESTURE_BUTTON: u16 = 0x00c3;
const SOLAAR_PID: u32 = 4242;

struct Rig {
    session: Session<Emu>,
    registry: Registry,
    store: Arc<Store>,
    tree: Tree,
}

/// `solaar`: a Solaar process holds the node.
fn rig(tag: &str, fixtures: &[&str], solaar: bool) -> Rig {
    let tree = Tree::new(tag);
    let registry = Registry::new(Changed::spawn(None));
    let store = Arc::new(Store::load(&tree.0.join("devices.toml")));
    let node = tree.0.join("hidraw0");
    let _ = std::fs::write(&node, b"");
    let proc_root = if solaar {
        proc_holding(&tree.0, SOLAAR_PID, "solaar", &node)
    } else {
        tree.0.join("proc")
    };
    let ctx = Context {
        registry: registry.clone(),
        store: Arc::clone(&store),
        proc_root,
        node,
        focus: crate::focus::Focus::default(),
        sink: Box::new(Ignore),
    };
    let session = Session::new(
        Link::new(Emu::new(fixtures)),
        Shape::Receiver(ReceiverKind::Bolt),
        ctx,
    );
    Rig {
        session,
        registry,
        store,
        tree,
    }
}

/// The receiver's connection notice; `up` false is the link going down.
fn notice(slot: u8, wpid: u16, up: bool) -> Vec<u8> {
    let [high, low] = wpid.to_be_bytes();
    vec![0x10, slot, 0x41, 0x04, if up { 0 } else { 0x40 }, low, high]
}

impl Rig {
    fn push(&mut self, report: Vec<u8>) {
        self.session
            .link_mut()
            .transport_mut()
            .inbox
            .push_back(report);
    }

    fn turns(&mut self, n: usize) {
        for _ in 0..n {
            let _ = self.session.step(Duration::ZERO);
        }
    }

    fn sent(&self) -> &[Vec<u8>] {
        &self.session.link().transport().sent
    }

    fn clear_sent(&mut self) {
        self.session.link_mut().transport_mut().sent.clear();
    }

    fn connect_mouse(&mut self) -> Device {
        self.session.start();
        self.push(notice(MOUSE_SLOT, 0xb034, true));
        self.turns(3);
        self.only("MX Master 3S")
    }

    fn only(&self, name: &str) -> Device {
        let found: Vec<Device> = self
            .registry
            .snapshot()
            .into_iter()
            .filter(|d| d.name == name)
            .collect();
        assert_eq!(found.len(), 1, "{name}: {:?}", self.registry.snapshot());
        found[0].clone()
    }

    fn store_gestures_and_speed(&self, id: &DeviceId) {
        self.store
            .edit(|s| {
                let d = s.devices.entry(id.clone()).or_default();
                d.base.bindings.insert(
                    ControlId(GESTURE_BUTTON),
                    Action::Gestures(Gestures::default()),
                );
                d.base.pointer_speed = Some(1600);
            })
            .unwrap_or_else(|e| panic!("store: {e}"));
    }
}

/// `setCidReporting` (reprog controls at index 9, fn 3) for the gesture button.
fn divert_of_gesture_button(report: &[u8]) -> Option<u8> {
    (report.len() == 20 && report[1] == MOUSE_SLOT && report[2] == 9 && report[3] >> 4 == 3)
        .then_some(())
        .filter(|_| u16::from_be_bytes([report[4], report[5]]) == GESTURE_BUTTON)
        .map(|_| report[6])
}

/// The DPI set (adjustable DPI at index 13, fn 3) and its value.
fn dpi_set(report: &[u8]) -> Option<u16> {
    (report.len() == 20 && report[1] == MOUSE_SLOT && report[2] == 13 && report[3] >> 4 == 3)
        .then(|| u16::from_be_bytes([report[5], report[6]]))
}

fn pointer_speed(device: &Device) -> Option<u16> {
    device.capabilities.iter().find_map(|c| match c {
        Capability::PointerSpeed { value, .. } => Some(*value),
        _ => None,
    })
}

#[test]
fn reconnect_reapplies_volatile_state() {
    let mut rig = rig("reconnect", &[MOUSE], false);
    let mouse = rig.connect_mouse();
    rig.store_gestures_and_speed(&mouse.id);
    rig.push(notice(MOUSE_SLOT, 0xb034, false));
    rig.turns(1);
    assert!(!rig.only("MX Master 3S").connected);
    rig.clear_sent();
    rig.push(notice(MOUSE_SLOT, 0xb034, true));
    rig.turns(2);
    let diverts: Vec<u8> = rig
        .sent()
        .iter()
        .filter_map(|r| divert_of_gesture_button(r))
        .collect();
    // Divert (0x01) and raw XY (0x10), each with its valid bit.
    assert_eq!(diverts, vec![0x33]);
    assert_eq!(
        rig.sent()
            .iter()
            .filter_map(|r| dpi_set(r))
            .collect::<Vec<_>>(),
        vec![1600]
    );
    let mouse = rig.only("MX Master 3S");
    assert!(mouse.connected);
    assert_eq!(pointer_speed(&mouse), Some(1600));
}

#[test]
fn a_stop_gives_the_diverted_controls_back() {
    let mut rig = rig("release", &[MOUSE], false);
    let mouse = rig.connect_mouse();
    rig.store_gestures_and_speed(&mouse.id);
    rig.push(notice(MOUSE_SLOT, 0xb034, false));
    rig.turns(1);
    rig.push(notice(MOUSE_SLOT, 0xb034, true));
    rig.turns(2);
    rig.clear_sent();
    rig.session.release();
    let diverts: Vec<u8> = rig
        .sent()
        .iter()
        .filter_map(|r| divert_of_gesture_button(r))
        .collect();
    // Divert and raw XY off, each with its valid bit.
    assert_eq!(diverts, vec![0x22]);
}

#[test]
fn solaar_holding_the_node_blocks_diverts() {
    let id = rig("solaar-probe", &[MOUSE], false).connect_mouse().id;
    let mut rig = rig("solaar", &[MOUSE], true);
    rig.store_gestures_and_speed(&id);
    let mouse = rig.connect_mouse();
    assert_eq!(mouse.note, Some(Note::SolaarHoldsIt));
    assert!(rig
        .sent()
        .iter()
        .all(|r| divert_of_gesture_button(r).is_none()));
    // Solaar quits; a recheck diverts.
    let _ = std::fs::remove_dir_all(rig.tree.0.join("proc").join(SOLAAR_PID.to_string()));
    let handle = rig
        .registry
        .handle(&mouse.id)
        .unwrap_or_else(|| panic!("no handle"));
    handle.notify(Command::Recheck);
    rig.turns(1);
    assert_eq!(
        rig.sent()
            .iter()
            .filter_map(|r| divert_of_gesture_button(r))
            .collect::<Vec<_>>(),
        vec![0x33]
    );
    assert_eq!(rig.only("MX Master 3S").note, None);
}

#[test]
fn set_reads_back() {
    let mut rig = rig("set", &[MOUSE], false);
    let mouse = rig.connect_mouse();
    assert_eq!(pointer_speed(&mouse), Some(800));
    let handle = rig
        .registry
        .handle(&mouse.id)
        .unwrap_or_else(|| panic!("no handle"));
    let caller =
        std::thread::spawn(move || handle.call(Command::Set(SetValue::PointerSpeed(1600))));
    while !caller.is_finished() {
        rig.turns(1);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(caller.join().ok(), Some(Ok(())));
    assert_eq!(pointer_speed(&rig.only("MX Master 3S")), Some(1600));
}

#[test]
fn a_silent_slot_does_not_block_another() {
    let mut rig = rig("silent", &[MOUSE, KEYBOARD], false);
    rig.session
        .link_mut()
        .transport_mut()
        .silent_slots
        .push(MOUSE_SLOT);
    rig.session.start();
    rig.push(notice(MOUSE_SLOT, 0xb034, true));
    rig.push(notice(KEYBOARD_SLOT, 0xb378, true));
    rig.turns(4);
    let names: Vec<String> = rig
        .registry
        .snapshot()
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert_eq!(names, vec!["MX Keys S".to_owned()]);
}

#[test]
fn battery_event_updates_the_registry() {
    let mut rig = rig("battery", &[MOUSE], false);
    rig.connect_mouse();
    // Unified battery (index 8) event 0: 50 %, discharging.
    let mut event = vec![0x11, MOUSE_SLOT, 8, 0x00, 50, 0x04, 0x00];
    event.resize(20, 0);
    rig.push(event);
    rig.turns(1);
    let cells = rig
        .only("MX Master 3S")
        .capabilities
        .into_iter()
        .find_map(|c| match c {
            Capability::Battery { cells } => Some(cells),
            _ => None,
        })
        .unwrap_or_default();
    assert_eq!(
        cells.iter().map(|c| c.percent).collect::<Vec<_>>(),
        vec![50]
    );
}
