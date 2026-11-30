//! The pure geometry of a picture turned in perspective: a flat rectangle
//! turned about its left edge, cut into vertical strips the painter fills one
//! by one.

/// The most strips one rectangle is cut into.
const MAX_STRIPS: usize = 1024;

/// The widest turn used, in degrees.
const MAX_DEGREES: f32 = 80.0;

/// How a flat rectangle is turned about its left edge, its right edge going away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tilt {
    /// The turn in degrees; 0 is flat. Used clamped to 0..=80.
    pub degrees: f32,
    /// The eye's distance in front of the middle of the left edge, logical px.
    pub eye: f32,
    /// The size factor, about the middle of the left edge.
    pub scale: f32,
}

impl Tilt {
    /// No turn, no change of size.
    pub const FLAT: Tilt = Tilt {
        degrees: 0.0,
        eye: 520.0,
        scale: 1.0,
    };

    /// A point `u` logical px from the left edge of the scaled rectangle:
    /// its projected distance from the left edge and the factor its height
    /// takes: s = eye / (eye + u sin a), x = u cos a · s.
    #[must_use]
    pub fn project(self, u: f32) -> (f32, f32) {
        let angle = self.degrees.clamp(0.0, MAX_DEGREES).to_radians();
        let s = self.eye / (self.eye + u * angle.sin());
        (u * angle.cos() * s, s)
    }
}

/// One vertical strip: `u0..u1` in the scaled rectangle, `x0..x1` projected
/// (both logical px from the left edge), `s` the height factor at its middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    pub u0: f32,
    pub u1: f32,
    pub x0: f32,
    pub x1: f32,
    pub s: f32,
}

/// The strip width in device px for an output scale: clamp(4 · dpr, 4, 8);
/// 4 when not finite.
#[must_use]
pub fn strip_px(dpr: f32) -> f32 {
    if dpr.is_finite() {
        (4.0 * dpr).clamp(4.0, 8.0)
    } else {
        4.0
    }
}

/// The strips of a rectangle `width` logical px wide whose picture reaches
/// `pad` logical px past it on each side. Empty when nothing can be drawn.
#[must_use]
pub fn tilt_strips(width: f32, pad: f32, tilt: Tilt, dpr: f32) -> Vec<Strip> {
    let finite = [width, pad, tilt.degrees, tilt.eye, tilt.scale, dpr]
        .iter()
        .all(|v| v.is_finite());
    if !finite || width <= 0.0 || pad < 0.0 || tilt.eye <= 0.0 || tilt.scale <= 0.0 || dpr <= 0.0 {
        return Vec::new();
    }
    let u_min = -pad * tilt.scale;
    let u_max = (width + pad) * tilt.scale;
    let sin = tilt.degrees.clamp(0.0, MAX_DEGREES).to_radians().sin();
    if !u_max.is_finite() || tilt.eye + u_min * sin <= 0.0 {
        return Vec::new();
    }
    let span = (tilt.project(u_max).0 - tilt.project(u_min).0) * dpr / strip_px(dpr);
    if !span.is_finite() {
        return Vec::new();
    }
    let count = (span.ceil().max(1.0) as usize).min(MAX_STRIPS);
    let bounds: Vec<(f32, f32)> = (0..=count)
        .map(|i| {
            let u = if i == count {
                u_max
            } else {
                u_min + (u_max - u_min) * i as f32 / count as f32
            };
            (u, tilt.project(u).0)
        })
        .collect();
    bounds
        .windows(2)
        .map(|pair| {
            let ((u0, x0), (u1, x1)) = (pair[0], pair[1]);
            Strip {
                u0,
                u1,
                x0,
                x1,
                s: tilt.project((u0 + u1) / 2.0).1,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHELF: Tilt = Tilt {
        degrees: 22.0,
        eye: 520.0,
        scale: 1.0,
    };

    fn near(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    #[test]
    fn the_far_edge_at_22_degrees_and_eye_520() {
        let (x, s) = SHELF.project(160.0);
        assert!(near(x, 133.017, 0.01), "x {x}");
        assert!(near(s, 0.89665, 1e-4), "s {s}");
        assert_eq!(SHELF.project(0.0), (0.0, 1.0));
        let corners = [
            (20.0, 400.0),
            (20.0, 508.0),
            (20.0 + x, 454.0 - 54.0 * s),
            (20.0 + x, 454.0 + 54.0 * s),
        ];
        let want = [
            (20.0, 400.0),
            (20.0, 508.0),
            (153.02, 405.58),
            (153.02, 502.42),
        ];
        for (got, want) in corners.iter().zip(want) {
            assert!(near(got.0, want.0, 0.02) && near(got.1, want.1, 0.02));
        }
    }

    #[test]
    fn zero_degrees_is_the_flat_rectangle() {
        let strips = tilt_strips(160.0, 0.0, Tilt::FLAT, 1.0);
        assert_eq!(strips.len(), 40);
        assert_eq!(strips[0].x0, 0.0);
        assert_eq!(strips[strips.len() - 1].x1, 160.0);
        for strip in &strips {
            assert_eq!(strip.x0, strip.u0);
            assert_eq!(strip.x1, strip.u1);
            assert_eq!(strip.s, 1.0);
        }
    }

    #[test]
    fn strips_tile_the_quad_with_no_gap_or_overlap() {
        for degrees in [0.0, 8.0, 22.0, 45.0, 80.0] {
            for pad in [0.0, 1.26] {
                for dpr in [1.0, 1.5, 2.5] {
                    let tilt = Tilt { degrees, ..SHELF };
                    let strips = tilt_strips(160.0, pad, tilt, dpr);
                    assert!(!strips.is_empty());
                    for pair in strips.windows(2) {
                        assert_eq!(pair[0].u1.to_bits(), pair[1].u0.to_bits());
                        assert_eq!(pair[0].x1.to_bits(), pair[1].x0.to_bits());
                    }
                    assert_eq!(strips[0].u0, -pad);
                    assert_eq!(strips[strips.len() - 1].u1, 160.0 + pad);
                }
            }
        }
    }

    #[test]
    fn the_right_edge_moves_monotonically() {
        for degrees in [0.0, 22.0, 80.0] {
            let tilt = Tilt { degrees, ..SHELF };
            let strips = tilt_strips(160.0, 0.0, tilt, 1.0);
            for strip in &strips {
                assert!(strip.u1 > strip.u0 && strip.x1 > strip.x0);
            }
            if degrees > 0.0 {
                for pair in strips.windows(2) {
                    assert!(pair[1].s < pair[0].s);
                }
            }
        }
    }

    #[test]
    fn strip_width_follows_the_scale() {
        assert_eq!(strip_px(1.0), 4.0);
        assert_eq!(strip_px(1.5), 6.0);
        assert_eq!(strip_px(2.0), 8.0);
        assert_eq!(strip_px(2.5), 8.0);
        assert_eq!(strip_px(0.5), 4.0);
        assert_eq!(strip_px(f32::NAN), 4.0);
    }

    #[test]
    fn the_strip_count_follows_the_projected_width() {
        assert_eq!(tilt_strips(160.0, 0.0, SHELF, 1.0).len(), 34);
        assert_eq!(tilt_strips(160.0, 0.0, SHELF, 1.5).len(), 34);
        assert_eq!(tilt_strips(160.0, 0.0, SHELF, 2.5).len(), 42);
    }

    #[test]
    fn the_size_factor_scales_about_the_left_edge() {
        let tilt = Tilt {
            scale: 1.06,
            ..SHELF
        };
        let strips = tilt_strips(160.0, 0.0, tilt, 1.0);
        assert_eq!(strips[0].u0, 0.0);
        assert!(near(strips[strips.len() - 1].u1, 169.6, 1e-4));
    }

    #[test]
    fn a_tiny_or_hostile_rectangle_is_safe() {
        assert_eq!(tilt_strips(1.0, 0.0, SHELF, 1.0).len(), 1);
        for width in [0.0, -3.0, f32::NAN] {
            assert!(tilt_strips(width, 0.0, SHELF, 1.0).is_empty());
        }
        for eye in [0.0, f32::NAN] {
            assert!(tilt_strips(160.0, 0.0, Tilt { eye, ..SHELF }, 1.0).is_empty());
        }
        let flat = Tilt {
            scale: 0.0,
            ..SHELF
        };
        assert!(tilt_strips(160.0, 0.0, flat, 1.0).is_empty());
        assert!(tilt_strips(160.0, 0.0, SHELF, 0.0).is_empty());
        assert!(tilt_strips(160.0, -1.0, SHELF, 1.0).is_empty());
        let nan = Tilt {
            degrees: f32::NAN,
            ..SHELF
        };
        assert!(tilt_strips(160.0, 0.0, nan, 1.0).is_empty());
        let over = Tilt {
            degrees: 400.0,
            ..SHELF
        };
        let at80 = Tilt {
            degrees: 80.0,
            ..SHELF
        };
        assert_eq!(
            tilt_strips(160.0, 0.0, over, 1.0),
            tilt_strips(160.0, 0.0, at80, 1.0)
        );
        assert!(tilt_strips(1.0e9, 0.0, SHELF, 1.0).len() <= 1024);
    }
}
