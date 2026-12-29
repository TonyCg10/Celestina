//! The icon a `.desktop` launcher names.

use std::path::Path;

use celestina_core::desktop_entry;

use crate::{icons::Dirs, picture, Art, ArtError};

pub(crate) fn art(path: &Path, side: u32, dirs: &Dirs) -> Result<Option<Art>, ArtError> {
    // The reader takes regular files of a bounded size only.
    match desktop_entry::read(path) {
        Ok(entry) => icon_art(&entry.icon, side, dirs),
        Err(_) => Ok(None),
    }
}

/// The picture of an `Icon=` value: theme by theme and largest first, the
/// vector (`scalable`) before the rasters.
pub(crate) fn icon_art(icon: &str, side: u32, dirs: &Dirs) -> Result<Option<Art>, ArtError> {
    let Some(file) = dirs.find(icon, &["svg", "png"]) else {
        return Ok(None);
    };
    Ok(crate::read(&file, crate::MAX_PICTURE_BYTES)?
        .and_then(|bytes| picture::icon_file(&bytes, side)))
}
