//! A vertical scroll offset: pure state, set from the content's extent each
//! frame and moved by the wheel; and its inertia: the wheel notch's eased
//! glide, the touchpad's coast after the fingers lift, and the velocity the
//! coast starts with.
#![forbid(unsafe_code)]

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use celestina_tokens::generated::motion;

use crate::curve::ONE_UI;

/// How long a wheel notch glides at the normal animation speed, in ms.
pub const GLIDE_MS: f32 = motion::WHEEL_GLIDE_MS as f32;
/// The share of its velocity a coast keeps every [`COAST_FRAME_MS`].
pub const COAST_DECAY: f32 = 0.95;
/// The frame the decay is counted in, in ms.
pub const COAST_FRAME_MS: f32 = 8.0;
/// Below this speed a coast stops, in px per ms.
pub const COAST_STOP: f32 = 0.02;
/// The fastest a coast starts, in px per ms: deltas the loop read late arrive
/// together and would measure a flick far faster than the fingers moved.
pub const COAST_MAX: f32 = 8.0;
/// The touchpad deltas a lift's velocity is measured over, in ms.
pub const VELOCITY_WINDOW_MS: f32 = 50.0;

/// How far a body is scrolled, in logical px, within its extent.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Scroll {
    offset: f32,
    max: f32,
    /// The notch glide at the person's animation speed; `None` is
    /// [`GLIDE_MS`].
    glide_ms: Option<f32>,
}

impl Scroll {
    /// Sets the content and viewport heights: the most it scrolls is
    /// `(content - viewport).max(0)`, and the offset is pulled back inside
    /// it. A non-finite extent counts as no scroll.
    pub fn set_extent(&mut self, content: f32, viewport: f32) {
        let max = content - viewport;
        self.max = if max.is_finite() { max.max(0.0) } else { 0.0 };
        self.offset = self.offset.clamp(0.0, self.max);
    }

    /// Scrolls by `vertical` logical px (positive goes down the content).
    /// Whether the offset moved; a non-finite amount moves nothing.
    pub fn wheel(&mut self, vertical: f32) -> bool {
        if !vertical.is_finite() {
            return false;
        }
        let next = (self.offset + vertical).clamp(0.0, self.max);
        let moved = next != self.offset;
        self.offset = next;
        moved
    }

    pub fn offset(&self) -> f32 {
        self.offset
    }

    /// How long a notch glides from now on.
    pub fn set_glide(&mut self, time: Duration) {
        self.glide_ms = Some(time.as_secs_f32() * 1000.0);
    }

    /// The px of content hidden above and below the viewport.
    pub fn hidden(&self) -> (f32, f32) {
        (self.offset, (self.max - self.offset).max(0.0))
    }

    /// Whether the content is taller than the viewport.
    pub fn can_scroll(&self) -> bool {
        self.max > 0.0
    }
}

/// How a shown offset moves towards a [`Scroll`]'s offset: at rest, easing
/// to it (a wheel notch, a reveal), or coasting (a touchpad lift, which moves
/// the destination itself until it slows down or meets an end).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Glide {
    #[default]
    Rest,
    /// From `from` to the destination over [`GLIDE_MS`] on the One UI
    /// curve; the clock starts on the first step. A new destination
    /// restarts it from where the offset is, so notches add up.
    Ease { from: f32, start: Option<Instant> },
    /// At `velocity` px per ms, decaying by [`COAST_DECAY`] each
    /// [`COAST_FRAME_MS`]; `last` is the previous step.
    Coast {
        velocity: f32,
        last: Option<Instant>,
    },
}

impl Glide {
    /// An ease from `shown` to wherever the destination is.
    pub fn ease(shown: f32) -> Glide {
        Glide::ease_since(shown, None)
    }

    /// An ease from `shown` whose clock started at `start` (the last frame,
    /// for a notch that lands while the offset still moves); `None` starts
    /// it at the next step.
    pub fn ease_since(shown: f32, start: Option<Instant>) -> Glide {
        Glide::Ease { from: shown, start }
    }

    /// A coast at `velocity` px per ms, at most [`COAST_MAX`]; rest when it
    /// is already too slow.
    pub fn coast(velocity: f32) -> Glide {
        if velocity.is_finite() && velocity.abs() >= COAST_STOP {
            Glide::Coast {
                velocity: velocity.clamp(-COAST_MAX, COAST_MAX),
                last: None,
            }
        } else {
            Glide::Rest
        }
    }

    /// Whether the offset is moving.
    pub fn is_moving(&self) -> bool {
        !matches!(self, Glide::Rest)
    }

    /// Advances to `now` and returns the offset to show and whether another
    /// frame is due. A coast moves `target` and shows it; an ease leaves
    /// `target` alone. With `reduced_motion` the offset jumps to `target`
    /// and the motion stops.
    pub fn step(&mut self, target: &mut Scroll, now: Instant, reduced_motion: bool) -> (f32, bool) {
        if reduced_motion {
            *self = Glide::Rest;
            return (target.offset(), false);
        }
        match *self {
            Glide::Rest => (target.offset(), false),
            Glide::Ease { from, start } => {
                let Some(start) = start else {
                    *self = Glide::Ease {
                        from,
                        start: Some(now),
                    };
                    return (from, true);
                };
                let elapsed = now.saturating_duration_since(start).as_secs_f32() * 1000.0;
                let to = target.offset();
                let time = target.glide_ms.unwrap_or(GLIDE_MS);
                if elapsed >= time {
                    *self = Glide::Rest;
                    return (to, false);
                }
                (from + (to - from) * ONE_UI.eval(elapsed / time), true)
            }
            Glide::Coast { velocity, last } => {
                let Some(last) = last else {
                    *self = Glide::Coast {
                        velocity,
                        last: Some(now),
                    };
                    return (target.offset(), true);
                };
                let frames =
                    now.saturating_duration_since(last).as_secs_f32() * 1000.0 / COAST_FRAME_MS;
                let kept = COAST_DECAY.powf(frames);
                // The decaying velocity's integral over the elapsed frames.
                let distance = velocity * COAST_FRAME_MS * (1.0 - kept) / -COAST_DECAY.ln();
                let before = target.offset();
                target.wheel(distance);
                let met_an_end = (target.offset() - before - distance).abs() > 0.01;
                let velocity = velocity * kept;
                if met_an_end || velocity.abs() < COAST_STOP || !velocity.is_finite() {
                    *self = Glide::Rest;
                    return (target.offset(), false);
                }
                *self = Glide::Coast {
                    velocity,
                    last: Some(now),
                };
                (target.offset(), true)
            }
        }
    }
}

/// The touchpad's recent deltas, for the velocity a lift coasts with.
#[derive(Clone, Debug, Default)]
pub struct Velocity {
    samples: VecDeque<(Instant, f32)>,
}

impl Velocity {
    /// Records a delta of `dy` px at `now`, forgetting what is older than
    /// [`VELOCITY_WINDOW_MS`].
    pub fn push(&mut self, now: Instant, dy: f32) {
        if !dy.is_finite() {
            return;
        }
        self.forget(now);
        self.samples.push_back((now, dy));
    }

    /// The speed over the window, in px per ms; 0 when the fingers rested
    /// longer than the window before lifting.
    pub fn take(&mut self, now: Instant) -> f32 {
        self.forget(now);
        let Some(&(first, _)) = self.samples.front() else {
            return 0.0;
        };
        let distance: f32 = self.samples.iter().map(|&(_, dy)| dy).sum();
        // One frame at least, so a single delta is not an infinite speed.
        let span =
            (now.saturating_duration_since(first).as_secs_f32() * 1000.0).max(COAST_FRAME_MS);
        self.samples.clear();
        distance / span
    }

    /// Forgets every sample (a wheel took over).
    pub fn clear(&mut self) {
        self.samples.clear();
    }

    fn forget(&mut self, now: Instant) {
        while let Some(&(at, _)) = self.samples.front() {
            if now.saturating_duration_since(at).as_secs_f32() * 1000.0 > VELOCITY_WINDOW_MS {
                self.samples.pop_front();
            } else {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Steps `glide` every 8 ms from `t0` until it rests or `limit` frames
    /// pass; the offsets shown and the frames it asked for.
    fn run(glide: &mut Glide, target: &mut Scroll, t0: Instant) -> (Vec<f32>, usize) {
        let mut seen = Vec::new();
        let mut frames = 0;
        for i in 0..2000u64 {
            let (shown, again) = glide.step(target, t0 + ms(8 * i), false);
            seen.push(shown);
            if !again {
                break;
            }
            frames += 1;
        }
        (seen, frames)
    }

    #[test]
    fn wheel_notches_glide_and_add_up() {
        let t0 = Instant::now();
        let mut target = Scroll::default();
        target.set_extent(2000.0, 200.0);
        target.wheel(80.0);
        let mut glide = Glide::ease(0.0);
        let (shown, _) = glide.step(&mut target, t0, false);
        assert_eq!(shown, 0.0, "the first frame starts the clock");
        let (mid, again) = glide.step(&mut target, t0 + ms(60), false);
        assert!(again && mid > 0.0 && mid < 80.0, "{mid}");
        // A second notch mid-glide: the destination adds up, the ease restarts from here.
        target.wheel(80.0);
        glide = Glide::ease(mid);
        let (seen, _) = run(&mut glide, &mut target, t0 + ms(60));
        assert!(seen.windows(2).all(|w| w[1] >= w[0]), "monotonic: {seen:?}");
        assert_eq!(*seen.last().unwrap(), 160.0);
        assert!(
            seen.len() <= (GLIDE_MS / 8.0) as usize + 2,
            "{}",
            seen.len()
        );
    }

    #[test]
    fn touchpad_lift_coasts_and_stops() {
        let t0 = Instant::now();
        let mut v = Velocity::default();
        for i in 0..6u64 {
            v.push(t0 + ms(8 * i), 16.0);
        }
        let speed = v.take(t0 + ms(48));
        assert!((speed - 2.0).abs() < 0.01, "{speed}");
        let mut target = Scroll::default();
        target.set_extent(100_000.0, 200.0);
        let mut glide = Glide::coast(speed);
        let (seen, frames) = run(&mut glide, &mut target, t0);
        assert_eq!(glide, Glide::Rest);
        let end = *seen.last().unwrap();
        // 2 px/ms decaying 5 % per 8 ms travels about 2 * 8 / -ln(0.95) = 312 px.
        assert!((end - 312.0).abs() < 10.0, "{end}");
        assert!(frames > 10 && frames < 200, "{frames}");
        assert!(seen.windows(2).all(|w| w[1] >= w[0]));
    }

    #[test]
    fn a_lift_after_a_rest_does_not_coast() {
        let t0 = Instant::now();
        let mut v = Velocity::default();
        v.push(t0, 30.0);
        assert_eq!(v.take(t0 + ms(200)), 0.0);
        assert_eq!(Glide::coast(0.0), Glide::Rest);
        assert_eq!(Glide::coast(f32::NAN), Glide::Rest);
    }

    #[test]
    fn glide_clamps_at_ends() {
        let t0 = Instant::now();
        let mut target = Scroll::default();
        target.set_extent(400.0, 200.0);
        let mut glide = Glide::coast(5.0);
        let (seen, _) = run(&mut glide, &mut target, t0);
        assert_eq!(*seen.last().unwrap(), 200.0);
        assert_eq!(glide, Glide::Rest, "an end stops the coast");
        let mut glide = Glide::coast(-5.0);
        let (seen, _) = run(&mut glide, &mut target, t0);
        assert_eq!(*seen.last().unwrap(), 0.0);
        target.wheel(10_000.0);
        let mut glide = Glide::ease(0.0);
        let (seen, _) = run(&mut glide, &mut target, t0);
        assert!(seen.iter().all(|&y| (0.0..=200.0).contains(&y)), "{seen:?}");
    }

    #[test]
    fn reduced_motion_jumps() {
        let t0 = Instant::now();
        let mut target = Scroll::default();
        target.set_extent(1000.0, 200.0);
        target.wheel(80.0);
        for mut glide in [Glide::ease(0.0), Glide::coast(3.0)] {
            assert_eq!(glide.step(&mut target, t0, true), (80.0, false));
            assert_eq!(glide, Glide::Rest);
        }
    }

    #[test]
    fn no_frames_at_rest_after_glide() {
        let t0 = Instant::now();
        let mut target = Scroll::default();
        target.set_extent(1000.0, 200.0);
        target.wheel(80.0);
        let mut glide = Glide::ease(0.0);
        run(&mut glide, &mut target, t0);
        assert!(!glide.is_moving());
        assert_eq!(glide.step(&mut target, t0 + ms(5000), false), (80.0, false));
    }

    #[test]
    fn the_scroll_offset_stays_within_its_content() {
        let mut s = Scroll::default();
        s.set_extent(500.0, 200.0);
        assert!(s.can_scroll());
        assert!(s.wheel(120.0));
        assert_eq!(s.offset(), 120.0);
        assert!(s.wheel(1000.0));
        assert_eq!(s.offset(), 300.0);
        assert!(!s.wheel(10.0), "already at the end");
        assert!(s.wheel(-1000.0));
        assert_eq!(s.offset(), 0.0);
        assert!(!s.wheel(-1.0));
    }

    #[test]
    fn a_body_that_fits_does_not_scroll() {
        let mut s = Scroll::default();
        s.set_extent(200.0, 200.0);
        assert!(!s.can_scroll());
        assert!(!s.wheel(50.0));
        assert_eq!(s.offset(), 0.0);
        s.set_extent(100.0, 200.0);
        assert!(!s.can_scroll());
        assert!(!s.wheel(50.0));
    }

    #[test]
    fn a_shrinking_content_pulls_the_offset_back() {
        let mut s = Scroll::default();
        s.set_extent(500.0, 200.0);
        s.wheel(300.0);
        s.set_extent(350.0, 200.0);
        assert_eq!(s.offset(), 150.0);
        s.set_extent(100.0, 200.0);
        assert_eq!(s.offset(), 0.0);
        s.set_extent(f32::NAN, 200.0);
        assert!(!s.can_scroll());
    }

    #[test]
    fn a_non_finite_wheel_moves_nothing() {
        let mut s = Scroll::default();
        s.set_extent(500.0, 200.0);
        s.wheel(40.0);
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(!s.wheel(v));
            assert_eq!(s.offset(), 40.0);
        }
    }
}
