//! Integration tests for the HID++ crate on a scripted transport built from the dump fixtures.
mod base;
mod common {
    pub use turmalina_hidpp::testing::*;
}
mod keyboard;
mod mouse;
mod pairing;
