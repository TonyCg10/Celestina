//! Barita, the suite's security centre: a window on Calisto's areas (vulnerabilities, sensors,
//! application permissions, AUR approvals, ports, the antivirus, startup units and changes), built on
//! `celestina-app` over `calisto-client`.
//!
//! [`app::Barita`] is the one `App` value; each section is a page that renders the `AreaView` of its
//! area and nothing else, and [`states`] draws what stands in for a page when Calisto or the area
//! cannot be read. Blocking calls (`act`, `undo`) run on [`source::Workers`]. What the pages share,
//! Permisos and Inicio are the package `barita-parts`.
#![forbid(unsafe_code)]

pub mod antivirus;
pub mod app;
pub mod blocks;
pub mod connections;
pub mod drift;
pub mod listeners;
pub mod reviews;
pub mod sensors;
pub mod summary;
pub mod vulnerabilities;

// The parts under their `crate::` names, so a page reads them the same in either package.
pub use barita_parts::{
    activation, args, browser, clock, copy, copy_profiles, panic, permissions, services, source,
    states, widgets,
};

#[cfg(test)]
mod layout_tests;
#[cfg(test)]
mod tests;
