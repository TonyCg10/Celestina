//! Rows for peripherals no driver claims: name, connection, kind when known,
//! battery when the system publishes one, and `Note::NoDriver`.

use std::collections::{BTreeMap, BTreeSet};

use turmalina_core::{Capability, Cell, CellName, Connection, Device, DeviceId, Kind, Note};

use crate::discover::bluez::BtDevice;
use crate::discover::hidraw::{Bus, Node};
use crate::discover::power::{Owner, Supply};

/// Every generic row; `claimed_node` and `claimed_bt` say what a driver owns.
pub(crate) fn rows(
    nodes: &[Node],
    bluetooth: &[BtDevice],
    supplies: &[Supply],
    hidden: &BTreeSet<DeviceId>,
    claimed_node: impl Fn(&Node) -> bool,
    claimed_bt: impl Fn(&BtDevice) -> bool,
) -> Vec<Device> {
    let mut rows: BTreeMap<DeviceId, Device> = BTreeMap::new();
    for node in nodes {
        // Bluetooth HID devices are listed from BlueZ, which knows them paired.
        if node.bus != Bus::Usb || node.removable.as_deref() == Some("fixed") || claimed_node(node)
        {
            continue;
        }
        let id = DeviceId::usb(node.vendor, node.product, node.uniq.as_deref());
        if hidden.contains(&id) || rows.contains_key(&id) {
            continue;
        }
        let name = if node.name.is_empty() {
            format!("{:04x}:{:04x}", node.vendor, node.product)
        } else {
            node.name.clone()
        };
        let mut device = Device::new(id.clone(), &name, Kind::Other, Connection::Usb);
        device.note = Some(Note::NoDriver);
        device.capabilities.push(Capability::Info {
            maker: None,
            detail: Some(format!("USB {:04x}:{:04x}", node.vendor, node.product)),
        });
        let hid = node.hid.as_str();
        if let Some(supply) = supplies
            .iter()
            .find(|s| s.owner == Owner::Hid(hid.to_owned()))
        {
            device
                .capabilities
                .insert(0, battery(supply.percent, supply.charging));
        }
        rows.insert(id, device);
    }
    for bt in bluetooth {
        if claimed_bt(bt) {
            continue;
        }
        let Ok(id) = DeviceId::bluetooth(&bt.address) else {
            continue;
        };
        if hidden.contains(&id) {
            continue;
        }
        let mut device = Device::new(id.clone(), &bt.name, bt.kind(), Connection::Bluetooth);
        device.connected = bt.connected;
        device.note = Some(Note::NoDriver);
        let published = bt.battery.map(|p| (p, false)).or_else(|| {
            supplies
                .iter()
                .find(|s| s.owner == Owner::Address(bt.address.clone()))
                .map(|s| (s.percent, s.charging))
        });
        if let Some((percent, charging)) = published.filter(|_| bt.connected) {
            device.capabilities.push(battery(percent, charging));
        }
        device.capabilities.push(Capability::Info {
            maker: None,
            detail: Some(format!("Bluetooth {}", bt.address)),
        });
        rows.insert(id, device);
    }
    rows.into_values().collect()
}

pub(crate) fn battery(percent: u8, charging: bool) -> Capability {
    Capability::Battery {
        cells: vec![Cell {
            name: CellName::Main,
            percent,
            charging,
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn node(n: u8, product: u16, removable: &str) -> Node {
        Node {
            path: PathBuf::from(format!("/dev/hidraw{n}")),
            vendor: 0x2972,
            product,
            name: format!("Device {n}"),
            uniq: None,
            descriptor_has_report_11: false,
            bus: Bus::Usb,
            removable: Some(removable.to_owned()),
            hid: format!("0003:2972:{product:04X}.000{n}"),
        }
    }

    #[test]
    fn fixed_usb_devices_are_skipped() {
        let nodes = [
            node(1, 0x0149, "removable"),
            node(2, 0x0001, "fixed"),
            node(3, 0x0149, "removable"),
        ];
        let rows = rows(&nodes, &[], &[], &BTreeSet::new(), |_| false, |_| false);
        assert_eq!(rows.len(), 1, "one row per device, none for the fixed one");
        assert_eq!(rows[0].note, Some(Note::NoDriver));
        assert_eq!(rows[0].connection, Connection::Usb);
    }

    #[test]
    fn hidden_devices_are_skipped() {
        let nodes = [node(1, 0x0149, "removable"), node(2, 0x0150, "removable")];
        let hidden = BTreeSet::from([DeviceId::usb(0x2972, 0x0149, None)]);
        let rows = rows(&nodes, &[], &[], &hidden, |_| false, |_| false);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, DeviceId::usb(0x2972, 0x0150, None));
    }

    #[test]
    fn a_claimed_node_has_no_generic_row() {
        let nodes = [node(1, 0x0149, "removable")];
        assert!(rows(&nodes, &[], &[], &BTreeSet::new(), |_| true, |_| false).is_empty());
    }
}
