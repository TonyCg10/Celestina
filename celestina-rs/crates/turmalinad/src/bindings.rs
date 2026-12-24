//! Control events of one HID++ node turned into actions: a recogniser per
//! held gesture control, keys and buttons held while their control is held,
//! other plain bindings fired on press, a second quick press as its own
//! action, and the thumb wheel as horizontal scroll or as a repeated action.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use turmalina_core::{Action, Capability, Device, DeviceId, Direction, Gestures, Recogniser};
use turmalina_hidpp::controls::ControlEvent;

use crate::act::input::NOTCH;
use crate::act::{Actor, Local};
use crate::logitech::device::THUMB_SPEED_DEFAULT;
use crate::logitech::receiver::Sink;

/// Thumb-wheel units per fired action when it is bound to one.
const THUMB_STEP: i32 = 15;
/// Hi-res units per thumb-wheel unit at the default speed (50). Untuned:
/// about one notch per 15 units; the hardware check confirms it.
const THUMB_HI_RES: i32 = NOTCH / THUMB_STEP;
/// Recognisers assume this resolution until the device reports its own.
const DPI_FALLBACK: u16 = 1000;
/// From releasing a first press to the second press of a double press.
pub(crate) const DOUBLE_PRESS_WINDOW: Duration = Duration::from_millis(300);

pub(crate) struct Bindings {
    actor: Arc<Actor>,
    held: BTreeMap<DeviceId, BTreeSet<u16>>,
    gestures: BTreeMap<(DeviceId, u16), (Recogniser, Gestures)>,
    /// Codes pressed for a held control, released when it is let go.
    down: BTreeMap<(DeviceId, u16), Vec<u16>>,
    /// Controls with a double press whose current press is a first one.
    first: BTreeSet<(DeviceId, u16)>,
    /// When such a first press was released: a press before the window
    /// ends is the second.
    released: BTreeMap<(DeviceId, u16), Instant>,
    thumb: BTreeMap<DeviceId, i32>,
}

impl Bindings {
    pub(crate) fn new(actor: Arc<Actor>) -> Bindings {
        Bindings {
            actor,
            held: BTreeMap::new(),
            gestures: BTreeMap::new(),
            down: BTreeMap::new(),
            first: BTreeSet::new(),
            released: BTreeMap::new(),
            thumb: BTreeMap::new(),
        }
    }
}

fn binding(device: &Device, cid: u16) -> Action {
    device
        .capabilities
        .iter()
        .find_map(|c| match c {
            Capability::Controls { controls } => controls
                .iter()
                .find(|c| c.id.0 == cid)
                .map(|c| c.binding.clone()),
            _ => None,
        })
        .unwrap_or(Action::Default)
}

fn dpi(device: &Device) -> u16 {
    device
        .capabilities
        .iter()
        .find_map(|c| match c {
            Capability::PointerSpeed { value, .. } => Some(*value),
            _ => None,
        })
        .unwrap_or(DPI_FALLBACK)
}

impl Bindings {
    /// [`Sink::control`] at the instant `at`.
    pub(crate) fn control_at(
        &mut self,
        device: &Device,
        event: ControlEvent,
        at: Instant,
    ) -> Option<Local> {
        let id = &device.id;
        let mut local = None;
        let mut fire = |actor: &Actor, action: Action| {
            if let Some(l) = actor.run(&action) {
                local.get_or_insert(l);
            }
        };
        match event {
            ControlEvent::Pressed(cids) => {
                let now: BTreeSet<u16> = cids.into_iter().collect();
                let before = self
                    .held
                    .insert(id.clone(), now.clone())
                    .unwrap_or_default();
                for cid in now.difference(&before) {
                    match binding(device, *cid) {
                        Action::Gestures(g) => {
                            let mut r = Recogniser::new(dpi(device));
                            r.press();
                            self.gestures.insert((id.clone(), *cid), (r, g));
                        }
                        Action::Default => {}
                        other => {
                            let key = (id.clone(), *cid);
                            if let Some(double) = other.double() {
                                let second = self
                                    .released
                                    .remove(&key)
                                    .is_some_and(|t| at.duration_since(t) <= DOUBLE_PRESS_WINDOW);
                                if second {
                                    fire(&self.actor, double.clone().into());
                                    continue;
                                }
                                self.first.insert(key.clone());
                            }
                            let single = other.single();
                            match Actor::held_codes(&single) {
                                Some(codes) => {
                                    self.actor.press(&codes);
                                    self.down.insert(key, codes);
                                }
                                None => fire(&self.actor, single),
                            }
                        }
                    }
                }
                for cid in before.difference(&now) {
                    if self.first.remove(&(id.clone(), *cid)) {
                        self.released.insert((id.clone(), *cid), at);
                    }
                    if let Some(codes) = self.down.remove(&(id.clone(), *cid)) {
                        self.actor.release(&codes);
                    }
                    if let Some((mut r, g)) = self.gestures.remove(&(id.clone(), *cid)) {
                        if r.release().is_some() {
                            fire(&self.actor, g.press.into());
                        }
                    }
                }
            }
            ControlEvent::RawXy(dx, dy) => {
                for ((owner, _), (r, g)) in &mut self.gestures {
                    if owner != id {
                        continue;
                    }
                    if let Some(direction) = r.motion(dx, dy) {
                        let action = match direction {
                            Direction::Up => g.up.clone(),
                            Direction::Down => g.down.clone(),
                            Direction::Left => g.left.clone(),
                            Direction::Right => g.right.clone(),
                        };
                        fire(&self.actor, action.into());
                    }
                }
            }
        }
        local
    }
}

impl Sink for Bindings {
    fn control(&mut self, device: &Device, event: ControlEvent) -> Option<Local> {
        self.control_at(device, event, Instant::now())
    }

    fn thumb(&mut self, device: &Device, rotation: i16) -> Option<Local> {
        let (action, speed) = device.capabilities.iter().find_map(|c| match c {
            Capability::ThumbWheel { action, speed, .. } => Some((action.clone(), *speed)),
            _ => None,
        })?;
        let rotation = i32::from(rotation);
        if action == Action::Default {
            let hi_res =
                rotation * THUMB_HI_RES * i32::from(speed) / i32::from(THUMB_SPEED_DEFAULT);
            if hi_res != 0 {
                self.actor.hscroll(hi_res);
            }
            return None;
        }
        let total = self.thumb.entry(device.id.clone()).or_default();
        *total += rotation.abs();
        let mut local = None;
        while *total >= THUMB_STEP {
            *total -= THUMB_STEP;
            if let Some(l) = self.actor.run(&action) {
                local.get_or_insert(l);
            }
        }
        local
    }

    fn let_go(&mut self, device: &DeviceId) {
        let keys: Vec<(DeviceId, u16)> = self
            .down
            .keys()
            .filter(|(owner, _)| owner == device)
            .cloned()
            .collect();
        for key in keys {
            if let Some(codes) = self.down.remove(&key) {
                self.actor.release(&codes);
            }
        }
        self.gestures.retain(|(owner, _), _| owner != device);
        self.first.retain(|(owner, _)| owner != device);
        self.released.retain(|(owner, _), _| owner != device);
        self.held.remove(device);
        self.thumb.remove(device);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::act::tests::recording;
    use crate::lock::LockOk;
    use std::time::Duration;
    use turmalina_core::{
        Chord, Connection, Control, ControlId, KeyName, Kind, MouseButton, NiriAction, PlainAction,
    };

    const GESTURE: u16 = 0x00c3;

    fn mouse() -> Device {
        let mut d = Device::new(
            DeviceId::logitech(0xb034, 1),
            "MX Master 3S",
            Kind::Mouse,
            Connection::receiver("Bolt"),
        );
        let gestures = Gestures {
            press: PlainAction::MouseButton(MouseButton::Middle),
            up: PlainAction::Niri(NiriAction::FocusWorkspaceUp),
            down: PlainAction::Niri(NiriAction::FocusWorkspaceDown),
            left: PlainAction::Niri(NiriAction::FocusColumnLeft),
            right: PlainAction::Niri(NiriAction::FocusColumnRight),
        };
        d.capabilities = vec![
            Capability::PointerSpeed {
                min: 200,
                max: 8000,
                step: 50,
                value: 1000,
            },
            Capability::Controls {
                controls: vec![Control {
                    id: ControlId(GESTURE),
                    name: None,
                    gestures: true,
                    binding: Action::Gestures(gestures),
                }],
            },
        ];
        d
    }

    #[test]
    fn a_chord_stays_down_while_its_control_is_held() {
        const FORWARD: u16 = 0x0056;
        let (actor, keys, _) = recording();
        let mut b = Bindings::new(Arc::new(actor));
        let mut d = mouse();
        let chord = Chord::new(vec![KeyName::SuperLeft]).unwrap_or_else(|e| panic!("{e}"));
        if let Some(Capability::Controls { controls }) = d.capabilities.get_mut(1) {
            controls.push(Control {
                id: ControlId(FORWARD),
                name: None,
                gestures: false,
                binding: Action::Keys(chord),
            });
        }
        let sup = KeyName::SuperLeft.code();
        b.control(&d, ControlEvent::Pressed(vec![FORWARD]));
        b.control(&d, ControlEvent::RawXy(40, 0));
        assert_eq!(*keys.0.lock_ok(), vec![(sup, 1)], "still held while moving");
        b.control(&d, ControlEvent::Pressed(Vec::new()));
        assert_eq!(*keys.0.lock_ok(), vec![(sup, 1), (sup, 0)]);
        // Going offline mid-hold lets the key go too.
        b.control(&d, ControlEvent::Pressed(vec![FORWARD]));
        b.let_go(&d.id);
        assert_eq!(keys.0.lock_ok().last(), Some(&(sup, 0)));
        b.control(&d, ControlEvent::Pressed(Vec::new()));
        assert_eq!(keys.0.lock_ok().len(), 4, "released once");
    }

    #[test]
    fn a_quick_second_press_runs_the_double_action() {
        const THUMB: u16 = 0x00c3;
        let (actor, keys, niri) = recording();
        let mut b = Bindings::new(Arc::new(actor));
        let mut d = mouse();
        let chord = Chord::new(vec![KeyName::SuperLeft]).unwrap_or_else(|e| panic!("{e}"));
        let binding = Action::Keys(chord)
            .with_double(PlainAction::Niri(NiriAction::ToggleOverview))
            .unwrap_or_else(|| panic!("a chord carries a double press"));
        if let Some(Capability::Controls { controls }) = d.capabilities.get_mut(1) {
            controls[0] = Control {
                id: ControlId(THUMB),
                name: None,
                gestures: true,
                binding,
            };
        }
        let sup = KeyName::SuperLeft.code();
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        b.control_at(&d, ControlEvent::Pressed(vec![THUMB]), at(0));
        b.control_at(&d, ControlEvent::Pressed(Vec::new()), at(80));
        assert_eq!(
            *keys.0.lock_ok(),
            vec![(sup, 1), (sup, 0)],
            "the first press is Super"
        );
        b.control_at(&d, ControlEvent::Pressed(vec![THUMB]), at(200));
        b.control_at(&d, ControlEvent::Pressed(Vec::new()), at(260));
        assert_eq!(*niri.0.lock_ok(), vec![NiriAction::ToggleOverview]);
        assert_eq!(keys.0.lock_ok().len(), 2, "the second press holds nothing");
        // A third press right after is a first press again; a late one too.
        b.control_at(&d, ControlEvent::Pressed(vec![THUMB]), at(300));
        b.control_at(&d, ControlEvent::Pressed(Vec::new()), at(340));
        assert_eq!(keys.0.lock_ok().len(), 4);
        b.control_at(&d, ControlEvent::Pressed(vec![THUMB]), at(1000));
        b.control_at(&d, ControlEvent::Pressed(Vec::new()), at(1040));
        assert_eq!(keys.0.lock_ok().len(), 6);
        assert_eq!(niri.0.lock_ok().len(), 1);
    }

    #[test]
    fn press_without_motion_runs_the_press_action() {
        let (actor, keys, niri) = recording();
        let mut b = Bindings::new(Arc::new(actor));
        let d = mouse();
        b.control(&d, ControlEvent::Pressed(vec![GESTURE]));
        b.control(&d, ControlEvent::RawXy(3, -2));
        b.control(&d, ControlEvent::Pressed(Vec::new()));
        let middle = MouseButton::Middle.code();
        assert_eq!(*keys.0.lock_ok(), vec![(middle, 1), (middle, 0)]);
        assert!(niri.0.lock_ok().is_empty());
    }

    #[test]
    fn motion_runs_one_direction_once() {
        let (actor, keys, niri) = recording();
        let mut b = Bindings::new(Arc::new(actor));
        let d = mouse();
        b.control(&d, ControlEvent::Pressed(vec![GESTURE]));
        for _ in 0..12 {
            b.control(&d, ControlEvent::RawXy(0, -30));
        }
        b.control(&d, ControlEvent::Pressed(Vec::new()));
        assert_eq!(*niri.0.lock_ok(), vec![NiriAction::FocusWorkspaceUp]);
        assert!(keys.0.lock_ok().is_empty(), "no press after a direction");
    }
}
