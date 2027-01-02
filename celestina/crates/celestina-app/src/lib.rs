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
//! in a card of liquid over the window's content and keeps the focus inside
//! it until it goes. A notice ([`AppCx::show_notice`]) floats over the
//! window's lower edge for a few seconds and takes no input.
//! [`run`] opens one `xdg_toplevel` window for it, or none until the app
//! shows it ([`WindowOptions::start_hidden`]), and runs the loop until the
//! app quits; beside it the app may open layer surfaces
//! ([`AppCx::open_layer`]). This crate holds no product copy: every label
//! comes from the app.
#![forbid(unsafe_code)]

pub use celestina_app_kit::activation;
pub use celestina_app_kit::table;
mod app;
mod appearance;
pub mod controls;
mod error;
mod fields;
mod host;
mod label_popup;
pub mod list;
mod menu;
pub mod modal;
mod notice;
#[cfg(feature = "pictures")]
pub use celestina_app_kit::pictures;
mod scroll;
#[cfg(test)]
#[path = "surface/tests.rs"]
mod surface_tests;
pub mod worker;

// The host-free parts live in `celestina-app-kit` (split for the crate size
// cap); apps keep reaching them through this crate.
pub use celestina_app_kit::{args, file_icon, label_clock, mode, nav, page, qr, topbar};
use celestina_app_kit::{drag, glyph, motion, portal, secret};

pub use app::{
    run, run_on_layer, App, AppCx, AreaInput, ImageCx, LayerDrawn, LayerId, LayerOutput,
    LayerPlace, LayerSpec, PointerPhase, RawInput, SecondWindowSpec, Sender, Shortcut, TickCx,
    ViewCx, WindowId, WindowInput, WindowOptions, DROP_URI_LIST,
};
pub use celestina_app_contract::look::{material_style, theme_of};
pub use celestina_app_contract::surface::{ControlSurface, SurfaceLook};
pub use celestina_app_kit::portal::FileFilter;
pub use celestina_app_kit::video::{Graveyard, Lingering, VideoCx, Waker};
pub use celestina_paint::{Rect, Theme};
pub use celestina_ui::{FieldId, Key, Secret, SecretFieldState, UiEvent, View};
pub use celestina_wayland::{
    Anchoring, CursorShape, DragActions, DragIcon, DropAction, Margin, Modifiers, RuntimeGone,
};
pub use error::AppError;
pub use fields::Fields;
pub use menu::{MenuIcon, MenuItem, MenuItemKind};
pub use motion::{Glide, Lit, Pose};
pub use notice::{Notice, NoticeAction, NoticeKind};
pub use scroll::{scroll_area, wheel_key, ScrollState};
pub use secret::{secret_field, SecretInput};
