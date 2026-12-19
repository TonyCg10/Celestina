//! What a pointer or key landed on, for the context menus: an entry, the
//! card's background, a path crumb or a side-panel row.

use std::path::PathBuf;

use celestina_app::Key;

use super::side::{self, Section};
use super::{bar, card, views, Entry, Location, Window};

/// A place a menu opens on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContextTarget {
    Entry(PathBuf),
    Background,
    Crumb(usize),
    Row(Section, usize),
}

impl ContextTarget {
    /// The node the menu hangs under.
    pub fn anchor(&self) -> Key {
        match self {
            ContextTarget::Entry(path) => views::entry_key(path),
            ContextTarget::Background => card::card_key(),
            ContextTarget::Crumb(i) => bar::crumb_key(*i),
            ContextTarget::Row(section, i) => side::row_key(*section, *i),
        }
    }
}

impl Window {
    /// The target `key` names, if it is one a menu opens on.
    pub fn context_target(&self, key: Key) -> Option<ContextTarget> {
        if let Some(entry) = self
            .listed()
            .into_iter()
            .find(|e| views::entry_key(&e.path) == key || views::slot_key(&e.path) == key)
        {
            return Some(ContextTarget::Entry(entry.path.clone()));
        }
        if key == card::card_key() || key == views::background_key() {
            return Some(ContextTarget::Background);
        }
        let crumbs = bar::crumbs(&self.location).len();
        if let Some(i) = (0..crumbs).find(|i| bar::crumb_key(*i) == key) {
            return Some(ContextTarget::Crumb(i));
        }
        let lens = [
            (Section::Places, self.side.places.len()),
            (Section::Devices, self.side.volumes.len()),
            (Section::Phone, self.side.phones.len()),
            (Section::Favorites, self.side.favorites.len()),
            (Section::Bookmarks, self.side.bookmarks.len()),
        ];
        lens.into_iter().find_map(|(section, n)| {
            (0..n)
                .find(|i| side::row_key(section, *i) == key)
                .map(|i| ContextTarget::Row(section, i))
        })
    }

    /// The folder crumb `index` names: the whole path for the last crumb.
    pub fn crumb_path(&self, index: usize) -> Option<PathBuf> {
        let path = match &self.location {
            Location::Folder(path) => path.clone(),
            Location::Home => return self.home.clone(),
            _ => return None,
        };
        let last = bar::crumbs(&self.location).len().checked_sub(1)?;
        if index == last {
            Some(path)
        } else {
            Some(path.components().take(index + 1).collect())
        }
    }

    /// The folder on screen.
    pub fn folder_on_screen(&self) -> Option<PathBuf> {
        match &self.location {
            Location::Folder(path) => Some(path.clone()),
            Location::Home => self.home.clone(),
            _ => None,
        }
    }

    /// The entries a menu on `path` acts on, in the order shown: the
    /// selection when `path` is part of it, else `path` alone (which a
    /// right-click also selects).
    pub fn acting_on(&mut self, path: &std::path::Path) -> Vec<Entry> {
        if !self.selected.contains(path) {
            self.select_only(path);
        }
        let chosen: Vec<Entry> = self
            .listed()
            .into_iter()
            .filter(|e| self.selected.contains(&e.path))
            .cloned()
            .collect();
        if chosen.is_empty() {
            self.entries
                .iter()
                .filter(|e| e.path == path)
                .cloned()
                .collect()
        } else {
            chosen
        }
    }

    /// Selects everything on screen.
    pub fn select_all(&mut self) {
        self.selected = self.listed().into_iter().map(|e| e.path.clone()).collect();
    }
}
