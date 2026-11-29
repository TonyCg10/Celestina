//! The corner's pure carousel: which item of the arc is the main one and how
//! many slots every item sits from it. The order of the windows never changes;
//! the wheel only moves the main one along it, in a circle.

/// An item of the arc: a minimized window, or the window being dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Item {
    /// A window of the minimized list, by its id.
    Window(u64),
    /// The window under an interactive move, not in the list yet.
    Ghost(u64),
}

/// Which window of the arc the wheel has made the main one.
///
/// Every method takes the minimized windows as they are now, oldest first, so
/// the last one is the newest.
#[derive(Debug, Default)]
pub struct Carousel {
    /// The main window the wheel chose.
    chosen: Option<u64>,
}

impl Carousel {
    /// The arc's items in order: `windows`, then the ghost if any. A ghost
    /// already in `windows` (the list arrived before its move ended) is not
    /// listed twice.
    #[must_use]
    pub fn items(windows: &[u64], ghost: Option<u64>) -> Vec<Item> {
        windows
            .iter()
            .copied()
            .map(Item::Window)
            .chain(unlisted(windows, ghost).map(Item::Ghost))
            .collect()
    }

    /// The main item: the ghost if any; else the chosen window if it is still
    /// listed; else the last window.
    #[must_use]
    pub fn main(&self, windows: &[u64], ghost: Option<u64>) -> Option<Item> {
        if let Some(id) = unlisted(windows, ghost) {
            return Some(Item::Ghost(id));
        }
        self.chosen
            .filter(|id| windows.contains(id))
            .or_else(|| windows.last().copied())
            .map(Item::Window)
    }

    /// The offset of every item from the main one, in the order of
    /// [`Carousel::items`]: the shorter way round the circle, and forward when
    /// both ways are as long.
    #[must_use]
    pub fn offsets(&self, windows: &[u64], ghost: Option<u64>) -> Vec<(Item, i32)> {
        let items = Self::items(windows, ghost);
        let main = self.main(windows, ghost);
        let Some((m, _)) = (0_i32..).zip(&items).find(|(_, item)| Some(**item) == main) else {
            return Vec::new();
        };
        let n = items.len() as i32;
        (0..n)
            .zip(items)
            .map(|(i, item)| {
                let k = (i - m).rem_euclid(n);
                (item, if k > n / 2 { k - n } else { k })
            })
            .collect()
    }

    /// One wheel step: `forward` makes the next window of the list the main
    /// one, else the previous, circularly. False, and nothing changes, with
    /// fewer than two windows.
    pub fn step(&mut self, windows: &[u64], forward: bool) -> bool {
        let count = windows.len();
        if count < 2 {
            return false;
        }
        let main = self.main(windows, None);
        let Some(at) = windows
            .iter()
            .position(|&id| Some(Item::Window(id)) == main)
        else {
            return false;
        };
        // One step back is `count - 1` steps forward.
        let steps = if forward { 1 } else { count - 1 };
        self.chosen = windows.get((at + steps) % count).copied();
        true
    }

    /// Forgets a chosen window that is no longer listed.
    pub fn reconcile(&mut self, windows: &[u64]) {
        self.chosen = self.chosen.filter(|id| windows.contains(id));
    }

    /// Forgets the choice altogether: the radial closed.
    pub fn reset(&mut self) {
        self.chosen = None;
    }
}

/// The ghost, unless `windows` lists it already.
fn unlisted(windows: &[u64], ghost: Option<u64>) -> Option<u64> {
    ghost.filter(|id| !windows.contains(id))
}

#[cfg(test)]
mod tests {
    use super::Item::{Ghost, Window};
    use super::*;

    #[test]
    fn the_last_window_is_main_on_open() {
        let carousel = Carousel::default();
        assert_eq!(carousel.main(&[1, 2, 3], None), Some(Window(3)));
        // One window on each side: the first one is a step ahead, round the end.
        assert_eq!(
            carousel.offsets(&[1, 2, 3], None),
            [(Window(1), 1), (Window(2), -1), (Window(3), 0)]
        );
    }

    #[test]
    fn offsets_wrap_past_half() {
        let offsets = Carousel::default().offsets(&[1, 2, 3, 4, 5, 6, 7], None);
        assert_eq!(
            offsets,
            [
                (Window(1), 1),
                (Window(2), 2),
                (Window(3), 3),
                (Window(4), -3),
                (Window(5), -2),
                (Window(6), -1),
                (Window(7), 0),
            ]
        );
        assert_eq!(offsets.iter().filter(|(_, k)| k.abs() <= 2).count(), 5);
    }

    #[test]
    fn two_windows_sit_at_zero_and_one() {
        assert_eq!(
            Carousel::default().offsets(&[1, 2], None),
            [(Window(1), 1), (Window(2), 0)]
        );
    }

    #[test]
    fn a_step_moves_the_main_without_reordering() {
        let windows = [1, 2, 3];
        let order = [Window(1), Window(2), Window(3)];
        let mut carousel = Carousel::default();
        for (forward, main) in [(true, 1), (true, 2), (false, 1), (false, 3)] {
            assert!(carousel.step(&windows, forward));
            assert_eq!(carousel.main(&windows, None), Some(Window(main)));
            assert_eq!(Carousel::items(&windows, None), order);
            let listed: Vec<Item> = carousel
                .offsets(&windows, None)
                .into_iter()
                .map(|(item, _)| item)
                .collect();
            assert_eq!(listed, order);
        }
    }

    #[test]
    fn a_step_needs_two_windows() {
        let mut carousel = Carousel::default();
        for forward in [true, false] {
            assert!(!carousel.step(&[], forward));
            assert!(!carousel.step(&[1], forward));
        }
        // The refused steps chose nothing: a newer window is still the main one.
        assert_eq!(carousel.main(&[1, 2], None), Some(Window(2)));
    }

    #[test]
    fn the_ghost_is_main_and_the_windows_shift() {
        let mut carousel = Carousel::default();
        assert!(carousel.step(&[1, 2, 3], true));
        assert_eq!(
            Carousel::items(&[1, 2, 3], Some(9)),
            [Window(1), Window(2), Window(3), Ghost(9)]
        );
        assert_eq!(carousel.main(&[1, 2, 3], Some(9)), Some(Ghost(9)));
        assert_eq!(
            carousel.offsets(&[1, 2, 3], Some(9)),
            [
                (Window(1), 1),
                (Window(2), 2),
                (Window(3), -1),
                (Ghost(9), 0),
            ]
        );
        assert_eq!(carousel.offsets(&[], Some(9)), [(Ghost(9), 0)]);
    }

    #[test]
    fn a_vanished_choice_falls_back_to_the_last() {
        let mut carousel = Carousel::default();
        assert!(carousel.step(&[1, 2, 3], true));
        assert_eq!(carousel.main(&[1, 2, 3], None), Some(Window(1)));
        assert_eq!(carousel.main(&[2, 3], None), Some(Window(3)));
        carousel.reconcile(&[2, 3]);
        assert_eq!(carousel.main(&[2, 3], None), Some(Window(3)));
        // Forgotten, not merely hidden: the window coming back is not chosen.
        assert_eq!(carousel.main(&[2, 3, 1], None), Some(Window(1)));
        assert_eq!(carousel.main(&[1, 2, 3], None), Some(Window(3)));
    }

    #[test]
    fn a_listed_choice_survives_a_change_of_the_list() {
        let mut carousel = Carousel::default();
        assert!(carousel.step(&[1, 2, 3], true));
        carousel.reconcile(&[1, 3, 4]);
        assert_eq!(carousel.main(&[1, 3, 4], None), Some(Window(1)));
        carousel.reset();
        assert_eq!(carousel.main(&[1, 3, 4], None), Some(Window(4)));
    }

    #[test]
    fn a_ghost_already_minimized_is_not_doubled() {
        assert_eq!(Carousel::items(&[1, 9], Some(9)), [Window(1), Window(9)]);
        let carousel = Carousel::default();
        assert_eq!(carousel.main(&[1, 9], Some(9)), Some(Window(9)));
        assert_eq!(
            carousel.offsets(&[1, 9], Some(9)),
            [(Window(1), 1), (Window(9), 0)]
        );
    }

    #[test]
    fn no_items_no_main() {
        let mut carousel = Carousel::default();
        assert_eq!(carousel.main(&[], None), None);
        assert!(carousel.offsets(&[], None).is_empty());
        assert!(Carousel::items(&[], None).is_empty());
        carousel.reconcile(&[]);
        assert_eq!(carousel.main(&[], None), None);
    }
}
