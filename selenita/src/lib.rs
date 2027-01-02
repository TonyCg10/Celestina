//! Selenita, written in Rust (plan `2026-12-14-selenita-rust-plan.md`): the
//! window of the suite's capture and recording tool, built on `celestina-app`
//! over `selenita-engine`.
//!
//! [`app::Selenita`] is the one `App` value; the binary reads its arguments
//! ([`args`]), settles the single instance ([`app::claim`]) and runs it.
//! Product copy is in [`copy`].
#![forbid(unsafe_code)]

pub mod app;
pub mod args;
pub mod bus;
pub mod capture;
pub mod choose;
pub mod copy;
pub mod history;
pub mod pictures;
pub mod preview;
pub mod record;
pub mod round;

#[cfg(test)]
mod testing;
#[cfg(test)]
mod tests;
