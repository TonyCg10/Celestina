//! Grafita in Rust (plan `2026-12-18-grafita-rust-plan.md`): the window of
//! the suite's text editor on `celestina-app`.
//!
//! [`app::Grafita`] is the one `App` value: the top bar with its tabs
//! ([`tabs`], [`topbar`]), the page of the active tab ([`start`] or its
//! editor), the status line ([`status`]) and the question about unsaved text
//! ([`close`]). Documents, colouring and find arrive in later chunks. A second launch hands its paths to the running window
//! ([`activation`]); product copy is in [`copy`].
#![forbid(unsafe_code)]

pub mod activation;
pub mod app;
pub mod args;
pub mod banner;
pub mod close;
pub mod colour;
pub mod copy;
pub mod document;
pub mod drop;
pub mod encoding;
pub mod find;
pub mod keys;
pub mod preferences;
pub mod start;
pub mod status;
pub mod tabs;
pub mod topbar;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod window_tests;
