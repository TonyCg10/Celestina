//! Unified battery (0x1004): percent, level and charge state, as a read or a device event.
use crate::error::HidppError;
use crate::link::Link;
use crate::message::Event;
use crate::root::FeatureTable;
use crate::transport::Transport;
use turmalina_core::{Cell, CellName};

pub const UNIFIED_BATTERY: u16 = 0x1004;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargeStatus {
    Discharging,
    Recharging,
    AlmostFull,
    Full,
    SlowRecharge,
    InvalidBattery,
    ThermalError,
    Unknown(u8),
}

impl ChargeStatus {
    fn from_byte(b: u8) -> ChargeStatus {
        match b {
            0 => ChargeStatus::Discharging,
            1 => ChargeStatus::Recharging,
            2 => ChargeStatus::AlmostFull,
            3 => ChargeStatus::Full,
            4 => ChargeStatus::SlowRecharge,
            5 => ChargeStatus::InvalidBattery,
            6 => ChargeStatus::ThermalError,
            other => ChargeStatus::Unknown(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    /// 0..=100. When the device reports 0 this is the level's approximation (5, 20, 50, 90).
    pub percent: u8,
    /// Level flags as sent: 8 full, 4 good, 2 low, 1 critical.
    pub level: u8,
    pub status: ChargeStatus,
}

impl Battery {
    /// True while the battery takes charge. `Full` means charged on external power, not charging.
    pub fn charging(&self) -> bool {
        matches!(
            self.status,
            ChargeStatus::Recharging | ChargeStatus::AlmostFull | ChargeStatus::SlowRecharge
        )
    }

    pub fn cells(&self) -> Vec<Cell> {
        vec![Cell {
            name: CellName::Main,
            percent: self.percent,
            charging: self.charging(),
        }]
    }

    /// Fact: Solaar, lib/logitech_receiver/hidpp20.py decipher_battery_unified (bytes 0..3:
    /// percent, level, status; 0 percent falls back to the level) and common.py BatteryStatus.
    fn decode(p: &[u8]) -> Battery {
        let level = p[1];
        let approx = match level {
            8 => 90,
            4 => 50,
            2 => 20,
            1 => 5,
            _ => 0,
        };
        Battery {
            percent: if p[0] != 0 { p[0].min(100) } else { approx },
            level,
            status: ChargeStatus::from_byte(p[2]),
        }
    }
}

/// Unified battery fn 1 (`getStatus`).
pub fn read<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
) -> Result<Battery, HidppError> {
    let index = table.require(UNIFIED_BATTERY)?;
    Ok(Battery::decode(&link.call(slot, index, 1, &[])?))
}

/// Event 0 carries the same payload as fn 1 (Solaar notifications.py, UNIFIED_BATTERY).
pub fn from_event(table: &FeatureTable, event: &Event) -> Option<Battery> {
    let index = table.index_of(UNIFIED_BATTERY)?;
    let d = event.data();
    (event.index() == index && event.function() == 0 && event.sw() == 0 && d.len() >= 3)
        .then(|| Battery::decode(d))
}
