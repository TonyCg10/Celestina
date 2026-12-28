//! Geometry of the Island at rest with live activities: how far it reaches
//! from the clock's centre, how tall it is, and the progress outline.

use celestina_paint::{Rect, ShapePath};

use crate::island::state::CAPSULE_H;

/// Points a full turn of an [`outline`]'s corners is drawn with.
const TURN_POINTS: f32 = 48.0;

/// The Island at rest around the centre of its surface, where the clock is:
/// one side may reach further than the other, so the clock never moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RestShape {
    /// How far it reaches left and right of the centre, logical px.
    pub left: f32,
    pub right: f32,
    pub h: f32,
}

impl RestShape {
    /// `w` wide, rounded up to an even number of px so its edges fall on
    /// whole ones, and `h` tall.
    #[must_use]
    pub fn centred(w: f32, h: f32) -> Self {
        let half = (w / 2.0).ceil();
        Self {
            left: half,
            right: half,
            h,
        }
    }

    /// The line alone, `clock` in its middle with what its sides hold.
    #[must_use]
    pub fn line(clock: Rect, left: Option<Rect>, right: Option<Rect>) -> Self {
        let centre = clock.x + clock.w / 2.0;
        let half = clock.w / 2.0;
        Self {
            left: left.map_or(half, |r| half.max(centre - r.x)).ceil(),
            right: right.map_or(half, |r| half.max(r.x + r.w - centre)).ceil(),
            h: CAPSULE_H,
        }
    }

    /// The farther of its two sides.
    #[must_use]
    pub fn reach(self) -> f32 {
        self.left.max(self.right)
    }

    /// With a card under the line: as wide on both sides as the farther one,
    /// `card_w` at least, and never narrower than `held` on a side, what the
    /// Island had when the card opened. The pointer that opened it from the
    /// end of the line stays over the Island.
    #[must_use]
    pub fn widened(self, card_w: f32, held: f32) -> Self {
        let half = self.reach().max((card_w / 2.0).ceil()).max(held);
        Self {
            left: half,
            right: half,
            ..self
        }
    }

    /// `below` px taller, up to `max_h`.
    #[must_use]
    pub fn deepened(self, below: f32, max_h: f32) -> Self {
        Self {
            h: (self.h + below.max(0.0)).ceil().min(max_h.max(CAPSULE_H)),
            ..self
        }
    }

    /// Between `self` and `to`.
    #[must_use]
    pub fn towards(self, to: Self, t: f32) -> Self {
        let at = |a: f32, b: f32| a + (b - a) * t;
        Self {
            left: at(self.left, to.left),
            right: at(self.right, to.right),
            h: at(self.h, to.h),
        }
    }

    /// Its rect on a surface `surface_w` wide, its top at `y`.
    #[must_use]
    pub fn rect(self, surface_w: f32, y: f32) -> Rect {
        Rect {
            x: surface_w / 2.0 - self.left,
            y,
            w: self.left + self.right,
            h: self.h,
        }
    }
}

/// The first `share` (0..=1) of the outline of a pill `w` by `h`, `inset`
/// px inside it, clockwise from the middle of its top. A square one is a ring.
#[must_use]
pub fn outline(w: f32, h: f32, inset: f32, share: f32) -> ShapePath {
    use std::f32::consts::{FRAC_PI_2, PI};

    let mut path = ShapePath::new();
    let radius = (h / 2.0 - inset).max(0.0);
    let flat = (w - h).max(0.0);
    let corner = PI * radius;
    // Where each stretch ends: half the top, a corner, the bottom, the other
    // corner, the rest of the top.
    let ends = [
        flat / 2.0,
        flat / 2.0 + corner,
        flat * 1.5 + corner,
        flat * 1.5 + 2.0 * corner,
        2.0 * (flat + corner),
    ];
    let (near, far) = (h / 2.0, w.max(h) - h / 2.0);
    let at = |d: f32| {
        let on = |cx: f32, angle: f32| (cx + radius * angle.cos(), near + radius * angle.sin());
        let turned = |from: f32| {
            if corner > 0.0 {
                (d - from) / radius
            } else {
                0.0
            }
        };
        if d <= ends[0] {
            (w.max(h) / 2.0 + d, inset)
        } else if d <= ends[1] {
            on(far, turned(ends[0]) - FRAC_PI_2)
        } else if d <= ends[2] {
            (far - (d - ends[1]), h - inset)
        } else if d <= ends[3] {
            on(near, turned(ends[2]) + FRAC_PI_2)
        } else {
            (near + (d - ends[3]), inset)
        }
    };
    let target = ends[4] * share.clamp(0.0, 1.0);
    let step = 2.0 * corner / TURN_POINTS;
    let (x, y) = at(0.0);
    path.move_to(x, y);
    if step <= 0.0 {
        return path;
    }
    // The ends of the stretches are points of their own, or a corner would
    // cut into the straight line before it.
    let mut points: Vec<f32> = (1..)
        .map(|i| i as f32 * step)
        .take_while(|d| *d < target)
        .chain(ends)
        .filter(|d| *d > 0.0 && *d <= target)
        .chain([target])
        .collect();
    points.sort_by(f32::total_cmp);
    points.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
    for d in points {
        let (x, y) = at(d);
        path.line_to(x, y);
    }
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Option<Rect>, b: Rect) -> bool {
        a.is_some_and(|a| {
            [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h]
                .iter()
                .all(|d| d.abs() < 0.1)
        })
    }

    #[test]
    fn an_outline_runs_clockwise_from_the_middle_of_the_top() {
        let rect = |x, y, w, h| Rect { x, y, w, h };
        // A whole pill touches its box less the inset; a half is its right.
        assert!(close(
            outline(100.0, 40.0, 1.0, 1.0).bounds(),
            rect(1.0, 1.0, 98.0, 38.0)
        ));
        assert!(close(
            outline(100.0, 40.0, 1.0, 0.5).bounds(),
            rect(50.0, 1.0, 49.0, 38.0)
        ));
        // A square one is a ring.
        assert!(close(
            outline(20.0, 20.0, 1.0, 0.25).bounds(),
            rect(10.0, 1.0, 9.0, 9.0)
        ));
    }

    #[test]
    fn one_side_grows_without_moving_the_centre() {
        let clock = Rect {
            x: 900.0,
            y: 8.0,
            w: 120.0,
            h: 40.0,
        };
        let right = Rect {
            x: 1020.0,
            w: 80.0,
            ..clock
        };
        let line = RestShape::line(clock, None, Some(right));
        assert_eq!((line.left, line.right), (60.0, 140.0));
        let rect = line.rect(1920.0, 8.0);
        assert_eq!((rect.x, rect.w), (900.0, 200.0));
        let open = line.widened(420.0, 0.0).deepened(70.4, 600.0);
        assert_eq!((open.left, open.right, open.h), (210.0, 210.0, 111.0));
        assert_eq!(line.widened(420.0, 260.0).reach(), 260.0);
        assert_eq!(line.deepened(900.0, 600.0).h, 600.0);
    }
}
