//! Malaquita (plan `2026-12-25-malaquita-plan.md`, chunk M8): the window of the
//! suite's software store and update centre, built on `celestina-app` over
//! `malaquita-core`.
//!
//! The window is a side list of five sections, a top bar that always carries the
//! search field, and the page of the selected section. [`app::Malaquita`] is the one
//! `App` value. Explorar ([`explore`]), the search results ([`search`]) and an
//! application's card ([`card`]) are written here; the other four sections are
//! [`section::SectionView`] pages a later chunk fills. Every read of the machine goes
//! through a [`source::Source`], on a worker thread; `MALAQUITA_FAKE=1` swaps it for
//! the scripted one in [`fake`].
#![forbid(unsafe_code)]

pub mod activation;
pub mod app;
pub mod appimage;
pub mod args;
pub mod card;
pub mod copy;
pub mod dialogs;
pub mod exec;
pub mod explore;
pub mod fake;
pub mod history;
pub mod installed;
pub mod jobs;
pub mod leftovers;
pub mod maintenance;
pub mod panel;
pub mod rows;
pub mod search;
pub mod section;
pub mod source;
pub mod updates;
pub mod widgets;
pub mod worker;

#[cfg(test)]
mod tests;
