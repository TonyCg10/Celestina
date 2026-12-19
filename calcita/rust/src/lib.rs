//! Calcita in Rust (plan `2026-12-18-calcita-rust-plan.md`): the window of
//! the suite's PDF reader on `celestina-app`.
//!
//! [`app::Calcita`] is the one `App` value. A second launch hands its paths
//! to the running window ([`activation`]); product copy is in [`copy`].
#![forbid(unsafe_code)]

pub mod activation;
pub mod app;
pub mod args;
pub mod bar;
pub mod canvas;
pub mod copy;
pub mod doc;
pub mod edit;
pub mod empty;
pub mod errors;
pub mod forms;
pub mod links;
pub mod note;
pub mod open;
pub mod outline;
pub mod paging;
pub mod password;
pub mod reading;
pub mod recents;
pub mod save;
pub mod search;
pub mod selection;
pub mod tiles;
pub mod tools;
pub mod windows;
pub mod worker;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod canvas_tests;

#[cfg(test)]
mod window_tests;

#[cfg(test)]
mod search_tests;

#[cfg(test)]
mod edit_tests;

#[cfg(test)]
mod forms_tests;

#[cfg(test)]
mod windows_tests;

#[cfg(test)]
mod paging_tests;
