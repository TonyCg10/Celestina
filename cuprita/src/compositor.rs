//! The one writer of niri's material file (`celestina-material.kdl`) for the
//! Material and Apariencia workers: both inputs are read from disk under one
//! lock, so neither thread writes a stale value of the other's.

use std::sync::{Mutex, PoisonError};

use celestina_settings::{load_material, load_stored, write_niri_material, SettingsError};

static WRITING: Mutex<()> = Mutex::new(());

/// Writes the stored material with the stored roundness. Call it after saving
/// either of them.
///
/// # Errors
///
/// The file could not be written.
pub(crate) fn write() -> Result<(), SettingsError> {
    let _writing = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    write_niri_material(&load_material(), load_stored().roundness)
}
