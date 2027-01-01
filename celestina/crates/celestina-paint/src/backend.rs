//! The private femtovg backend: the only module that names femtovg types
//! (besides `celestina_wayland::egl::femtovg_renderer`, which builds the
//! renderer). A wgpu backend later replaces this module and nothing else.
//!
//! Coordinates are logical px. `begin` sizes the canvas in buffer px with a
//! femtovg dpi of 1 and applies `scale(dpr)`, so one logical px is `dpr`
//! buffer px and edge fringes are one buffer px wide (from the spike's
//! `src/paint/mod.rs`).
#![forbid(unsafe_code)]

use std::ffi::c_void;

mod fade;

pub(crate) use fade::{Band, EdgeBlur};
use fade::{FadeLayer, StripLayers};
use femtovg::imgref::Img;
use femtovg::renderer::OpenGl;
use femtovg::rgb::FromSlice;
use femtovg::{
    BlendFactor, Canvas, CompositeOperation, DrawCommand, FillRule, GlyphDrawCommands, ImageFilter,
    ImageFlags, ImageId, ImageSource, LineCap, LineJoin, Paint, Path, PixelFormat, Quad,
    RenderTarget, Solidity,
};

use crate::color::Color;
use crate::shape::{Seg, ShapePath};
use celestina_wayland::egl::{femtovg_renderer, EglError};
use celestina_wayland::Rect;

/// A backend failure, the source of a `PaintError`; opaque so femtovg's
/// types stay out of the public API.
#[derive(Debug, thiserror::Error)]
#[error(transparent)]
pub struct GpuError(#[from] Fault);

#[derive(Debug, thiserror::Error)]
pub(crate) enum Fault {
    #[error(transparent)]
    Femtovg(femtovg::ErrorKind),
    #[error("{len} bytes are not {width}×{height} RGBA texels")]
    Texels { width: u32, height: u32, len: usize },
}

impl From<femtovg::ErrorKind> for GpuError {
    fn from(e: femtovg::ErrorKind) -> GpuError {
        GpuError(Fault::Femtovg(e))
    }
}

/// `rgba` as `width`×`height` texels, refusing an empty or mismatched size
/// (imgref panics on a zero stride).
fn texels(width: u32, height: u32, rgba: &[u8]) -> Result<Img<&[femtovg::rgb::RGBA8]>, GpuError> {
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4));
    if width == 0 || height == 0 || expected != Some(rgba.len()) {
        return Err(GpuError(Fault::Texels {
            width,
            height,
            len: rgba.len(),
        }));
    }
    Ok(Img::new(rgba.as_rgba(), width as usize, height as usize))
}

/// A texture of the canvas.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ImageHandle(ImageId);

/// How a texture is sampled and what its texels hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ImageKind {
    /// Premultiplied texels (rasterised icons).
    Premultiplied,
    /// Straight-alpha texels (ARGB pixmaps converted to RGBA).
    Straight,
}

impl ImageKind {
    fn flags(self) -> ImageFlags {
        match self {
            ImageKind::Premultiplied => ImageFlags::PREMULTIPLIED,
            ImageKind::Straight => ImageFlags::empty(),
        }
    }
}

/// A textured quad of the glyph atlas: position in logical px, texture
/// coordinates normalised to the page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GlyphQuad {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub s0: f32,
    pub t0: f32,
    pub s1: f32,
    pub t1: f32,
}

impl GlyphQuad {
    /// The quad `dy` logical px lower.
    pub(crate) fn lowered(self, dy: f32) -> GlyphQuad {
        GlyphQuad {
            y0: self.y0 + dy,
            y1: self.y1 + dy,
            ..self
        }
    }
}

pub(crate) fn fv_color(c: Color) -> femtovg::Color {
    femtovg::Color::rgbaf(
        f32::from(c.0) / 255.0,
        f32::from(c.1) / 255.0,
        f32::from(c.2) / 255.0,
        c.3,
    )
}

/// The rule `fill_path_with` fills by: even-odd makes a sub-path inside
/// another a hole whichever way it runs.
fn fill_rule(even_odd: bool) -> FillRule {
    if even_odd {
        FillRule::EvenOdd
    } else {
        FillRule::NonZero
    }
}

/// The gradient line of a vertical gradient: down `x` from `y0` to `y1`.
fn gradient_axis(x: f32, y0: f32, y1: f32) -> (f32, f32, f32, f32) {
    (x, y0, x, y1)
}

/// `stops` as femtovg takes them. Its texture of three or more stops, or of
/// two inside the ends, stays transparent past a last stop short of 1, so that
/// colour is repeated at 1.
fn gradient_stops(stops: &[(f32, Color)]) -> Vec<(f32, femtovg::Color)> {
    let mut out: Vec<(f32, femtovg::Color)> = stops
        .iter()
        .map(|&(offset, color)| (offset, fv_color(color)))
        .collect();
    if let Some(&(offset, color)) = out.last() {
        if offset < 1.0 {
            out.push((1.0, color));
        }
    }
    out
}

/// The tree's rounded rect: [`ShapePath::rounded`] through [`fv_path`].
///
/// femtovg's own `rounded_rect` keeps a side whose length is `2r` (a pill, a
/// circle, a 1 px meter fill) as a zero-length line. femtovg 0.27 never merges
/// the repeated point, so the contour reads as concave (a full outward fringe)
/// and the fringe at that point extrudes twice as far: the spike of CEL-D-021.
/// `ShapePath::rounded` leaves such sides out. A radius of zero, negative or
/// NaN is a plain rect, as in femtovg.
fn rounded(rect: Rect, radius: f32) -> Path {
    if radius.is_nan() || radius <= 0.0 {
        let mut path = Path::new();
        path.rect(rect.x, rect.y, rect.w, rect.h);
        return path;
    }
    // An infinite radius asks for the largest corner, which the clamp gives.
    fv_path(&ShapePath::rounded(rect, radius.min(f32::MAX)))
}

/// One femtovg path call, mirrored so a test can read what `fv_path` draws
/// without a GL context. Private to the crate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PathOp {
    Move(f32, f32),
    Line(f32, f32),
    Bezier(f32, f32, f32, f32, f32, f32),
    Close,
}

/// The femtovg calls of `path`, one per segment, in order.
pub(crate) fn ops(path: &ShapePath) -> Vec<PathOp> {
    path.segs()
        .iter()
        .map(|seg| match *seg {
            Seg::Move(x, y) => PathOp::Move(x, y),
            Seg::Line(x, y) => PathOp::Line(x, y),
            Seg::Cubic { c1, c2, to } => PathOp::Bezier(c1.0, c1.1, c2.0, c2.1, to.0, to.1),
            Seg::Close => PathOp::Close,
        })
        .collect()
}

/// A femtovg path of `path`'s sub-paths, each marked `Solid`.
///
/// femtovg takes a solid contour to run counter-clockwise on screen and builds
/// its anti-alias fringe from that: on a clockwise one, as [`ShapePath`] winds
/// them, the whole fringe lies outside and the edge sits one buffer px beyond
/// the geometry (the menu glass that made its capsule grow, CEL-D-024).
/// `Solid` turns a clockwise contour round and leaves a counter-clockwise one
/// as it is. Every contour ends up wound the same way, so under non-zero
/// overlapping ones are still their union.
fn fv_path(path: &ShapePath) -> Path {
    let mut out = Path::new();
    for op in ops(path) {
        match op {
            PathOp::Move(x, y) => {
                out.move_to(x, y);
                out.solidity(Solidity::Solid);
            }
            PathOp::Line(x, y) => out.line_to(x, y),
            PathOp::Bezier(a, b, c, d, x, y) => out.bezier_to(a, b, c, d, x, y),
            PathOp::Close => out.close(),
        }
    }
    out
}

/// A femtovg path of `path` to stroke: its sub-paths as they are written,
/// with no solidity set, so an open one keeps its direction and its ends.
fn fv_line(path: &ShapePath) -> Path {
    let mut out = Path::new();
    for op in ops(path) {
        match op {
            PathOp::Move(x, y) => out.move_to(x, y),
            PathOp::Line(x, y) => out.line_to(x, y),
            PathOp::Bezier(a, b, c, d, x, y) => out.bezier_to(a, b, c, d, x, y),
            PathOp::Close => out.close(),
        }
    }
    out
}

/// The femtovg canvas over the shared GL context.
pub(crate) struct Backend {
    canvas: Canvas<OpenGl>,
    /// The offscreen images of the progressive-blur row, kept while the
    /// pixel size holds.
    row: Option<RowLayers>,
    /// The pixel size an image could not be made for; not retried.
    row_failed: Option<(u32, u32)>,
    /// The offscreen image pairs of group and uniformly blurred layers, one
    /// per pixel size in use; a pair not used in a frame is freed at its
    /// flush.
    blurs: Vec<BlurLayer>,
    /// The pixel size a blur image could not be made for, kept until another
    /// size fails (so a size is tried again later).
    blur_failed: Vec<(u32, u32)>,
    /// Images freed after the next flush: commands recorded this frame may
    /// still read them.
    retired: Vec<ImageId>,
    /// Where drawing goes back to after a layer: the window, or the picture
    /// of `begin_picture`.
    base: RenderTarget,
    /// The layers being drawn into, innermost last.
    targets: Vec<RenderTarget>,
    /// The image pairs of soft scroll edges, apart from `blurs` so a layer
    /// drawn inside an edge never takes the edge's own.
    fades: Vec<FadeLayer>,
    /// The blur strips of scroll edges, only for the blurred mode.
    strips: Vec<StripLayers>,
}

/// The offscreen images of one layer: the content and its blurred copy, which
/// a layer drawn back unfiltered leaves unused.
#[derive(Clone, Copy)]
pub(crate) struct BlurLayer {
    w: u32,
    h: u32,
    src: ImageId,
    out: ImageId,
    used: bool,
}

impl BlurLayer {
    pub(crate) fn size(&self) -> (u32, u32) {
        (self.w, self.h)
    }
}

/// The offscreen images of a blurred row at one pixel size.
#[derive(Clone, Copy)]
pub(crate) struct RowLayers {
    w: u32,
    h: u32,
    src: ImageId,
    blur: [ImageId; 3],
    mask: [ImageId; 4],
    acc: ImageId,
}

impl RowLayers {
    pub(crate) fn size(&self) -> (u32, u32) {
        (self.w, self.h)
    }

    fn ids(self) -> impl Iterator<Item = ImageId> {
        std::iter::once(self.src)
            .chain(self.blur)
            .chain(self.mask)
            .chain(std::iter::once(self.acc))
    }
}

/// Why the backend could not be created.
#[derive(Debug)]
pub(crate) enum BackendInit {
    Renderer(EglError),
    Canvas(GpuError),
}

impl Backend {
    /// Builds the canvas on the current GL context.
    pub(crate) fn new(
        proc_address: &dyn Fn(&str) -> *const c_void,
    ) -> Result<Backend, BackendInit> {
        let renderer = femtovg_renderer(proc_address).map_err(BackendInit::Renderer)?;
        let canvas = Canvas::new(renderer).map_err(|e| BackendInit::Canvas(e.into()))?;
        Ok(Backend {
            canvas,
            row: None,
            row_failed: None,
            blurs: Vec::new(),
            blur_failed: Vec::new(),
            retired: Vec::new(),
            base: RenderTarget::Screen,
            targets: Vec::new(),
            fades: Vec::new(),
            strips: Vec::new(),
        })
    }

    /// Starts a frame of `w`×`h` buffer px at `dpr`, cleared to transparent.
    pub(crate) fn begin(&mut self, w: u32, h: u32, dpr: f32) {
        for b in &mut self.blurs {
            b.used = false;
        }
        for f in &mut self.fades {
            f.used = false;
            f.busy = false;
        }
        for s in &mut self.strips {
            s.used = false;
        }
        self.targets.clear();
        self.canvas.reset();
        self.canvas.set_size(w, h, 1.0);
        self.canvas.scale(dpr, dpr);
        self.canvas.set_global_alpha(1.0);
        self.canvas
            .clear_rect(0, 0, w, h, femtovg::Color::rgbaf(0.0, 0.0, 0.0, 0.0));
    }

    /// Executes the recorded commands on the current framebuffer.
    pub(crate) fn flush(&mut self) {
        self.canvas.flush();
        let (kept, unused): (Vec<BlurLayer>, Vec<BlurLayer>) =
            self.blurs.drain(..).partition(|b| b.used);
        self.blurs = kept;
        let (kept, idle): (Vec<FadeLayer>, Vec<FadeLayer>) =
            self.fades.drain(..).partition(|f| f.used);
        self.fades = kept;
        self.retired.extend(idle.into_iter().map(|f| f.src));
        let (kept, idle): (Vec<StripLayers>, Vec<StripLayers>) =
            self.strips.drain(..).partition(|s| s.used);
        self.strips = kept;
        self.retired
            .extend(idle.into_iter().flat_map(|s| [s.src, s.out]));
        // A frame that blurred nothing forgets the sizes that failed, so the
        // next blur tries them again.
        if self.blurs.is_empty() {
            self.blur_failed.clear();
        }
        self.retired
            .extend(unused.into_iter().flat_map(|b| [b.src, b.out]));
        for id in self.retired.drain(..) {
            self.canvas.delete_image(id);
        }
    }

    /// An empty premultiplied render-target image.
    fn target_image(&mut self, w: u32, h: u32) -> Option<ImageId> {
        self.canvas
            .create_image_empty(
                w as usize,
                h as usize,
                PixelFormat::Rgba8,
                ImageFlags::FLIP_Y | ImageFlags::PREMULTIPLIED,
            )
            .ok()
    }

    /// `n` target images of one size, or none (and nothing leaked).
    fn target_images(&mut self, n: usize, w: u32, h: u32) -> Option<Vec<ImageId>> {
        let mut made = Vec::with_capacity(n);
        for _ in 0..n {
            match self.target_image(w, h) {
                Some(id) => made.push(id),
                None => {
                    self.retired.extend(made);
                    return None;
                }
            }
        }
        Some(made)
    }

    /// The offscreen images for a `w`×`h` px row, kept while the size holds;
    /// a new size frees and remakes them. `None` when an image cannot be
    /// made (the size is then not tried again).
    pub(crate) fn row_layers(&mut self, w: u32, h: u32) -> Option<RowLayers> {
        if let Some(l) = self.row {
            if (l.w, l.h) == (w, h) {
                return Some(l);
            }
            self.retired.extend(l.ids());
            self.row = None;
        }
        if self.row_failed == Some((w, h)) {
            return None;
        }
        let Some(ids) = self.target_images(9, w, h) else {
            self.row_failed = Some((w, h));
            return None;
        };
        let l = RowLayers {
            w,
            h,
            src: ids[0],
            blur: [ids[1], ids[2], ids[3]],
            mask: [ids[4], ids[5], ids[6], ids[7]],
            acc: ids[8],
        };
        self.row = Some(l);
        Some(l)
    }

    fn note_failed(&mut self, size: (u32, u32)) {
        if self.blur_failed.len() >= 4 {
            self.blur_failed.remove(0);
        }
        self.blur_failed.push(size);
    }

    /// The offscreen pair for a `w`×`h` px blurred layer, kept while frames
    /// use it. `None` when an image cannot be made (the size is then not
    /// tried again).
    pub(crate) fn blur_layer(&mut self, w: u32, h: u32) -> Option<BlurLayer> {
        if self.blur_failed.contains(&(w, h)) {
            return None;
        }
        if let Some(b) = self.blurs.iter_mut().find(|b| (b.w, b.h) == (w, h)) {
            b.used = true;
            return Some(*b);
        }
        let Some(ids) = self.target_images(2, w, h) else {
            self.note_failed((w, h));
            return None;
        };
        let b = BlurLayer {
            w,
            h,
            src: ids[0],
            out: ids[1],
            used: true,
        };
        self.blurs.push(b);
        Some(b)
    }

    /// Starts drawing the layer's content into its source image.
    pub(crate) fn begin_blur(&mut self, l: &BlurLayer, origin: (f32, f32), dpr: f32) {
        self.begin_offscreen(l.src, (l.w, l.h), origin, dpr);
    }

    pub(crate) fn end_blur(&mut self) {
        self.end_offscreen();
    }

    /// Blurs the content by `sigma_px` (buffer px) and draws it over `rect`
    /// (logical px) under the current alpha, clip and transform.
    pub(crate) fn draw_blur(&mut self, l: &BlurLayer, sigma_px: f32, rect: Rect) {
        self.canvas
            .filter_image(l.out, ImageFilter::GaussianBlur { sigma: sigma_px }, l.src);
        self.blit(l.out, rect);
    }

    /// Draws the layer's content, unfiltered, over `rect` (logical px) under
    /// the current alpha, clip and transform.
    pub(crate) fn draw_layer(&mut self, l: &BlurLayer, rect: Rect) {
        self.blit(l.src, rect);
    }

    /// Redirects drawing into `image` (`w`×`h` px), cleared: logical
    /// (`ox`, `oy`) is its top-left. Ends with `end_offscreen`.
    fn begin_offscreen(
        &mut self,
        image: ImageId,
        (w, h): (u32, u32),
        origin: (f32, f32),
        dpr: f32,
    ) {
        self.resume_offscreen(image, origin, dpr);
        self.canvas
            .clear_rect(0, 0, w, h, femtovg::Color::rgbaf(0.0, 0.0, 0.0, 0.0));
    }

    /// [`Self::begin_offscreen`] over what `image` already holds.
    fn resume_offscreen(&mut self, image: ImageId, origin: (f32, f32), dpr: f32) {
        self.targets.push(RenderTarget::Image(image));
        self.canvas.set_render_target(RenderTarget::Image(image));
        self.canvas.save();
        self.canvas.reset_transform();
        self.canvas.reset_scissor();
        self.canvas.set_global_alpha(1.0);
        self.canvas.scale(dpr, dpr);
        self.canvas.translate(-origin.0, -origin.1);
    }

    fn end_offscreen(&mut self) {
        self.canvas.restore();
        self.targets.pop();
        self.canvas.set_render_target(self.target());
    }

    /// Redirects drawing into a new `w`×`h` px picture, cleared, with picture
    /// px (`ox`, `oy`) at its top-left; ends with `end_picture`.
    pub(crate) fn begin_picture(
        &mut self,
        (w, h): (u32, u32),
        origin: (f32, f32),
    ) -> Result<ImageHandle, GpuError> {
        let image = self.canvas.create_image_empty(
            w as usize,
            h as usize,
            PixelFormat::Rgba8,
            ImageFlags::FLIP_Y | ImageFlags::PREMULTIPLIED,
        )?;
        self.base = RenderTarget::Image(image);
        self.begin_offscreen(image, (w, h), origin, 1.0);
        Ok(ImageHandle(image))
    }

    /// Runs the picture's commands and reads it back: `w`×`h` premultiplied
    /// RGBA8 texels, rows top first. Drawing goes back to the window and the
    /// picture is freed.
    pub(crate) fn end_picture(
        &mut self,
        picture: ImageHandle,
        (w, h): (u32, u32),
    ) -> Result<Vec<u8>, GpuError> {
        self.canvas.restore();
        self.targets.pop();
        self.flush();
        // The picture's framebuffer is still bound after the flush, which is
        // what femtovg's screenshot reads.
        let shot = self.canvas.screenshot();
        self.base = RenderTarget::Screen;
        self.canvas.set_render_target(RenderTarget::Screen);
        self.retired.push(picture.0);
        let shot = shot?;
        let (got_w, got_h) = (shot.width(), shot.height());
        let rgba: Vec<u8> = shot
            .into_buf()
            .into_iter()
            .flat_map(|p| [p.r, p.g, p.b, p.a])
            .collect();
        if (got_w, got_h) != (w as usize, h as usize) {
            return Err(GpuError(Fault::Texels {
                width: w,
                height: h,
                len: rgba.len(),
            }));
        }
        Ok(rgba)
    }

    /// Starts drawing the row into the source image.
    pub(crate) fn begin_row(&mut self, l: &RowLayers, origin: (f32, f32), dpr: f32) {
        self.begin_offscreen(l.src, (l.w, l.h), origin, dpr);
    }

    pub(crate) fn end_row(&mut self) {
        self.end_offscreen();
    }

    /// Blurs the source into three levels, masks the four levels (sharp,
    /// then the blurs) by `stops` across the window and sums them into the
    /// accumulator. `window_x`/`window_w` are px of the row image; each
    /// level's stops are `(offset 0..=1 across the window, alpha)`.
    pub(crate) fn compose_row(
        &mut self,
        l: &RowLayers,
        sigmas_px: [f32; 3],
        window: (f32, f32),
        stops: &[Vec<(f32, f32)>; 4],
    ) {
        for (blur, sigma) in l.blur.into_iter().zip(sigmas_px) {
            self.canvas
                .filter_image(blur, ImageFilter::GaussianBlur { sigma }, l.src);
        }
        let (w, h) = (l.w as f32, l.h as f32);
        let mut full = Path::new();
        full.rect(0.0, 0.0, w, h);
        let clear = femtovg::Color::rgbaf(0.0, 0.0, 0.0, 0.0);
        let levels = [l.src, l.blur[0], l.blur[1], l.blur[2]];
        for ((level, mask), level_stops) in levels.into_iter().zip(l.mask).zip(stops) {
            self.canvas.set_render_target(RenderTarget::Image(mask));
            self.canvas.save();
            self.canvas.reset_transform();
            self.canvas.reset_scissor();
            self.canvas.set_global_alpha(1.0);
            self.canvas.clear_rect(0, 0, l.w, l.h, clear);
            self.canvas.fill_path(
                &full,
                &Paint::image(level, 0.0, 0.0, w, h, 0.0, 1.0).with_anti_alias(false),
            );
            self.canvas
                .global_composite_operation(CompositeOperation::DestinationIn);
            let colors = level_stops
                .iter()
                .map(|&(offset, alpha)| (offset, femtovg::Color::rgbaf(1.0, 1.0, 1.0, alpha)));
            self.canvas.fill_path(
                &full,
                &Paint::linear_gradient_stops(window.0, 0.0, window.0 + window.1, 0.0, colors)
                    .with_anti_alias(false),
            );
            self.canvas.restore();
        }
        self.canvas.set_render_target(RenderTarget::Image(l.acc));
        self.canvas.save();
        self.canvas.reset_transform();
        self.canvas.reset_scissor();
        self.canvas.set_global_alpha(1.0);
        self.canvas.clear_rect(0, 0, l.w, l.h, clear);
        self.canvas
            .global_composite_operation(CompositeOperation::Lighter);
        for mask in l.mask {
            self.canvas.fill_path(
                &full,
                &Paint::image(mask, 0.0, 0.0, w, h, 0.0, 1.0).with_anti_alias(false),
            );
        }
        self.canvas.restore();
        self.canvas.set_render_target(self.target());
    }

    /// Draws the summed row over `rect` (logical px) as it is.
    pub(crate) fn draw_row(&mut self, l: &RowLayers, rect: Rect) {
        self.blit(l.acc, rect);
    }

    /// Draws `image` stretched over `rect` with no fringe, under the
    /// current alpha, clip and transform.
    fn blit(&mut self, image: ImageId, rect: Rect) {
        let mut path = Path::new();
        path.rect(rect.x, rect.y, rect.w, rect.h);
        self.canvas.fill_path(
            &path,
            &Paint::image(image, rect.x, rect.y, rect.w, rect.h, 0.0, 1.0).with_anti_alias(false),
        );
    }

    pub(crate) fn save(&mut self) {
        self.canvas.save();
    }

    pub(crate) fn restore(&mut self) {
        self.canvas.restore();
    }

    pub(crate) fn set_global_alpha(&mut self, alpha: f32) {
        self.canvas.set_global_alpha(alpha);
    }

    pub(crate) fn translate(&mut self, dx: f32, dy: f32) {
        self.canvas.translate(dx, dy);
    }

    /// Scales by (`sx`, `sy`) about the origin of the current transform.
    pub(crate) fn scale(&mut self, sx: f32, sy: f32) {
        self.canvas.scale(sx, sy);
    }

    pub(crate) fn scale_about(&mut self, cx: f32, cy: f32, s: f32) {
        self.canvas.translate(cx, cy);
        self.canvas.scale(s, s);
        self.canvas.translate(-cx, -cy);
    }

    /// Turns by `degrees` clockwise about (`cx`, `cy`).
    pub(crate) fn rotate_about(&mut self, cx: f32, cy: f32, degrees: f32) {
        self.canvas.translate(cx, cy);
        self.canvas.rotate(degrees.to_radians());
        self.canvas.translate(-cx, -cy);
    }

    pub(crate) fn clip_rounded(&mut self, rect: Rect, radius: f32) {
        self.canvas
            .intersect_rounded_scissor(rect.x, rect.y, rect.w, rect.h, radius.max(0.0));
    }

    pub(crate) fn fill_rounded(&mut self, rect: Rect, radius: f32, color: Color) {
        self.canvas
            .fill_path(&rounded(rect, radius), &Paint::color(fv_color(color)));
    }

    /// The glass's knee over `rect`, on an opaque layer: black at `veil`,
    /// then a grey of `lift` blended as `grey·d + d·(1 - d)`.
    pub(crate) fn knee(&mut self, rect: Rect, veil: f32, lift: f32) {
        let mut path = Path::new();
        path.rect(rect.x, rect.y, rect.w, rect.h);
        self.canvas.save();
        let black = femtovg::Color::rgbaf(0.0, 0.0, 0.0, veil);
        self.canvas
            .fill_path(&path, &Paint::color(black).with_anti_alias(false));
        if lift > 0.0 {
            self.canvas
                .global_composite_blend_func(BlendFactor::DstColor, BlendFactor::OneMinusDstColor);
            let grey = femtovg::Color::rgbaf(lift, lift, lift, 1.0);
            self.canvas
                .fill_path(&path, &Paint::color(grey).with_anti_alias(false));
        }
        self.canvas.restore();
    }

    /// Multiplies what is under the rounded rect by what its fill does not
    /// cover (destination out).
    pub(crate) fn erase_rounded(&mut self, rect: Rect, radius: f32) {
        self.canvas.save();
        self.canvas
            .global_composite_operation(CompositeOperation::DestinationOut);
        self.fill_rounded(rect, radius, Color(0, 0, 0, 1.0));
        self.canvas.restore();
    }

    /// Multiplies what is under `path` (filled non-zero) by what its fill
    /// does not cover (destination out).
    pub(crate) fn erase_path(&mut self, path: &ShapePath) {
        self.canvas.save();
        self.canvas
            .global_composite_operation(CompositeOperation::DestinationOut);
        self.fill_path(path, Color(0, 0, 0, 1.0));
        self.canvas.restore();
    }

    /// Multiplies what is under `area` and outside the closed outline `path`
    /// by what the fill does not cover (destination out). `path` must not
    /// cross itself: the area is taken away even-odd.
    pub(crate) fn erase_outside_path(&mut self, path: &ShapePath, area: Rect) {
        let mut both = ShapePath::new();
        both.move_to(area.x, area.y);
        both.line_to(area.x + area.w, area.y);
        both.line_to(area.x + area.w, area.y + area.h);
        both.line_to(area.x, area.y + area.h);
        both.close();
        both.append(path);
        self.canvas.save();
        self.canvas
            .global_composite_operation(CompositeOperation::DestinationOut);
        self.fill_path_by(&both, Color(0, 0, 0, 1.0), true);
        self.canvas.restore();
    }

    /// Fills `path` non-zero. Every sub-path is solid whichever way it runs
    /// (see [`fv_path`]): overlapping ones are their union and none cuts a
    /// hole.
    pub(crate) fn fill_path(&mut self, path: &ShapePath, color: Color) {
        let paint = Paint::color(fv_color(color)).with_fill_rule(FillRule::NonZero);
        self.canvas.fill_path(&fv_path(path), &paint);
    }

    /// Fills `path` as [`Backend::fill_path`] does, or even-odd when asked.
    /// An even-odd path keeps its contours as written: the winding that
    /// [`fv_path`] normalises is what even-odd ignores.
    pub(crate) fn fill_path_by(&mut self, path: &ShapePath, color: Color, even_odd: bool) {
        if !even_odd {
            return self.fill_path(path, color);
        }
        let paint = Paint::color(fv_color(color)).with_fill_rule(fill_rule(true));
        self.canvas.fill_path(&fv_line(path), &paint);
    }

    /// Fills `path` with a gradient down the line x = 0, y0 (`top`) to y1
    /// (`bottom`); past either end the end colour holds.
    pub(crate) fn fill_path_gradient(
        &mut self,
        path: &ShapePath,
        (y0, top): (f32, Color),
        (y1, bottom): (f32, Color),
        even_odd: bool,
    ) {
        let (x0, y0, x1, y1) = gradient_axis(0.0, y0, y1);
        let paint = Paint::linear_gradient(x0, y0, x1, y1, fv_color(top), fv_color(bottom))
            .with_fill_rule(fill_rule(even_odd));
        let path = if even_odd {
            fv_line(path)
        } else {
            fv_path(path)
        };
        self.canvas.fill_path(&path, &paint);
    }

    /// Fills `rect` with a gradient whose line runs down `rect.x` from `y0`
    /// (colour `top`) to `y1` (colour `bottom`); past either end the end
    /// colour holds.
    pub(crate) fn fill_vertical_gradient(
        &mut self,
        rect: Rect,
        (y0, top): (f32, Color),
        (y1, bottom): (f32, Color),
    ) {
        let (x0, y0, x1, y1) = gradient_axis(rect.x, y0, y1);
        let paint = Paint::linear_gradient(x0, y0, x1, y1, fv_color(top), fv_color(bottom));
        let mut path = Path::new();
        path.rect(rect.x, rect.y, rect.w, rect.h);
        self.canvas.fill_path(&path, &paint);
    }

    /// Fills the rounded rect with a gradient along the line `from`..`to`
    /// through `stops`; no stops fill nothing.
    pub(crate) fn fill_gradient(
        &mut self,
        rect: Rect,
        radius: f32,
        from: (f32, f32),
        to: (f32, f32),
        stops: &[(f32, Color)],
    ) {
        let stops = gradient_stops(stops);
        // femtovg paints a gradient without stops black.
        if stops.is_empty() {
            return;
        }
        let paint = Paint::linear_gradient_stops(from.0, from.1, to.0, to.1, stops);
        self.canvas.fill_path(&rounded(rect, radius), &paint);
    }

    /// Strokes `path` `width` wide, centred on it, with round caps and
    /// round joins; an open sub-path stays open. femtovg stencils a stroke,
    /// so one that crosses itself is still drawn once.
    pub(crate) fn stroke_path(&mut self, path: &ShapePath, width: f32, color: Color) {
        let paint = Paint::color(fv_color(color))
            .with_line_width(width)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);
        self.canvas.stroke_path(&fv_line(path), &paint);
    }

    /// Fills the rounded rect with `color` fading to nothing inwards: half
    /// strength at the edge, none `depth` px inside it (an inset blur's glow).
    pub(crate) fn fill_inner_glow(&mut self, rect: Rect, radius: f32, depth: f32, color: Color) {
        let clear = Color(color.0, color.1, color.2, 0.0);
        let paint = Paint::box_gradient(
            rect.x,
            rect.y,
            rect.w,
            rect.h,
            radius,
            2.0 * depth,
            fv_color(clear),
            fv_color(color),
        );
        self.canvas.fill_path(&rounded(rect, radius), &paint);
    }

    /// Fills what the rounded rect has and the same rect moved by (`dx`, `dy`)
    /// has not, inside the rounded rect: a crescent that is `dx` wide on the
    /// side the move leaves and thins to nothing at the two corners.
    pub(crate) fn fill_crescent(
        &mut self,
        rect: Rect,
        radius: f32,
        (dx, dy): (f32, f32),
        color: Color,
    ) {
        let reach = dx.abs().max(dy.abs()) + 2.0;
        let mut path = ShapePath::new();
        path.move_to(rect.x - reach, rect.y - reach);
        path.line_to(rect.x + rect.w + reach, rect.y - reach);
        path.line_to(rect.x + rect.w + reach, rect.y + rect.h + reach);
        path.line_to(rect.x - reach, rect.y + rect.h + reach);
        path.close();
        path.rounded_rect(
            Rect {
                x: rect.x + dx,
                y: rect.y + dy,
                ..rect
            },
            radius,
        );
        self.canvas.save();
        self.clip_rounded(rect, radius);
        self.fill_path_by(&path, color, true);
        self.canvas.restore();
    }

    /// A rounded outline of `width` centred on the rect edge.
    pub(crate) fn stroke_rounded(&mut self, rect: Rect, radius: f32, width: f32, color: Color) {
        let paint = Paint::color(fv_color(color)).with_line_width(width);
        self.canvas.stroke_path(&rounded(rect, radius), &paint);
    }

    /// Fills a rounded rect with `image` mapped onto `placement`, multiplied
    /// by `tint`.
    pub(crate) fn fill_image(
        &mut self,
        rect: Rect,
        radius: f32,
        image: ImageHandle,
        placement: Rect,
        tint: Color,
    ) {
        let paint = Paint::image_tint(
            image.0,
            placement.x,
            placement.y,
            placement.w,
            placement.h,
            0.0,
            fv_color(tint),
        );
        self.canvas.fill_path(&rounded(rect, radius), &paint);
    }

    /// Draws `image` stretched exactly over `rect` with no tint and no
    /// antialiased fringe, so its edge texels are not blended with the
    /// clear colour (the wallpaper).
    pub(crate) fn blit_image(&mut self, rect: Rect, image: ImageHandle) {
        self.fill_image_plain(rect, image, rect);
    }

    /// Fills `rect` with `image` mapped onto `placement`, with no antialiased
    /// fringe.
    pub(crate) fn fill_image_plain(&mut self, rect: Rect, image: ImageHandle, placement: Rect) {
        let paint = Paint::image(
            image.0,
            placement.x,
            placement.y,
            placement.w,
            placement.h,
            0.0,
            1.0,
        )
        .with_anti_alias(false);
        let mut path = Path::new();
        path.rect(rect.x, rect.y, rect.w, rect.h);
        self.canvas.fill_path(&path, &paint);
    }

    /// Uploads `width`×`height` RGBA texels as a new texture.
    pub(crate) fn create_image(
        &mut self,
        width: u32,
        height: u32,
        rgba: &[u8],
        kind: ImageKind,
    ) -> Result<ImageHandle, GpuError> {
        let img = texels(width, height, rgba)?;
        self.canvas
            .create_image(ImageSource::Rgba(img), kind.flags())
            .map(ImageHandle)
            .map_err(GpuError::from)
    }

    /// Wraps the GL texture `name` of `width`×`height` RGBA8 texels, which
    /// the caller owns and deletes, as an image; `delete_image` forgets it
    /// without deleting the texture.
    pub(crate) fn adopt_texture(
        &mut self,
        name: std::num::NonZeroU32,
        width: u32,
        height: u32,
    ) -> Result<ImageHandle, GpuError> {
        let info = femtovg::ImageInfo::new(
            ImageFlags::empty(),
            width as usize,
            height as usize,
            PixelFormat::Rgba8,
        );
        self.canvas
            .create_image_from_native_texture(glow::NativeTexture(name), info)
            .map(ImageHandle)
            .map_err(GpuError::from)
    }

    /// An empty `size`×`size` RGBA page for the glyph atlas.
    pub(crate) fn create_atlas(&mut self, size: u32) -> Result<ImageHandle, GpuError> {
        self.canvas
            .create_image_empty(
                size as usize,
                size as usize,
                PixelFormat::Rgba8,
                ImageFlags::empty(),
            )
            .map(ImageHandle)
            .map_err(GpuError::from)
    }

    /// Replaces a `width`×`height` region of a texture at (`x`, `y`).
    pub(crate) fn update_image(
        &mut self,
        image: ImageHandle,
        (x, y): (u32, u32),
        (width, height): (u32, u32),
        rgba: &[u8],
    ) -> Result<(), GpuError> {
        let img = texels(width, height, rgba)?;
        self.canvas
            .update_image(image.0, ImageSource::Rgba(img), x as usize, y as usize)
            .map_err(GpuError::from)
    }

    pub(crate) fn delete_image(&mut self, image: ImageHandle) {
        self.canvas.delete_image(image.0);
    }

    /// Draws atlas quads under the current alpha: coverage glyphs through
    /// femtovg's glyph path in `color`; colour glyphs (emoji) as image fills
    /// of the page, because the glyph path's colour texture discards the
    /// paint alpha (and with it `opacity`), while an image fill honours it.
    pub(crate) fn draw_glyphs(
        &mut self,
        atlas: ImageHandle,
        coverage: Vec<GlyphQuad>,
        colored: Vec<GlyphQuad>,
        color: Color,
    ) {
        if !coverage.is_empty() {
            let commands = GlyphDrawCommands {
                alpha_glyphs: vec![DrawCommand {
                    image_id: atlas.0,
                    quads: coverage
                        .into_iter()
                        .map(|q| Quad {
                            x0: q.x0,
                            y0: q.y0,
                            s0: q.s0,
                            t0: q.t0,
                            x1: q.x1,
                            y1: q.y1,
                            s1: q.s1,
                            t1: q.t1,
                        })
                        .collect(),
                }],
                color_glyphs: Vec::new(),
            };
            self.canvas
                .draw_glyph_commands(commands, &Paint::color(fv_color(color)));
        }
        for quad in colored {
            let Some(page) = page_placement(&quad) else {
                continue;
            };
            let cell = Rect {
                x: quad.x0,
                y: quad.y0,
                w: quad.x1 - quad.x0,
                h: quad.y1 - quad.y0,
            };
            // No fringe, as the coverage glyphs have none: the strips of a
            // faded colour glyph would show a seam where two of them meet.
            self.fill_image_plain(cell, atlas, page);
        }
    }
}

/// Where the whole atlas page lies, in the quad's coordinates, so that an
/// image fill of the quad's rect samples exactly its cell.
fn page_placement(q: &GlyphQuad) -> Option<Rect> {
    let (ds, dt) = (q.s1 - q.s0, q.t1 - q.t0);
    if ds <= 0.0 || dt <= 0.0 {
        return None;
    }
    let w = (q.x1 - q.x0) / ds;
    let h = (q.y1 - q.y0) / dt;
    Some(Rect {
        x: q.x0 - q.s0 * w,
        y: q.y0 - q.t0 * h,
        w,
        h,
    })
}

#[cfg(test)]
mod tests {
    use femtovg::Verb;

    use super::*;
    use crate::theme::{Role, Theme};

    #[test]
    fn a_path_converts_segment_for_segment() {
        let mut path = ShapePath::new();
        path.move_to(1.0, 2.0);
        path.line_to(3.0, 4.0);
        path.cubic_to((5.0, 6.0), (7.0, 8.0), (9.0, 10.0));
        path.close();
        path.move_to(11.0, 12.0);
        path.close();
        assert_eq!(
            ops(&path),
            vec![
                PathOp::Move(1.0, 2.0),
                PathOp::Line(3.0, 4.0),
                PathOp::Bezier(5.0, 6.0, 7.0, 8.0, 9.0, 10.0),
                PathOp::Close,
                PathOp::Move(11.0, 12.0),
                PathOp::Close,
            ]
        );
        assert!(ops(&ShapePath::new()).is_empty());
    }

    /// The femtovg verbs of `path` as [`PathOp`]s, and whether a `Solid`
    /// verb closes it.
    fn verbs(path: &Path) -> (Vec<PathOp>, bool) {
        let mut out = Vec::new();
        let mut solid = false;
        for verb in path.verbs() {
            match verb {
                Verb::MoveTo(x, y) => out.push(PathOp::Move(x, y)),
                Verb::LineTo(x, y) => out.push(PathOp::Line(x, y)),
                Verb::BezierTo(a, b, c, d, x, y) => out.push(PathOp::Bezier(a, b, c, d, x, y)),
                Verb::Close => out.push(PathOp::Close),
                Verb::Solid => solid = true,
                Verb::Hole => panic!("a hole in a rounded rect"),
            }
        }
        (out, solid)
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn a_path_to_stroke_keeps_its_open_ends_and_sets_no_solidity() {
        let mut path = ShapePath::new();
        path.move_to(1.0, 2.0);
        path.line_to(3.0, 4.0);
        path.cubic_to((5.0, 6.0), (7.0, 8.0), (9.0, 10.0));
        path.move_to(11.0, 12.0);
        path.line_to(13.0, 14.0);
        path.close();
        let (drawn, solid) = verbs(&fv_line(&path));
        assert_eq!(drawn, ops(&path));
        // A solid sub-path may be turned round to fix its winding: a stroke
        // that is drawn from its start must not be.
        assert!(!solid);
        let (_, solid) = verbs(&fv_path(&path));
        assert!(solid);
    }

    #[test]
    fn the_tree_rounded_rect_is_the_shape_path_one_marked_solid() {
        // A 1 px meter fill (h = 2r after the clamp), a pill, a circle and a
        // card: every one is `ShapePath::rounded`, so no side of zero length
        // reaches femtovg, and `Solid` makes femtovg wind it as convex.
        for (r, radius) in [
            (rect(10.0, 23.16, 4.0, 0.84), 2.0),
            (rect(0.0, 0.0, 120.0, 40.0), 20.0),
            (rect(5.0, 5.0, 8.0, 8.0), 4.0),
            (rect(0.0, 0.0, 300.0, 200.0), 12.0),
        ] {
            let (got, solid) = verbs(&rounded(r, radius));
            assert_eq!(got, ops(&ShapePath::rounded(r, radius)), "{r:?}");
            assert!(solid, "{r:?}");
        }
        let dot = rect(5.0, 5.0, 8.0, 8.0);
        assert_eq!(
            verbs(&rounded(dot, f32::INFINITY)).0,
            ops(&ShapePath::rounded(dot, 4.0))
        );
    }

    #[test]
    fn a_short_meter_fill_has_no_zero_length_side() {
        let (got, _) = verbs(&rounded(rect(10.0, 23.16, 4.0, 0.84), 2.0));
        let mut at = (0.0, 0.0);
        for op in &got {
            match *op {
                PathOp::Move(x, y) => at = (x, y),
                PathOp::Line(x, y) => {
                    let len = (x - at.0).hypot(y - at.1);
                    assert!(len >= 0.01, "line of {len} to {x},{y} in {got:?}");
                    at = (x, y);
                }
                PathOp::Bezier(.., x, y) => at = (x, y),
                PathOp::Close => {}
            }
        }
        // Top side, two end caps of two quarter cubics each, bottom side.
        let lines = got
            .iter()
            .filter(|op| matches!(op, PathOp::Line(..)))
            .count();
        let cubics = got
            .iter()
            .filter(|op| matches!(op, PathOp::Bezier(..)))
            .count();
        assert_eq!((lines, cubics), (2, 4), "{got:?}");
    }

    #[test]
    fn a_square_cornered_tree_rect_is_a_plain_rect() {
        for radius in [0.0, -3.0, f32::NAN] {
            let (got, solid) = verbs(&rounded(rect(1.0, 2.0, 30.0, 4.0), radius));
            assert_eq!(
                got,
                vec![
                    PathOp::Move(1.0, 2.0),
                    PathOp::Line(1.0, 6.0),
                    PathOp::Line(31.0, 6.0),
                    PathOp::Line(31.0, 2.0),
                    PathOp::Close,
                ],
                "{radius}"
            );
            assert!(!solid, "{radius}");
        }
    }

    #[test]
    fn a_glass_path_contour_reaches_femtovg_as_the_trees_rounded_rect_does() {
        // A capsule at rest is the tree's rounded rect; with its menu it is
        // the first contour of the glass path, the window the second. Both
        // must reach femtovg with the same verbs, winding included, or the
        // edge moves and the capsule grows as the menu opens (CEL-D-024):
        // femtovg 0.27 puts the whole fringe of a clockwise contour outside.
        let capsule = rect(100.0, 8.0, 400.0, 40.0);
        let window = rect(180.0, 56.0, 320.0, 200.0);
        let mut joined = ShapePath::rounded(capsule, 20.0);
        joined.rounded_rect(window, 20.0);
        let all = |path: Path| path.verbs().map(|v| format!("{v:?}")).collect::<Vec<_>>();
        let mut tree = all(rounded(capsule, 20.0));
        tree.extend(all(rounded(window, 20.0)));
        assert_eq!(all(fv_path(&joined)), tree);
    }

    #[test]
    fn color_converts_to_femtovg_keeping_alpha() {
        let theme = Theme::dark();
        let c = fv_color(theme.color(Role::Divider));
        assert!((c.a - 22.0 / 255.0).abs() < 1e-6);
        // The card is a translucent white (level 1): colour and alpha both kept.
        let c = fv_color(theme.color(Role::Card));
        assert!((c.a - 17.0 / 255.0).abs() < 1e-6);
        assert_eq!((c.r, c.g, c.b), (1.0, 1.0, 1.0));
        let c = fv_color(theme.color(Role::Canvas));
        assert_eq!(c.a, 1.0);
        assert!((c.r - 16.0 / 255.0).abs() < 1e-6);
        assert!((c.b - 21.0 / 255.0).abs() < 1e-6);
        let c = fv_color(Color(255, 255, 255, 0.5));
        assert_eq!((c.r, c.g, c.b, c.a), (1.0, 1.0, 1.0, 0.5));
    }

    #[test]
    fn a_vertical_gradient_axis_is_set_apart_from_the_rect() {
        let rect = Rect {
            x: 10.0,
            y: 52.0,
            w: 300.0,
            h: 148.0,
        };
        assert_eq!(
            gradient_axis(rect.x, 52.0, 200.0),
            (10.0, 52.0, 10.0, 200.0)
        );
    }

    #[test]
    fn even_odd_names_the_rule_that_leaves_a_hole_and_the_gradient_runs_down() {
        assert!(matches!(fill_rule(true), FillRule::EvenOdd));
        assert!(matches!(fill_rule(false), FillRule::NonZero));
        assert_eq!(gradient_axis(0.0, 3.0, 9.0), (0.0, 3.0, 0.0, 9.0));
    }

    #[test]
    fn a_gradient_that_stops_short_holds_its_last_colour() {
        let (a, b) = (Color(255, 0, 0, 1.0), Color(0, 0, 255, 0.5));
        assert_eq!(
            gradient_stops(&[(0.0, a), (0.55, b)]),
            vec![(0.0, fv_color(a)), (0.55, fv_color(b)), (1.0, fv_color(b))]
        );
        assert_eq!(
            gradient_stops(&[(0.2, a), (1.0, b)]),
            vec![(0.2, fv_color(a)), (1.0, fv_color(b))]
        );
        assert!(gradient_stops(&[]).is_empty());
    }

    #[test]
    fn texels_refuse_empty_and_mismatched_sizes() {
        assert!(texels(2, 1, &[0; 8]).is_ok());
        assert!(matches!(
            texels(0, 1, &[]),
            Err(GpuError(Fault::Texels { .. }))
        ));
        assert!(matches!(
            texels(2, 1, &[0; 7]),
            Err(GpuError(Fault::Texels { .. }))
        ));
        assert!(matches!(
            texels(u32::MAX, u32::MAX, &[]),
            Err(GpuError(Fault::Texels { .. }))
        ));
    }

    #[test]
    fn a_colour_glyph_fill_maps_the_page_onto_its_cell() {
        // A 20×20 texel cell at (512, 256) of the 1024 page, drawn at
        // (10, 30) logical px at dpr 2 (10×10 logical).
        let quad = GlyphQuad {
            x0: 10.0,
            y0: 30.0,
            x1: 20.0,
            y1: 40.0,
            s0: 512.0 / 1024.0,
            t0: 256.0 / 1024.0,
            s1: 532.0 / 1024.0,
            t1: 276.0 / 1024.0,
        };
        let page = page_placement(&quad).expect("a non-empty cell");
        assert_eq!((page.w, page.h), (512.0, 512.0), "1024 texels at dpr 2");
        assert_eq!((page.x, page.y), (10.0 - 256.0, 30.0 - 128.0));
        let empty = GlyphQuad {
            s1: quad.s0,
            ..quad
        };
        assert!(page_placement(&empty).is_none());
    }
}
