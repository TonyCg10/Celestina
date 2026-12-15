//! When the label of an icon-only control shows and goes (the icon labels
//! design, `docs/superpowers/specs/2026-12-14-icon-labels-design.md`, §5.3),
//! without a surface: `LABEL_DELAY` of rest, at once within `LABEL_GRACE` of
//! the last label, at once on a keyboard focus move. The window host's label
//! popup and the shell's recording capsule both run on it.

use std::time::{Duration, Instant};

use celestina_ui::Key;

/// How long the pointer rests on a control before its label shows. Token
/// candidate.
pub const LABEL_DELAY: Duration = Duration::from_millis(500);
/// How soon after a label went the next one shows at once (a sweep along a
/// toolbar). Token candidate.
pub const LABEL_GRACE: Duration = Duration::from_millis(300);

/// Which labelled control should show its label, and when.
#[derive(Debug, Default)]
pub struct LabelClock {
    /// The labelled control under the pointer.
    hovered: Option<Key>,
    /// The control whose label waits to show, and from when.
    wanted: Option<(Key, Instant)>,
    /// The control whose label shows.
    shown: Option<Key>,
    /// When the last label went.
    hidden_at: Option<Instant>,
}

impl LabelClock {
    /// Within the grace of the last label at `now`.
    fn in_grace(&self, now: Instant) -> bool {
        self.hidden_at
            .is_some_and(|at| now.saturating_duration_since(at) < LABEL_GRACE)
    }

    /// The shown label goes at `now`.
    fn drop_shown(&mut self, now: Instant) {
        if self.shown.take().is_some() {
            self.hidden_at = Some(now);
        }
    }

    /// The pointer is over the labelled control `key` (or none) at `now`.
    /// A new control waits `LABEL_DELAY`, or nothing within the grace of
    /// the last label; leaving one hides its label at once.
    pub fn hover(&mut self, key: Option<Key>, now: Instant) {
        if key == self.hovered {
            return;
        }
        self.hovered = key;
        // The control whose label already shows (keyboard focus) keeps it.
        if key.is_some() && key == self.shown {
            self.wanted = None;
            return;
        }
        let quick = self.shown.is_some() || self.in_grace(now);
        self.drop_shown(now);
        self.wanted = key.map(|key| (key, if quick { now } else { now + LABEL_DELAY }));
    }

    /// The keyboard moved the focus to the labelled control `key` at `now`:
    /// its label shows at once.
    pub fn focus(&mut self, key: Key, now: Instant) {
        self.drop_shown(now);
        self.wanted = Some((key, now));
    }

    /// Every label goes at `now`; the control under the pointer shows its
    /// label again only once the pointer reaches another.
    pub fn hide(&mut self, now: Instant) {
        self.drop_shown(now);
        self.wanted = None;
    }

    /// The control whose label shows from `now`, once: its time came.
    pub fn poll(&mut self, now: Instant) -> Option<Key> {
        let (key, due) = self.wanted?;
        if due > now {
            return None;
        }
        self.wanted = None;
        self.shown = Some(key);
        Some(key)
    }

    /// The control whose label shows.
    pub fn shown(&self) -> Option<Key> {
        self.shown
    }

    /// How long until a waiting label shows, or until the grace of the last
    /// one is over.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        let wanted = self.wanted.map(|(_, due)| due);
        let grace = self
            .hidden_at
            .map(|at| at + LABEL_GRACE)
            .filter(|end| *end > now);
        [wanted, grace]
            .into_iter()
            .flatten()
            .min()
            .map(|at| at.saturating_duration_since(now))
    }

    /// Whether the label surface may stay, drawing nothing, at `now`: a
    /// label went less than `LABEL_GRACE` ago and the next may follow.
    pub fn may_park(&self, now: Instant) -> bool {
        self.in_grace(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn a_rest_of_500_ms_shows_the_label_and_a_sweep_is_at_once() {
        let t0 = Instant::now();
        let mut clock = LabelClock::default();
        clock.hover(Some(Key::named("a")), t0);
        assert_eq!(clock.poll(t0 + 499 * MS), None);
        assert_eq!(clock.wait(t0 + 499 * MS), Some(MS));
        assert_eq!(clock.poll(t0 + 500 * MS), Some(Key::named("a")));
        clock.hover(Some(Key::named("b")), t0 + 600 * MS);
        assert_eq!(clock.poll(t0 + 600 * MS), Some(Key::named("b")));
        clock.hover(None, t0 + 700 * MS);
        assert_eq!(clock.shown(), None);
        clock.hover(Some(Key::named("a")), t0 + 1100 * MS);
        assert_eq!(clock.poll(t0 + 1100 * MS), None, "the grace is over");
    }
}
