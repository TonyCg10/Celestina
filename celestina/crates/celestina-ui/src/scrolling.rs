//! The arithmetic of a scrolled list (the launcher's, the tray menu pane's, the app toolkit's lists):
//! which offset reveals a row, which rows to build and where the scroll bar
//! sits. Pure, in logical pixels. Non-finite inputs count as zero and results are always finite
//! and clamped.

use std::ops::Range;
use std::time::{Duration, Instant};

/// The scroll bar's width.
pub const THUMB_W: f32 = 4.0;
/// The scroll bar's distance from the area's right edge.
pub const THUMB_INSET: f32 = 2.0;
/// The scroll bar's corner radius.
pub const THUMB_RADIUS: f32 = 2.0;
/// The shortest the scroll bar's thumb gets.
pub const THUMB_MIN: f32 = 24.0;
/// How long the scroll bar stays after the offset last changed.
pub const THUMB_LINGER: Duration = Duration::from_millis(800);

/// How far one wheel notch scrolls a list, in logical px: three rows. A fraction of a notch from a high-resolution wheel
/// moves the same fraction of it.
// style: allow a scroll distance, not a box size
pub const WHEEL_STEP: f32 = 3.0 * celestina_tokens::spacing::ROW_HEIGHT;

/// How far a scroll of `vertical` compositor px with `notches` wheel notches
/// moves a list, in logical px: a wheel's notches as [`WHEEL_STEP`] each (the
/// compositor sends 15 px a notch under libinput, which braked every list), a
/// touchpad's `vertical` px as they are (it has no notches).
#[must_use]
pub fn wheel_px(vertical: f32, notches: f32) -> f32 {
    if notches != 0.0 {
        notches * WHEEL_STEP
    } else {
        vertical
    }
}

/// Notches closer than this are one burst, and each speeds the next up.
const BURST_GAP: Duration = Duration::from_millis(120);
/// A rest longer than this starts again at one step.
const PACE_RESET: Duration = Duration::from_millis(250);
/// The multiple of [`WHEEL_STEP`] by how many notches the burst has turned.
/// The first two are plain, so one flick of the wheel moves about what the
/// shell's lists do; a long spin reaches twice the step.
const PACE: [f32; 5] = [1.0, 1.0, 1.25, 1.5, 2.0];

/// The acceleration of a wheel: notches turned in quick succession move
/// further each, up to two steps. A rest or a turn the other way starts
/// again.
#[derive(Clone, Copy, Debug, Default)]
pub struct WheelPace {
    last: Option<(Instant, bool)>,
    /// The notches the burst has turned before the current one.
    turned: f32,
}

impl WheelPace {
    /// The multiple of the step for `notches` turned at `now`. A
    /// high-resolution wheel's fractions count as fractions.
    pub fn factor(&mut self, now: Instant, notches: f32) -> f32 {
        if notches == 0.0 || !notches.is_finite() {
            return 1.0;
        }
        let down = notches > 0.0;
        match self.last {
            Some((at, was)) if was == down => {
                let gap = now.saturating_duration_since(at);
                if gap > PACE_RESET {
                    self.turned = 0.0;
                } else if gap < BURST_GAP {
                    self.turned += notches.abs();
                }
            }
            _ => self.turned = 0.0,
        }
        self.last = Some((now, down));
        // `as usize` saturates.
        PACE[(self.turned as usize).min(PACE.len() - 1)]
    }
}

/// A finite, non-negative length: NaN, infinities and negatives count as 0.
fn len(x: f32) -> f32 {
    if x.is_finite() {
        x.max(0.0)
    } else {
        0.0
    }
}

/// The new offset that shows `[top, top + height)` with the least change.
/// A row taller than the viewport shows its top.
pub fn reveal(offset: f32, top: f32, height: f32, viewport: f32) -> f32 {
    let (offset, top, height, viewport) = (len(offset), len(top), len(height), len(viewport));
    if height >= viewport || top < offset {
        top
    } else if top + height > offset + viewport {
        top + height - viewport
    } else {
        offset
    }
}

/// [`reveal`] that also keeps the row `margin` px clear of the viewport's
/// ends, so a soft scroll edge never covers it. The margin gives way to a
/// viewport too short for both; the owner's clamp keeps the real ends.
pub fn reveal_clear(offset: f32, top: f32, height: f32, viewport: f32, margin: f32) -> f32 {
    let margin = len(margin).min(((len(viewport) - len(height)) / 2.0).max(0.0));
    reveal(offset, top - margin, height + 2.0 * margin, viewport).max(0.0)
}

/// The items to build: those in view plus `margin` on each side, clamped to
/// `0..count`.
pub fn built(offset: f32, item: f32, viewport: f32, count: usize, margin: usize) -> Range<usize> {
    let (offset, item, viewport) = (len(offset), len(item), len(viewport));
    if item <= 0.0 {
        return 0..0;
    }
    // `as usize` saturates, so huge values stay in range after the clamp.
    let first = (offset / item).floor() as usize;
    let end = ((offset + viewport) / item).ceil() as usize;
    first.saturating_sub(margin).min(count)..end.saturating_add(margin).min(count)
}

/// Like [`built`] for rows of different heights: `tops` are the prefix sums
/// of the row heights (`tops[i]` is where row `i` starts, `tops[count]` the
/// content's height, so `tops.len() == count + 1`). Same clamping and
/// non-finite rules as [`built`].
pub fn built_varied(offset: f32, tops: &[f32], viewport: f32, margin: usize) -> Range<usize> {
    let count = tops.len().saturating_sub(1);
    let starts = &tops[..count];
    let (offset, viewport) = (len(offset), len(viewport));
    // The last row that starts at or before the offset holds it; the rows
    // that start before the viewport's end are the last ones in view.
    let first = starts.partition_point(|&t| t <= offset).saturating_sub(1);
    let end = starts.partition_point(|&t| t < offset + viewport);
    // Rows of no height can put the viewport's end before its start.
    first.min(end).saturating_sub(margin)..end.saturating_add(margin).min(count)
}

/// The bar's y and height, `None` when `content <= viewport`.
pub fn thumb(offset: f32, content: f32, viewport: f32) -> Option<(f32, f32)> {
    let (offset, content, viewport) = (len(offset), len(content), len(viewport));
    if viewport <= 0.0 || content <= viewport {
        return None;
    }
    let height = (viewport * viewport / content).max(THUMB_MIN).min(viewport);
    let progress = (offset / (content - viewport)).clamp(0.0, 1.0);
    Some((progress * (viewport - height), height))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Prefix sums of `heights`: what `built_varied` takes.
    fn tops(heights: &[f32]) -> Vec<f32> {
        let mut out = vec![0.0];
        for h in heights {
            out.push(out.last().copied().unwrap_or(0.0) + h);
        }
        out
    }

    fn at(t0: Instant, ms: u64) -> Instant {
        t0 + Duration::from_millis(ms)
    }

    #[test]
    fn a_burst_of_notches_speeds_up_to_the_cap() {
        let (mut pace, t0) = (WheelPace::default(), Instant::now());
        let factors: Vec<f32> = (0..7).map(|i| pace.factor(at(t0, i * 50), 1.0)).collect();
        assert_eq!(factors, [1.0, 1.0, 1.25, 1.5, 2.0, 2.0, 2.0]);
    }

    #[test]
    fn one_flick_moves_little_more_than_the_shell() {
        // Five notches 20 ms apart, as one quick turn of a wheel: the shell
        // moves five steps, an application not even seven.
        let (mut pace, t0) = (WheelPace::default(), Instant::now());
        let steps: f32 = (0..5).map(|i| pace.factor(at(t0, i * 20), 1.0)).sum();
        assert!(steps < 7.0, "{steps}");
    }

    #[test]
    fn a_rest_or_a_turn_back_starts_again() {
        let (mut pace, t0) = (WheelPace::default(), Instant::now());
        pace.factor(t0, 1.0);
        pace.factor(at(t0, 50), 1.0);
        assert_eq!(pace.factor(at(t0, 100), 1.0), 1.25);
        // A short rest keeps the pace without adding to it.
        assert_eq!(pace.factor(at(t0, 300), 1.0), 1.25);
        assert_eq!(pace.factor(at(t0, 650), 1.0), 1.0);
        pace.factor(at(t0, 700), 1.0);
        assert_eq!(pace.factor(at(t0, 750), 1.0), 1.25);
        assert_eq!(pace.factor(at(t0, 800), -1.0), 1.0);
    }

    #[test]
    fn fractions_of_a_notch_count_as_fractions() {
        let (mut pace, t0) = (WheelPace::default(), Instant::now());
        for i in 0..16 {
            assert_eq!(pace.factor(at(t0, i * 10), 0.125), 1.0);
        }
        assert_eq!(pace.factor(at(t0, 160), 0.125), 1.25);
    }

    #[test]
    fn built_varied_covers_the_viewport_plus_margin() {
        // Rows of 52 and 34 alternate; the viewport 200..400 starts in row 5 (tops 215..).
        let heights: Vec<f32> = (0..40)
            .map(|i| if i % 2 == 0 { 52.0 } else { 34.0 })
            .collect();
        let t = tops(&heights);
        let r = built_varied(200.0, &t, 200.0, 2);
        assert!(t[r.start + 2] <= 200.0 && t[r.start + 3] > 200.0, "{r:?}");
        assert!(t[r.end - 3] < 400.0 && t[r.end - 2] >= 400.0, "{r:?}");
        assert_eq!(built_varied(0.0, &t, 200.0, 0).start, 0);
        assert_eq!(built_varied(1.0e9, &t, 200.0, 4), 35..40);
    }

    #[test]
    fn built_varied_never_returns_an_inverted_range() {
        for (offset, tops, viewport) in [
            (0.0, vec![0.0; 11], 0.0),
            (30.0, vec![0.0, 30.0, 30.0, 60.0], 0.0),
            (f32::NAN, vec![0.0, 10.0, f32::NAN, 30.0], f32::NAN),
        ] {
            let r = built_varied(offset, &tops, viewport, 0);
            assert!(r.start <= r.end, "{r:?}");
        }
    }

    #[test]
    fn built_varied_with_no_rows_is_empty() {
        assert_eq!(built_varied(0.0, &[0.0], 200.0, 4), 0..0);
        assert_eq!(built_varied(0.0, &[], 200.0, 4), 0..0);
        assert_eq!(built_varied(f32::NAN, &[0.0, 30.0], f32::NAN, 4), 0..1);
    }

    #[test]
    fn reveal_scrolls_down_to_show_the_bottom() {
        assert_eq!(reveal(0.0, 400.0, 40.0, 320.0), 120.0);
    }

    #[test]
    fn reveal_scrolls_up_to_show_the_top() {
        assert_eq!(reveal(200.0, 40.0, 40.0, 320.0), 40.0);
    }

    #[test]
    fn a_revealed_row_stays_clear_of_both_edges() {
        assert_eq!(reveal_clear(0.0, 400.0, 40.0, 320.0, 28.0), 148.0);
        assert_eq!(reveal_clear(200.0, 210.0, 40.0, 320.0, 28.0), 182.0);
        assert_eq!(
            reveal_clear(200.0, 10.0, 40.0, 320.0, 28.0),
            0.0,
            "the top is real"
        );
        assert_eq!(reveal_clear(100.0, 200.0, 40.0, 320.0, 28.0), 100.0);
        assert_eq!(
            reveal_clear(0.0, 100.0, 40.0, 40.0, 28.0),
            100.0,
            "no room for a margin"
        );
    }

    #[test]
    fn reveal_leaves_a_visible_row_alone() {
        assert_eq!(reveal(100.0, 120.0, 40.0, 320.0), 100.0);
        assert_eq!(reveal(100.0, 100.0, 40.0, 320.0), 100.0);
        assert_eq!(reveal(100.0, 380.0, 40.0, 320.0), 100.0);
    }

    #[test]
    fn built_adds_the_margin_around_the_visible_rows() {
        // Rows 2..11 are in view; four more each side, clamped at the top.
        assert_eq!(built(85.0, 40.0, 320.0, 100, 4), 0..15);
        assert_eq!(built(400.0, 40.0, 320.0, 100, 4), 6..22);
        assert_eq!(built(0.0, 40.0, 320.0, 30, 4), 0..12);
    }

    #[test]
    fn built_is_clamped_at_both_ends() {
        assert_eq!(built(0.0, 40.0, 320.0, 5, 4), 0..5);
        assert_eq!(built(4000.0, 40.0, 320.0, 100, 4), 96..100);
        assert_eq!(built(0.0, 40.0, 320.0, 0, 4), 0..0);
    }

    #[test]
    fn thumb_is_proportional() {
        assert_eq!(thumb(0.0, 640.0, 320.0), Some((0.0, 160.0)));
        assert_eq!(thumb(320.0, 640.0, 320.0), Some((160.0, 160.0)));
        assert_eq!(thumb(160.0, 640.0, 320.0), Some((80.0, 160.0)));
    }

    #[test]
    fn thumb_is_never_shorter_than_the_minimum() {
        let (y, h) = thumb(0.0, 100_000.0, 320.0).unwrap();
        assert_eq!((y, h), (0.0, THUMB_MIN));
        let (y, h) = thumb(100_000.0 - 320.0, 100_000.0, 320.0).unwrap();
        assert_eq!(h, THUMB_MIN);
        assert_eq!(y, 320.0 - THUMB_MIN);
    }

    #[test]
    fn thumb_is_absent_when_nothing_scrolls() {
        assert_eq!(thumb(0.0, 320.0, 320.0), None);
        assert_eq!(thumb(0.0, 100.0, 320.0), None);
    }

    #[test]
    fn bad_inputs_give_finite_clamped_results() {
        let bad = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -50.0];
        for &a in &bad {
            for &b in &bad {
                assert!(reveal(a, b, a, b).is_finite());
                assert!(reveal(0.0, a, b, 320.0).is_finite());
                let r = built(a, b, a, 10, 4);
                assert!(r.start <= r.end && r.end <= 10, "{r:?}");
                if let Some((y, h)) = thumb(a, b, a) {
                    assert!(y.is_finite() && h.is_finite() && y >= 0.0 && h >= 0.0);
                }
                if let Some((y, h)) = thumb(a, 640.0, 320.0) {
                    assert!(y >= 0.0 && y + h <= 320.0);
                }
            }
        }
        assert_eq!(reveal(f32::NAN, 400.0, 40.0, 320.0), 120.0);
        assert!(reveal(-10.0, 0.0, 40.0, 320.0) >= 0.0);
        assert_eq!(built(f32::NAN, 40.0, 320.0, 100, 4), 0..12);
        assert_eq!(built(0.0, f32::NAN, 320.0, 100, 4), 0..0);
        let (y, _) = thumb(-30.0, 640.0, 320.0).unwrap();
        assert_eq!(y, 0.0);
        let (y, h) = thumb(9999.0, 640.0, 320.0).unwrap();
        assert_eq!(y + h, 320.0);
    }
}
