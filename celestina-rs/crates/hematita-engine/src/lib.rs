//! Hematita's engine: everything the resource monitor does that is not a
//! window.
//!
//! The sampling thread and the immutable snapshot it publishes
//! ([`sampler`]), the rules a window applies before it shows a number
//! ([`publish`]), the one signal path ([`signal`]) and the one unit action
//! path ([`units`]), the one place anything runs as root ([`privilege`]), and
//! the storage section's starting points, listings, scan and actions. A
//! window — the Qt build today, the Rust build next — subscribes, asks, and
//! shows what comes back; it decides no policy of its own.
//!
//! Blocking calls here say so; a window runs them off its UI thread. The
//! storage workers answer through a sink the window gives them
//! ([`scan::AnalysisEvent`]), so nothing here knows which toolkit listens.

pub mod analysis_session;
pub mod analysis_view;
pub mod browse;
pub mod kernel_text;
pub mod locations;
pub mod privilege;
pub mod publish;
pub mod sampler;
pub mod scan;
pub mod signal;
pub mod storage_actions;
pub mod units;
pub mod watchdog;
