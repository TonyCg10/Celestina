//! The last tile size niri had for each window, kept after the window leaves
//! the model: a minimized window is not in it, and its thumbnail needs its size to
//! place it again (design 8.2). Pure state, fed from each model the loop
//! receives.

use std::collections::HashMap;

use super::niri::NiriModel;

/// How many windows' sizes are remembered.
pub const MAX_REMEMBERED: usize = 1024;

/// The last tile size the niri model had for each window, kept after the
/// window leaves the model (a minimized window is not in it).
#[derive(Debug, Default)]
pub struct TileSizes {
    sizes: HashMap<u64, (i32, i32)>,
}

impl TileSizes {
    /// Records every window of `model` whose tile size has two positive sides.
    /// An empty model (the stream lost) changes nothing.
    pub fn record(&mut self, model: &NiriModel) {
        for window in &model.windows {
            let (width, height) = window.tile_size;
            if width > 0 && height > 0 {
                self.sizes.insert(window.id, (width, height));
            }
        }
        if self.sizes.len() <= MAX_REMEMBERED {
            return;
        }
        // Niri's ids grow, so the lowest absent id is the oldest.
        let mut absent: Vec<u64> = self
            .sizes
            .keys()
            .copied()
            .filter(|id| !model.windows.iter().any(|window| window.id == *id))
            .collect();
        absent.sort_unstable();
        let excess = self.sizes.len() - MAX_REMEMBERED;
        for id in absent.into_iter().take(excess) {
            self.sizes.remove(&id);
        }
    }

    /// The last size recorded for `window`, in whole logical px.
    #[must_use]
    pub fn get(&self, window: u64) -> Option<(i32, i32)> {
        self.sizes.get(&window).copied()
    }

    /// Forgets `window`: it is neither in the model nor minimized any more.
    pub fn forget(&mut self, window: u64) {
        self.sizes.remove(&window);
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.sizes.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sizes.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::super::niri::Window;
    use super::*;

    fn model(windows: &[(u64, (i32, i32))]) -> NiriModel {
        NiriModel {
            windows: windows
                .iter()
                .map(|&(id, tile_size)| Window {
                    id,
                    tile_size,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_size_outlives_its_window() {
        let mut sizes = TileSizes::default();
        sizes.record(&model(&[(7, (1256, 1360))]));
        sizes.record(&model(&[(8, (100, 100))]));
        assert_eq!(sizes.get(7), Some((1256, 1360)));
    }

    #[test]
    fn a_new_size_replaces_the_old() {
        let mut sizes = TileSizes::default();
        sizes.record(&model(&[(7, (1256, 1360))]));
        sizes.record(&model(&[(7, (800, 600))]));
        assert_eq!(sizes.get(7), Some((800, 600)));
        assert_eq!(sizes.len(), 1);
    }

    #[test]
    fn a_size_without_area_is_not_recorded() {
        let mut sizes = TileSizes::default();
        sizes.record(&model(&[(1, (0, 0)), (2, (0, 500)), (3, (-3, 10))]));
        assert_eq!(sizes.get(1), None);
        assert_eq!(sizes.get(2), None);
        assert_eq!(sizes.get(3), None);
        assert!(sizes.is_empty());
        sizes.record(&model(&[(1, (640, 360))]));
        sizes.record(&model(&[(1, (0, 0))]));
        assert_eq!(sizes.get(1), Some((640, 360)));
    }

    #[test]
    fn the_empty_model_of_a_lost_stream_forgets_nothing() {
        let mut sizes = TileSizes::default();
        sizes.record(&model(&[(7, (1256, 1360))]));
        sizes.record(&NiriModel::default());
        assert_eq!(sizes.get(7), Some((1256, 1360)));
    }

    #[test]
    fn the_memory_is_bounded_and_drops_the_oldest_absent_window() {
        let mut sizes = TileSizes::default();
        let first: Vec<(u64, (i32, i32))> = (1..=1024).map(|id| (id, (100, 100))).collect();
        sizes.record(&model(&first));
        assert_eq!(sizes.len(), MAX_REMEMBERED);
        let next: Vec<(u64, (i32, i32))> = (2000..=2009).map(|id| (id, (200, 200))).collect();
        sizes.record(&model(&next));
        assert_eq!(sizes.len(), MAX_REMEMBERED);
        assert_eq!(sizes.get(1), None);
        assert!(sizes.get(11).is_some());
        assert!(sizes.get(2005).is_some());
    }

    #[test]
    fn forgetting_a_window_removes_it() {
        let mut sizes = TileSizes::default();
        sizes.record(&model(&[(7, (1256, 1360))]));
        sizes.forget(7);
        assert_eq!(sizes.get(7), None);
        assert!(sizes.is_empty());
    }
}
