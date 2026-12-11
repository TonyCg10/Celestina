//! The window host of the suite's Rust applications (app base, unit A1;
//! `docs/superpowers/specs/2026-12-06-app-base-design.md`, §6.3 and its
//! amendment 1).
//!
//! An application implements [`App`]: its whole window is a [`View`] built
//! from its state, and it is told of clicks, activations, field and slider
//! changes and scrolls ([`UiEvent`]), of its workers' messages and of its
//! shortcuts. A password field is a [`SecretInput`] the app holds and shows
//! with [`secret_field`]; the host hands it its keys ([`App::secret`]).
//! [`run`] opens one `xdg_toplevel` window for it and runs the loop until
//! the app quits. This crate holds no product copy: every label
//! comes from the app.
#![forbid(unsafe_code)]

mod app;
mod appearance;
pub mod controls;
mod error;
mod glyph;
mod host;
mod motion;
mod scroll;
mod secret;

pub use app::{run, App, AppCx, Sender, Shortcut, TickCx, ViewCx, WindowOptions};
pub use celestina_paint::{Rect, Theme};
pub use celestina_ui::{FieldId, Key, Secret, SecretFieldState, UiEvent, View};
pub use celestina_wayland::RuntimeGone;
pub use error::AppError;
pub use motion::{Glide, Lit, Pose};
pub use scroll::{scroll_area, ScrollState};
pub use secret::{secret_field, SecretInput};
