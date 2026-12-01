//! The title marquee (the Now Bar design, "Title marquee"): how far a title
//! too wide for its box has run, and how its glyph quads are cut to the box
//! and faded at the edges. Pure arithmetic; the caller keeps the clock.
#![forbid(unsafe_code)]

use std::time::Duration;

use celestina_wayland::Rect;

use crate::backend::GlyphQuad;

/// How long a title stands still before it runs.
pub const HOLD: Duration = Duration::from_secs(2);

/// How fast a title runs to the left, px/s.
pub const SPEED: f32 = 30.0;

/// The room between a title and the copy that follows it, px.
pub const GAP: f32 = 48.0;

/// The width of the fade at an edge of the title's box, px.
pub const FADE: f32 = 20.0;

/// The width of one step of a fade, px.
const STRIP: f32 = 2.0;

/// How far left a title of `text_w` px in a box of `box_w` px has moved after
/// `run` of motion: nothing when it fits. Else it stands for [`HOLD`], runs at
/// [`SPEED`] until its copy, [`GAP`] behind it, reaches the start, and begins
/// again. A width that is not finite leaves it still.
pub fn offset(run: Duration, text_w: f32, box_w: f32) -> f32 {
    if !text_w.is_finite() || !box_w.is_finite() || text_w <= box_w {
        return 0.0;
    }
    let span = f64::from(text_w) + f64::from(GAP);
    if span <= 0.0 {
        return 0.0;
    }
    // In f64, so that hours of motion keep the sub-pixel.
    let period = HOLD.as_secs_f64() + span / f64::from(SPEED);
    let moving = (run.as_secs_f64() % period - HOLD.as_secs_f64()).max(0.0);
    (moving * f64::from(SPEED)).min(span) as f32
}

/// `quad` cut to `window`, its texture coordinates cut in proportion, left to
/// right, each piece with the alpha it is drawn at. The [`FADE`] px beside an
/// edge asked for (`left`, `right`) are split in 2 px strips, whose alpha is
/// the ramp from 0 at the edge to 1 at its inner end, read at the strip's
/// middle; the rest is one piece at 1. Where the two bands overlap the fainter
/// one wins. A quad with nothing inside the window, and a quad or window that
/// is not finite, give nothing.
pub(crate) fn slices(
    quad: GlyphQuad,
    window: Rect,
    left: bool,
    right: bool,
) -> Vec<(f32, GlyphQuad)> {
    let end = window.x + window.w;
    let (x0, x1) = (quad.x0.max(window.x), quad.x1.min(end));
    let (y0, y1) = (quad.y0.max(window.y), quad.y1.min(window.y + window.h));
    // `max` and `min` pass over a NaN, so the sides are checked themselves.
    let finite = [
        quad.x0, quad.y0, quad.x1, quad.y1, window.x, window.y, window.w, window.h,
    ]
    .iter()
    .all(|v| v.is_finite());
    if !(finite && x1 > x0 && y1 > y0) {
        return Vec::new();
    }
    let mut edges = vec![x0, x1];
    for i in 1..=(FADE / STRIP) as u32 {
        let inward = i as f32 * STRIP;
        if left {
            edges.push(window.x + inward);
        }
        if right {
            edges.push(end - inward);
        }
    }
    edges.retain(|x| (x0..=x1).contains(x));
    edges.sort_by(f32::total_cmp);
    edges.dedup();
    // The ramp at the middle of the strip `inward` px from an edge falls in.
    let ramp = |inward: f32| {
        if inward >= FADE {
            1.0
        } else {
            ((inward / STRIP).floor() + 0.5) * STRIP / FADE
        }
    };
    let s = |x: f32| quad.s0 + (quad.s1 - quad.s0) * (x - quad.x0) / (quad.x1 - quad.x0);
    let t = |y: f32| quad.t0 + (quad.t1 - quad.t0) * (y - quad.y0) / (quad.y1 - quad.y0);
    edges
        .iter()
        .zip(edges.iter().skip(1))
        .map(|(&a, &b)| {
            let middle = (a + b) / 2.0;
            let mut alpha = 1.0_f32;
            if left {
                alpha = alpha.min(ramp(middle - window.x));
            }
            if right {
                alpha = alpha.min(ramp(end - middle));
            }
            let piece = GlyphQuad {
                x0: a,
                y0,
                x1: b,
                y1,
                s0: s(a),
                t0: t(y0),
                s1: s(b),
                t1: t(y1),
            };
            (alpha, piece)
        })
        .collect()
}

/// The pieces of a run that are drawn at one alpha.
#[derive(Debug)]
pub(crate) struct AlphaGroup {
    pub alpha: f32,
    pub coverage: Vec<GlyphQuad>,
    pub colored: Vec<GlyphQuad>,
}

/// The [`slices`] of a run's coverage and colour quads, gathered by alpha, so
/// that each alpha is drawn once.
pub(crate) fn by_alpha(
    coverage: Vec<GlyphQuad>,
    colored: Vec<GlyphQuad>,
    window: Rect,
    left: bool,
    right: bool,
) -> Vec<AlphaGroup> {
    let mut groups: Vec<AlphaGroup> = Vec::new();
    let quads = coverage
        .into_iter()
        .map(|q| (q, false))
        .chain(colored.into_iter().map(|q| (q, true)));
    for (quad, is_colored) in quads {
        for (alpha, piece) in slices(quad, window, left, right) {
            let at = groups
                .iter()
                .position(|g| g.alpha == alpha)
                .unwrap_or_else(|| {
                    groups.push(AlphaGroup {
                        alpha,
                        coverage: Vec::new(),
                        colored: Vec::new(),
                    });
                    groups.len() - 1
                });
            let group = &mut groups[at];
            if is_colored {
                group.colored.push(piece);
            } else {
                group.coverage.push(piece);
            }
        }
    }
    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 10 px tall box from x 100 to 290.
    const WINDOW: Rect = Rect {
        x: 100.0,
        y: 20.0,
        w: 190.0,
        h: 10.0,
    };

    /// A quad from `x0` to `x1` and `y0` to `y1` over a cell whose texture
    /// coordinates run one unit per 100 px.
    fn quad(x0: f32, x1: f32, y0: f32, y1: f32) -> GlyphQuad {
        GlyphQuad {
            x0,
            y0,
            x1,
            y1,
            s0: 0.10,
            t0: 0.20,
            s1: 0.10 + (x1 - x0) / 100.0,
            t1: 0.20 + (y1 - y0) / 100.0,
        }
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn the_numbers_are_the_designs() {
        assert_eq!(HOLD, Duration::from_secs(2));
        assert_eq!((SPEED, GAP, FADE), (30.0, 48.0, 20.0));
    }

    #[test]
    fn a_title_holds_two_seconds_then_runs_and_restarts() {
        assert_eq!(offset(Duration::from_millis(1999), 300.0, 190.0), 0.0);
        assert_eq!(offset(Duration::from_secs(3), 300.0, 190.0), 30.0);
        let period = Duration::from_secs_f32(2.0 + 348.0 / 30.0);
        assert_eq!(offset(period, 300.0, 190.0), 0.0);
        assert_eq!(offset(Duration::from_secs(3), 190.0, 190.0), 0.0);
        let later = period * 1000 + Duration::from_secs(3);
        assert!((offset(later, 300.0, 190.0) - 30.0).abs() < 0.05);
    }

    #[test]
    fn a_title_never_runs_past_its_copy() {
        for ms in (0..30_000).step_by(7) {
            let at = offset(Duration::from_millis(ms), 300.0, 190.0);
            assert!((0.0..=348.0).contains(&at), "{ms} ms: {at}");
        }
    }

    #[test]
    fn a_width_that_is_not_finite_stays_still() {
        let run = Duration::from_secs(9);
        for (text_w, box_w) in [
            (f32::NAN, 190.0),
            (f32::INFINITY, 190.0),
            (300.0, f32::NAN),
            (300.0, f32::NEG_INFINITY),
        ] {
            assert_eq!(offset(run, text_w, box_w), 0.0, "{text_w} in {box_w}");
        }
        let huge = offset(Duration::MAX, f32::MAX, 190.0);
        assert!(huge.is_finite() && huge >= 0.0, "{huge}");
    }

    #[test]
    fn slices_cut_to_the_window_and_fade_only_the_asked_edges() {
        // Across the right edge: from x 260 to 300, the window ends at 290.
        let q = quad(260.0, 300.0, 20.0, 30.0);
        let cut = slices(q, WINDOW, false, true);
        // One whole piece up to the band at 270, then ten 2 px strips.
        assert_eq!(cut.len(), 11);
        assert_eq!(cut[0].0, 1.0);
        assert_eq!((cut[0].1.x0, cut[0].1.x1), (260.0, 270.0));
        assert!(cut.iter().all(|(_, p)| p.x1 <= 290.0), "{cut:?}");
        assert!(cut.windows(2).all(|p| p[1].0 < p[0].0), "{cut:?}");
        assert!(cut.windows(2).all(|p| p[0].1.x1 == p[1].1.x0), "{cut:?}");
        assert_eq!(cut.last().map(|(_, p)| p.x1), Some(290.0));
        for (alpha, piece) in &cut[1..] {
            assert!(close(piece.x1 - piece.x0, 2.0), "{piece:?}");
            // The ramp at the strip's middle: 0 at the edge, 1 at 20 px.
            let middle = (piece.x0 + piece.x1) / 2.0;
            assert!(close(*alpha, (290.0 - middle) / 20.0), "{alpha} {middle}");
        }
        // The texture is cut as the quad is.
        for (_, piece) in &cut {
            assert!(close(piece.s0, 0.10 + (piece.x0 - 260.0) / 100.0));
            assert!(close(piece.s1, 0.10 + (piece.x1 - 260.0) / 100.0));
            assert_eq!((piece.y0, piece.y1), (20.0, 30.0));
            assert_eq!((piece.t0, piece.t1), (q.t0, q.t1));
        }

        // An edge not asked for cuts without fading.
        let q = quad(90.0, 130.0, 20.0, 30.0);
        let cut = slices(q, WINDOW, false, true);
        assert_eq!(cut.len(), 1);
        assert_eq!(cut[0].0, 1.0);
        assert_eq!((cut[0].1.x0, cut[0].1.x1), (100.0, 130.0));
        assert!(close(cut[0].1.s0, 0.20), "{}", cut[0].1.s0);
        assert!(close(cut[0].1.s1, q.s1));

        // Asked for, the left band rises away from its edge.
        let cut = slices(q, WINDOW, true, false);
        assert_eq!(cut.len(), 11);
        assert!(cut.windows(2).all(|p| p[1].0 > p[0].0), "{cut:?}");
        assert!(close(cut[0].0, 0.05) && close(cut[9].0, 0.95));
        assert_eq!((cut[10].0, cut[10].1.x0, cut[10].1.x1), (1.0, 120.0, 130.0));
    }

    #[test]
    fn a_quad_outside_the_bands_is_one_piece_as_it_was() {
        let q = quad(150.0, 160.0, 21.0, 29.0);
        assert_eq!(slices(q, WINDOW, true, true), vec![(1.0, q)]);
        let across = quad(100.0, 290.0, 20.0, 30.0);
        assert_eq!(slices(across, WINDOW, false, false), vec![(1.0, across)]);
    }

    #[test]
    fn a_quad_outside_the_window_is_dropped() {
        for q in [
            quad(60.0, 100.0, 20.0, 30.0),
            quad(290.0, 300.0, 20.0, 30.0),
            quad(150.0, 160.0, 30.0, 40.0),
            quad(150.0, 150.0, 20.0, 30.0),
            quad(f32::NAN, 160.0, 20.0, 30.0),
        ] {
            assert!(slices(q, WINDOW, true, true).is_empty(), "{q:?}");
        }
        // Nor is anything seen through a window without a size or a place.
        for window in [
            Rect { w: 0.0, ..WINDOW },
            Rect {
                x: f32::NAN,
                ..WINDOW
            },
            Rect {
                h: f32::INFINITY,
                ..WINDOW
            },
        ] {
            let q = quad(90.0, 110.0, 20.0, 30.0);
            assert!(slices(q, window, true, true).is_empty(), "{window:?}");
        }
    }

    #[test]
    fn a_quad_is_cut_at_the_top_and_bottom_too() {
        let q = quad(150.0, 160.0, 15.0, 35.0);
        let cut = slices(q, WINDOW, true, true);
        assert_eq!(cut.len(), 1);
        let piece = cut[0].1;
        assert_eq!((piece.y0, piece.y1), (20.0, 30.0));
        assert!(close(piece.t0, 0.25) && close(piece.t1, 0.35), "{piece:?}");
        assert_eq!((piece.s0, piece.s1), (q.s0, q.s1));
    }

    #[test]
    fn bands_that_overlap_take_the_fainter_edge() {
        let narrow = Rect { w: 30.0, ..WINDOW };
        let cut = slices(quad(100.0, 130.0, 20.0, 30.0), narrow, true, true);
        assert_eq!(cut.first().map(|p| p.1.x0), Some(100.0));
        assert_eq!(cut.last().map(|p| p.1.x1), Some(130.0));
        assert!(cut.windows(2).all(|p| p[0].1.x1 == p[1].1.x0));
        for (alpha, piece) in &cut {
            let middle = (piece.x0 + piece.x1) / 2.0;
            let nearer = (middle - 100.0).min(130.0 - middle);
            assert!(close(*alpha, nearer / 20.0), "{alpha} at {middle}");
        }
    }

    #[test]
    fn strips_of_one_alpha_are_drawn_together() {
        // Two glyphs in the middle, one in the right band, and a colour glyph
        // across both bands' strips.
        let coverage = vec![
            quad(140.0, 150.0, 20.0, 30.0),
            quad(160.0, 170.0, 20.0, 30.0),
            quad(286.0, 290.0, 20.0, 30.0),
        ];
        let colored = vec![quad(100.0, 104.0, 20.0, 30.0)];
        let groups = by_alpha(coverage, colored, WINDOW, true, true);
        let alphas: Vec<f32> = groups.iter().map(|g| g.alpha).collect();
        // 1.0, then the two strips nearest an edge, shared by both bands.
        assert_eq!(alphas.len(), 3, "{alphas:?}");
        for (i, a) in alphas.iter().enumerate() {
            assert!(!alphas[i + 1..].contains(a), "{alphas:?}");
        }
        let of = |alpha: f32| {
            groups
                .iter()
                .find(|g| close(g.alpha, alpha))
                .map(|g| (g.coverage.len(), g.colored.len()))
        };
        assert_eq!(of(1.0), Some((2, 0)));
        assert_eq!(of(0.15), Some((1, 1)));
        assert_eq!(of(0.05), Some((1, 1)));
    }
}
