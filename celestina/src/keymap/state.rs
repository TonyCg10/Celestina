//! One output's dot through time: it appears when a mode starts, grows into
//! the card under the pointer, shrinks back a moment after the pointer leaves
//! and fades out when the mode ends.
//!
//! Pure: every call takes its `now`. A frame asks [`Dot::look`] what to
//! draw, [`Dot::animating`] whether to ask for another and [`Dot::due`] when
//! the next one is wanted with nothing moving. Durations are the theme's
//! ladder; the two waits that have no token are named here. Under reduced
//! motion the morph and the growth are one step and the fades stay.
#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use celestina_paint::{MotionMs, Theme};
use celestina_tokens::generated::motion;
use celestina_ui::{Animated, Motion, Reduced, LINEAR, ONE_UI};

/// How long after the pointer leaves the card starts to close; a return
/// within it cancels the close.
pub const CLOSE_DELAY: Duration = Duration::from_millis(motion::POINTER_GRACE_MS as u64);
/// How long after the morph starts the content starts to fade in.
pub const CONTENT_DELAY: Duration = Duration::from_millis(motion::CONTENT_DELAY_MS as u64);
/// The size a dot starts growing from.
const APPEAR_SCALE: f32 = 0.4;

/// What a frame draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// The opacity of everything: 0 gone, 1 there.
    pub presence: f32,
    /// How far the dot is on its way to the card: 0 the dot, 1 the card.
    pub open: f32,
    /// The opacity of the card's content.
    pub content: f32,
}

/// The state of one dot.
#[derive(Clone, Copy, Debug)]
pub struct Dot {
    presence: Animated,
    /// The size factor of the appearing dot.
    grow: Animated,
    open: Animated,
    content: Animated,
    /// Whether the pointer was last said to be on the dot or the card, kept
    /// while it leaves for the case that it is revived.
    inside: bool,
    /// When the card starts to close.
    close_at: Option<Instant>,
    /// When the mode ended.
    left: Option<Instant>,
    reduced: bool,
    ladder: MotionMs,
}

impl Dot {
    /// A dot that appears from `now`, closed.
    #[must_use]
    pub fn new(now: Instant, reduced: bool) -> Dot {
        let mut dot = Dot {
            presence: Animated::new(0.0),
            grow: Animated::new(1.0),
            open: Animated::new(0.0),
            content: Animated::new(0.0),
            inside: false,
            close_at: None,
            left: None,
            reduced,
            ladder: Theme::dark().motion,
        };
        dot.appear(now);
        dot
    }

    /// Takes the reduced-motion switch in force; turning it on ends every
    /// movement under way.
    pub fn set_reduced(&mut self, reduced: bool) {
        if reduced && !self.reduced {
            self.grow.set(self.grow.target());
            self.open.set(self.open.target());
        }
        self.reduced = reduced;
    }

    /// The pointer is on the corner or the card (`inside`), or it is not. A
    /// leaving dot only remembers it.
    pub fn pointer(&mut self, inside: bool, now: Instant) {
        self.inside = inside;
        if self.left.is_none() {
            self.follow_pointer(now);
        }
    }

    /// The mode ended: the dot, or the card, fades out from `now`.
    pub fn leave_mode(&mut self, now: Instant) {
        if self.left.is_some() {
            return;
        }
        self.left = Some(now);
        self.close_at = None;
        let fade = self.duration(Motion::Normal);
        self.presence
            .animate_to(0.0, fade, ONE_UI, now, Reduced::Opacity);
    }

    /// A mode started while the dot was leaving: it comes back from where it
    /// is, or appears anew when it was already gone.
    pub fn enter_mode(&mut self, now: Instant) {
        let gone = self.gone(now);
        if self.left.take().is_none() {
            return;
        }
        if gone {
            self.open.set(0.0);
            self.content.set(0.0);
            self.appear(now);
        } else {
            let fade = self.duration(Motion::Normal);
            self.presence
                .animate_to(1.0, fade, ONE_UI, now, Reduced::Opacity);
        }
        self.follow_pointer(now);
    }

    /// Starts the close whose wait ended by `now`.
    pub fn tick(&mut self, now: Instant) {
        if self.close_at.is_none_or(|at| now < at) {
            return;
        }
        self.close_at = None;
        let (morph, fade) = (self.duration(Motion::Slow), self.duration(Motion::Fast));
        let spatial = Reduced::spatial(self.reduced);
        self.open.animate_to(0.0, morph, ONE_UI, now, spatial);
        self.content
            .animate_to(0.0, fade, LINEAR, now, Reduced::Opacity);
    }

    /// How long until a frame must call [`Dot::tick`], when a close waits.
    #[must_use]
    pub fn due(&self, now: Instant) -> Option<Duration> {
        self.close_at.map(|at| at.saturating_duration_since(now))
    }

    /// Whether the next frame differs from this one, or the dot is leaving and
    /// not yet gone.
    #[must_use]
    pub fn animating(&self, now: Instant) -> bool {
        [&self.presence, &self.grow, &self.open, &self.content]
            .iter()
            .any(|motion| motion.is_animating(now))
            || (self.left.is_some() && !self.gone(now))
    }

    /// Whether the mode ended and the fade is over: nothing is left to draw.
    #[must_use]
    pub fn gone(&self, now: Instant) -> bool {
        let fade = self.duration(Motion::Normal);
        self.left
            .is_some_and(|left| now.saturating_duration_since(left) >= fade)
    }

    /// Whether the mode ended: the dot takes no pointer.
    #[must_use]
    pub fn leaving(&self) -> bool {
        self.left.is_some()
    }

    /// Whether the card is open or opening.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.open.target() > 0.0
    }

    /// The size factor of the dot as it appears.
    #[must_use]
    pub fn scale(&self, now: Instant) -> f32 {
        self.grow.value(now)
    }

    /// What to draw at `now`.
    #[must_use]
    pub fn look(&self, now: Instant) -> Look {
        Look {
            presence: self.presence.value(now),
            open: self.open.value(now),
            content: self.content.value(now),
        }
    }

    /// Fades in from nothing, growing from [`APPEAR_SCALE`].
    fn appear(&mut self, now: Instant) {
        let step = self.duration(Motion::Normal);
        self.presence.set(0.0);
        self.presence
            .animate_to(1.0, step, ONE_UI, now, Reduced::Opacity);
        self.grow.set(APPEAR_SCALE);
        self.grow
            .animate_to(1.0, step, ONE_UI, now, Reduced::spatial(self.reduced));
    }

    /// Opens under the pointer, or starts the wait before the close.
    fn follow_pointer(&mut self, now: Instant) {
        if self.inside {
            self.close_at = None;
            self.show_card(now);
        } else if self.is_open() && self.close_at.is_none() {
            self.close_at = Some(now + CLOSE_DELAY);
        }
    }

    fn show_card(&mut self, now: Instant) {
        if self.is_open() {
            return;
        }
        let (morph, fade) = (self.duration(Motion::Slow), self.duration(Motion::Normal));
        let spatial = Reduced::spatial(self.reduced);
        self.open.animate_to(1.0, morph, ONE_UI, now, spatial);
        // Content still seen comes back from where it is; there is none to
        // wait for the card.
        let from = if self.content.value(now) > 0.0 {
            now
        } else {
            now + self.ladder.time(CONTENT_DELAY)
        };
        self.content
            .animate_to(1.0, fade, LINEAR, from, Reduced::Opacity);
    }

    fn duration(&self, motion: Motion) -> Duration {
        motion.duration(&self.ladder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn open_at(t0: Instant) -> Dot {
        let mut dot = Dot::new(t0, false);
        dot.pointer(true, t0 + ms(300));
        dot
    }

    #[test]
    fn a_dot_appears_over_the_normal_step_growing_to_its_size() {
        let t0 = Instant::now();
        let dot = Dot::new(t0, false);
        assert_eq!(dot.look(t0).presence, 0.0);
        assert!((dot.scale(t0) - 0.4).abs() < 1e-6);
        assert!(dot.animating(t0 + ms(119)));
        assert_eq!(dot.look(t0 + ms(120)).presence, 1.0);
        assert_eq!(dot.scale(t0 + ms(120)), 1.0);
        assert!(!dot.is_open());
    }

    #[test]
    fn a_return_within_the_delay_cancels_the_close() {
        let t0 = Instant::now();
        let mut dot = Dot::new(t0, false);
        dot.pointer(true, t0 + ms(300));
        assert_eq!(dot.look(t0 + ms(700)).open, 1.0);
        dot.pointer(false, t0 + ms(700));
        assert_eq!(dot.due(t0 + ms(760)), Some(CLOSE_DELAY - ms(60)));
        dot.tick(t0 + ms(760));
        assert_eq!(dot.look(t0 + ms(760)).open, 1.0, "inside the delay");
        dot.pointer(true, t0 + ms(780));
        assert_eq!(dot.due(t0 + ms(780)), None);
        dot.tick(t0 + ms(900));
        assert_eq!(
            dot.look(t0 + ms(1200)).open,
            1.0,
            "the return cancels the close"
        );
    }

    #[test]
    fn it_closes_after_the_delay_and_the_slow_step() {
        let t0 = Instant::now();
        let mut dot = open_at(t0);
        dot.pointer(false, t0 + ms(1000));
        // A second report of the same does not put the close off.
        dot.pointer(false, t0 + ms(1060));
        assert_eq!(dot.due(t0 + ms(1060)), Some(CLOSE_DELAY - ms(60)));
        dot.tick(t0 + ms(1000) + CLOSE_DELAY - ms(1));
        assert!(dot.is_open());
        dot.tick(t0 + CLOSE_DELAY + ms(1000));
        assert!(!dot.is_open());
        assert_eq!(dot.look(t0 + ms(1500)).open, 0.0);
        assert_eq!(dot.look(t0 + ms(1500)).content, 0.0);
    }

    #[test]
    fn the_content_comes_after_the_morph_starts_and_leaves_before_it_ends() {
        let t0 = Instant::now();
        let dot = open_at(t0);
        let opened = t0 + ms(300);
        assert!(dot.look(opened + ms(30)).open > 0.0);
        assert_eq!(dot.look(opened + ms(65)).content, 0.0);
        assert!(dot.animating(opened + ms(65)), "the wait asks for frames");
        assert!(dot.look(opened + ms(126)).content > 0.0);
        assert_eq!(dot.look(opened + CONTENT_DELAY + ms(120)).content, 1.0);
        assert_eq!(dot.look(opened + ms(220)).open, 1.0);

        let mut dot = open_at(t0);
        dot.pointer(false, t0 + ms(1000));
        let closed = t0 + ms(1000) + CLOSE_DELAY;
        dot.tick(closed);
        let mid = dot.look(closed + ms(35));
        assert!(mid.content < 1.0 && mid.content > 0.0, "{mid:?}");
        let gone = dot.look(closed + ms(70));
        assert_eq!(gone.content, 0.0);
        assert!(gone.open > 0.0, "the card is still shrinking: {gone:?}");
        assert_eq!(dot.look(closed + ms(220)).open, 0.0);
    }

    #[test]
    fn a_reopening_in_mid_close_goes_on_from_where_it_is() {
        let t0 = Instant::now();
        let mut dot = open_at(t0);
        dot.pointer(false, t0 + ms(1000));
        dot.tick(t0 + ms(1150));
        let back = t0 + ms(1180);
        let before = dot.look(back);
        dot.pointer(true, back);
        let after = dot.look(back);
        assert_eq!((after.open, after.content), (before.open, before.content));
        assert_eq!(dot.look(back + ms(400)).content, 1.0);
        assert_eq!(dot.look(back + ms(400)).open, 1.0);
    }

    #[test]
    fn leaving_takes_the_normal_step_from_open_and_from_closed() {
        let t0 = Instant::now();
        for mut dot in [Dot::new(t0, false), open_at(t0)] {
            let left = t0 + ms(1000);
            dot.leave_mode(left);
            assert!(dot.leaving());
            assert!(!dot.gone(left + ms(119)));
            assert!(dot.animating(left + ms(119)));
            assert!(dot.gone(left + ms(120)));
            assert_eq!(dot.look(left + ms(120)).presence, 0.0);
            assert_eq!(dot.scale(left + ms(60)), 1.0, "a leave does not shrink");
        }
    }

    #[test]
    fn a_leave_before_the_first_step_still_ends_on_time() {
        let t0 = Instant::now();
        let mut dot = Dot::new(t0, false);
        dot.leave_mode(t0);
        assert!(dot.animating(t0 + ms(100)), "frames go on until it is gone");
        assert!(dot.gone(t0 + ms(200)));
        assert!(!dot.animating(t0 + ms(200)));
    }

    #[test]
    fn the_mode_entered_again_revives_the_dot() {
        let t0 = Instant::now();
        let mut dot = Dot::new(t0, false);
        dot.leave_mode(t0 + ms(500));
        dot.enter_mode(t0 + ms(600));
        assert!(!dot.leaving() && !dot.gone(t0 + ms(900)));
        assert_eq!(dot.look(t0 + ms(800)).presence, 1.0);
        assert_eq!(dot.scale(t0 + ms(600)), 1.0);
        // Once gone, it appears anew.
        dot.leave_mode(t0 + ms(1000));
        dot.enter_mode(t0 + ms(2000));
        assert_eq!(dot.look(t0 + ms(2000)).presence, 0.0);
        assert!((dot.scale(t0 + ms(2000)) - 0.4).abs() < 1e-6);
    }

    #[test]
    fn a_leaving_dot_takes_no_pointer_and_closes_after_it_revives() {
        let t0 = Instant::now();
        let mut dot = open_at(t0);
        dot.leave_mode(t0 + ms(1000));
        // The input region is emptied: the pointer leaves the surface.
        dot.pointer(false, t0 + ms(1010));
        assert_eq!(dot.due(t0 + ms(1010)), None);
        assert!(dot.is_open(), "an open card fades as a card");
        dot.enter_mode(t0 + ms(1050));
        assert_eq!(dot.due(t0 + ms(1050)), Some(CLOSE_DELAY));
        // A closed dot with the pointer resting on it opens as it revives.
        let mut dot = Dot::new(t0, false);
        dot.leave_mode(t0 + ms(500));
        dot.pointer(true, t0 + ms(510));
        assert!(!dot.is_open());
        dot.enter_mode(t0 + ms(550));
        assert!(dot.is_open());
    }

    #[test]
    fn a_dot_that_was_gone_comes_back_closed_unless_the_pointer_is_on_it() {
        let t0 = Instant::now();
        let mut dot = open_at(t0);
        dot.leave_mode(t0 + ms(1000));
        dot.pointer(false, t0 + ms(1010));
        dot.enter_mode(t0 + ms(2000));
        let look = dot.look(t0 + ms(2000));
        assert_eq!((look.open, look.content), (0.0, 0.0));
        assert!(!dot.is_open());
    }

    #[test]
    fn reduced_motion_moves_in_one_step_and_still_fades() {
        let t0 = Instant::now();
        let mut dot = Dot::new(t0, true);
        assert_eq!(dot.scale(t0), 1.0);
        assert_eq!(dot.look(t0).presence, 0.0);
        let half = dot.look(t0 + ms(60)).presence;
        assert!(half > 0.0 && half < 1.0, "{half}");
        dot.pointer(true, t0 + ms(300));
        assert_eq!(dot.look(t0 + ms(300)).open, 1.0);
        assert_eq!(dot.look(t0 + ms(300)).content, 0.0);
        let fading = dot.look(t0 + ms(426)).content;
        assert!(fading > 0.0 && fading < 1.0, "{fading}");
        dot.pointer(false, t0 + ms(1000));
        dot.tick(t0 + ms(1000) + CLOSE_DELAY);
        assert_eq!(dot.look(t0 + ms(1000) + CLOSE_DELAY).open, 0.0);
    }

    #[test]
    fn switching_reduced_motion_on_ends_the_movement_under_way() {
        let t0 = Instant::now();
        let mut dot = open_at(t0);
        dot.set_reduced(true);
        assert_eq!(dot.look(t0 + ms(310)).open, 1.0);
        assert_eq!(dot.scale(t0 + ms(10)), 1.0);
    }

    #[test]
    fn a_dot_at_rest_asks_for_nothing() {
        let t0 = Instant::now();
        let dot = Dot::new(t0, false);
        assert!(!dot.animating(t0 + ms(500)));
        assert_eq!(dot.due(t0 + ms(500)), None);
        let open = open_at(t0);
        assert!(!open.animating(t0 + ms(900)));
        assert_eq!(open.due(t0 + ms(900)), None);
    }
}
