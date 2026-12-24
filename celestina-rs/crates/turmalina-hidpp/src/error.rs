//! HID++ errors: timeout, HID++ 1.0 and 2.0 error codes, transport failure, malformed reports.
use std::fmt;

/// HID++ 1.0 error code of a slot with no device or one that is asleep.
pub const SLOT_EMPTY: u8 = 0x09;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HidppError {
    /// No matching answer within `REQUEST_TIMEOUT`.
    Timeout,
    /// HID++ 1.0 error report (`0x8F`) with its code.
    Hidpp10(u8),
    /// HID++ 2.0 error report (`0xFF`) with its code.
    Hidpp20(u8),
    Transport(String),
    /// A report too short or too long for what was asked, or a request that does not fit a report.
    Malformed,
}

impl HidppError {
    pub fn is_slot_empty(&self) -> bool {
        *self == HidppError::Hidpp10(SLOT_EMPTY)
    }
}

impl fmt::Display for HidppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HidppError::Timeout => write!(f, "no answer from the device in time"),
            HidppError::Hidpp10(c) => write!(f, "HID++ 1.0 error {c:#04x}"),
            HidppError::Hidpp20(c) => write!(f, "HID++ 2.0 error {c:#04x}"),
            HidppError::Transport(e) => write!(f, "transport error: {e}"),
            HidppError::Malformed => write!(f, "malformed HID++ report"),
        }
    }
}

impl std::error::Error for HidppError {}
