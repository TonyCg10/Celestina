//! HID++ report framing: request builders, the event view of a report, limits.
use crate::error::HidppError;
use std::time::Duration;

pub const REPORT_SHORT: u8 = 0x10;
pub const REPORT_LONG: u8 = 0x11;
/// Slot of the receiver itself, and of a device reached directly.
pub const RECEIVER_SLOT: u8 = 0xFF;
/// Every request waits this long for its answer.
pub const REQUEST_TIMEOUT: Duration = Duration::from_millis(1500);
/// Software id in every request; nonzero so answers are told apart from device events (sw id 0).
/// Solaar uses 0x0B and the spike 0x0D, so another program's answers never match ours.
pub const SW_ID: u8 = 0x0A;
/// Parameter bytes in a long report.
pub const PARAMS: usize = 16;
/// Reports kept for the caller; the oldest is dropped past this.
pub const EVENT_QUEUE_MAX: usize = 256;
const REPORT_MAX: usize = 64;

/// `[0x11, slot, feature index, function << 4 | SW_ID, params padded to 16]`.
pub fn request(slot: u8, index: u8, function: u8, params: &[u8]) -> Result<[u8; 20], HidppError> {
    if params.len() > PARAMS || function > 0x0F {
        return Err(HidppError::Malformed);
    }
    let mut r = [0u8; 20];
    r[0] = REPORT_LONG;
    r[1] = slot;
    r[2] = index;
    r[3] = function << 4 | SW_ID;
    r[4..4 + params.len()].copy_from_slice(params);
    Ok(r)
}

/// `[0x10, slot, 0x80, register, 3 value bytes]`: a HID++ 1.0 register write.
pub fn register_write(slot: u8, register: u8, value: [u8; 3]) -> [u8; 7] {
    [
        REPORT_SHORT,
        slot,
        0x80,
        register,
        value[0],
        value[1],
        value[2],
    ]
}

/// `[0x11, slot, 0x82, register, 16 value bytes]`: a HID++ 1.0 long
/// register write (Solaar's register numbers `0x2xx`).
pub fn long_register_write(slot: u8, register: u8, value: [u8; PARAMS]) -> [u8; 20] {
    let mut r = [0u8; 20];
    r[0] = REPORT_LONG;
    r[1] = slot;
    r[2] = 0x82;
    r[3] = register;
    r[4..].copy_from_slice(&value);
    r
}

/// A report that is not the answer to the request in flight: a device event or a notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    report: Vec<u8>,
}

impl Event {
    /// `None` for anything shorter than the 4-byte head or longer than 64 bytes.
    pub fn from_report(report: &[u8]) -> Option<Event> {
        if report.len() < 4 || report.len() > REPORT_MAX {
            return None;
        }
        Some(Event {
            report: report.to_vec(),
        })
    }

    pub fn raw(&self) -> &[u8] {
        &self.report
    }

    pub fn report_id(&self) -> u8 {
        self.report[0]
    }

    pub fn slot(&self) -> u8 {
        self.report[1]
    }

    /// Feature index of a HID++ 2.0 event; the sub-id of a HID++ 1.0 notice (`0x41`).
    pub fn index(&self) -> u8 {
        self.report[2]
    }

    /// Event number of a HID++ 2.0 event (high nibble of byte 3).
    pub fn function(&self) -> u8 {
        self.report[3] >> 4
    }

    /// Low nibble of byte 3: 0 for a device event, nonzero for an answer to some program's request.
    pub fn sw(&self) -> u8 {
        self.report[3] & 0x0F
    }

    /// Bytes after the 4-byte head.
    pub fn data(&self) -> &[u8] {
        &self.report[4..]
    }
}
