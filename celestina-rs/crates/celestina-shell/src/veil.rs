//! How long the shell waits for Melibea's black veil before a session
//! transition goes ahead (CEL-D-040, design
//! `docs/superpowers/specs/2026-12-03-celestina-session-transitions-design.md`,
//! "Celestina CEL-D-040").
//!
//! The shell asks the compositor for `VeilOut` before the machine sleeps,
//! powers off, reboots or the session logs out. The veil fades every output
//! to black over [`VEIL_FADE`]; the shell lets the transition go once that
//! fade has run, counted from the compositor's answer, and never later than
//! [`VEIL_CAP`] after it asked, answer or none. A refusal (a niri without the
//! veil, a request that could not be sent) ends the wait at once: today's
//! behaviour.
//!
//! [`VeilWait`] holds no clock and no timer. Whoever holds one arms a timer
//! for [`VeilWait::due`], so the end of the wait never depends on another
//! event arriving.

use std::time::{Duration, Instant};

/// The veil's fade to black, as the compositor draws it: its own time, not a
/// step of the suite's ladder.
pub const VEIL_FADE: Duration = Duration::from_millis(350);
/// The longest wait after asking, whatever the compositor says or does not.
pub const VEIL_CAP: Duration = Duration::from_millis(600);

/// A request for the veil whose fade may still be running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VeilWait {
    asked: Instant,
    due: Instant,
}

impl VeilWait {
    /// `VeilOut` was asked at `asked`: no answer yet, so the wait ends at the
    /// cap.
    #[must_use]
    pub fn asked(asked: Instant) -> Self {
        Self {
            asked,
            due: asked + VEIL_CAP,
        }
    }

    /// The compositor answered at `now`. `handled` keeps the wait until the
    /// fade has run (within the cap); anything else ends it: `None`.
    #[must_use]
    pub fn answered(self, now: Instant, handled: bool) -> Option<Self> {
        if !handled {
            return None;
        }
        let due = (now + VEIL_FADE).min(self.asked + VEIL_CAP);
        Some(Self { due, ..self })
    }

    /// When the wait ends.
    #[must_use]
    pub fn due(&self) -> Instant {
        self.due
    }

    /// Whether the wait is over at `now`.
    #[must_use]
    pub fn over(&self, now: Instant) -> bool {
        now >= self.due
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    #[test]
    fn an_unanswered_veil_is_waited_for_until_the_cap_only() {
        let t = Instant::now();
        let wait = VeilWait::asked(t);
        assert_eq!(wait.due(), t + ms(600));
        assert!(!wait.over(t + ms(599)));
        assert!(wait.over(t + ms(600)));
    }

    #[test]
    fn a_handled_veil_is_waited_for_its_fade_from_the_answer_within_the_cap() {
        let t = Instant::now();
        let wait = VeilWait::asked(t).answered(t + ms(10), true);
        assert_eq!(wait.map(|w| w.due()), Some(t + ms(360)));
        let late = VeilWait::asked(t).answered(t + ms(400), true);
        assert_eq!(late.map(|w| w.due()), Some(t + ms(600)));
    }

    #[test]
    fn a_refused_veil_ends_the_wait_at_once() {
        let t = Instant::now();
        assert_eq!(VeilWait::asked(t).answered(t + ms(5), false), None);
    }
}
