//! Files dropped on the window: where each one goes and the bounded queue that
//! adds them one after another.

use std::{collections::VecDeque, path::PathBuf};

use crate::BottleSlug;

/// The most files waiting to be added.
pub const DROP_QUEUE_MAX: usize = 32;

/// Where a dropped file goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DropPlace {
    /// Straight into an environment.
    Bottle(BottleSlug),
    /// Straight among the loose programs.
    Loose,
    /// The add dialog asks.
    Ask,
}

/// The dropped files not added yet, in order.
#[derive(Debug, Default)]
pub struct DropQueue(VecDeque<(PathBuf, DropPlace)>);

impl DropQueue {
    /// Queues `paths` for `place`; returns how many did not fit.
    pub fn push(&mut self, paths: Vec<PathBuf>, place: &DropPlace) -> usize {
        let room = DROP_QUEUE_MAX - self.0.len().min(DROP_QUEUE_MAX);
        let left_out = paths.len().saturating_sub(room);
        let taken = paths.into_iter().take(room);
        self.0.extend(taken.map(|path| (path, place.clone())));
        left_out
    }

    pub fn pop(&mut self) -> Option<(PathBuf, DropPlace)> {
        self.0.pop_front()
    }

    /// Puts back a file that could not be taken yet.
    pub fn put_back(&mut self, path: PathBuf, place: DropPlace) {
        self.0.push_front((path, place));
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_come_out_in_order_and_the_queue_is_bounded() {
        let mut queue = DropQueue::default();
        let paths = (0..DROP_QUEUE_MAX + 3).map(|n| PathBuf::from(format!("/{n}")));
        assert_eq!(queue.push(paths.collect(), &DropPlace::Loose), 3);
        assert_eq!(queue.push(vec!["/late".into()], &DropPlace::Ask), 1);
        let first = queue.pop();
        assert_eq!(first, Some(("/0".into(), DropPlace::Loose)));
        queue.put_back("/0".into(), DropPlace::Loose);
        assert_eq!(queue.pop(), first);
        queue.clear();
        assert!(queue.is_empty());
    }
}
