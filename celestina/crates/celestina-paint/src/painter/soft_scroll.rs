//! The soft edge of a scrolled body: its content fades, darkens or blurs at
//! the top and bottom where more of it is hidden, instead of a hard cut.

use super::{blur_plan, Painter};
use crate::{
    backend::{Band, EdgeBlur},
    Color, EdgeMode, Rect,
};

/// The layer and strip sides are whole multiples of this many px, so a window
/// that morphs or grows keeps its images over many frames.
const SIDE_STEP: u32 = 256;

/// `px` rounded up to [`SIDE_STEP`], never past the GPU's `max`.
fn stable_side(px: u32, max: u32) -> u32 {
    px.div_ceil(SIDE_STEP)
        .saturating_mul(SIDE_STEP)
        .min(max)
        .max(px)
}

/// The blur of a `height` px edge with `sigma` logical px at `dpr`: drawn
/// small enough for the filter's strongest sigma, with three sigmas of
/// content past the band.
fn edge_blur(height: f32, sigma: f32, dpr: f32) -> Option<EdgeBlur> {
    let sigma_px = sigma * dpr;
    if !(sigma_px.is_finite() && sigma_px > 0.0) {
        return None;
    }
    let (k, small) = blur_plan(sigma_px);
    let tall = ((height + 6.0 * sigma) * dpr / k as f32).ceil() as u32;
    Some(EdgeBlur {
        k,
        sigma: small,
        pad: 3.0 * sigma,
        height: tall.max(1),
    })
}

/// The bands of `window` for `height` px edges over content hidden `above`
/// and `below` it: each as tall as what is hidden, up to `height`.
fn bands(window: Rect, height: f32, (above, below): (f32, f32)) -> Vec<Band> {
    let size = |hidden: f32| {
        let size = hidden.min(height).min(window.h / 2.0);
        (size >= 0.5).then_some(size)
    };
    let mut bands = Vec::new();
    if let Some(h) = size(above) {
        bands.push(Band {
            rect: Rect { h, ..window },
            outer: window.y,
            inner: window.y + h,
        });
    }
    if let Some(h) = size(below) {
        let end = window.y + window.h;
        bands.push(Band {
            rect: Rect {
                y: end - h,
                h,
                ..window
            },
            outer: end,
            inner: end - h,
        });
    }
    bands
}

impl Painter {
    /// Draws `draw`, the content of the scrolled `window` (corner `radius`),
    /// with the person's soft edge over it where `hidden` (px above, px
    /// below) says there is more. With the edge off, nothing hidden or no
    /// image to draw in, it draws plainly and costs nothing more.
    pub fn soft_scroll(
        &mut self,
        window: Rect,
        radius: f32,
        hidden: (f32, f32),
        draw: &mut dyn FnMut(&mut Painter),
    ) {
        let edge = self.theme.scroll_edge;
        let bands = bands(window, edge.height, hidden);
        if edge.mode == EdgeMode::None || bands.is_empty() || window.w <= 0.0 {
            draw(self);
            return;
        }
        if edge.mode == EdgeMode::Shade {
            draw(self);
            let shade = Color(0, 0, 0, edge.shade.clamp(0.0, 1.0));
            self.push_clip(window, radius);
            for band in bands {
                self.backend.shade_band(band, shade);
            }
            self.pop_clip();
            return;
        }
        let dpr = self.dpr;
        let max = self.max_texture_side;
        let made = super::layer_px(window, dpr, max).and_then(|(w, h, origin)| {
            let (w, h) = (stable_side(w, max), stable_side(h, max));
            Some((self.backend.fade_layer(w, h, SIDE_STEP)?, origin))
        });
        let Some((layer, origin)) = made else {
            draw(self);
            return;
        };
        self.push_state();
        self.backend.begin_fade(&layer, origin, dpr);
        self.alpha.current = 1.0;
        draw(self);
        let blur = (edge.mode == EdgeMode::FadeBlur)
            .then(|| edge_blur(edge.height, edge.blur, dpr))
            .flatten();
        self.backend.fade_bands(&layer, origin, dpr, &bands, blur);
        self.backend.end_blur();
        self.pop_state();
        let (w, h) = layer.size();
        let drawn = Rect {
            x: origin.0,
            y: origin.1,
            w: w as f32 / dpr,
            h: h as f32 / dpr,
        };
        self.push_clip(window, radius);
        self.backend.draw_fade(&layer, drawn);
        self.pop_clip();
        self.backend.release_fade(&layer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Rect = Rect {
        x: 0.0,
        y: 100.0,
        w: 200.0,
        h: 300.0,
    };

    #[test]
    fn a_morphing_window_keeps_its_layer() {
        assert_eq!(stable_side(300, 16_384), stable_side(500, 16_384));
        assert_eq!(stable_side(16_300, 16_384), 16_384);
    }

    #[test]
    fn the_blur_stays_within_the_filter_at_any_scale() {
        for dpr in [1.0, 1.5, 2.0, 3.0] {
            let blur = edge_blur(28.0, 5.0, dpr).unwrap();
            assert!(blur.sigma <= 8.0, "{blur:?}");
            assert!((blur.sigma * blur.k as f32 - 5.0 * dpr).abs() < 1e-3);
        }
        assert!(edge_blur(28.0, 0.0, 2.0).is_none());
    }

    #[test]
    fn a_band_grows_with_what_is_hidden_up_to_the_height() {
        assert!(bands(WINDOW, 28.0, (0.0, 0.0)).is_empty());
        let top = bands(WINDOW, 28.0, (10.0, 0.0));
        assert_eq!((top.len(), top[0].rect.h, top[0].inner), (1, 10.0, 110.0));
        let both = bands(WINDOW, 28.0, (500.0, 500.0));
        assert_eq!(both[0].rect.h, 28.0);
        assert_eq!((both[1].outer, both[1].inner), (400.0, 372.0));
    }
}
