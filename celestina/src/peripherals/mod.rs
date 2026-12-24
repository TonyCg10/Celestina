//! Peripherals (TUR-1): the devices Turmalina's daemon lists, reduced to what
//! the bar's Peripherals piece and its sheet show. The provider fills it;
//! nothing here does IO.

pub mod view;

use turmalina_core::{Capability, Cell, CellName, Connection, Device, Kind};

use crate::copy;

/// At or under this charge, a connected peripheral's piece is on the bar.
pub const LOW: u8 = turmalina_core::device::LOW_BATTERY;

/// One device as the bar and its sheet read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peripheral {
    /// The icon of its kind (a name of the shell's icon set).
    pub glyph: &'static str,
    pub name: String,
    /// The line under the name in the sheet: how it connects, or each cell.
    pub detail: String,
    /// The lowest cell, the earbuds' case left out; `None` without a battery.
    pub percent: Option<u8>,
    /// Whether a cell other than the case is charging.
    pub charging: bool,
    pub connected: bool,
}

/// What the sheet's buttons ask of the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeripheralsAction {
    /// Focus Turmalina's window, or start Turmalina.
    OpenTurmalina,
}

fn glyph(kind: Kind) -> &'static str {
    match kind {
        Kind::Mouse => "mouse",
        Kind::Keyboard => "keyboard",
        Kind::Earbuds => "headphones",
        Kind::Gamepad => "gamepad-2",
        Kind::Other => "bluetooth",
    }
}

fn cells(device: &Device) -> &[Cell] {
    device
        .capabilities
        .iter()
        .find_map(|c| match c {
            Capability::Battery { cells } => Some(cells.as_slice()),
            _ => None,
        })
        .unwrap_or_default()
}

fn detail(device: &Device, cells: &[Cell]) -> String {
    if cells.len() > 1 {
        let parts: Vec<String> = cells
            .iter()
            .map(|c| {
                let label = match c.name {
                    CellName::Main => copy::PERIPHERAL_CELL_MAIN,
                    CellName::Left => copy::PERIPHERAL_CELL_LEFT,
                    CellName::Right => copy::PERIPHERAL_CELL_RIGHT,
                    CellName::Case => copy::PERIPHERAL_CELL_CASE,
                };
                format!("{label} {}", copy::charge_percent(c.percent))
            })
            .collect();
        return parts.join(copy::PERIPHERAL_CELL_SEP);
    }
    match &device.connection {
        Connection::Receiver(name) => copy::peripheral_via_receiver(name),
        Connection::Usb => copy::PERIPHERAL_USB.to_owned(),
        Connection::Bluetooth => copy::PERIPHERAL_BLUETOOTH.to_owned(),
    }
}

/// The bar's list for the daemon's `devices`: the ones with a battery and the
/// ones that are off (the sheet names those), none that the daemon cannot
/// drive (a note says why it lists them).
#[must_use]
pub fn reduce(devices: &[Device]) -> Vec<Peripheral> {
    devices
        .iter()
        .filter(|d| d.note.is_none())
        .filter_map(|d| {
            let cells = cells(d);
            if cells.is_empty() && d.connected {
                return None;
            }
            let counted = || cells.iter().filter(|c| c.name != CellName::Case);
            Some(Peripheral {
                glyph: glyph(d.kind),
                name: d.name.clone(),
                detail: detail(d, cells),
                percent: d.lowest_cell(),
                charging: counted().any(|c| c.charging),
                connected: d.connected,
            })
        })
        .collect()
}

/// The connected peripheral with the lowest charge at or under [`LOW`]: the
/// one the piece shows. `None` draws no piece.
#[must_use]
pub fn worst(list: &[Peripheral]) -> Option<&Peripheral> {
    list.iter()
        .filter(|p| p.connected && p.percent.is_some_and(|n| n <= LOW))
        .min_by_key(|p| p.percent)
}

/// The peripherals the sheet lists, in the daemon's order.
pub fn connected(list: &[Peripheral]) -> impl Iterator<Item = &Peripheral> {
    list.iter().filter(|p| p.connected)
}

/// The names of the ones that are off.
pub fn offline(list: &[Peripheral]) -> impl Iterator<Item = &Peripheral> {
    list.iter().filter(|p| !p.connected)
}

#[cfg(test)]
mod tests {
    use turmalina_client::fake;

    use super::*;

    fn fake_list() -> Vec<Peripheral> {
        reduce(&fake::devices())
    }

    #[test]
    fn the_list_keeps_batteries_and_offline_devices_only() {
        let names: Vec<String> = fake_list().into_iter().map(|p| p.name).collect();
        assert_eq!(
            names,
            ["MX Master 3S", "MX Keys S", "Buds4 Pro", "DualSense"]
        );
    }

    #[test]
    fn earbuds_count_by_their_lowest_bud() {
        let mut devices = fake::devices();
        let buds = devices
            .iter_mut()
            .find(|d| d.kind == Kind::Earbuds)
            .expect("buds");
        for capability in &mut buds.capabilities {
            if let Capability::Battery { cells } = capability {
                for cell in cells.iter_mut() {
                    cell.percent = match cell.name {
                        CellName::Left => 18,
                        CellName::Case => 5,
                        _ => 90,
                    };
                }
            }
        }
        let list = reduce(&devices);
        let buds = list.iter().find(|p| p.name == "Buds4 Pro").expect("buds");
        assert_eq!(buds.percent, Some(18), "the case at 5 % does not count");
        assert_eq!(worst(&list).map(|p| p.name.as_str()), Some("Buds4 Pro"));
    }

    #[test]
    fn the_detail_names_the_link_or_each_cell() {
        let list = fake_list();
        assert_eq!(list[0].detail, copy::peripheral_via_receiver("Bolt"));
        assert!(list[2].detail.contains(copy::PERIPHERAL_CELL_CASE));
        assert!(list[2].detail.contains(copy::PERIPHERAL_CELL_SEP));
    }
}
