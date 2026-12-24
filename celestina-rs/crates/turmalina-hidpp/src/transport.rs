//! Byte transport under the link: whole HID++ reports in and out, no framing of its own.
use crate::error::HidppError;
use std::time::Duration;

/// A hidraw node, or a script in tests. Implementations never block longer than `timeout` in `recv`.
pub trait Transport {
    /// Sends a long report (`0x11`, 20 bytes).
    fn send(&mut self, report: &[u8; 20]) -> Result<(), HidppError>;
    /// Sends a short report (`0x10`, 7 bytes); receiver registers use these.
    fn send_short(&mut self, report: &[u8; 7]) -> Result<(), HidppError>;
    /// The next report of any kind, or `None` when `timeout` passes first.
    fn recv(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, HidppError>;
}
