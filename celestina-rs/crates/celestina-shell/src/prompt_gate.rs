//! The gate of a prompt a stranger can raise (portal access, network secrets):
//! one card, the queue, the rate cap, the cool-down and the regrab gap.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// The most requests that wait behind the card that is up.
pub const MAX_QUEUED: usize = 4;
/// The most cards shown in [`RATE_WINDOW`].
pub const MAX_SHOWN_PER_MINUTE: usize = 6;
/// The window of [`MAX_SHOWN_PER_MINUTE`].
pub const RATE_WINDOW: Duration = Duration::from_secs(60);
/// Cards in a row that end without a person's answer before the cool-down.
pub const BACKOFF_ENDINGS: u32 = 3;
/// How long the cool-down refuses every request.
pub const BACKOFF_COOLDOWN: Duration = Duration::from_secs(60);
/// No card takes the keyboard sooner than this after the previous one ended.
pub const REGRAB_GAP: Duration = Duration::from_secs(3);

/// How a card's ending counts toward the cool-down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Resets the count.
    Answered,
    /// Counts: [`BACKOFF_ENDINGS`] of these with no answer between them start
    /// the cool-down.
    Unanswered,
    /// Neither counts nor resets: the card ended for a reason of its own.
    Neutral,
}

/// What [`Gate::admit`] decided for a new request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
    /// It is the card now and was counted as shown. A caller that still
    /// cannot show it (another prompt holds the keyboard, no output) calls
    /// [`Gate::hold`].
    Show,
    /// It waits; [`Gate::next`] says when it is shown.
    Queue,
    /// Answer it with an error; with `notice`, raise the cool-down
    /// notice (once per cool-down).
    Refuse { notice: bool },
}

/// What [`Gate::next`] decided for the front waiting request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// A card is up or nothing waits.
    Idle,
    /// The front may not take the keyboard before this moment.
    Later(Instant),
    /// The front is the card now and was counted as shown.
    Show,
    /// The front is refused: answer it with an error and call again.
    Refuse { notice: bool },
}

/// The counts of one prompt: one card, [`MAX_QUEUED`] waiting, the rate
/// cap, the cool-down and its one notice, and the regrab gap. It holds no
/// request: the caller keeps them in the same order and tells the gate.
#[derive(Debug, Default)]
pub struct Gate {
    up: bool,
    waiting: usize,
    shown: VecDeque<Instant>,
    unanswered: u32,
    cooldown_until: Option<Instant>,
    notice_due: bool,
    last_ended: Option<Instant>,
}

impl Gate {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether a card may take the keyboard at `now` ([`REGRAB_GAP`]).
    #[must_use]
    pub fn may_grab(&self, now: Instant) -> bool {
        self.last_ended
            .is_none_or(|ended| now.saturating_duration_since(ended) >= REGRAB_GAP)
    }

    fn refusal(&mut self, now: Instant) -> Option<bool> {
        while self
            .shown
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= RATE_WINDOW)
        {
            self.shown.pop_front();
        }
        if self.cooldown_until.is_some_and(|until| now < until) {
            return Some(std::mem::take(&mut self.notice_due));
        }
        (self.shown.len() >= MAX_SHOWN_PER_MINUTE).then_some(false)
    }

    fn show(&mut self, now: Instant) {
        self.up = true;
        self.shown.push_back(now);
    }

    /// Decide a new request at `now`.
    pub fn admit(&mut self, now: Instant) -> Admission {
        if let Some(notice) = self.refusal(now) {
            return Admission::Refuse { notice };
        }
        if !self.up && self.waiting == 0 && self.may_grab(now) {
            self.show(now);
            return Admission::Show;
        }
        if self.waiting >= MAX_QUEUED {
            return Admission::Refuse { notice: false };
        }
        self.waiting += 1;
        Admission::Queue
    }

    /// Decide the front waiting request. Call after an ending and when a
    /// [`Next::Later`] moment comes, until [`Next::Idle`] or [`Next::Later`].
    pub fn next(&mut self, now: Instant) -> Next {
        if self.up || self.waiting == 0 {
            return Next::Idle;
        }
        if let Some(notice) = self.refusal(now) {
            self.waiting -= 1;
            return Next::Refuse { notice };
        }
        if let Some(ended) = self.last_ended.filter(|_| !self.may_grab(now)) {
            return Next::Later(ended + REGRAB_GAP);
        }
        self.waiting -= 1;
        self.show(now);
        Next::Show
    }

    /// The card that is up ended at `now`.
    pub fn ended(&mut self, outcome: Outcome, now: Instant) {
        if !self.up {
            return;
        }
        self.up = false;
        self.last_ended = Some(now);
        match outcome {
            Outcome::Answered => self.unanswered = 0,
            Outcome::Unanswered => {
                self.unanswered += 1;
                if self.unanswered >= BACKOFF_ENDINGS {
                    self.unanswered = 0;
                    self.cooldown_until = Some(now + BACKOFF_COOLDOWN);
                    self.notice_due = true;
                }
            }
            Outcome::Neutral => {}
        }
    }

    /// The card just admitted could not be shown after all: it waits at the
    /// front instead, and is not counted as shown.
    pub fn hold(&mut self) {
        if self.up {
            self.up = false;
            self.shown.pop_back();
            self.waiting += 1;
        }
    }

    /// A waiting request left without being shown (its caller withdrew it, the lock).
    pub fn dropped(&mut self) {
        self.waiting = self.waiting.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_card_is_not_counted_as_shown() {
        let now = Instant::now();
        let mut gate = Gate::new();
        for _ in 0..=MAX_SHOWN_PER_MINUTE {
            assert_eq!(gate.admit(now), Admission::Show);
            gate.hold();
            gate.dropped();
        }
        assert_eq!(gate.admit(now), Admission::Show);
    }

    #[test]
    fn an_ending_with_no_card_up_changes_nothing() {
        let now = Instant::now();
        let mut gate = Gate::new();
        for _ in 0..BACKOFF_ENDINGS {
            gate.ended(Outcome::Unanswered, now);
        }
        assert_eq!(gate.admit(now), Admission::Show);
    }
}
