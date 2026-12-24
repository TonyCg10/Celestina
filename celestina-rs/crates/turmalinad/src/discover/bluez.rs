//! Paired Bluetooth devices from BlueZ's object manager, over a connection
//! the caller gives (the system bus, or one end of a p2p pair in tests).

use std::collections::HashMap;

use turmalina_core::{bounded, Kind};
use zbus::blocking::Connection;
use zbus::zvariant::{OwnedObjectPath, OwnedValue};

pub(crate) const SERVICE: &str = "org.bluez";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";
/// Objects read from one answer; a machine has a few paired devices.
const OBJECTS_MAX: usize = 512;

type Managed = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

/// One paired device as BlueZ describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BtDevice {
    /// Lowercase `aa:bb:cc:dd:ee:ff`.
    pub(crate) address: String,
    pub(crate) name: String,
    pub(crate) connected: bool,
    pub(crate) icon: Option<String>,
    /// `bluetooth:v0075pA013d0001`.
    pub(crate) modalias: Option<String>,
    pub(crate) battery: Option<u8>,
    /// BlueZ's object path, for a profile connection to the device.
    pub(crate) path: String,
}

impl BtDevice {
    /// The kind BlueZ's icon names; a driver may say better.
    pub(crate) fn kind(&self) -> Kind {
        match self.icon.as_deref() {
            Some("input-mouse") | Some("input-tablet") => Kind::Mouse,
            Some("input-keyboard") => Kind::Keyboard,
            Some("audio-headphones") | Some("audio-headset") | Some("audio-card") => Kind::Earbuds,
            Some("input-gaming") => Kind::Gamepad,
            _ => Kind::Other,
        }
    }

    /// The modalias vendor, `0075` for Samsung.
    pub(crate) fn vendor(&self) -> Option<u16> {
        let rest = self.modalias.as_deref()?.strip_prefix("bluetooth:v")?;
        u16::from_str_radix(rest.get(..4)?, 16).ok()
    }
}

/// Every paired device; `destination` is BlueZ's name on a bus, `None` on a
/// p2p connection.
pub(crate) fn paired(
    connection: &Connection,
    destination: Option<&str>,
) -> zbus::Result<Vec<BtDevice>> {
    let reply = connection.call_method(
        destination,
        "/",
        Some("org.freedesktop.DBus.ObjectManager"),
        "GetManagedObjects",
        &(),
    )?;
    let managed: Managed = reply.body().deserialize()?;
    let mut devices: Vec<BtDevice> = managed
        .iter()
        .take(OBJECTS_MAX)
        .filter_map(|(path, interfaces)| device(path.as_str(), interfaces))
        .collect();
    devices.sort_by(|a, b| a.address.cmp(&b.address));
    Ok(devices)
}

fn device(
    path: &str,
    interfaces: &HashMap<String, HashMap<String, OwnedValue>>,
) -> Option<BtDevice> {
    let props = interfaces.get(DEVICE)?;
    if !flag(props, "Paired") {
        return None;
    }
    let address = text(props, "Address")?.to_ascii_lowercase();
    let name = text(props, "Alias")
        .or_else(|| text(props, "Name"))
        .unwrap_or_else(|| address.clone());
    let battery = interfaces
        .get(BATTERY)
        .and_then(|b| b.get("Percentage"))
        .and_then(|v| u8::try_from(v).ok())
        .map(|p| p.min(100));
    Some(BtDevice {
        address,
        name: bounded::text(&name, bounded::NAME_MAX),
        connected: flag(props, "Connected"),
        icon: text(props, "Icon"),
        modalias: text(props, "Modalias"),
        battery,
        path: bounded::text(path, 256),
    })
}

fn flag(props: &HashMap<String, OwnedValue>, key: &str) -> bool {
    props
        .get(key)
        .and_then(|v| bool::try_from(v).ok())
        .unwrap_or(false)
}

fn text(props: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    let value: &str = props.get(key)?.downcast_ref().ok()?;
    Some(bounded::text(value, 128))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testbus;

    struct Device1 {
        address: String,
        alias: String,
        paired: bool,
        connected: bool,
        icon: String,
        modalias: String,
    }

    #[zbus::interface(name = "org.bluez.Device1")]
    impl Device1 {
        #[zbus(property)]
        fn address(&self) -> String {
            self.address.clone()
        }
        #[zbus(property)]
        fn alias(&self) -> String {
            self.alias.clone()
        }
        #[zbus(property)]
        fn paired(&self) -> bool {
            self.paired
        }
        #[zbus(property)]
        fn connected(&self) -> bool {
            self.connected
        }
        #[zbus(property)]
        fn icon(&self) -> String {
            self.icon.clone()
        }
        #[zbus(property)]
        fn modalias(&self) -> String {
            self.modalias.clone()
        }
    }

    struct Battery1;

    #[zbus::interface(name = "org.bluez.Battery1")]
    impl Battery1 {
        #[zbus(property)]
        fn percentage(&self) -> u8 {
            85
        }
    }

    fn buds(paired: bool) -> Device1 {
        Device1 {
            address: "A0:B1:C2:D3:E4:F5".into(),
            alias: "Buds4 Pro".into(),
            paired,
            connected: true,
            icon: "audio-headphones".into(),
            modalias: "bluetooth:v0075pA013d0001".into(),
        }
    }

    #[test]
    fn bluez_paired_device_becomes_a_row() -> Result<(), Box<dyn std::error::Error>> {
        let (client, _server) = testbus::pair(|builder| {
            builder
                .serve_at("/", zbus::fdo::ObjectManager)?
                .serve_at("/org/bluez/hci0/dev_A0", buds(true))?
                .serve_at("/org/bluez/hci0/dev_A0", Battery1)?
                .serve_at("/org/bluez/hci0/dev_B0", {
                    let mut other = buds(false);
                    other.address = "B0:00:00:00:00:01".into();
                    other
                })
        })?;
        let devices = paired(&client, None)?;
        assert_eq!(devices.len(), 1);
        let row = &devices[0];
        assert_eq!(row.address, "a0:b1:c2:d3:e4:f5");
        assert_eq!(row.name, "Buds4 Pro");
        assert!(row.connected);
        assert_eq!(row.battery, Some(85));
        assert_eq!(row.kind(), Kind::Earbuds);
        assert_eq!(row.vendor(), Some(0x0075));
        assert_eq!(row.path, "/org/bluez/hci0/dev_A0");
        Ok(())
    }
}
