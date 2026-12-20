//! The wallpaper's decode: the shell's side of [`celestina_image`].
//!
//! The bounded decoder and the scaler live in `celestina-image` (unit IMG of
//! the Cuprita plan moved them there so the applications share them); this
//! module is the adapter that knows the wallpaper's [`Mode`] and the one
//! placement rule (`celestina_shell::wallpaper::placement`), and the names
//! the shell imports.

use std::path::Path;

use celestina_settings::shell_file::Mode;
use celestina_shell::wallpaper::placement;

use celestina_image::{decode_placed, Placement};
pub use celestina_image::{
    decode_png_thumbnail, open_regular, DecodeError, Decoded, BAR_RGB, EXTENSIONS, MAX_FILE_BYTES,
    PNG_METADATA_BYTES, TILE_MAX_SOURCE_PIXELS,
};

/// Decodes the image at `path` and lays it by `mode` into an opaque RGBA
/// buffer of exactly `target_px` (width, height) device pixels; see
/// [`celestina_image::decode_placed`] for the bounds and the errors.
///
/// # Errors
///
/// A [`DecodeError`] naming the first bound or check the file failed.
pub fn decode(path: &Path, target_px: (u32, u32), mode: Mode) -> Result<Decoded, DecodeError> {
    decode_placed(path, target_px, |image_px| {
        let rect = placement(mode, image_px, target_px);
        Placement {
            x: rect.x,
            y: rect.y,
            w: rect.w,
            h: rect.h,
        }
    })
}
