//! Malaquita's wire contract, shared by the window, the root helper and the
//! `paru-sudo` shim: what the helper may be asked, what it says back, what
//! paru's sudo calls may mean, and which cached package files go.
//!
//! The crate has no I/O. The helper (root) and the window (user) each parse
//! the same typed values, so no side trusts the other's text.

#![forbid(unsafe_code)]

pub mod cache;
pub mod event;
pub mod paru;
pub mod request;

pub use event::{Answer, Event, Outcome, QuestionKind, Stage};
pub use request::{Name, Refused, Request};

/// Where the packaged helper lives; root-owned, installed by pacman.
pub const HELPER_PATH: &str = "/usr/lib/malaquita/malaquita-helper";

/// How long the helper waits for an answer before it cancels, in seconds.
pub const QUESTION_DEADLINE_SECS: u64 = 600;

/// How long an `aur-session` helper stays idle before it exits, in seconds.
pub const SESSION_IDLE_SECS: u64 = 1800;

/// The most a helper request may name.
pub const MAX_NAMES: usize = 500;

/// The longest package name a request may carry, in bytes.
pub const MAX_NAME_LEN: usize = 128;

/// The largest package file the helper installs, in bytes.
pub const MAX_PACKAGE_FILE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
