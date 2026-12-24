//! DualSense output reports (USB `0x02`, Bluetooth `0x31` with its CRC-32)
//! and the busy rule: another process holding the gamepad's node.
#![forbid(unsafe_code)]

pub mod busy;
pub mod crc;
pub mod report;

pub use report::{Level, Output, Resistance, Rgb};
