//! Samsung Galaxy Buds over RFCOMM: the frame codec (start, length and flags,
//! id, payload, CRC-16, end), the status messages and the set messages.
#![forbid(unsafe_code)]

pub mod crc;
pub mod frame;
pub mod set;
pub mod status;

pub use frame::{Decoder, Frame};
