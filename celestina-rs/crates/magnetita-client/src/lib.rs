#![forbid(unsafe_code)]

//! Magnetita's Qt-free client: the `Devices1`/`Mirror1` bus calls, the
//! projections the screens read, pairing, send, the mirror's input queue and
//! engine options, and the worker lifecycle. The Qt app and the Rust app both
//! build on it, so neither owns a copy.

pub mod commands;
pub mod controller;
pub mod devices;
pub mod lifecycle;
pub mod messages;
pub mod mirror_input;
pub mod mirror_view;
pub mod niri;
pub mod pairing;
pub mod projection;
pub mod send;
