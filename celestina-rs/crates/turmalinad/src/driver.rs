//! The seam between discovery and device drivers: what a scan found, and
//! the trait a driver implements to claim nodes and keep its threads.

use std::collections::BTreeSet;

use turmalina_core::DeviceId;

use crate::discover::bluez::BtDevice;
use crate::discover::hidraw::Node;
use crate::discover::power::Supply;

/// The error a driver answers for a value or command its device lacks.
pub(crate) const NOT_HERE: &str = "not available for this device";

/// One discovery pass.
#[derive(Clone, Debug, Default)]
pub(crate) struct Found {
    pub(crate) nodes: Vec<Node>,
    pub(crate) bluetooth: Vec<BtDevice>,
    pub(crate) supplies: Vec<Supply>,
    pub(crate) hidden: BTreeSet<DeviceId>,
}

/// A device family. `update` runs on the discovery thread after every pass:
/// it starts a thread per new device and ends those of devices that left.
pub(crate) trait Driver: Send {
    fn claims_node(&self, node: &Node) -> bool;
    fn claims_bluetooth(&self, _device: &BtDevice) -> bool {
        false
    }
    fn update(&mut self, found: &Found);
}
