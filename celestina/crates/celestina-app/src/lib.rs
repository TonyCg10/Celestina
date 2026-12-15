//! The window host of the suite's Rust applications (app base, unit A1;
//! `docs/superpowers/specs/2026-12-06-app-base-design.md`, §6.3 and its
//! amendment 1).
//!
//! An application implements [`App`]: its whole window is a [`View`] built
//! from its state, and it is told of clicks, activations, field and slider
//! changes and scrolls ([`UiEvent`]), of its workers' messages and of its
//! shortcuts. A password field is a [`SecretInput`] the app holds and shows
//! with [`secret_field`]; the host hands it its keys ([`App::secret`]). A
//! context menu opens in a popup under its anchor ([`AppCx::open_menu`]) and
//! its choice reaches [`App::menu_picked`]. A dialog ([`App::modal`]) sits
//! in a card over the window's blurred content and keeps the focus inside
//! it until it goes. A notice ([`AppCx::show_notice`]) floats over the
//! window's lower edge for a few seconds and takes no input.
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
mod label_popup;
pub mod list;
mod menu;
mod modal;
mod motion;
mod notice;
mod scroll;
mod secret;
mod surface;

pub use app::{run, App, AppCx, ImageCx, Sender, Shortcut, TickCx, ViewCx, WindowOptions};
pub use celestina_paint::{Rect, Theme};
pub use celestina_ui::{FieldId, Key, Secret, SecretFieldState, UiEvent, View};
pub use celestina_wayland::RuntimeGone;
pub use error::AppError;
pub use menu::{MenuItem, MenuItemKind};
pub use motion::{Glide, Lit, Pose};
pub use notice::{Notice, NoticeKind};
pub use scroll::{scroll_area, ScrollState};
pub use secret::{secret_field, SecretInput};
pub use surface::{ControlSurface, SurfaceLook};
