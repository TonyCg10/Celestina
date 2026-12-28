//! The offscreen images of a soft scroll edge: the content is drawn into one,
//! its bands are faded there (and blurred in small strips), and it is drawn back.

use femtovg::{CompositeOperation, ImageFilter, ImageId, Paint, Path, RenderTarget};

use super::Backend;
use crate::{Color, Rect};

/// The blurred copy's opacity half way down a band; it is nothing at both of
/// the band's ends, so the edge still reaches zero and no line shows inside.
const BLUR_PEAK: f32 = 0.5;

/// The image a scrolled body is drawn into, kept while frames use it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FadeLayer {
    pub(super) w: u32,
    pub(super) h: u32,
    pub(super) src: ImageId,
    pub(super) used: bool,
    /// A scroll edge is drawing into it.
    pub(super) busy: bool,
}

impl FadeLayer {
    pub(crate) fn size(&self) -> (u32, u32) {
        (self.w, self.h)
    }
}

/// The two small images a band is blurred in: its content, and the blur.
#[derive(Clone, Copy, Debug)]
pub(super) struct StripLayers {
    pub(super) w: u32,
    pub(super) h: u32,
    pub(super) src: ImageId,
    pub(super) out: ImageId,
    pub(super) used: bool,
}

/// How the bands are blurred: the strips are `1 / k` of the layer's
/// resolution and `height` px tall, hold `pad` logical px of content past
/// their band and are blurred by `sigma` of their own px.
#[derive(Clone, Copy, Debug)]
pub(crate) struct EdgeBlur {
    pub k: u32,
    pub sigma: f32,
    pub pad: f32,
    pub height: u32,
}

/// A band of a scroll edge in logical px: where its content is gone (`outer`)
/// and where it is whole (`inner`), both heights down the window.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Band {
    pub rect: Rect,
    pub outer: f32,
    pub inner: f32,
}

impl Backend {
    /// Where drawing goes now: the innermost layer, else the frame.
    pub(super) fn target(&self) -> RenderTarget {
        self.targets.last().copied().unwrap_or(self.base)
    }

    /// A free image of at least `w`×`h` px, and not much larger, for a
    /// scroll edge: one that no enclosing scroll edge is drawing into.
    pub(crate) fn fade_layer(&mut self, w: u32, h: u32, slack: u32) -> Option<FadeLayer> {
        let fits = |have: u32, need: u32| have >= need && have - need <= slack;
        if let Some(l) = self
            .fades
            .iter_mut()
            .find(|l| fits(l.w, w) && fits(l.h, h) && !l.busy)
        {
            l.used = true;
            l.busy = true;
            return Some(*l);
        }
        if self.blur_failed.contains(&(w, h)) {
            return None;
        }
        let Some(ids) = self.target_images(1, w, h) else {
            self.note_failed((w, h));
            return None;
        };
        let layer = FadeLayer {
            w,
            h,
            src: ids[0],
            used: true,
            busy: true,
        };
        self.fades.push(layer);
        Some(layer)
    }

    fn strip_layers(&mut self, w: u32, h: u32) -> Option<StripLayers> {
        if let Some(s) = self.strips.iter_mut().find(|s| (s.w, s.h) == (w, h)) {
            s.used = true;
            return Some(*s);
        }
        if self.blur_failed.contains(&(w, h)) {
            return None;
        }
        let Some(ids) = self.target_images(2, w, h) else {
            self.note_failed((w, h));
            return None;
        };
        let strip = StripLayers {
            w,
            h,
            src: ids[0],
            out: ids[1],
            used: true,
        };
        self.strips.push(strip);
        Some(strip)
    }

    pub(crate) fn begin_fade(&mut self, l: &FadeLayer, origin: (f32, f32), dpr: f32) {
        self.begin_offscreen(l.src, (l.w, l.h), origin, dpr);
    }

    pub(crate) fn draw_fade(&mut self, l: &FadeLayer, rect: Rect) {
        self.blit(l.src, rect);
    }

    /// Gives the image back once its content has been drawn.
    pub(crate) fn release_fade(&mut self, layer: &FadeLayer) {
        if let Some(l) = self.fades.iter_mut().find(|l| l.src == layer.src) {
            l.busy = false;
        }
    }

    /// Fades the content under way (in `layer`, whose pixels start at logical
    /// `origin`, at `dpr`) out over each band. With `blur` the band also gets
    /// a blurred copy of its content.
    pub(crate) fn fade_bands(
        &mut self,
        layer: &FadeLayer,
        origin: (f32, f32),
        dpr: f32,
        bands: &[Band],
        blur: Option<EdgeBlur>,
    ) {
        let clear = femtovg::Color::rgbaf(1.0, 1.0, 1.0, 0.0);
        // The copies are taken before the content is faded, and laid on after.
        for band in bands {
            let strip = blur.and_then(|b| {
                let w = layer.w.div_ceil(b.k);
                Some((self.strip_layers(w, b.height)?, b))
            });
            let copy = strip
                .map(|(strip, b)| (strip, self.blur_band(layer, origin, dpr, band, &strip, b)));
            self.canvas.save();
            self.canvas
                .global_composite_operation(CompositeOperation::DestinationIn);
            let whole = femtovg::Color::rgbaf(1.0, 1.0, 1.0, 1.0);
            let paint = Paint::linear_gradient(0.0, band.outer, 0.0, band.inner, clear, whole)
                .with_anti_alias(false);
            self.canvas.fill_path(&rect_path(band.rect), &paint);
            self.canvas.restore();
            if let Some((strip, at)) = copy {
                let paint = Paint::image(strip.out, at.x, at.y, at.w, at.h, 0.0, 1.0)
                    .with_anti_alias(false);
                self.canvas.fill_path(&rect_path(band.rect), &paint);
            }
        }
    }

    /// Blurs `band`'s content into `strip.out`, nothing at the band's ends;
    /// the logical rect the strip maps to.
    fn blur_band(
        &mut self,
        layer: &FadeLayer,
        (ox, oy): (f32, f32),
        dpr: f32,
        band: &Band,
        strip: &StripLayers,
        blur: EdgeBlur,
    ) -> Rect {
        let scale = dpr / blur.k as f32;
        let at = Rect {
            x: ox,
            y: band.rect.y - blur.pad,
            w: strip.w as f32 / scale,
            h: strip.h as f32 / scale,
        };
        let (lw, lh) = (layer.w as f32 / dpr, layer.h as f32 / dpr);
        self.begin_offscreen(strip.src, (strip.w, strip.h), (at.x, at.y), scale);
        let paint = Paint::image(layer.src, ox, oy, lw, lh, 0.0, 1.0).with_anti_alias(false);
        self.canvas.fill_path(&rect_path(at), &paint);
        self.end_offscreen();
        self.canvas.filter_image(
            strip.out,
            ImageFilter::GaussianBlur { sigma: blur.sigma },
            strip.src,
        );
        self.resume_offscreen(strip.out, (at.x, at.y), scale);
        self.canvas
            .global_composite_operation(CompositeOperation::DestinationIn);
        let clear = femtovg::Color::rgbaf(1.0, 1.0, 1.0, 0.0);
        let peak = femtovg::Color::rgbaf(1.0, 1.0, 1.0, BLUR_PEAK);
        let mid = (band.outer + band.inner) / 2.0;
        for (from, to, a, b) in [
            (band.outer, mid, clear, peak),
            (mid, band.inner, peak, clear),
        ] {
            let half = Rect {
                y: from.min(to),
                h: (to - from).abs(),
                ..band.rect
            };
            let paint = Paint::linear_gradient(0.0, from, 0.0, to, a, b).with_anti_alias(false);
            self.canvas.fill_path(&rect_path(half), &paint);
        }
        self.end_offscreen();
        at
    }

    /// The shade of a scroll edge: `colour` at `outer`, nothing at `inner`.
    pub(crate) fn shade_band(&mut self, band: Band, colour: Color) {
        let gone = Color(colour.0, colour.1, colour.2, 0.0);
        if band.outer <= band.inner {
            self.fill_vertical_gradient(band.rect, (band.outer, colour), (band.inner, gone));
        } else {
            self.fill_vertical_gradient(band.rect, (band.inner, gone), (band.outer, colour));
        }
    }
}

fn rect_path(rect: Rect) -> Path {
    let mut path = Path::new();
    path.rect(rect.x, rect.y, rect.w, rect.h);
    path
}
