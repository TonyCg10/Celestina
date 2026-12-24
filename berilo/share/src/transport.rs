//! Frames between the capture thread and the window: one slot holding the
//! latest frame (an older one is dropped, never queued) and the 30 a second
//! pace.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

pub const WIDTH: u32 = 1920;
pub const HEIGHT: u32 = 1080;
pub const FRAME_BYTES: usize = (WIDTH as usize) * (HEIGHT as usize) * 4;
pub const MIN_GAP: Duration = Duration::from_millis(33);

/// The latest captured frame, shared by the capture thread and the window.
#[derive(Clone, Debug, Default)]
pub struct Latest(Arc<Mutex<(Option<Vec<u8>>, u64)>>);

impl Latest {
    /// Puts a frame; true when the slot was empty (the window needs a
    /// wake), false when an untaken frame was dropped for it.
    pub fn put(&self, frame: Vec<u8>) -> bool {
        let mut slot = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let was_empty = slot.0.is_none();
        if !was_empty {
            slot.1 += 1;
        }
        slot.0 = Some(frame);
        was_empty
    }

    pub fn take(&self) -> Option<Vec<u8>> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .0
            .take()
    }

    /// Frames replaced before the window took them.
    pub fn dropped(&self) -> u64 {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).1
    }
}

/// At most one frame per [`MIN_GAP`].
#[derive(Debug, Default)]
pub struct Pace {
    last: Option<Instant>,
}

impl Pace {
    pub fn admit(&mut self, now: Instant) -> bool {
        if self
            .last
            .is_some_and(|at| now.saturating_duration_since(at) < MIN_GAP)
        {
            return false;
        }
        self.last = Some(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lagging_renderer_drops_frames() {
        let latest = Latest::default();
        assert!(latest.put(vec![1]));
        assert!(!latest.put(vec![2]), "the second frame replaces the first");
        assert_eq!(latest.take(), Some(vec![2]));
        assert_eq!(latest.take(), None);
        assert_eq!(latest.dropped(), 1);
    }

    #[test]
    fn at_most_thirty_a_second() {
        let mut pace = Pace::default();
        let t0 = Instant::now();
        assert!(pace.admit(t0));
        assert!(!pace.admit(t0 + Duration::from_millis(10)));
        assert!(pace.admit(t0 + MIN_GAP));
        let admitted = (0..1000)
            .filter(|i| pace.admit(t0 + Duration::from_millis(100 + i)))
            .count();
        assert!(admitted <= 31, "{admitted} in a second");
    }
}
