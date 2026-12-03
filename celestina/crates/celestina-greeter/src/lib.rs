//! `celestina-greeter`: the login screen greetd starts (CEL-I-020, design
//! `docs/superpowers/specs/2026-12-01-celestina-greeter-design.md`).
//!
//! The core, from the inside out:
//!
//! * [`harden`] — what the process does first: refuse to run as root, not
//!   dumpable, no core file, a fixed umask.
//! * [`system`] — the bounded reads of the start: accounts, sessions, the
//!   remembered user and the backdrop bundle; and the one file it writes.
//! * [`greetd`] — the worker thread that owns the socket to greetd, and the
//!   only place where the password is turned into bytes for it.
//!
//! * [`copy`] — every Spanish string the screen shows.
//! * [`view`] — the screen as a `celestina_ui::View` tree, a pure function of
//!   the machine's scene and a few facts the view needs besides.
//! * [`backdrop`] — the backdrop file decoded, and the geometry that places
//!   it; the painter calls belong to the Wayland app.
//!
//! * [`clock`] — the UTC offset asked of `date` on a worker, and the
//!   arithmetic from a Unix time to the clock's two lines.
//! * [`power`] — suspend, restart and power off through logind, on a worker.
//! * [`app`] — the Wayland app: a layer surface on every output, keys and the
//!   pointer, the focus, the timers; thin over its pure core ([`app::login`]).
//!
//! The login machine itself is pure and lives in `celestina-greetd`. No
//! module here has `unsafe`.
#![forbid(unsafe_code)]

pub mod app;
pub mod backdrop;
pub mod clock;
pub mod copy;
pub mod greetd;
pub mod harden;
pub mod power;
pub mod system;
pub mod view;
