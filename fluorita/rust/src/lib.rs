//! Fluorita in Rust (plan `2026-12-18-fluorita-rust-plan.md`): the window of
//! the suite's media library and player on `celestina-app`.
//!
//! [`app::Fluorita`] is the one `App` value; this chunk opens it empty. A
//! second launch hands its files to the running window ([`activation`]); the
//! command line is read in [`args`] and the product copy is in [`copy`].
#![forbid(unsafe_code)]

pub mod activation;
pub mod adopt;
pub mod app;
pub mod args;
pub mod batch;
pub mod copy;
pub mod dialogs;
pub mod drop;
pub mod folders;
pub mod gallery;
pub mod glance;
pub mod library;
pub mod menu;
pub mod mpris;
pub mod music;
pub mod pacing;
pub mod player;
pub mod sidebar;
pub mod stage;
pub mod states;
pub mod streams;
pub mod thumbnails;
pub mod topbar;
pub mod trim;
pub mod trim_copy;
pub mod workers;

// The image editor lives in `fluorita-edit`; its modules keep their paths here.
pub use fluorita_edit as edit;
pub use fluorita_edit::{editor_copy, image, recipes};

#[cfg(test)]
mod dialog_tests;
#[cfg(test)]
mod edit_app_tests;
#[cfg(test)]
mod library_tests;
#[cfg(test)]
mod stage_tests;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod trim_tests;
