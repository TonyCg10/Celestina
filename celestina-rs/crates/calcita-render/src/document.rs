//! The opened PDF, its tile render (one render cache per renderer, the
//! region as a translation, white paper) and its pages' text.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use hayro::hayro_interpret::util::TransformExt;
use hayro::hayro_interpret::{InterpreterSettings, RenderContent};
use hayro::hayro_syntax::{LoadPdfError, Pdf, PdfData};
use hayro::kurbo::Affine;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::peniko::ImageAlphaType;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{render_into, RenderCache, RenderSettings};

use crate::error::{OpenError, RenderError};
use crate::links::{self, Link};
use crate::outline::{self, OutlineItem};
use crate::text::{self, PageText};
use crate::tiles::{clamp_factor, PxRect};

/// Bounds a hostile or huge file must stay inside.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// A page longer than this on a side is drawn shrunk to fit it.
    pub max_page_pt: f32,
    /// Memory cap for one JBIG2 image; hayro 0.10 does not take it (its own
    /// cap is 1 GiB), so the caller's budget check reads it, not hayro.
    pub jbig2_memory: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_page_pt: 14_400.0,
            jbig2_memory: 256 * 1024 * 1024,
        }
    }
}

/// Straight (not premultiplied) RGBA8 over opaque paper.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raster {
    pub px: (u32, u32),
    pub rgba: Vec<u8>,
}

struct Bytes(Arc<[u8]>);

impl AsRef<[u8]> for Bytes {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

pub struct Document {
    pub(crate) pdf: Pdf,
    warnings: Arc<AtomicUsize>,
}

impl Document {
    pub fn open(bytes: Arc<[u8]>, password: &str) -> Result<Self, OpenError> {
        let data = PdfData::from(Arc::new(Bytes(bytes)));
        let loaded = catch_unwind(AssertUnwindSafe(|| {
            let pdf = Pdf::new_with_password(data, password)?;
            // The page tree is read lazily by some files; count it here so a
            // bad one fails at open.
            let pages = pdf.pages().len();
            Ok::<_, LoadPdfError>((pdf, pages))
        }));
        match loaded {
            Ok(Ok((pdf, pages))) if pages > 0 => Ok(Self {
                pdf,
                warnings: Arc::new(AtomicUsize::new(0)),
            }),
            Ok(Ok(_)) => Err(OpenError::Damaged("no pages".into())),
            Ok(Err(LoadPdfError::Decryption(
                hayro::hayro_syntax::DecryptionError::PasswordProtected,
            ))) => Err(if password.is_empty() {
                OpenError::PasswordRequired
            } else {
                OpenError::WrongPassword
            }),
            Ok(Err(error)) => Err(OpenError::Damaged(error.to_string())),
            Err(_) => Err(OpenError::Damaged("the parser gave up".into())),
        }
    }

    pub fn page_count(&self) -> usize {
        self.pdf.pages().len()
    }

    /// Points, `/Rotate` and `/CropBox` applied; `(0, 0)` past the last page.
    pub fn page_size(&self, index: usize) -> (f32, f32) {
        self.pdf
            .pages()
            .get(index)
            .map_or((0.0, 0.0), |page| page.render_dimensions())
    }

    /// Interpreter warnings seen by every render of this document so far.
    pub fn warnings(&self) -> usize {
        self.warnings.load(Ordering::Relaxed)
    }

    /// The page's text, built on each call (the caller keeps it); empty past
    /// the last page or when the page cannot be read.
    pub fn page_text(&self, index: usize) -> Arc<PageText> {
        let pages = self.pdf.pages();
        let Some(page) = pages.get(index) else {
            return Arc::default();
        };
        let settings = InterpreterSettings {
            render_content: RenderContent::PAGE,
            ..self.settings()
        };
        Arc::new(text::extract(page, settings))
    }

    /// The bookmarks in reading order, flat with their nesting depth; empty
    /// when there are none or the outline cannot be read.
    pub fn outline(&self) -> Vec<OutlineItem> {
        catch_unwind(AssertUnwindSafe(|| outline::read(&self.pdf))).unwrap_or_default()
    }

    /// The page's link annotations with view rectangles; empty past the last
    /// page or when the annotations cannot be read.
    pub fn links(&self, page: usize) -> Vec<Link> {
        catch_unwind(AssertUnwindSafe(|| links::read(&self.pdf, page))).unwrap_or_default()
    }

    fn settings(&self) -> InterpreterSettings {
        let counter = self.warnings.clone();
        InterpreterSettings {
            warning_sink: Arc::new(move |_| {
                counter.fetch_add(1, Ordering::Relaxed);
            }),
            ..Default::default()
        }
    }

    pub fn renderer(&self) -> Renderer<'_> {
        Renderer {
            document: self,
            cache: RenderCache::new(),
        }
    }

    /// One tile with a fresh cache; a caller drawing many keeps a `Renderer`.
    pub fn render(
        &self,
        page: usize,
        scale: f32,
        region: PxRect,
        limits: &Limits,
    ) -> Result<Raster, RenderError> {
        self.renderer().render(page, scale, region, limits)
    }
}

/// Draws tiles of one document, sharing hayro's font and glyph caches.
pub struct Renderer<'d> {
    document: &'d Document,
    cache: RenderCache<'d>,
}

impl Renderer<'_> {
    pub fn render(
        &self,
        page: usize,
        scale: f32,
        region: PxRect,
        limits: &Limits,
    ) -> Result<Raster, RenderError> {
        if !(scale.is_finite() && scale > 0.0) {
            return Err(RenderError::BadScale);
        }
        region.check()?;
        let pages = self.document.pdf.pages();
        let page_ref = pages.get(page).ok_or(RenderError::NoSuchPage {
            index: page,
            count: pages.len(),
        })?;
        let (width, height) = page_ref.render_dimensions();
        if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
            return Err(RenderError::BadPage);
        }
        let scale = scale * clamp_factor(width, height, limits.max_page_pt);
        let transform = Affine::translate((-f64::from(region.x), -f64::from(region.y)))
            * Affine::scale(f64::from(scale))
            * page_ref.initial_transform(true).to_kurbo();

        let settings = self.document.settings();
        // Region sides are at most 1024, so they fit hayro's u16 sizes.
        let (w, h) = (region.w as u16, region.h as u16);
        let drawn = catch_unwind(AssertUnwindSafe(|| {
            let mut ctx = RenderContext::new(w, h);
            render_into(
                page_ref,
                &self.cache,
                &settings,
                &RenderSettings::default(),
                &mut ctx,
                transform,
            );
            ctx.flush();
            let mut pixmap = Pixmap::new(w, h);
            ctx.render_with(
                &mut pixmap,
                &mut Resources::default(),
                RasterizerSettings {
                    target_init: TargetInit::Clear(WHITE),
                    ..Default::default()
                },
            );
            pixmap.take_rgba8(ImageAlphaType::Alpha)
        }));
        match drawn {
            Ok(rgba) => Ok(Raster {
                px: (region.w, region.h),
                rgba,
            }),
            Err(_) => Err(RenderError::Failed),
        }
    }
}
