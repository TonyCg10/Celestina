//! The Wayland toolkit of the suite, in two profiles.
//!
//! The **shell profile** (feature `gl`, on by default) is the runtime of the
//! shell: outputs, layer surfaces, `xdg_popup` children, fractional scale,
//! blur and input regions, frame pacing and EGL, as the design specifies in
//! §5.2 (`docs/superpowers/specs/2026-10-14-celestina-rust-shell-design.md`),
//! and the `xdg_toplevel` windows of the suite's applications (ADR 0015),
//! with their popups and `xdg-activation`.
//!
//! The **lock profile** ([`lock`]) is the session-lock client of
//! `celestina-lock` (CEL-2-H design §4.13): a black cover on every output, the
//! keyboard and pointer, and one non-cloneable capability that ends the lock.
//! It needs no GPU, so it is what remains with `gl` off; the process that can
//! end the session lock links no EGL, GL, popup, window, activation or
//! clipboard code.
//!
//! `unsafe` is allowed in [`egl`] only; this root denies it and every other
//! module forbids it outright.
#![deny(unsafe_code)]

#[cfg(feature = "gl")]
mod activation;
#[cfg(feature = "gl")]
pub mod blur;
#[cfg(feature = "gl")]
mod data_device;
#[cfg(feature = "gl")]
pub mod dmabuf;
#[cfg(feature = "gl")]
mod dnd;
#[cfg(feature = "gl")]
mod drop_target;
#[cfg(feature = "gl")]
pub mod egl;
#[cfg(feature = "gl")]
mod exit_signals;
#[cfg(feature = "gl")]
mod foreign;
pub mod geometry;
#[cfg(feature = "gl")]
mod handlers;
mod ids;
pub mod input;
pub mod lock;
pub mod metrics;
mod output;
mod paste_read;
#[cfg(feature = "gl")]
pub mod popup;
#[cfg(feature = "gl")]
pub mod runtime;
mod sender;
#[cfg(feature = "gl")]
mod subsurface;
#[cfg(feature = "gl")]
pub mod surface;
#[cfg(feature = "gl")]
mod text_input;
#[cfg(feature = "gl")]
mod window;

#[cfg(feature = "gl")]
pub use dnd::{DragActions, DragEnd, DragIcon};
#[cfg(feature = "gl")]
pub use drop_target::DropEvent;
pub use geometry::{PixelRect, Rect};
pub use ids::{CloseReason, PopupId, SurfaceId, WindowState};
pub use input::{CursorShape, DropAction, InputEvent, Modifiers};
pub use output::{OutputId, OutputInfo};
#[cfg(feature = "gl")]
pub use popup::{AnchorEdge, Gravity, Placement, PopupAction};
#[cfg(feature = "gl")]
pub use runtime::{
    run, Anchoring, Config, FrameCx, KeyboardInteractivity, Layer, LayerSpec, Margin, OutputEvent,
    PanelFrame, PopupShell, RunReport, Runtime, RuntimeCtl, RuntimeError, Shell, SurfaceCtl,
};
pub use sender::{RuntimeGone, Sender};
#[cfg(feature = "gl")]
pub use subsurface::GlassRect;
#[cfg(feature = "gl")]
pub use window::WindowSpec;
