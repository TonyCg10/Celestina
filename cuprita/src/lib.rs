//! Cuprita in Rust (plan CUP-4, unit R1): the window of the suite's settings
//! and personalization application, built on `celestina-app`.
//!
//! The window is a side list of sections, a top bar and a content column.
//! [`app::Cuprita`] is the one `App` value; each section is a
//! [`section::SectionView`] the later units (R2 to R5) fill, and its blocking
//! work runs through [`worker::Workers`].
#![forbid(unsafe_code)]

pub mod activation;
pub mod app;
pub mod appearance;
pub mod args;
pub mod audio;
pub mod bluetooth;
pub mod cards;
pub mod column;
pub mod copy;
pub mod fake;
pub mod nav;
pub mod network;
pub mod section;
pub mod topbar;
pub mod worker;

#[cfg(test)]
mod tests;
