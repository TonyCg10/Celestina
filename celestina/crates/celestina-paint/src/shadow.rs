//! The shadow a surface's own glass casts on what is under it, paint only
//! (direction §5.1, IDN-4): one blurred layer holding every caster, bounded
//! to where the casters' shadows reach. A box shadow falls outside its box
//! alone; the caller erases the glass it paints next
//! ([`Painter::erase_rounded`], [`Painter::erase_path`]) before painting it.
#![forbid(unsafe_code)]

use celestina_wayland::Rect;

use crate::color::Color;
use crate::painter::Painter;

/// The grid a shadow layer's edges snap out to, logical px. The painter
/// keeps a blur image per size, so a shape that grows a little every frame
/// asks for a new size only when it crosses a step.
const LAYER_STEP: f32 = 32.0;

/// A box shadow: how far below its caster, its CSS blur radius (twice the
/// Gaussian's sigma) and its colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub offset_y: f32,
    pub blur: f32,
    pub color: Color,
}

/// A shape that casts: a rounded rect and how much of its shadow shows,
/// 0..=1 (its glass's opacity).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Caster {
    pub rect: Rect,
    pub radius: f32,
    pub weight: f32,
}

impl Shadow {
    /// The Gaussian's sigma: a CSS blur radius is twice it.
    #[must_use]
    pub fn sigma(&self) -> f32 {
        self.blur / 2.0
    }

    /// The layer the shadow of `casters` is drawn in: each caster that shows
    /// lowered by the offset and grown by the blur's reach (3 sigma), their
    /// bounds snapped out to a grid of `LAYER_STEP` px and cut to `bounds`.
    /// `None` when nothing casts there.
    #[must_use]
    pub fn layer(&self, casters: &[Caster], bounds: Rect) -> Option<Rect> {
        let reach = 3.0 * self.sigma();
        let mut out: Option<(f32, f32, f32, f32)> = None;
        for c in casters.iter().filter(|c| casts(c)) {
            let r = c.rect;
            let (x0, y0) = (r.x - reach, r.y + self.offset_y - reach);
            let (x1, y1) = (r.x + r.w + reach, r.y + self.offset_y + r.h + reach);
            out = Some(match out {
                None => (x0, y0, x1, y1),
                Some((l, t, rt, b)) => (l.min(x0), t.min(y0), rt.max(x1), b.max(y1)),
            });
        }
        let (x0, y0, x1, y1) = out?;
        let down = |v: f32| (v / LAYER_STEP).floor() * LAYER_STEP;
        let up = |v: f32| (v / LAYER_STEP).ceil() * LAYER_STEP;
        let x0 = down(x0).max(bounds.x);
        let y0 = down(y0).max(bounds.y);
        let x1 = up(x1).min(bounds.x + bounds.w);
        let y1 = up(y1).min(bounds.y + bounds.h);
        (x1 > x0 && y1 > y0).then_some(Rect {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        })
    }
}

/// Whether `c` casts anything: some weight and some area.
fn casts(c: &Caster) -> bool {
    c.weight > 0.0 && c.rect.w > 0.0 && c.rect.h > 0.0
}

impl Painter {
    /// Draws the shadow `shadow` of `casters` in one blurred layer cut to
    /// `bounds` (the surface): each caster filled solid at its weight, so
    /// overlapping casters darken as one shape, and the layer drawn back at
    /// the shadow colour's alpha under the current opacity. The shadow lies
    /// under the casters too: erase the glass before painting it. Whether
    /// anything was drawn (nothing casts within `bounds` otherwise).
    pub fn shadow(&mut self, shadow: &Shadow, casters: &[Caster], bounds: Rect) -> bool {
        let Some(layer) = shadow.layer(casters, bounds) else {
            return false;
        };
        let Color(r, g, b, alpha) = shadow.color;
        self.push_state();
        self.opacity(alpha);
        self.blurred(layer, shadow.sigma(), &mut |p| {
            for c in casters.iter().filter(|c| casts(c)) {
                let below = Rect {
                    y: c.rect.y + shadow.offset_y,
                    ..c.rect
                };
                p.fill_rounded(below, c.radius, Color(r, g, b, c.weight.min(1.0)));
            }
        });
        self.pop_state();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAPSULE: Shadow = Shadow {
        offset_y: 10.0,
        blur: 28.0,
        color: Color(0, 0, 0, 0.30),
    };

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    fn caster(r: Rect, weight: f32) -> Caster {
        Caster {
            rect: r,
            radius: 20.0,
            weight,
        }
    }

    #[test]
    fn the_sigma_is_half_the_css_blur() {
        assert_eq!(CAPSULE.sigma(), 14.0);
    }

    #[test]
    fn the_layer_holds_the_lowered_caster_and_three_sigmas_snapped_out() {
        let surface = rect(0.0, 0.0, 2560.0, 560.0);
        let layer = CAPSULE.layer(&[caster(rect(1000.0, 8.0, 200.0, 40.0), 1.0)], surface);
        // Reach 42: x 958..1242, y 8+10-42 = -24 .. 8+10+40+42 = 100; snapped
        // to 32: 928..1248, -32..128; cut to the surface at y 0.
        assert_eq!(layer, Some(rect(928.0, 0.0, 320.0, 128.0)));
    }

    #[test]
    fn the_layer_is_the_bounds_of_every_caster_and_cut_to_the_surface() {
        let surface = rect(0.0, 0.0, 1280.0, 560.0);
        let casters = [
            caster(rect(8.0, 8.0, 300.0, 40.0), 1.0),
            caster(rect(1000.0, 8.0, 272.0, 40.0), 1.0),
        ];
        assert_eq!(
            CAPSULE.layer(&casters, surface),
            Some(rect(0.0, 0.0, 1280.0, 128.0))
        );
    }

    #[test]
    fn a_shape_that_does_not_show_casts_nothing() {
        let surface = rect(0.0, 0.0, 1280.0, 560.0);
        let gone = [
            caster(rect(100.0, 8.0, 200.0, 40.0), 0.0),
            caster(rect(400.0, 8.0, 0.0, 40.0), 1.0),
        ];
        assert_eq!(CAPSULE.layer(&gone, surface), None);
        assert_eq!(CAPSULE.layer(&[], surface), None);
        let one = [gone[0], caster(rect(600.0, 8.0, 100.0, 40.0), 0.5)];
        assert_eq!(
            CAPSULE.layer(&one, surface),
            Some(rect(544.0, 0.0, 224.0, 128.0))
        );
    }

    #[test]
    fn a_growing_shape_keeps_its_layer_size_within_a_step() {
        let surface = rect(0.0, 0.0, 2560.0, 560.0);
        let at = |h: f32| CAPSULE.layer(&[caster(rect(1000.0, 8.0, 200.0, h), 1.0)], surface);
        assert_eq!(at(40.0), at(50.0));
        assert_ne!(at(40.0), at(80.0));
    }

    #[test]
    fn a_caster_off_the_surface_casts_nothing() {
        let surface = rect(0.0, 0.0, 1280.0, 560.0);
        let off = [caster(rect(0.0, 900.0, 200.0, 40.0), 1.0)];
        assert_eq!(CAPSULE.layer(&off, surface), None);
    }
}
