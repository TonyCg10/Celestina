//! The saved picture: the base read and turned on the CPU, the marks drawn by
//! the painter off screen through the same walk the window uses, composited
//! and encoded on the save worker.

use std::{
    collections::VecDeque,
    io::Cursor,
    path::Path,
    sync::{mpsc, Arc, Mutex, PoisonError},
    time::Duration,
};

use celestina_paint::{Color, Painter, Rect, Rgba8Image, Role, ShapePath, TextStyle, Weight};
use fluorita_core::{Axis, Composition, Ink, OutputFormat, Quarter, Transform};
use fluorita_engine::{RasterFailure, Rasteriser};
use image::{imageops, DynamicImage, ImageFormat, RgbaImage};

use super::marks::{draw_composition, ImageToView, Surface, REDACTION};

/// How long a save waits for the window to draw its marks.
const DRAW_TIMEOUT: Duration = Duration::from_secs(60);

/// Draws a composition's marks over nothing: straight alpha, `size` px.
pub trait Marks: Send + Sync {
    fn draw(&self, size: (u32, u32), composition: &Composition) -> Result<Rgba8Image, String>;
}

/// The engine's rasteriser over the toolkit's pieces.
pub struct Raster {
    marks: Arc<dyn Marks>,
}

impl Raster {
    pub fn new(marks: Arc<dyn Marks>) -> Raster {
        Raster { marks }
    }
}

impl Rasteriser for Raster {
    fn render(
        &self,
        source: &Path,
        composition: &Composition,
        format: OutputFormat,
        quality: Option<u8>,
    ) -> Result<Vec<u8>, RasterFailure> {
        let picture = celestina_image::decode_full_file(source)
            .map_err(|error| RasterFailure::new(format!("cannot read the picture: {error}")))?;
        let (width, height) = (picture.width, picture.height);
        let base = RgbaImage::from_raw(width, height, picture.rgba)
            .ok_or_else(|| RasterFailure::new("the decoded picture has the wrong length"))?;
        let mut canvas = apply(base, &composition.transforms, 1.0);
        let expected = (composition.canvas.width(), composition.canvas.height());
        if canvas.dimensions() != expected {
            return Err(RasterFailure::new(format!(
                "the editor produced {:?} where the document says {expected:?}",
                canvas.dimensions()
            )));
        }
        if !composition.objects.is_empty() {
            let marks = self
                .marks
                .draw(expected, composition)
                .map_err(RasterFailure::new)?;
            composite(&mut canvas, &marks)?;
        }
        encode(canvas, format, quality)
    }
}

/// `transforms` applied to `image` in order; lengths and areas are stored
/// for the full picture, so `scale` carries them to a smaller copy of it.
pub fn apply(image: RgbaImage, transforms: &[Transform], scale: f32) -> RgbaImage {
    let mut image = image;
    for transform in transforms {
        image = match *transform {
            Transform::Rotate(Quarter::Clockwise) => imageops::rotate90(&image),
            Transform::Rotate(Quarter::Half) => imageops::rotate180(&image),
            Transform::Rotate(Quarter::CounterClockwise) => imageops::rotate270(&image),
            Transform::Flip(Axis::Horizontal) => imageops::flip_horizontal(&image),
            Transform::Flip(Axis::Vertical) => imageops::flip_vertical(&image),
            Transform::Crop(area) => {
                let (w, h) = image.dimensions();
                let x = ((area.origin.x * scale).round().max(0.0) as u32).min(w.saturating_sub(1));
                let y = ((area.origin.y * scale).round().max(0.0) as u32).min(h.saturating_sub(1));
                let cw = ((area.width * scale).round().max(1.0) as u32).min(w - x);
                let ch = ((area.height * scale).round().max(1.0) as u32).min(h - y);
                imageops::crop_imm(&image, x, y, cw, ch).to_image()
            }
            Transform::Resize(to) => {
                let w = ((to.width() as f32 * scale).round().max(1.0)) as u32;
                let h = ((to.height() as f32 * scale).round().max(1.0)) as u32;
                imageops::resize(&image, w, h, imageops::FilterType::Lanczos3)
            }
        };
    }
    image
}

/// Lays the straight-alpha `marks` over the opaque `canvas`.
fn composite(canvas: &mut RgbaImage, marks: &Rgba8Image) -> Result<(), RasterFailure> {
    if (marks.width, marks.height) != canvas.dimensions()
        || marks.rgba.len() != canvas.as_raw().len()
    {
        return Err(RasterFailure::new("the marks came back at another size"));
    }
    for (under, over) in canvas.pixels_mut().zip(marks.rgba.as_chunks::<4>().0) {
        let alpha = u32::from(over[3]);
        if alpha == 0 {
            continue;
        }
        for channel in 0..3 {
            let mixed =
                u32::from(over[channel]) * alpha + u32::from(under[channel]) * (255 - alpha);
            under[channel] = ((mixed + 127) / 255) as u8;
        }
        under[3] = 255;
    }
    Ok(())
}

fn encode(
    canvas: RgbaImage,
    format: OutputFormat,
    quality: Option<u8>,
) -> Result<Vec<u8>, RasterFailure> {
    let failed = |error: image::ImageError| RasterFailure::new(format!("cannot encode: {error}"));
    let mut bytes = Cursor::new(Vec::new());
    match format {
        OutputFormat::Jpeg => {
            let rgb = DynamicImage::ImageRgba8(canvas).into_rgb8();
            let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(
                &mut bytes,
                quality.unwrap_or(fluorita_core::HIGH_QUALITY),
            );
            DynamicImage::ImageRgb8(rgb)
                .write_with_encoder(encoder)
                .map_err(failed)?;
        }
        OutputFormat::Webp => return Err(RasterFailure::new("WebP is not written")),
        OutputFormat::Png => DynamicImage::ImageRgba8(canvas)
            .write_to(&mut bytes, ImageFormat::Png)
            .map_err(failed)?,
        OutputFormat::Bmp => DynamicImage::ImageRgba8(canvas)
            .write_to(&mut bytes, ImageFormat::Bmp)
            .map_err(failed)?,
        OutputFormat::Tiff => DynamicImage::ImageRgba8(canvas)
            .write_to(&mut bytes, ImageFormat::Tiff)
            .map_err(failed)?,
    }
    Ok(bytes.into_inner())
}

/// The marks of a composition at its own size: what the raster paints.
pub fn paint(surface: &mut dyn Surface, composition: &Composition) {
    draw_composition(surface, composition, ImageToView::IDENTITY);
}

/// A painter as a surface for the walk.
pub struct Paint<'a>(pub &'a mut Painter);

fn color(ink: Ink) -> Color {
    Color(ink.red, ink.green, ink.blue, f32::from(ink.alpha) / 255.0)
}

impl Surface for Paint<'_> {
    fn fill_rect(&mut self, rect: Rect, ink: Ink) {
        self.0.fill_rounded(rect, 0.0, color(ink));
    }

    fn fill_path(&mut self, path: &ShapePath, ink: Ink) {
        self.0.fill_path(path, color(ink));
    }

    fn stroke_path(&mut self, path: &ShapePath, width: f32, ink: Ink) {
        self.0.stroke_path(path, width, color(ink));
    }

    fn redact(&mut self, rect: Rect) {
        self.fill_rect(rect, REDACTION);
    }

    fn text(&mut self, words: &str, rect: Rect, size: f32, ink: Ink, quarters: u8) {
        let style = TextStyle {
            size,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextHi,
        };
        let run = self.0.text().layout(words, &style, Some(rect.w), 1.0);
        if quarters == 0 {
            self.0.glyphs(&run, rect.x, rect.y, color(ink));
            return;
        }
        self.0.push_state();
        self.0.rotate_about(
            rect.x + rect.w / 2.0,
            rect.y + rect.h / 2.0,
            90.0 * f32::from(quarters),
        );
        self.0.glyphs(&run, rect.x, rect.y, color(ink));
        self.0.pop_state();
    }
}

/// One picture the window is asked to draw the marks of.
pub struct Job {
    pub size: (u32, u32),
    pub composition: Composition,
    reply: mpsc::Sender<Result<Rgba8Image, String>>,
}

impl Job {
    pub fn answer(self, result: Result<Rgba8Image, String>) {
        let _ = self.reply.send(result);
    }
}

/// How the loop is asked for a frame.
type Wake = Arc<dyn Fn() + Send + Sync>;

/// The queue between the save worker and the loop, which owns the GL context:
/// the worker asks and waits, a frame draws.
#[derive(Clone, Default)]
pub struct Offscreen {
    jobs: Arc<Mutex<VecDeque<Job>>>,
    wake: Arc<Mutex<Option<Wake>>>,
}

impl Offscreen {
    /// How the loop is asked for a frame when a job waits.
    pub fn set_wake(&self, wake: Wake) {
        *self.wake.lock().unwrap_or_else(PoisonError::into_inner) = Some(wake);
    }

    /// The jobs waiting for a frame.
    pub fn take(&self) -> Vec<Job> {
        self.jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain(..)
            .collect()
    }
}

impl Marks for Offscreen {
    fn draw(&self, size: (u32, u32), composition: &Composition) -> Result<Rgba8Image, String> {
        let wake = self
            .wake
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .ok_or_else(|| "the window cannot draw yet".to_owned())?;
        let (reply, answer) = mpsc::channel();
        self.jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(Job {
                size,
                composition: composition.clone(),
                reply,
            });
        wake();
        answer
            .recv_timeout(DRAW_TIMEOUT)
            .map_err(|_| "the window did not draw the marks".to_owned())?
    }
}
