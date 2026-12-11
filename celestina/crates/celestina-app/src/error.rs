//! Why a window could not run.
#![forbid(unsafe_code)]

use celestina_paint::{PaintError, TextError};
use celestina_wayland::RuntimeError;

/// What stops [`crate::run`]: the runtime, the painter or the fonts.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// The Wayland runtime could not start, or the window could not be
    /// created.
    #[error(transparent)]
    Runtime(#[from] RuntimeError),
    /// The painter could not be created on the window's GL context.
    #[error(transparent)]
    Paint(#[from] PaintError),
    /// The fonts the window draws with are missing.
    #[error(transparent)]
    Text(#[from] TextError),
}
