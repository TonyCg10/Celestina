//! Device: identity, kind, connection, notes and capabilities as the daemon publishes them.
use crate::bounded::{self, NAME_MAX};
use crate::capability::{Capability, CellName};
use crate::id::DeviceId;
use crate::kind::Kind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Connection {
    /// Behind a receiver, named by the receiver's (bounded) name.
    Receiver(String),
    Usb,
    Bluetooth,
}

impl Connection {
    pub fn receiver(name: &str) -> Connection {
        Connection::Receiver(bounded::text(name, NAME_MAX))
    }
}

/// Why a device is listed but not controlled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Note {
    SolaarHoldsIt,
    BusyElsewhere,
    NoDriver,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: DeviceId,
    pub name: String,
    pub kind: Kind,
    pub connection: Connection,
    pub connected: bool,
    pub note: Option<Note>,
    pub capabilities: Vec<Capability>,
}

/// At or under this percent a battery is low: the window warns, the bar
/// shows the device and the daemon sends its first notice.
pub const LOW_BATTERY: u8 = 20;

impl Device {
    /// The lowest battery cell, the earbuds' case not counted (it charges
    /// the buds, it is not worn); `None` without a battery.
    pub fn lowest_cell(&self) -> Option<u8> {
        self.capabilities.iter().find_map(|c| match c {
            Capability::Battery { cells } => cells
                .iter()
                .filter(|c| c.name != CellName::Case)
                .map(|c| c.percent)
                .min(),
            _ => None,
        })
    }

    /// A device with its texts bounded.
    pub fn new(id: DeviceId, name: &str, kind: Kind, connection: Connection) -> Device {
        let mut d = Device {
            id,
            name: name.to_string(),
            kind,
            connection,
            connected: true,
            note: None,
            capabilities: Vec::new(),
        };
        d.clamp_text();
        d
    }

    /// Cuts every text of the device to its bound; call on anything read from a device or a peer.
    pub fn clamp_text(&mut self) {
        self.name = bounded::text(&self.name, NAME_MAX);
        if let Connection::Receiver(n) = &mut self.connection {
            *n = bounded::text(n, NAME_MAX);
        }
        for c in &mut self.capabilities {
            c.clamp_text();
        }
    }

    pub fn capability_mut(
        &mut self,
        pred: impl Fn(&Capability) -> bool,
    ) -> Option<&mut Capability> {
        self.capabilities.iter_mut().find(|c| pred(c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capability::{Capability, Cell, Host};

    #[test]
    fn the_case_does_not_count_as_low() -> Result<(), crate::id::IdError> {
        let mut buds = Device::new(
            DeviceId::bluetooth("5c:d3:3d:49:38:bd")?,
            "Buds",
            Kind::Earbuds,
            Connection::Bluetooth,
        );
        let cell = |name, percent| Cell {
            name,
            percent,
            charging: false,
        };
        buds.capabilities.push(Capability::Battery {
            cells: vec![
                cell(CellName::Left, 80),
                cell(CellName::Right, 60),
                cell(CellName::Case, 5),
            ],
        });
        assert_eq!(buds.lowest_cell(), Some(60));
        Ok(())
    }

    #[test]
    fn device_text_is_bounded() {
        let id = DeviceId::usb(1, 2, None);
        let long = "\u{e9}".repeat(100);
        let d = Device::new(id.clone(), &long, Kind::Mouse, Connection::receiver(&long));
        assert!(d.name.len() <= NAME_MAX);
        assert!(d.name.chars().all(|c| c == '\u{e9}'));
        match &d.connection {
            Connection::Receiver(n) => assert!(n.len() <= NAME_MAX),
            other => panic!("{other:?}"),
        }
        let mut d = d;
        d.capabilities.push(Capability::Hosts {
            slots: vec![Host {
                name: Some(long.clone()),
                bus: Some(long),
                paired: true,
            }],
            current: 0,
        });
        d.clamp_text();
        match &d.capabilities[0] {
            Capability::Hosts { slots, .. } => {
                assert!(slots[0].name.as_deref().map_or(0, str::len) <= NAME_MAX);
                assert!(slots[0].bus.as_deref().map_or(0, str::len) <= NAME_MAX);
            }
            other => panic!("{other:?}"),
        }
    }
}
