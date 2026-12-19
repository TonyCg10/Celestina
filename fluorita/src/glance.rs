//! The hover glance (F14): 700 ms over an available film starts a silent,
//! looping session in its cell; leaving, scrolling or a cell change stops it.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use fluorita_engine::SessionRequest;

/// How long the pointer rests on a film before it plays. Token candidate.
pub const DELAY: Duration = Duration::from_millis(700);

/// Where a glance begins: past a film's titles, a fixed offset rather than
/// a share so a long film does not start an hour in (Qt's rule).
const START_AT: Duration = Duration::from_secs(30);

/// The pointer's rest over a film and the glance it started.
#[derive(Debug, Default)]
pub struct Glance {
    armed: Option<(PathBuf, Instant)>,
    running: Option<PathBuf>,
}

impl Glance {
    /// The pointer is over `film` (an available one) since `now`, or over
    /// nothing that glances. True when a running glance is to stop.
    pub fn hover(&mut self, film: Option<PathBuf>, now: Instant) -> bool {
        let same = match (&film, &self.armed, &self.running) {
            (Some(path), Some((armed, _)), _) => path == armed,
            (Some(path), None, Some(running)) => path == running,
            _ => false,
        };
        if same {
            return false;
        }
        self.armed = film.map(|path| (path, now));
        self.running.take().is_some()
    }

    /// The film whose glance is due at `now`, once.
    pub fn tick(&mut self, now: Instant) -> Option<PathBuf> {
        let due = self
            .armed
            .as_ref()
            .is_some_and(|(_, since)| now.saturating_duration_since(*since) >= DELAY);
        if !due {
            return None;
        }
        let (path, _) = self.armed.take()?;
        self.running = Some(path.clone());
        Some(path)
    }

    /// How long until the armed glance is due.
    pub fn wake_in(&self, now: Instant) -> Option<Duration> {
        self.armed
            .as_ref()
            .map(|(_, since)| DELAY.saturating_sub(now.saturating_duration_since(*since)))
    }

    /// Scrolling or a change of the cells: nothing plays and nothing is
    /// armed. True when a glance was running.
    pub fn stop(&mut self) -> bool {
        self.armed = None;
        self.running.take().is_some()
    }

    pub fn running(&self) -> Option<&Path> {
        self.running.as_deref()
    }
}

/// A glance's session: no sound, no hardware decoder for a picture the size
/// of a cell, from inside the film, looping (a frozen last frame under the
/// pointer reads as a hang).
pub fn shape(mut request: SessionRequest) -> SessionRequest {
    request = request.silent().without_hardware_decoding();
    request.looping = true;
    request.start_at = Some(START_AT);
    request
}
