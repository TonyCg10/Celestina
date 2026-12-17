//! Magnetita, written in Rust (plan `2026-12-16-magnetita-rust-plan.md`): the
//! window of the suite's phone link, built on `celestina-app` over
//! `magnetita-client`.
//!
//! [`app::Magnetita`] is the one `App` value: a side list of three sections
//! ([`section::Section`]), a top bar and the page of the selected one
//! ([`section::Page`]; `devices`, `messages` and `settings` modules fill them
//! in later chunks). Its data comes from a [`source::Source`], the daemon on
//! the bus or the scripted [`fake`]; reads run on worker threads
//! ([`app::Workers`]). Product copy is in [`copy`].
#![forbid(unsafe_code)]

pub mod adb_pair;
pub mod app;
pub mod args;
pub mod calls;
pub mod contacts;
pub mod copy;
pub mod devices;
pub mod fake;
pub mod inbox;
pub mod look;
pub mod messages;
pub mod mirror;
pub mod pairing;
pub mod section;
pub mod send;
pub mod settings;
pub mod source;

#[cfg(test)]
mod tests;
