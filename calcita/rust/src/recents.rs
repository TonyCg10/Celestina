//! The recent documents the empty page lists: the first six of the core's
//! store, the row keys, and forgetting one.

use std::{path::Path, time::SystemTime};

use calcita_core::{
    reading::Reading,
    recent::{Recent, RecentStore},
};
use celestina_ui::Key;

use crate::open::OpenRequest;

/// The rows the empty page shows.
pub const SHOWN: usize = 6;

pub fn recent_key(index: usize) -> Key {
    Key::indexed("calcita-recent", index as u64)
}

/// The area around row `index` that takes the right button (its menu).
pub fn recent_menu_key(index: usize) -> Key {
    Key::indexed("calcita-recent-menu", index as u64)
}

/// The recents list.
#[derive(Debug, Default)]
pub struct Recents {
    store: RecentStore,
}

impl Recents {
    pub fn new(store: RecentStore) -> Recents {
        Recents { store }
    }

    /// The rows shown, newest first.
    pub fn shown(&self) -> &[Recent] {
        let all = self.store.entries();
        &all[..all.len().min(SHOWN)]
    }

    /// The recent of the row keyed `key`.
    pub fn of(&self, key: Key) -> Option<&Recent> {
        self.shown()
            .iter()
            .enumerate()
            .find(|(at, _)| recent_key(*at) == key)
            .map(|(_, recent)| recent)
    }

    /// The row whose menu area is keyed `key`.
    pub fn row_of_menu(&self, key: Key) -> Option<Key> {
        (0..self.shown().len())
            .find(|at| recent_menu_key(*at) == key)
            .map(recent_key)
    }

    /// The request a row makes: the document at the page it was left on.
    pub fn request(recent: &Recent) -> OpenRequest {
        OpenRequest {
            path: recent.path.clone(),
            page: Some(recent.reading().page as usize),
        }
    }

    /// Forgets `path` and writes the store; false when it was not listed.
    /// A store that cannot be written still forgets for this run.
    pub fn forget(&mut self, path: &Path) -> bool {
        let forgotten = self.store.forget(path);
        if forgotten {
            let _ = self.store.save();
        }
        forgotten
    }

    /// Where `path` was left, if it is remembered.
    pub fn reading_for(&self, path: &Path) -> Option<Reading> {
        self.store.reading_for(path)
    }

    /// Puts `path` first, left at `reading`, and writes the store. A store
    /// that cannot be written still remembers for this run.
    pub fn record(&mut self, path: &Path, reading: Reading) {
        self.store.touch(Recent {
            path: path.to_path_buf(),
            page: reading.page,
            zoom: reading.zoom,
            opened_at: SystemTime::now(),
            dark: reading.dark,
        });
        let _ = self.store.save();
    }
}
