//! Hematita in Rust (plan `2026-12-13-hematita-rust-plan.md`, unit H1): the
//! window of the suite's resource monitor, built on `celestina-app` over
//! `hematita-engine`.
//!
//! The window is a side list of six sections, a top bar and the page of the
//! selected section. [`app::Hematita`] is the one `App` value; it holds the
//! newest snapshot of the one sampler subscription ([`worker::subscribe`]).
//! Each section is a [`section::SectionView`] the later units (H2 to H5) fill;
//! its blocking work runs through [`worker::Workers`] and every action on the
//! machine through [`actions::Actions`], which fake mode
//! ([`fake::Mode`]) replaces with a recorder.
#![forbid(unsafe_code)]

pub mod actions;
pub mod activation;
pub mod app;
pub mod applications;
pub mod args;
pub mod copy;
pub mod fake;
pub mod nav;
pub mod performance;
pub mod processes;
pub mod section;
pub mod sensors;
pub mod services;
pub mod storage;
pub mod topbar;
pub mod worker;

#[cfg(test)]
mod tests;
