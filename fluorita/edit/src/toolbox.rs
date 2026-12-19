//! What a run and a save write and trash with (`Tools`), and a picture's
//! measured size.

use std::{path::Path, sync::Arc};

use fluorita_engine::{Bin, DesktopTrash, RasterFailure, Rasteriser};

/// What a run and a save write and trash with. The rasteriser is the
/// editor's (`edit::raster`); [`Tools::desktop`] has none, for tests, and a
/// turn that has to redraw pixels fails with it (a header-only turn of a JPEG
/// does not need one).
#[derive(Clone)]
pub struct Tools {
    pub raster: Arc<dyn Rasteriser + Send + Sync>,
    pub bin: Arc<dyn Bin + Send + Sync>,
}

struct NoRaster;

impl Rasteriser for NoRaster {
    fn render(
        &self,
        _source: &Path,
        _composition: &fluorita_core::Composition,
        _format: fluorita_core::OutputFormat,
        _quality: Option<u8>,
    ) -> Result<Vec<u8>, RasterFailure> {
        Err(RasterFailure::new("no rasteriser in this window yet"))
    }
}

impl Tools {
    pub fn with_raster(raster: Arc<dyn Rasteriser + Send + Sync>) -> Tools {
        Tools {
            raster,
            bin: Arc::new(DesktopTrash),
        }
    }

    pub fn desktop() -> Tools {
        Tools {
            raster: Arc::new(NoRaster),
            bin: Arc::new(DesktopTrash),
        }
    }
}

/// A picture's size as the batch judges it, the way the viewer reads it.
pub fn measure_still(path: &Path) -> Option<(u32, u32)> {
    celestina_image::measure_still_file(path)
        .ok()
        .filter(|(w, h)| *w > 0 && *h > 0)
}
