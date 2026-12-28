//! The thread-side state of one Logitech node: a receiver with up to six
//! slots, or a direct device on slot 0xFF. Brings slots up, re-applies the
//! stored state on every connection, serves commands and routes events.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::mpsc::Receiver as Queue;
use std::sync::Arc;
use std::time::Duration;

use turmalina_core::profile::{diff, Effective};
use turmalina_core::{Action, Capability, Connection, ControlId, Device, DeviceId, Note, SetValue};
use turmalina_hidpp::controls::{self, Control, ControlEvent};
use turmalina_hidpp::message::RECEIVER_SLOT;
use turmalina_hidpp::receiver::{Receiver, ReceiverEvent, ReceiverKind};
use turmalina_hidpp::{battery, device as identity, thumb_wheel, Event, FeatureTable, HidppError};
use turmalina_hidpp::{Link, Transport};

use super::device::{self, Feature, NOT_HERE};
use super::solaar;
use crate::act::Local;
use crate::focus::{self, Focus};
use crate::log::log;
use crate::registry::{Command, Handle, Registry, Request};
use crate::store::Store;

/// Control events go here (`bindings::Bindings` in the daemon); an action
/// only the driver can carry out comes back.
pub(crate) trait Sink: Send {
    fn control(&mut self, device: &Device, event: ControlEvent) -> Option<Local>;
    fn thumb(&mut self, device: &Device, rotation: i16) -> Option<Local>;
    /// The device went offline: whatever it held down is let go.
    fn let_go(&mut self, device: &DeviceId);
}

#[cfg(test)]
pub(crate) struct Ignore;

#[cfg(test)]
impl Sink for Ignore {
    fn control(&mut self, _: &Device, _: ControlEvent) -> Option<Local> {
        None
    }
    fn thumb(&mut self, _: &Device, _: i16) -> Option<Local> {
        None
    }
    fn let_go(&mut self, _: &DeviceId) {}
}

pub(crate) struct Context {
    pub(crate) registry: Registry,
    pub(crate) store: Arc<Store>,
    pub(crate) proc_root: PathBuf,
    pub(crate) node: PathBuf,
    pub(crate) focus: Focus,
    pub(crate) sink: Box<dyn Sink>,
}

/// What the node is: a receiver, or a device on its own (cable or Bluetooth)
/// with its USB product id as model.
pub(crate) enum Shape {
    Receiver(ReceiverKind),
    Direct {
        product: u16,
        connection: Connection,
    },
}

struct Slot {
    table: FeatureTable,
    controls: Vec<Control>,
    device: Device,
    requests: Queue<Request>,
}

pub(crate) struct Session<T: Transport> {
    link: Link<T>,
    shape: Shape,
    ctx: Context,
    solaar: bool,
    slots: BTreeMap<u8, Slot>,
}

impl<T: Transport> Session<T> {
    pub(crate) fn new(link: Link<T>, shape: Shape, ctx: Context) -> Session<T> {
        Session {
            link,
            shape,
            ctx,
            solaar: false,
            slots: BTreeMap::new(),
        }
    }

    #[cfg(test)]
    pub(crate) fn link(&self) -> &Link<T> {
        &self.link
    }

    #[cfg(test)]
    pub(crate) fn link_mut(&mut self) -> &mut Link<T> {
        &mut self.link
    }

    pub(crate) fn start(&mut self) {
        self.solaar = solaar::holds(&self.ctx.proc_root, &self.ctx.node);
        if self.solaar {
            log(
                "logitech",
                &format!("{}: Solaar holds it; nothing diverted", self.node()),
            );
        }
        match &self.shape {
            Shape::Receiver(kind) => {
                if let Err(e) = Receiver::new(*kind).request_slots(&mut self.link) {
                    log("logitech", &format!("{}: slot scan: {e}", self.node()));
                }
            }
            Shape::Direct { product, .. } => {
                let product = *product;
                self.bring_up(RECEIVER_SLOT, product);
            }
        }
    }

    /// One turn: an event if one comes within `wait`, then every queued command.
    /// Fails only when the transport is gone.
    pub(crate) fn step(&mut self, wait: Duration) -> Result<(), HidppError> {
        match self.link.next_event(wait) {
            Ok(Some(event)) => self.on_event(&event),
            Ok(None) => {}
            Err(e @ HidppError::Transport(_)) => return Err(e),
            Err(_) => {}
        }
        let mut pending = Vec::new();
        for (number, slot) in &self.slots {
            while let Ok(request) = slot.requests.try_recv() {
                pending.push((*number, request));
            }
        }
        for (number, request) in pending {
            let result = self.command(number, request.command);
            if let Some(reply) = request.reply {
                let _ = reply.try_send(result);
            }
        }
        Ok(())
    }

    /// The daemon stops while the node is still there: every diverted
    /// control and the thumb wheel go back to the device, so its buttons
    /// work without Turmalina.
    pub(crate) fn release(&mut self) {
        if self.solaar {
            return;
        }
        let numbers: Vec<u8> = self.slots.keys().copied().collect();
        for number in numbers {
            let Some(slot) = self.slots.get(&number) else {
                continue;
            };
            if !slot.device.connected {
                continue;
            }
            let id = slot.device.id.clone();
            let wanted = self.wanted(&id);
            for c in &slot.controls {
                let diverted = wanted
                    .bindings
                    .get(&ControlId(c.cid))
                    .is_some_and(|b| *b != Action::Default);
                if diverted {
                    if let Err(e) =
                        controls::divert(&mut self.link, number, &slot.table, c, false, false)
                    {
                        log("logitech", &format!("{id}: give back {:#06x}: {e}", c.cid));
                    }
                }
            }
            let has_thumb = slot
                .device
                .capabilities
                .iter()
                .any(|c| matches!(c, Capability::ThumbWheel { .. }));
            if has_thumb {
                let back = device::thumb_divert(
                    &mut self.link,
                    number,
                    &slot.table,
                    &Action::Default,
                    device::THUMB_SPEED_DEFAULT,
                );
                if let Err(e) = back {
                    log("logitech", &format!("{id}: give back the thumb wheel: {e}"));
                }
            }
        }
    }

    /// The node is gone: every device it carried stays listed, offline.
    pub(crate) fn close(&mut self) {
        for slot in self.slots.values_mut() {
            slot.device.connected = false;
            self.ctx.sink.let_go(&slot.device.id);
            let device = slot.device.clone();
            self.ctx
                .registry
                .update(&device.id, |d| *d = device.clone());
        }
    }

    fn node(&self) -> String {
        self.ctx.node.display().to_string()
    }

    fn on_event(&mut self, event: &Event) {
        if let Shape::Receiver(kind) = &self.shape {
            match Receiver::new(*kind).on_event(event) {
                Some(ReceiverEvent::SlotConnected { slot, wpid }) => {
                    self.bring_up(slot, wpid);
                    return;
                }
                Some(ReceiverEvent::SlotGone(slot)) => {
                    self.edit(slot, |d| d.connected = false);
                    return;
                }
                None => {}
            }
        }
        let number = event.slot();
        let Some(slot) = self.slots.get(&number) else {
            return;
        };
        if let Some(b) = battery::from_event(&slot.table, event) {
            let cells = b.cells();
            self.edit(number, |d| {
                match d.capability_mut(|c| matches!(c, Capability::Battery { .. })) {
                    Some(c) => *c = Capability::Battery { cells },
                    None => d.capabilities.insert(0, Capability::Battery { cells }),
                }
            });
        } else if let Some(e) = controls::event(&slot.table, event) {
            if let Some(local) = self.ctx.sink.control(&slot.device, e) {
                self.local(number, local);
            }
        } else if let Some(r) = thumb_wheel::event(&slot.table, event) {
            if let Some(local) = self.ctx.sink.thumb(&slot.device, r) {
                self.local(number, local);
            }
        }
    }

    /// A pointer-speed cycle or a wheel-mode toggle from a binding: the
    /// device changes, the profile does not.
    fn local(&mut self, number: u8, local: Local) {
        let Some(slot) = self.slots.get(&number) else {
            return;
        };
        let id = slot.device.id.clone();
        let result = match local {
            Local::PointerSpeedCycle => {
                let speed = slot.device.capabilities.iter().find_map(|c| match c {
                    Capability::PointerSpeed {
                        min, max, value, ..
                    } => Some(device::next_speed(*min, *max, *value)),
                    _ => None,
                });
                match speed {
                    Some(v) => device::write(
                        &mut self.link,
                        number,
                        &slot.table,
                        &SetValue::PointerSpeed(v),
                    )
                    .map(|()| Some(Feature::PointerSpeed)),
                    None => Ok(None),
                }
            }
            Local::WheelModeToggle => {
                device::toggle_ratchet(&mut self.link, number, &slot.table).map(|()| None)
            }
        };
        match result {
            Ok(Some(feature)) => self.refresh(number, feature),
            Ok(None) => {}
            Err(e) => log("logitech", &format!("{id}: {local:?}: {e}")),
        }
    }

    fn wanted(&self, id: &DeviceId) -> Effective {
        let app = self.ctx.focus.app();
        self.ctx.store.read(|s| {
            focus::effective(
                &s.devices.get(id).cloned().unwrap_or_default(),
                app.as_ref(),
            )
        })
    }

    /// Reads the device on `slot` and lists it; a slot that does not answer is
    /// skipped after one timeout, so the other slots go on.
    fn bring_up(&mut self, number: u8, model: u16) {
        let table = match FeatureTable::read(&mut self.link, number) {
            Ok(table) => table,
            Err(e) => {
                log(
                    "logitech",
                    &format!("{} slot {number}: no answer: {e}", self.node()),
                );
                return self.edit(number, |d| d.connected = false);
            }
        };
        let who = match identity::identify(&mut self.link, number, &table) {
            Ok(who) => who,
            Err(e) => {
                log(
                    "logitech",
                    &format!("{} slot {number}: unnamed: {e}", self.node()),
                );
                return;
            }
        };
        let unit = who.unit_id.map_or(0, u32::from_be_bytes);
        let id = DeviceId::logitech(u32::from(model), unit);
        let connection = match &self.shape {
            Shape::Receiver(ReceiverKind::Bolt) => Connection::receiver("Bolt"),
            Shape::Receiver(ReceiverKind::Unifying) => Connection::receiver("Unifying"),
            Shape::Direct { connection, .. } => connection.clone(),
        };
        let controls = device::bindable(&mut self.link, number, &table);
        // Bindings show what is wanted: reapply diverts them right after.
        let wanted = self.wanted(&id);
        let mut found = Device::new(id.clone(), &who.name, who.kind, connection);
        found.capabilities =
            device::capabilities(&mut self.link, number, &table, &controls, &wanted);
        let reused = self
            .slots
            .remove(&number)
            .filter(|old| old.device.id == id)
            .map(|old| old.requests);
        let requests = match reused {
            Some(requests) => {
                self.ctx.registry.update(&id, |d| *d = found.clone());
                requests
            }
            None => {
                let (handle, requests) = Handle::new();
                self.ctx.registry.upsert(found.clone(), Some(handle));
                requests
            }
        };
        self.slots.insert(
            number,
            Slot {
                table,
                controls,
                device: found,
                requests,
            },
        );
        self.reapply(number);
    }

    fn command(&mut self, number: u8, command: Command) -> Result<(), String> {
        if !self.slots.get(&number).is_some_and(|s| s.device.connected) {
            return Err("the device is offline".to_owned());
        }
        match command {
            Command::Set(value) => self.set(number, value),
            Command::Recheck => {
                self.recheck();
                Ok(())
            }
            Command::TestVibration | Command::Find(_) | Command::XboxLease => {
                Err(NOT_HERE.to_owned())
            }
        }
    }

    fn set(&mut self, number: u8, value: SetValue) -> Result<(), String> {
        if let SetValue::Binding { control, action } = &value {
            return self.bind(number, *control, action);
        }
        let feature = device::feature_of(&value).ok_or(NOT_HERE)?;
        let Some(slot) = self.slots.get(&number) else {
            return Err(NOT_HERE.to_owned());
        };
        if let SetValue::ThumbWheelAction(_) | SetValue::ThumbWheelSpeed(_) = value {
            return self.thumb(number, Some(&value));
        }
        device::write(&mut self.link, number, &slot.table, &value)
            .map_err(|e| format!("the device refused it: {e}"))?;
        if feature == Feature::Hosts {
            // The device leaves for the other host: nothing to read back.
            self.edit(number, |d| {
                if let Some(c) = d.capability_mut(|c| matches!(c, Capability::Hosts { .. })) {
                    c.apply(&value);
                }
            });
            return Ok(());
        }
        self.refresh(number, feature);
        Ok(())
    }

    /// The thumb wheel's action or speed (`None`: as the capability has
    /// them), kept in the capability, with the diversion that follows them.
    fn thumb(&mut self, number: u8, value: Option<&SetValue>) -> Result<(), String> {
        let Some(slot) = self.slots.get(&number) else {
            return Err(NOT_HERE.to_owned());
        };
        let mut next = slot
            .device
            .capabilities
            .iter()
            .find(|c| matches!(c, Capability::ThumbWheel { .. }))
            .cloned()
            .ok_or(NOT_HERE)?;
        if let Some(value) = value {
            next.apply(value);
        }
        if let Capability::ThumbWheel { action, speed, .. } = &next {
            device::thumb_divert(&mut self.link, number, &slot.table, action, *speed)
                .map_err(|e| format!("the device refused it: {e}"))?;
        }
        self.edit(number, |d| {
            if let Some(c) = d.capability_mut(|c| matches!(c, Capability::ThumbWheel { .. })) {
                *c = next;
            }
        });
        Ok(())
    }

    /// Changes a control's diversion for its new binding; the daemon stores
    /// the binding.
    fn bind(&mut self, number: u8, control: ControlId, action: &Action) -> Result<(), String> {
        let Some(slot) = self.slots.get(&number) else {
            return Err(NOT_HERE.to_owned());
        };
        let Some(c) = slot.controls.iter().find(|c| c.cid == control.0).copied() else {
            return Err(NOT_HERE.to_owned());
        };
        if self.solaar {
            return Err("Solaar holds this receiver".to_owned());
        }
        device::divert_for(&mut self.link, number, &slot.table, &c, action)
            .map_err(|e| format!("the device refused it: {e}"))?;
        let value = SetValue::Binding {
            control,
            action: action.clone(),
        };
        self.edit(number, |d| {
            if let Some(c) = d.capability_mut(|c| matches!(c, Capability::Controls { .. })) {
                c.apply(&value);
            }
        });
        Ok(())
    }

    /// Volatile state comes back after every connection: diverted controls,
    /// the thumb wheel's diversion, and each wanted value the device does not
    /// have (the focused app's profile over the base, then the other stored
    /// values). The host is never re-applied: it would send the device away.
    fn reapply(&mut self, number: u8) {
        let Some(slot) = self.slots.get(&number) else {
            return;
        };
        let id = slot.device.id.clone();
        let wanted = self.wanted(&id);
        let others = self
            .ctx
            .store
            .read(|s| s.devices.get(&id).map(|d| d.values.clone()))
            .unwrap_or_default();
        if !self.solaar {
            for c in &slot.controls {
                let binding = wanted.bindings.get(&ControlId(c.cid));
                if let Some(binding) = binding.filter(|b| **b != Action::Default) {
                    if let Err(e) =
                        device::divert_for(&mut self.link, number, &slot.table, c, binding)
                    {
                        log("logitech", &format!("{id}: divert {:#06x}: {e}", c.cid));
                    }
                }
            }
        }
        let profiled = diff(&Effective::default(), &wanted).sets;
        let mut touched = Vec::new();
        for value in profiled.iter().chain(&others) {
            let Some(feature) = device::feature_of(value) else {
                continue;
            };
            if feature == Feature::Hosts {
                continue;
            }
            // The capability already holds them; the diversion follows below.
            if let SetValue::ThumbWheelAction(_) | SetValue::ThumbWheelSpeed(_) = value {
                continue;
            }
            let differs = slot.device.capabilities.iter().any(|c| {
                let mut next = c.clone();
                next.apply(value) && next != *c
            });
            if !differs {
                continue;
            }
            match device::write(&mut self.link, number, &slot.table, value) {
                Ok(()) => touched.push(feature),
                Err(e) => log(
                    "logitech",
                    &format!("{id}: re-apply {}: {e}", value.field()),
                ),
            }
        }
        touched.dedup();
        for feature in touched {
            self.refresh(number, feature);
        }
        // The device forgets the thumb wheel's diversion on every connection;
        // a device without one answers "not available", which is fine.
        let _ = self.thumb(number, None);
        let solaar = self.solaar;
        self.edit(number, |d| {
            d.note = solaar.then_some(Note::SolaarHoldsIt);
        });
    }

    fn recheck(&mut self) {
        let now = solaar::holds(&self.ctx.proc_root, &self.ctx.node);
        if now != self.solaar {
            self.solaar = now;
            log(
                "logitech",
                &format!(
                    "{}: {}",
                    self.node(),
                    if now {
                        "Solaar holds it"
                    } else {
                        "Solaar let go"
                    }
                ),
            );
        }
        let numbers: Vec<u8> = self
            .slots
            .iter()
            .filter(|(_, s)| s.device.connected)
            .map(|(n, _)| *n)
            .collect();
        for number in numbers {
            self.reapply(number);
        }
    }

    /// Reads one feature back and replaces its capability.
    fn refresh(&mut self, number: u8, feature: Feature) {
        let Some(slot) = self.slots.get(&number) else {
            return;
        };
        let id = slot.device.id.clone();
        let wanted = self.wanted(&id);
        let read = device::read(&mut self.link, number, &slot.table, feature, &wanted);
        match read {
            Ok(fresh) => self.edit(number, |d| {
                let same =
                    |c: &Capability| std::mem::discriminant(c) == std::mem::discriminant(&fresh);
                match d.capability_mut(same) {
                    Some(c) => *c = fresh.clone(),
                    None => d.capabilities.push(fresh.clone()),
                }
            }),
            Err(e) => log("logitech", &format!("{id}: read back {feature:?}: {e}")),
        }
    }

    /// Edits the slot's device and the registry's copy together.
    fn edit(&mut self, number: u8, change: impl FnOnce(&mut Device)) {
        let Some(slot) = self.slots.get_mut(&number) else {
            return;
        };
        change(&mut slot.device);
        if !slot.device.connected {
            self.ctx.sink.let_go(&slot.device.id);
        }
        let device = slot.device.clone();
        self.ctx
            .registry
            .update(&device.id, |d| *d = device.clone());
    }
}
