//! Barita, the suite's security centre: a window on Calisto's areas (vulnerabilities, sensors,
//! application permissions, AUR approvals, ports, startup units and changes), built on
//! `celestina-app` over `calisto-client`.
//!
//! [`app::Barita`] is the one `App` value; each section is a page that renders the `AreaView` of its
//! area and nothing else, and [`states`] draws what stands in for a page when Calisto or the area
//! cannot be read. Blocking calls (`act`, `undo`) run on [`source::Workers`].
#![forbid(unsafe_code)]

pub mod activation;
pub mod app;
pub mod args;
pub mod clock;
pub mod connections;
pub mod copy;
pub mod drift;
pub mod listeners;
pub mod permissions;
pub mod reviews;
pub mod sensors;
pub mod services;
pub mod source;
pub mod states;
pub mod summary;
pub mod vulnerabilities;
pub mod widgets;

#[cfg(test)]
mod tests;
