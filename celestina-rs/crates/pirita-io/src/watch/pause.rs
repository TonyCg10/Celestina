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
    last_added: Vec<u64>,
    last_added_at: Option<Instant>,
    frozen_since: Option<Instant>,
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
            last_added: Vec::new(),
            last_added_at: None,
            frozen_since: None,
            window_id: None,
            paused: Duration::ZERO,
        }
    }

    /// A new subscription: Melibea may have restarted, with its revisions
    /// counting from the start again.
    pub fn resubscribed(&mut self) {
        self.revision = None;
    }

    /// A `suspended` message. An older or repeated revision is ignored.
    pub fn on_suspended(&mut self, revision: u64, windows: &[SuspendedWindow], now: Instant) {
        if self.revision.is_some_and(|known| revision <= known) {
            return;
        }
        self.revision = Some(revision);
        let ids: Vec<u64> = windows.iter().map(|window| window.id).collect();
        self.last_added = ids
            .iter()
            .copied()
            .filter(|id| !self.list.contains(id))
            .collect();
        self.last_added_at = Some(now);
        self.list = ids;
        if self.frozen_since.is_some() && self.window_id.is_none() {
            self.attribute(now);
        }
    }

    /// One liveness scan's frozen state.
    pub fn on_scan(&mut self, frozen: bool, now: Instant) {
        match (frozen, self.frozen_since) {
            (true, None) => {
                self.frozen_since = Some(now);
                self.attribute(now);
            }
            (false, Some(since)) => {
                self.paused += now.saturating_duration_since(since);
                self.frozen_since = None;
                self.window_id = None;
            }
            _ => {}
        }
    }

    fn attribute(&mut self, now: Instant) {
        let recent = self
            .last_added_at
            .is_some_and(|at| now.saturating_duration_since(at) <= ATTRIBUTION_WINDOW);
        if let ([only], true) = (self.last_added.as_slice(), recent) {
            self.window_id = Some(*only);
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
