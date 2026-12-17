//! The pairing window's state: the QR the daemon's text makes, the 120 s it
//! lasts and the device that arrives while it is open.

use magnetita_client::{devices::Device, pairing};

/// What the pairing dialog shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pairing {
    /// The code's modules, row-major, `side` per row, `true` dark.
    pub modules: Vec<bool>,
    pub side: usize,
    /// Seconds the code is still good for.
    pub seconds_left: i32,
    /// The name of the device that paired while the window was open.
    pub arrived: Option<String>,
    watch: pairing::Watch,
}

impl Pairing {
    /// The dialog for the matrix text of the daemon's pairing URI
    /// ([`pairing::matrix`]), watching for a device not in `known_paired`.
    pub fn open<'a>(matrix: &str, known_paired: impl IntoIterator<Item = &'a str>) -> Pairing {
        let rows: Vec<&str> = matrix.lines().collect();
        let side = rows.len();
        Pairing {
            modules: rows
                .iter()
                .flat_map(|row| row.chars().map(|cell| cell == '#'))
                .collect(),
            side,
            seconds_left: pairing::WINDOW_SECONDS,
            arrived: None,
            watch: pairing::Watch::open(known_paired),
        }
    }

    /// One second passed.
    pub fn tick(&mut self) {
        if self.arrived.is_none() && self.seconds_left > 0 {
            self.seconds_left -= 1;
        }
    }

    /// The code is no longer good and nobody arrived.
    pub fn expired(&self) -> bool {
        self.arrived.is_none() && self.seconds_left <= 0
    }

    /// Reads the devices the daemon confirmed: a paired one that was not
    /// known when the window opened ends the wait. True when it changed.
    pub fn devices_changed(&mut self, devices: &[Device]) -> bool {
        if self.arrived.is_some() {
            return false;
        }
        let arrived = self.watch.arrived(
            devices
                .iter()
                .filter(|device| device.paired)
                .map(|device| (device.id.as_str(), device.name.as_str())),
        );
        self.arrived = arrived;
        self.arrived.is_some()
    }

    /// A fresh code in the same window.
    pub fn renew(&mut self, matrix: &str) {
        let known = std::mem::take(&mut self.watch);
        *self = Pairing {
            watch: known,
            ..Pairing::open(matrix, std::iter::empty())
        };
    }
}
