//! Selenita's engine: everything the capture and recording tool does that is
//! not a window.
//!
//! The capture worker and the history it owns ([`capture`]), the tools it
//! drives or their fakes ([`backend`]), the corner preview's work and its
//! hand-off to Fluorita ([`preview`]), the recording worker ([`record`]) with
//! its recorders ([`recorder`]) and the ScreenCast portal client
//! ([`portal`]), one window's cast ([`window_cast`]), the output chooser
//! ([`picker`]) and the command line
//! grammar ([`flags`]). The window sends requests and shows the reports that
//! come back; it decides no policy of its own.
//!
//! Blocking calls here say so; each worker is one named thread and a window
//! never waits on it.
pub mod backend;
pub mod capture;
pub mod flags;
pub mod picker;
pub mod portal;
pub mod preview;
pub mod record;
pub mod recorder;
pub mod window_cast;
