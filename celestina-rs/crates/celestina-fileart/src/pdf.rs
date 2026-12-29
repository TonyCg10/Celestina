//! The first page of a PDF, drawn small.

use std::path::Path;

use calcita_render::{Document, Limits, PxRect, MAX_TILE_SIDE};
use celestina_core::atomic_file;
use image::RgbaImage;

use crate::worker::{self, Job};
use crate::{picture, Art, ArtError};

/// A larger PDF gets no picture: the renderer takes the whole file in memory.
const MAX_BYTES: u64 = 64 * 1024 * 1024;

pub(crate) fn art(path: &Path, side: u32) -> Result<Option<Art>, ArtError> {
    // Opened here so what cannot be read is an error; a child draws it.
    let file = atomic_file::open_regular(path).map_err(ArtError::File)?;
    if file.metadata()?.len() > MAX_BYTES {
        return Ok(None);
    }
    Ok(worker::draw(Job::Pdf(path), side))
}

/// The child's half.
pub(crate) fn draw(path: &Path, side: u32) -> Option<Art> {
    first_page(crate::read(path, MAX_BYTES).ok()??, side)
}

/// Encrypted and damaged files give nothing.
fn first_page(bytes: Vec<u8>, side: u32) -> Option<Art> {
    let document = Document::open(bytes.into(), "").ok()?;
    let (width, height) = document.page_size(0);
    let longest = width.max(height);
    if !(width > 0.0 && height > 0.0 && longest.is_finite()) {
        return None;
    }
    let target = side.min(MAX_TILE_SIDE);
    let scale = target as f32 / longest;
    let pixels = |length: f32| ((length * scale).round() as u32).clamp(1, target);
    let region = PxRect::new(0, 0, pixels(width), pixels(height));
    // The scale already fits the page, however large it says it is.
    let limits = Limits {
        max_page_pt: f32::INFINITY,
        ..Limits::default()
    };
    let page = document.render(0, scale, region, &limits).ok()?;
    let page = RgbaImage::from_raw(page.px.0, page.px.1, page.rgba)?;
    picture::square(page, side)
}
