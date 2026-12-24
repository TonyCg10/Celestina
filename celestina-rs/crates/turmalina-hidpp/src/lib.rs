//! Logitech HID++ 1.0/2.0 over a byte transport: messages, the feature table,
//! the features Turmalina drives, the receiver's slots and Bolt pairing.
#![forbid(unsafe_code)]

pub mod backlight;
pub mod battery;
pub mod controls;
pub mod device;
pub mod dpi;
pub mod error;
pub mod fn_inversion;
pub mod hosts;
pub mod link;
pub mod message;
pub mod names;
pub mod pairing;
pub mod receiver;
pub mod root;
#[cfg(feature = "testing")]
pub mod testing;
pub mod thumb_wheel;
pub mod transport;
pub mod wheel;

pub use error::HidppError;
pub use link::Link;
pub use message::{Event, REQUEST_TIMEOUT, SW_ID};
pub use root::{FeatureEntry, FeatureTable};
pub use transport::Transport;
