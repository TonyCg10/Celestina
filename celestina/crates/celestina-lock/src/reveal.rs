//! The one motion of the lock: the prompt rises a few pixels and fades in the
//! first time it is shown (CEL-D-041, session transitions design, variant C).
//!
//! Pure: a time since the start in, a level out. The machine owns the start
//! and asks for every frame ([`FRAME`]); the view turns a level into pixels.
//!
//! The values are the style's: the duration is `motion.lockReveal` and the curve is
//! `motion.curveStandard` (the toolkit's `ONE_UI`), both read from
//! `celestina-tokens`. The toolkit itself (`celestina-ui`) is not in this
//! process's dependency closure (`tests/closure.allow`), so the few lines that
//! evaluate a cubic Bezier live here; the control points are not copied.
#![forbid(unsafe_code)]

use std::time::Duration;

use celestina_tokens::motion::{CURVE_STANDARD, LOCK_REVEAL_MS};

/// How long the prompt takes to arrive: `motion.lockReveal`, its own because
/// it follows the compositor's crossfade and not the ladder.
pub const DURATION: Duration = Duration::from_millis(LOCK_REVEAL_MS as u64);

/// How long the prompt waits, unseen, before it arrives: the compositor's
/// crossfade at the lock (Melibea U08) runs first, and the
/// prompt rises after it, as the approved preview orders them. Input is live
/// during the wait.
pub const HOLD: Duration = DURATION;

/// How far below its place the prompt starts, in logical pixels.
pub const RISE_PX: f32 = 6.0;

/// The pace of the frames while the prompt arrives, about 60 per second. The
/// machine arms its one timer this far ahead for each frame (the lock surface
/// has no frame callbacks, so the timer is the clock).
pub const FRAME: Duration = Duration::from_millis(16);

/// How much of the prompt shows: opacity and distance still to rise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    /// 0 (nothing) to 1 (all).
    pub alpha: f32,
    /// Logical pixels the prompt sits below its place, 6 down to 0.
    pub drop: f32,
}

impl Level {
    /// The prompt in its place and fully shown.
    pub const SETTLED: Self = Self {
        alpha: 1.0,
        drop: 0.0,
    };

    /// The level `elapsed` after the start of the arrival.
    #[must_use]
    pub fn at(elapsed: Duration) -> Self {
        let x = elapsed.as_secs_f32() / DURATION.as_secs_f32();
        let progress = ease(x);
        Self {
            alpha: progress,
            drop: RISE_PX * (1.0 - progress),
        }
    }

    /// Whether this is the settled level, so the painter may take its plain
    /// path.
    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.alpha >= 1.0 && self.drop <= 0.0
    }
}

/// Progress of the standard curve at time fraction `x`, clamped to 0..=1; NaN
/// counts as the end, so a broken clock settles instead of freezing.
#[must_use]
pub fn ease(x: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 || x.is_nan() {
        return 1.0;
    }
    let [x1, y1, x2, y2] = CURVE_STANDARD;
    // Bisection on the monotonic x(t): 32 halvings are far below a pixel.
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..32 {
        let mid = (lo + hi) / 2.0;
        if axis(mid, x1, x2) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    axis((lo + hi) / 2.0, y1, y2).clamp(0.0, 1.0)
}

/// One coordinate of the curve at parameter `t`, control values `a` and `b`.
fn axis(t: f32, a: f32, b: f32) -> f32 {
    let u = 1.0 - t;
    3.0 * u * u * t * a + 3.0 * u * t * t * b + t * t * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_duration_is_the_lock_reveal_token() {
        assert_eq!(DURATION, Duration::from_millis(350));
        assert_eq!(RISE_PX, 6.0);
        assert!(DURATION <= Duration::from_millis(500));
        assert_eq!(HOLD, DURATION, "the wait is the compositor's crossfade");
    }

    #[test]
    fn the_level_starts_hidden_six_down_and_ends_settled() {
        let start = Level::at(Duration::ZERO);
        assert_eq!((start.alpha, start.drop), (0.0, 6.0));
        let end = Level::at(DURATION);
        assert_eq!(end, Level::SETTLED);
        assert!(end.is_settled());
        assert_eq!(Level::at(DURATION * 3), Level::SETTLED);
        assert!(!Level::at(DURATION / 2).is_settled());
    }

    #[test]
    fn the_level_follows_the_standard_curve_and_never_goes_back() {
        let [x1, y1, x2, y2] = CURVE_STANDARD;
        // Points of the curve itself: (x(t), y(t)) for a few t.
        for n in 1..20 {
            let t = n as f32 / 20.0;
            let (x, y) = (axis(t, x1, x2), axis(t, y1, y2));
            assert!((ease(x) - y).abs() < 1e-4, "t={t}: {} vs {y}", ease(x));
        }
        // Fast start, long settle: past 80 % at the half.
        assert!(ease(0.5) > 0.8, "{}", ease(0.5));
        let mut last = 0.0;
        for ms in 0..=350 {
            let level = Level::at(Duration::from_millis(ms));
            assert!(level.alpha >= last, "{ms} ms");
            assert!((level.alpha + level.drop / RISE_PX - 1.0).abs() < 1e-5);
            last = level.alpha;
        }
        assert_eq!(ease(f32::NAN), 1.0);
        assert_eq!(ease(-1.0), 0.0);
    }
}
