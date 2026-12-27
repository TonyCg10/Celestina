//! The greeter's two passes through black (session transitions design,
//! "Celestina CEL-D-042", variant A): the screen comes in from black on every
//! output together, and a login leaves it to black before the session starts.
//!
//! * [`Reveal`]: every output stays black until each one has had its first
//!   frame callback (the compositor showed a frame of its surface), then
//!   [`REVEAL_MARGIN`] later all of them fade in over [`REVEAL_IN`] with one
//!   shared start. An output that never answers holds the others back for
//!   [`REVEAL_CAP`] at most. The slowest panel sets the pace.
//! * [`exit_levels`]: after greetd accepted the login, the card fades out over
//!   [`EXIT_CARD`], then the whole surface fades to black over
//!   [`EXIT_BLACK`]; [`handover`] is how long the session's start waits.
//!   If greetd then cannot start the session, [`return_level`] fades the
//!   screen back from that black over [`RETURN_IN`].
//!
//! Reduced motion makes both a cut; the wait for every output stays, since it
//! is not motion. Pure: time comes in with every call.
#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use celestina_tokens::motion;
use celestina_ui::ONE_UI;
use celestina_wayland::OutputId;

/// How long after the last output's first frame the fade in starts.
pub const REVEAL_MARGIN: Duration = Duration::from_millis(300);
/// The longest the screen stays black waiting for an output, from the start.
pub const REVEAL_CAP: Duration = Duration::from_secs(6);
/// The fade in from black.
pub const REVEAL_IN: Duration = Duration::from_millis(motion::CEILING_MS as u64);
/// The card's fade out after a login.
pub const EXIT_CARD: Duration = Duration::from_millis(motion::SLOW_MS as u64);
/// The whole surface's fade to black after the card's.
pub const EXIT_BLACK: Duration = Duration::from_millis(motion::SLOW_MS as u64);
/// The fade back from black when greetd could not start the session.
pub const RETURN_IN: Duration = Duration::from_millis(motion::SLOW_MS as u64);

/// The fade in from black of every output together.
#[derive(Clone, Debug)]
pub struct Reveal {
    since: Instant,
    /// Each output waited for, and when its first frame callback came.
    outputs: Vec<(OutputId, Option<Instant>)>,
    /// When the fade in starts, fixed once every output has had a frame.
    start: Option<Instant>,
}

impl Reveal {
    /// Black at `now`, waiting for a frame of each of `outputs`.
    #[must_use]
    pub fn new(outputs: &[OutputId], now: Instant) -> Reveal {
        Reveal {
            since: now,
            outputs: outputs.iter().map(|id| (*id, None)).collect(),
            start: None,
        }
    }

    /// An output appeared. While the screen still waits it is waited for
    /// too; once the fade in is decided it joins at the shared level.
    pub fn output_added(&mut self, output: OutputId) {
        if self.start.is_none() && !self.outputs.iter().any(|(id, _)| *id == output) {
            self.outputs.push((output, None));
        }
    }

    /// An output went away: it is no longer waited for.
    pub fn output_removed(&mut self, output: OutputId) {
        self.outputs.retain(|(id, _)| *id != output);
        self.settle();
    }

    /// A frame callback of `output` came at `now`. For the first one of an
    /// output still waited for, returns how long after the start it came.
    pub fn frame_done(&mut self, output: OutputId, now: Instant) -> Option<Duration> {
        let (_, seen) = self.outputs.iter_mut().find(|(id, _)| *id == output)?;
        if seen.is_some() {
            return None;
        }
        *seen = Some(now);
        self.settle();
        Some(now.saturating_duration_since(self.since))
    }

    /// Fixes the start once every output waited for has had its frame.
    fn settle(&mut self) {
        if self.start.is_some() || self.outputs.is_empty() {
            return;
        }
        let last = self
            .outputs
            .iter()
            .map(|(_, seen)| *seen)
            .try_fold(self.since, |last, seen| seen.map(|at| last.max(at)));
        self.start = last.map(|last| last + REVEAL_MARGIN);
    }

    /// When the fade in starts: after the margin, or at the cap.
    fn begins(&self) -> Instant {
        let cap = self.since + REVEAL_CAP;
        self.start.map_or(cap, |start| start.min(cap))
    }

    /// The next instant a frame must be drawn whether or not the compositor
    /// answered the last frame callback: the fade's start, then its end, so
    /// the screen shows at the cap even if no output ever answers. `None`
    /// once the fade in is over.
    #[must_use]
    pub fn next_deadline(&self, now: Instant) -> Option<Instant> {
        let begins = self.begins();
        let ends = begins + REVEAL_IN;
        if now < begins {
            Some(begins)
        } else if now < ends {
            Some(ends)
        } else {
            None
        }
    }

    /// The black's opacity at `now`, 1 (black) to 0. Reduced motion cuts to 0
    /// when the fade would start.
    #[must_use]
    pub fn level(&self, now: Instant, reduced: bool) -> f32 {
        let begins = self.begins();
        if now < begins {
            return 1.0;
        }
        if reduced {
            return 0.0;
        }
        let t = now.saturating_duration_since(begins).as_secs_f32() / REVEAL_IN.as_secs_f32();
        1.0 - ONE_UI.eval(t)
    }
}

/// The card's opacity and the black's over everything, `since` the login was
/// accepted: the card fades out over [`EXIT_CARD`], then the black comes in
/// over [`EXIT_BLACK`]. Reduced motion is black at once.
#[must_use]
pub fn exit_levels(since: Instant, now: Instant, reduced: bool) -> (f32, f32) {
    if reduced {
        return (0.0, 1.0);
    }
    let gone = now.saturating_duration_since(since);
    let card = gone.as_secs_f32() / EXIT_CARD.as_secs_f32();
    let black = gone.saturating_sub(EXIT_CARD).as_secs_f32() / EXIT_BLACK.as_secs_f32();
    (1.0 - ONE_UI.eval(card), ONE_UI.eval(black))
}

/// The black's opacity at `now` after a login that began at `began` failed
/// at `ended`: from the black it had reached back to 0 over [`RETURN_IN`].
/// Reduced motion is a cut.
#[must_use]
pub fn return_level(began: Instant, ended: Instant, now: Instant, reduced: bool) -> f32 {
    if reduced {
        return 0.0;
    }
    let from = exit_levels(began, ended, false).1;
    let t = now.saturating_duration_since(ended).as_secs_f32() / RETURN_IN.as_secs_f32();
    from * (1.0 - ONE_UI.eval(t))
}

/// How long the session's start waits after greetd accepted the login: until
/// the screen is black, or not at all under reduced motion.
#[must_use]
pub fn handover(reduced: bool) -> Duration {
    if reduced {
        Duration::ZERO
    } else {
        EXIT_CARD + EXIT_BLACK
    }
}

#[cfg(test)]
mod tests {
    use celestina_paint::Theme;

    use super::*;

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    const A: OutputId = OutputId(1);
    const B: OutputId = OutputId(2);
    const C: OutputId = OutputId(3);

    #[test]
    fn black_until_every_output_has_a_frame() {
        let t0 = Instant::now();
        let mut reveal = Reveal::new(&[A, B, C], t0);
        assert_eq!(reveal.frame_done(A, t0 + ms(900)), Some(ms(900)));
        assert!(reveal.frame_done(B, t0 + ms(1_600)).is_some());
        // A second callback of the same output changes nothing.
        assert_eq!(reveal.frame_done(A, t0 + ms(2_000)), None);
        assert_eq!(reveal.level(t0 + ms(3_100), false), 1.0);
        assert!(reveal.frame_done(C, t0 + ms(3_200)).is_some());
        assert_eq!(reveal.level(t0 + ms(3_400), false), 1.0);
        let mid = reveal.level(t0 + ms(3_750), false);
        assert!(mid > 0.0 && mid < 1.0, "{mid}");
        assert_eq!(reveal.level(t0 + ms(4_000), false), 0.0);
        assert_eq!(reveal.level(t0 + ms(9_000), false), 0.0);
    }

    #[test]
    fn fade_in_after_cap_without_every_output() {
        let t0 = Instant::now();
        let mut reveal = Reveal::new(&[A, B], t0);
        reveal.frame_done(A, t0 + ms(200));
        // B never answers.
        assert_eq!(reveal.level(t0 + ms(5_999), false), 1.0);
        let mid = reveal.level(t0 + REVEAL_CAP + ms(250), false);
        assert!(mid > 0.0 && mid < 1.0, "{mid}");
        assert_eq!(reveal.level(t0 + REVEAL_CAP + REVEAL_IN, false), 0.0);
        // No output at all: the cap still lifts it.
        let none = Reveal::new(&[], t0);
        assert_eq!(none.level(t0 + ms(5_999), false), 1.0);
        assert_eq!(none.level(t0 + REVEAL_CAP + REVEAL_IN, false), 0.0);
    }

    #[test]
    fn reduced_motion_cuts_but_still_waits() {
        let t0 = Instant::now();
        let mut reveal = Reveal::new(&[A, B], t0);
        reveal.frame_done(A, t0 + ms(100));
        assert_eq!(reveal.level(t0 + ms(3_000), true), 1.0);
        reveal.frame_done(B, t0 + ms(3_000));
        assert_eq!(reveal.level(t0 + ms(3_299), true), 1.0);
        assert_eq!(reveal.level(t0 + ms(3_300), true), 0.0);
        assert_eq!(handover(true), Duration::ZERO);
        assert_eq!(exit_levels(t0, t0, true), (0.0, 1.0));
    }

    #[test]
    fn an_unplugged_output_is_not_waited_for() {
        let t0 = Instant::now();
        let mut reveal = Reveal::new(&[A, B], t0);
        reveal.frame_done(A, t0 + ms(500));
        reveal.output_removed(B);
        // The margin counts from the last frame seen.
        assert_eq!(reveal.level(t0 + ms(799), false), 1.0);
        assert_eq!(reveal.level(t0 + ms(800) + REVEAL_IN, false), 0.0);
    }

    #[test]
    fn an_output_that_appears_is_waited_for_until_the_fade_is_decided() {
        let t0 = Instant::now();
        let mut reveal = Reveal::new(&[], t0);
        reveal.output_added(A);
        reveal.output_added(A);
        reveal.frame_done(A, t0 + ms(100));
        assert_eq!(reveal.level(t0 + ms(900), false), 0.0);
        // Decided: a late output joins at the shared level, without a fade.
        reveal.output_added(B);
        assert_eq!(reveal.frame_done(B, t0 + ms(1_000)), None);
        assert_eq!(reveal.level(t0 + ms(1_000), false), 0.0);
    }

    #[test]
    fn exit_fades_the_card_then_the_screen() {
        let t0 = Instant::now();
        assert_eq!(exit_levels(t0, t0, false), (1.0, 0.0));
        let (card, black) = exit_levels(t0, t0 + ms(175), false);
        assert!(card > 0.0 && card < 1.0, "{card}");
        assert_eq!(black, 0.0);
        assert_eq!(exit_levels(t0, t0 + EXIT_CARD, false), (0.0, 0.0));
        let (card, black) = exit_levels(t0, t0 + ms(525), false);
        assert_eq!(card, 0.0);
        assert!(black > 0.0 && black < 1.0, "{black}");
        assert_eq!(exit_levels(t0, t0 + ms(700), false), (0.0, 1.0));
        assert_eq!(handover(false), ms(700));
    }

    /// The frames a surface draws when the compositor never sends a frame
    /// callback: the first one (the configure), then only the forced
    /// deadlines the greeter asks for. The last frame must be visible.
    #[test]
    fn without_any_frame_callback_the_cap_still_shows_the_screen() {
        let t0 = Instant::now();
        let reveal = Reveal::new(&[A, B], t0);
        let mut now = t0 + ms(30);
        let mut drawn = vec![reveal.level(now, false)];
        while let Some(at) = reveal.next_deadline(now) {
            assert!(at > now, "a deadline in the past would spin");
            now = at;
            drawn.push(reveal.level(now, false));
            assert!(drawn.len() < 8, "{drawn:?}");
        }
        assert_eq!(drawn.first(), Some(&1.0));
        assert_eq!(drawn.last(), Some(&0.0), "{drawn:?}");
        assert!(now <= t0 + REVEAL_CAP + REVEAL_IN);
        // Reduced motion: the cut at the cap is the last frame.
        let mut now = t0;
        while let Some(at) = reveal.next_deadline(now) {
            now = at;
        }
        assert_eq!(reveal.level(now, true), 0.0);
        // With every frame seen, the deadlines follow the margin instead.
        let mut seen = Reveal::new(&[A], t0);
        let _ = seen.frame_done(A, t0 + ms(40));
        assert_eq!(seen.next_deadline(t0 + ms(50)), Some(t0 + ms(340)));
        assert_eq!(seen.next_deadline(t0 + ms(340)), Some(t0 + ms(840)));
        assert_eq!(seen.next_deadline(t0 + ms(840)), None);
    }

    #[test]
    fn a_failed_start_fades_the_screen_back_from_black() {
        let t0 = Instant::now();
        // Failed once black: from 1 back to 0 over `slow`.
        let ended = t0 + ms(800);
        assert_eq!(return_level(t0, ended, ended, false), 1.0);
        let mid = return_level(t0, ended, ended + ms(175), false);
        assert!(mid > 0.0 && mid < 1.0, "{mid}");
        assert_eq!(return_level(t0, ended, ended + RETURN_IN, false), 0.0);
        // Failed halfway to black: from that black, never darker.
        let ended = t0 + ms(525);
        let from = exit_levels(t0, ended, false).1;
        assert_eq!(return_level(t0, ended, ended, false), from);
        assert!(return_level(t0, ended, ended + ms(100), false) < from);
        // Reduced motion: a cut.
        assert_eq!(return_level(t0, t0, t0, true), 0.0);
        assert_eq!(RETURN_IN, EXIT_BLACK);
    }

    #[test]
    fn the_durations_are_the_motion_tokens() {
        let motion = Theme::dark().motion;
        assert_eq!(REVEAL_IN, ms(u64::from(motion.ceiling)));
        assert_eq!(EXIT_CARD, ms(u64::from(motion.slow)));
        assert_eq!(EXIT_BLACK, ms(u64::from(motion.slow)));
    }
}
