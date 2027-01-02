//! The liquid's rim: an inset line, lit and shaded crescents and an inner glow,
//! antialiased, with sizes and alphas from the theme's [`MaterialStyle`].
#![forbid(unsafe_code)]

use celestina_wayland::Rect;

use crate::haze::hairline_edge;
use crate::painter::Painter;

/// The shortest side a rim is drawn on; a thinner shape has no inside.
const MIN_SIDE: f32 = 2.0;

/// Whether a shape of `rect` and `radius` is a capsule: its corners meet.
pub(crate) fn is_capsule(rect: Rect, radius: f32) -> bool {
    radius * 2.0 >= rect.w.min(rect.h) - 0.5
}

impl Painter {
    /// Draws the rim of the liquid on the rounded rect, inside its edge: the
    /// glow, the inset line, then the shaded and the lit crescent. Only over
    /// the compositor's blur (the fallback has no rim). Nothing falls outside
    /// the rect. The crescents are the rect minus itself moved by their
    /// width, so they thin to nothing at two corners as an inset shadow does.
    pub fn rim(&mut self, rect: Rect, radius: f32) {
        let finite = [rect.x, rect.y, rect.w, rect.h, radius]
            .iter()
            .all(|v| v.is_finite());
        if !self.blur_available || !finite || rect.w < MIN_SIDE || rect.h < MIN_SIDE {
            return;
        }
        self.paint_rim(rect, radius);
    }

    /// The rim's strokes, with no condition on the compositor's blur: for
    /// [`Painter::liquid_glass`], which blurs by itself.
    pub(crate) fn paint_rim(&mut self, rect: Rect, radius: f32) {
        let rim = self.theme.material.rim;
        let radius = radius.clamp(0.0, rect.w.min(rect.h) / 2.0);
        let depth = if is_capsule(rect, radius) {
            rim.capsule_glow_depth
        } else {
            rim.glow_depth
        };
        if rim.glow.3 > 0.0 && depth > 0.0 {
            self.backend.fill_inner_glow(rect, radius, depth, rim.glow);
        }
        if rim.inset.3 > 0.0 && rim.inset_width > 0.0 {
            if let Some((edge, edge_radius)) = inset_edge(rect, radius, rim.inset_width) {
                self.backend
                    .stroke_rounded(edge, edge_radius, rim.inset_width, rim.inset);
            }
        }
        if rim.shade.3 > 0.0 && rim.shade_width > 0.0 {
            let w = rim.shade_width;
            self.backend
                .fill_crescent(rect, radius, (-w, -w), rim.shade);
        }
        if rim.lit.3 > 0.0 && rim.lit_width > 0.0 {
            let w = rim.lit_width;
            self.backend.fill_crescent(rect, radius, (w, w), rim.lit);
        }
    }
}

/// The rect and radius a line of `width` is stroked on so that it covers the
/// outermost `width` px of the shape and none outside it.
fn inset_edge(rect: Rect, radius: f32, width: f32) -> Option<(Rect, f32)> {
    if width <= 0.0 || rect.w <= width || rect.h <= width {
        return None;
    }
    if (width - crate::haze::HAIRLINE_WIDTH).abs() < f32::EPSILON {
        return hairline_edge(rect, radius);
    }
    let half = width / 2.0;
    let edge = Rect {
        x: rect.x + half,
        y: rect.y + half,
        w: rect.w - width,
        h: rect.h - width,
    };
    Some((edge, (radius - half).max(0.0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn a_capsule_is_a_shape_whose_corners_meet() {
        assert!(is_capsule(r(0.0, 0.0, 280.0, 40.0), 20.0));
        assert!(is_capsule(r(0.0, 0.0, 40.0, 40.0), 20.0));
        assert!(!is_capsule(r(0.0, 0.0, 280.0, 160.0), 32.0));
        assert!(!is_capsule(r(0.0, 0.0, 280.0, 40.0), 12.0));
    }

    #[test]
    fn the_inset_line_lies_inside_the_edge_whatever_its_width() {
        let (edge, radius) = inset_edge(r(10.0, 20.0, 100.0, 60.0), 32.0, 1.5).expect("an edge");
        assert_eq!(edge, r(10.75, 20.75, 98.5, 58.5));
        assert_eq!(radius, 31.25);
        let (unit, _) = inset_edge(r(10.0, 20.0, 100.0, 60.0), 8.0, 1.0).expect("an edge");
        assert_eq!(unit, r(10.5, 20.5, 99.0, 59.0));
        assert_eq!(inset_edge(r(0.0, 0.0, 1.0, 40.0), 0.5, 1.0), None);
    }
}
