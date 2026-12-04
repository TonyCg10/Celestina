//! The scale that stands for a hidden shelf: one notch on the left edge per
//! listed window, up to [`MAX`], centred where the column shows (the author's
//! choice of 2026-12-03, membrane preview variant B). Its geometry, its hit
//! test and its nearness.
//!
//! Everything is in logical px of a surface whose left edge is the screen's.

use celestina_paint::Rect;

/// A notch's width at rest; the state scales it, up to [`NEAR_SIZE`] while
/// the pointer is near.
pub const NOTCH: f32 = 5.0;
/// The factor of [`NOTCH`] while the pointer is near.
pub const NEAR_SIZE: f32 = 1.6;
/// A notch's height and the gap between two.
const HEIGHT: f32 = 22.0;
const GAP: f32 = 6.0;
/// The most notches drawn, however many windows are listed.
pub const MAX: usize = 5;
/// How far from the edge, and past the notches' ends, the pointer peeks.
const REACH: (f32, f32) = (24.0, 12.0);
/// How far from the edge, and past the notches' ends, the pointer is near.
const NEAR: (f32, f32) = (40.0, 20.0);

/// The column's centre on an output `height` tall under a bar `bar_top` tall.
#[must_use]
pub fn centre(height: f32, bar_top: f32) -> f32 {
    ((height + bar_top) / 2.0).round()
}

/// The span the notches of `count` windows take around `centre`, [`NOTCH`]
/// wide; none for no window or a centre that is not finite.
fn span(count: usize, centre: f32) -> Option<Rect> {
    let n = count.min(MAX);
    (n > 0 && centre.is_finite()).then(|| {
        let h = n as f32 * HEIGHT + (n - 1) as f32 * GAP;
        Rect {
            x: 0.0,
            y: (centre - h / 2.0).round(),
            w: NOTCH,
            h,
        }
    })
}

/// The notches, each `width` wide from the edge, top to bottom.
#[must_use]
pub fn notches(count: usize, centre: f32, width: f32) -> Vec<Rect> {
    let Some(span) = span(count, centre).filter(|_| width.is_finite() && width > 0.0) else {
        return Vec::new();
    };
    (0..count.min(MAX))
        .map(|i| Rect {
            x: 0.0,
            y: span.y + i as f32 * (HEIGHT + GAP),
            w: width,
            h: HEIGHT,
        })
        .collect()
}

/// Where the pointer peeks: from the edge, a little past the notches' ends.
#[must_use]
pub fn hit(count: usize, centre: f32) -> Option<Rect> {
    span(count, centre).map(|s| Rect {
        x: 0.0,
        y: s.y - REACH.1,
        w: REACH.0,
        h: s.h + 2.0 * REACH.1,
    })
}

/// Where the notches widen: the input region of a hidden shelf.
#[must_use]
pub fn reach(count: usize, centre: f32) -> Option<Rect> {
    span(count, centre).map(|s| Rect {
        x: 0.0,
        y: s.y - NEAR.1,
        w: NEAR.0,
        h: s.h + 2.0 * NEAR.1,
    })
}

/// Whether the pointer is near enough for the notches to widen.
#[must_use]
pub fn near(count: usize, centre: f32, x: f32, y: f32) -> bool {
    reach(count, centre).is_some_and(|r| r.contains(x, y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_notch_per_window_up_to_five_centred_on_the_column() {
        let c = centre(1440.0, 48.0);
        assert_eq!(c, 744.0);
        let three = notches(3, c, NOTCH);
        assert_eq!(three.len(), 3);
        assert_eq!((three[0].y, three[2].y + three[2].h), (705.0, 783.0));
        assert!(three.iter().all(|r| r.x == 0.0 && r.w == NOTCH));
        assert_eq!(notches(9, c, NOTCH).len(), MAX);
        assert!(notches(0, c, NOTCH).is_empty());
        assert!(notches(3, c, 0.0).is_empty());
        assert!(notches(3, f32::NAN, NOTCH).is_empty());
    }

    #[test]
    fn the_hit_and_the_nearness_reach_past_the_notches() {
        let c = centre(1440.0, 48.0);
        let hit = hit(3, c).expect("three notches");
        assert!(hit.contains(0.5, 694.0) && hit.contains(23.0, 794.0));
        assert!(!hit.contains(25.0, 744.0) && !hit.contains(1.0, 640.0));
        assert!(near(3, c, 39.0, 744.0) && near(3, c, 0.0, 686.0));
        assert!(
            !near(3, c, 41.0, 744.0)
                && reach(3, c).is_some_and(|r| r.contains(39.0, 744.0))
                && !near(3, c, 0.0, 600.0)
        );
        assert!(super::hit(0, c).is_none() && !near(0, c, 0.0, c));
    }
}
