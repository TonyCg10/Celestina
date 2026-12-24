//! The Logitech driver: owns every `046d` node, and runs one thread per
//! HID++ node (a Bolt or Unifying receiver, or a device on cable or
//! Bluetooth) that owns its link.

pub(crate) mod device;
pub(crate) mod receiver;
pub(crate) mod solaar;
pub(crate) mod transport;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use turmalina_core::Connection;
use turmalina_hidpp::receiver::ReceiverKind;
use turmalina_hidpp::Link;

use crate::act::Actor;
use crate::bindings::Bindings;
use crate::discover::bluez::BtDevice;
use crate::discover::hidraw::{Bus, Node};
use crate::driver::{Driver, Found};
use crate::focus::Focus;
use crate::log::log;
use crate::registry::Registry;
use crate::store::Store;
use receiver::{Context, Session, Shape};

pub(crate) const VENDOR: u16 = 0x046d;
/// How long a device thread waits for an event before serving commands.
const TURN: Duration = Duration::from_millis(50);

struct Worker {
    stop: Arc<AtomicBool>,
    /// Answers whether the node could not be opened.
    join: Option<JoinHandle<bool>>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

pub(crate) struct Logitech {
    registry: Registry,
    store: Arc<Store>,
    proc_root: PathBuf,
    focus: Focus,
    actor: Arc<Actor>,
    workers: BTreeMap<PathBuf, Worker>,
    /// Nodes that could not be opened; tried again once they reappear.
    refused: BTreeSet<PathBuf>,
}

impl Logitech {
    pub(crate) fn new(
        registry: Registry,
        store: Arc<Store>,
        proc_root: PathBuf,
        focus: Focus,
        actor: Arc<Actor>,
    ) -> Logitech {
        Logitech {
            registry,
            store,
            proc_root,
            focus,
            actor,
            workers: BTreeMap::new(),
            refused: BTreeSet::new(),
        }
    }

    fn spawn(&self, node: &Node) -> Option<Worker> {
        let shape = match ReceiverKind::from_product(node.product) {
            Some(kind) => Shape::Receiver(kind),
            None => Shape::Direct {
                product: node.product,
                connection: match node.bus {
                    Bus::Bluetooth => Connection::Bluetooth,
                    _ => Connection::Usb,
                },
            },
        };
        let ctx = Context {
            registry: self.registry.clone(),
            store: Arc::clone(&self.store),
            proc_root: self.proc_root.clone(),
            node: node.path.clone(),
            focus: self.focus.clone(),
            sink: Box::new(Bindings::new(Arc::clone(&self.actor))),
        };
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let join = thread::Builder::new()
            .name("turmalina-logitech".into())
            .spawn(move || run(shape, ctx, &flag))
            .map_err(|e| log("logitech", &format!("no device thread: {e}")))
            .ok()?;
        Some(Worker {
            stop,
            join: Some(join),
        })
    }
}

fn run(shape: Shape, ctx: Context, stop: &AtomicBool) -> bool {
    let node = ctx.node.clone();
    let transport = match transport::Hidraw::open(&node) {
        Ok(t) => t,
        Err(e) => {
            log("logitech", &format!("{}: not opened: {e}", node.display()));
            return true;
        }
    };
    log("logitech", &format!("{}: driving it", node.display()));
    let mut session = Session::new(Link::new(transport), shape, ctx);
    session.start();
    let mut gone = false;
    while !stop.load(Ordering::Relaxed) {
        if let Err(e) = session.step(TURN) {
            log("logitech", &format!("{}: {e}", node.display()));
            gone = true;
            break;
        }
    }
    if !gone {
        session.release();
    }
    session.close();
    false
}

impl Driver for Logitech {
    /// Every Logitech node: a receiver's keyboard and mouse interfaces are
    /// not rows of their own.
    fn claims_node(&self, node: &Node) -> bool {
        node.vendor == VENDOR
    }

    fn claims_bluetooth(&self, device: &BtDevice) -> bool {
        device
            .modalias
            .as_deref()
            .is_some_and(|m| m.to_ascii_lowercase().contains("v046dp"))
    }

    fn update(&mut self, found: &Found) {
        let wanted: BTreeMap<&PathBuf, &Node> = found
            .nodes
            .iter()
            .filter(|n| n.vendor == VENDOR && n.descriptor_has_report_11)
            .map(|n| (&n.path, n))
            .collect();
        self.refused.retain(|p| wanted.contains_key(p));
        // A finished thread lost its node or could not open it.
        let finished: Vec<PathBuf> = self
            .workers
            .iter()
            .filter(|(p, w)| {
                !wanted.contains_key(p) || w.join.as_ref().is_none_or(|j| j.is_finished())
            })
            .map(|(p, _)| p.clone())
            .collect();
        for path in finished {
            if let Some(mut worker) = self.workers.remove(&path) {
                worker.stop.store(true, Ordering::Relaxed);
                let refused = worker
                    .join
                    .take()
                    .is_some_and(|j| j.join().unwrap_or(false));
                if refused && wanted.contains_key(&path) {
                    self.refused.insert(path);
                }
            }
        }
        for (path, node) in wanted {
            if self.workers.contains_key(path) || self.refused.contains(path) {
                continue;
            }
            if let Some(worker) = self.spawn(node) {
                self.workers.insert(path.clone(), worker);
            }
        }
    }
}
