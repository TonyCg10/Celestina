//! The one writer of niri's material file (`celestina-material.kdl`) for the
//! Material and Apariencia workers: both inputs are read from disk under one
//! lock, so neither thread writes a stale value of the other's.

use std::sync::{Mutex, PoisonError};

use celestina_settings::{load_material, load_stored_strict, write_niri_material, SettingsError};

static WRITING: Mutex<()> = Mutex::new(());

/// Writes the stored material with the stored roundness and screen corners.
/// Call it after saving any of them.
///
/// # Errors
///
/// The file could not be written, or `appearance.toml` is damaged: the file
/// niri has then stays as it is, with the corners it holds.
pub(crate) fn write() -> Result<(), SettingsError> {
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let appearance = load_stored_strict()?;
    write_niri_material(&load_material(), appearance.roundness, appearance.corners)
}
