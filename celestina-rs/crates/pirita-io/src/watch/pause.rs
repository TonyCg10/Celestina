//! Whether this watcher's game is paused, and which suspended window is it:
//! the cgroup's frozen state says paused, Melibea's v3 list says which.

use std::time::{Duration, Instant};

use melibea_client::SuspendedWindow;

/// How long after a list change a freeze is still attributed to the entry
/// that change added (two liveness scans).
pub const ATTRIBUTION_WINDOW: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseState {
    Running,
    Paused { window_id: Option<u64> },
}

#[derive(Debug)]
pub struct Tracker {
    list: Vec<u64>,
    revision: Option<u64>,
    /// The current subscription sent `list`.
    linked: bool,
    /// The window a freeze after the last list change belongs to.
    last_added: Option<u64>,
    last_added_at: Option<Instant>,
    frozen_since: Option<Instant>,
    /// When the frozen game was seen thawed with its window still listed.
    thawed_at: Option<Instant>,
    window_id: Option<u64>,
    paused: Duration,
}

impl Default for Tracker {
    fn default() -> Self {
        Self::new()
    }
}

impl Tracker {
    pub fn new() -> Self {
        Self {
            list: Vec::new(),
            revision: None,
            linked: false,
            last_added: None,
            last_added_at: None,
            frozen_since: None,
            thawed_at: None,
            window_id: None,
            paused: Duration::ZERO,
        }
    }

    /// A new subscription: Melibea may have restarted, with its revisions
    /// counting from the start again.
    pub fn resubscribed(&mut self) {
        self.revision = None;
        self.linked = false;
    }

    /// The subscription is lost: only the cgroup says what is paused.
    pub fn unlinked(&mut self) {
        self.linked = false;
        self.settle();
    }

    /// A `suspended` message. An older or repeated revision is ignored.
    pub fn on_suspended(&mut self, revision: u64, windows: &[SuspendedWindow], now: Instant) {
        if self.revision.is_some_and(|known| revision <= known) {
            return;
        }
        // A change to a known list is one game's suspension, whose windows
        // Melibea resumes by any of their ids; a first list may hold
        // several games.
        let change = self.revision.is_some();
        self.revision = Some(revision);
        self.linked = true;
        let added: Vec<&SuspendedWindow> = windows
            .iter()
            .filter(|window| !self.list.contains(&window.id))
            .collect();
        let one_game = change
            || added
                .windows(2)
                .all(|pair| !pair[0].app_id.is_empty() && pair[0].app_id == pair[1].app_id);
        self.last_added = added.first().filter(|_| one_game).map(|window| window.id);
        self.last_added_at = Some(now);
        self.list = windows.iter().map(|window| window.id).collect();
        if self.frozen_since.is_some() && self.window_id.is_none() {
            self.attribute(now);
        }
        self.settle();
    }

    /// One liveness scan's frozen state.
    pub fn on_scan(&mut self, frozen: bool, now: Instant) {
        if frozen {
            self.thawed_at = None;
            if self.frozen_since.is_none() {
                self.frozen_since = Some(now);
                self.attribute(now);
            }
        } else if self.frozen_since.is_some() {
            self.thawed_at.get_or_insert(now);
            self.settle();
        }
    }

    /// Ends the pause of a thawed game, unless Melibea still lists its window:
    /// its keepalive thaws a suspended game for a few seconds now and then.
    fn settle(&mut self) {
        let (Some(since), Some(thawed)) = (self.frozen_since, self.thawed_at) else {
            return;
        };
        if self.linked && self.window_id.is_some_and(|id| self.list.contains(&id)) {
            return;
        }
        self.paused += thawed.saturating_duration_since(since);
        self.frozen_since = None;
        self.thawed_at = None;
        self.window_id = None;
    }

    fn attribute(&mut self, now: Instant) {
        let recent = self
            .last_added_at
            .is_some_and(|at| now.saturating_duration_since(at) <= ATTRIBUTION_WINDOW);
        if recent {
            self.window_id = self.last_added;
        }
    }

    pub fn state(&self) -> PauseState {
        match self.frozen_since {
            Some(_) => PauseState::Paused {
                window_id: self.window_id,
            },
            None => PauseState::Running,
        }
    }

    /// Time spent frozen, the current pause included.
    pub fn paused(&self, now: Instant) -> Duration {
        self.paused
            + self
                .frozen_since
                .map_or(Duration::ZERO, |since| now.saturating_duration_since(since))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn windows(entries: &[(u64, &str)]) -> Vec<SuspendedWindow> {
        entries
            .iter()
            .map(|(id, app_id)| SuspendedWindow {
                id: *id,
                app_id: (*app_id).to_owned(),
                title: String::new(),
            })
            .collect()
    }

    fn paused(window_id: u64) -> PauseState {
        PauseState::Paused {
            window_id: Some(window_id),
        }
    }

    /// A game suspended after the first list, frozen at `start`.
    fn suspended(start: Instant) -> Tracker {
        let mut tracker = Tracker::new();
        tracker.on_suspended(1, &[], start);
        tracker.on_suspended(2, &windows(&[(7, "game.exe")]), start);
        tracker.on_scan(true, start);
        tracker
    }

    #[test]
    fn a_game_with_two_windows_keeps_one_of_them() {
        let start = Instant::now();
        let mut tracker = Tracker::new();
        tracker.on_suspended(1, &[], start);
        tracker.on_suspended(2, &windows(&[(7, "game.exe"), (8, "launcher.exe")]), start);
        tracker.on_scan(true, start);
        assert_eq!(tracker.state(), paused(7));
    }

    #[test]
    fn a_first_list_with_two_games_names_neither() {
        let start = Instant::now();
        let mut tracker = Tracker::new();
        tracker.on_suspended(1, &windows(&[(7, "a.exe"), (8, "b.exe")]), start);
        tracker.on_scan(true, start);
        assert_eq!(tracker.state(), PauseState::Paused { window_id: None });
    }

    #[test]
    fn a_thaw_of_a_listed_game_is_still_its_pause() {
        let start = Instant::now();
        let mut tracker = suspended(start);
        let second = Duration::from_secs(1);
        tracker.on_scan(false, start + second);
        assert_eq!(tracker.state(), paused(7));
        tracker.on_scan(true, start + 2 * second);
        assert_eq!(tracker.state(), paused(7));
        assert_eq!(tracker.paused(start + 3 * second), 3 * second);
    }

    #[test]
    fn a_resume_ends_with_the_list_that_drops_the_game() {
        let start = Instant::now();
        let second = Duration::from_secs(1);
        let mut thaw_first = suspended(start);
        thaw_first.on_scan(false, start + second);
        thaw_first.on_suspended(3, &[], start + 2 * second);
        assert_eq!(thaw_first.state(), PauseState::Running);
        // Play counts again from the thaw, not from the list.
        assert_eq!(thaw_first.paused(start + 9 * second), second);

        let mut list_first = suspended(start);
        list_first.on_suspended(3, &[], start + second);
        list_first.on_scan(false, start + second);
        assert_eq!(list_first.state(), PauseState::Running);
    }

    #[test]
    fn without_melibea_the_cgroup_says_it() {
        let start = Instant::now();
        let second = Duration::from_secs(1);
        let mut lost_after = suspended(start);
        lost_after.on_scan(false, start + second);
        lost_after.unlinked();
        assert_eq!(lost_after.state(), PauseState::Running);

        let mut lost_before = suspended(start);
        lost_before.unlinked();
        lost_before.on_scan(false, start + second);
        assert_eq!(lost_before.state(), PauseState::Running);
    }
}
