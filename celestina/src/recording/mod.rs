//! The recording capsule (Selenita in Rust, design
//! `docs/superpowers/specs/2026-12-14-selenita-rust-design.md` §5.2, "Shell
//! capsule"): while Selenita records, a capsule sits left of the Island with
//! the pulsing dot and the time, pause or resume, stop and save, and discard.
//!
//! Selenita publishes `State` and `Elapsed` on `org.celestina.Selenita1`;
//! [`watch`] follows them on [`watch::SELENITA_NAME`] and sends
//! the loop a [`Published`] whenever they change. Each Island keeps a
//! [`Capsule`]: what the bar shows of the last [`Published`], and the one
//! piece of state that is the shell's own, the discard armed by a first press
//! ([`DISCARD_ARM`]). The capsule's view and its bar piece are [`view`]'s.
//!
//! The shell knows a recording only by what Selenita publishes: nothing else
//! (a window title, say) says it records.

pub mod view;
pub mod watch;

#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

pub use watch::{RecordingHandle, SELENITA_NAME};

/// How long a first press on discard keeps it armed: a second press within
/// it discards. Token candidate.
pub const DISCARD_ARM: Duration = Duration::from_secs(3);

/// What Selenita says its recording is doing: the `State` property's word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Phase {
    #[default]
    Idle,
    Preparing,
    Recording,
    Paused,
    Stopping,
    /// The last recording failed; Selenita shows why. The capsule treats it
    /// as idle.
    Failed,
}

impl Phase {
    /// The phase the bus word `word` names; an unknown word is idle.
    #[must_use]
    pub fn parse(word: &str) -> Phase {
        match word {
            "preparing" => Phase::Preparing,
            "recording" => Phase::Recording,
            "paused" => Phase::Paused,
            "stopping" => Phase::Stopping,
            "failed" => Phase::Failed,
            _ => Phase::Idle,
        }
    }

    /// Whether a recording is under way that a stop would end: starting,
    /// running or paused. Not `Stopping` (already ending) nor `Failed`.
    #[must_use]
    pub fn is_under_way(self) -> bool {
        matches!(self, Phase::Preparing | Phase::Recording | Phase::Paused)
    }

    /// Whether the bar shows the capsule in this phase.
    #[must_use]
    pub fn shows_capsule(self) -> bool {
        matches!(self, Phase::Recording | Phase::Paused | Phase::Stopping)
    }
}

/// What the watcher last read from Selenita: its phase, the whole seconds
/// recorded (paused time excluded) and whether a Selenita publishes them at
/// all (`false` with none, or one with no `State`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Published {
    pub phase: Phase,
    pub elapsed: u32,
    pub present: bool,
}

/// What the shell asks of the recording Selenita.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Pause,
    Resume,
    /// Stop and save.
    Stop,
    /// Stop and delete the segments.
    Discard,
    /// Raise Selenita's window (`org.celestina.Application1.Activate`).
    Raise,
}

/// The capsule's buttons, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// The dot and the time.
    Time,
    PauseResume,
    Stop,
    Discard,
}

/// One bar's capsule: the last state Selenita published and the discard's
/// arming.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Capsule {
    published: Published,
    /// When a first press armed discard.
    armed: Option<Instant>,
    /// When the stop began, for the spinner.
    stopping_since: Option<Instant>,
}

impl Capsule {
    /// Takes in `published` at `now`; whether what the capsule shows changed.
    /// A phase without a capsule disarms discard.
    pub fn set(&mut self, published: Published, now: Instant) -> bool {
        if published == self.published {
            return false;
        }
        if published.phase == Phase::Stopping {
            self.stopping_since.get_or_insert(now);
        } else {
            self.stopping_since = None;
        }
        if !published.phase.shows_capsule() || published.phase == Phase::Stopping {
            self.armed = None;
        }
        self.published = published;
        true
    }

    /// The last state Selenita published.
    #[must_use]
    pub fn published(&self) -> Published {
        self.published
    }

    /// Whether the bar shows the capsule.
    #[must_use]
    pub fn shows(&self) -> bool {
        self.published.present && self.published.phase.shows_capsule()
    }

    /// Whether discard is armed at `now`.
    #[must_use]
    pub fn armed(&self, now: Instant) -> bool {
        self.armed
            .is_some_and(|at| now.saturating_duration_since(at) < DISCARD_ARM)
    }

    /// When the stop began, while the capsule is stopping.
    #[must_use]
    pub fn stopping_since(&self) -> Option<Instant> {
        self.stopping_since
    }

    /// A press on `button` at `now`: what to ask of Selenita, if anything.
    /// Discard asks only on a second press within [`DISCARD_ARM`] of the
    /// first; a press after that arms it again. While stopping the capsule is
    /// the spinner alone and asks nothing.
    pub fn press(&mut self, button: Button, now: Instant) -> Option<Command> {
        if !self.shows() || self.published.phase == Phase::Stopping {
            return None;
        }
        match button {
            Button::Time => Some(Command::Raise),
            Button::PauseResume => Some(if self.published.phase == Phase::Paused {
                Command::Resume
            } else {
                Command::Pause
            }),
            Button::Stop => {
                self.armed = None;
                Some(Command::Stop)
            }
            Button::Discard => {
                if self.armed(now) {
                    self.armed = None;
                    Some(Command::Discard)
                } else {
                    self.armed = Some(now);
                    None
                }
            }
        }
    }

    /// Lets an expired arming go at `now`; whether the look changed.
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.armed.is_some() && !self.armed(now) {
            self.armed = None;
            return true;
        }
        false
    }

    /// How long until the arming expires at `now`, while armed.
    #[must_use]
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        let at = self.armed?;
        Some((at + DISCARD_ARM).saturating_duration_since(now))
    }
}

/// The time recorded as the capsule shows it: `m:ss`, or `h:mm:ss` from an
/// hour.
#[must_use]
pub fn clock(seconds: u32) -> String {
    let (h, m, s) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}
