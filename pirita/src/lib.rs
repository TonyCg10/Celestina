//! Pirita: the suite's centre for Windows games and programs outside Steam,
//! on `celestina-app`. Product copy is in [`copy`].
#![forbid(unsafe_code)]

pub mod activation;
pub mod app;
pub mod args;
pub mod console;
pub mod copy;
pub use pirita_run::{pad, run};
