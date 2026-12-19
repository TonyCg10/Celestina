//! Listed locations in the app: the Trash (read through `siderita-ops`, with
//! restore all and the two-step empty) and the recursive search (a bounded
//! walk on a worker, its scope told, its results in two sections). Neither is
//! a folder: the window holds their rows until the person goes somewhere
//! (Qt `controller/trash.rs`, `find.rs`).

use std::{path::PathBuf, time::Instant};

use celestina_app::NoticeKind;
use celestina_core::CancellationToken;

use super::Siderita;
use crate::{
    actions::{Request, WriteOp},
    dialogs::Confirmed,
    ops::OpEvent,
    search::{self, SearchOutcome},
    trash,
    window::{
        card::{SearchEnd, SearchStatus},
        views::Entry,
        Location, TrashAsk,
    },
};

pub use crate::search::SEARCH_LIMIT;

/// Which listed location the app is reading for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    Nothing,
    Trash,
    Search,
    Recent,
}

/// What the listed locations hold between a request and its answer.
pub struct Listing {
    shown: Shown,
    /// Bumped at every request and every departure: an answer for another
    /// number is dropped.
    generation: u64,
    cancel: Option<CancellationToken>,
    /// The folder a search walks from.
    scope: Option<PathBuf>,
    pub source: trash::Source,
    /// Where Recientes is read from.
    pub recent: crate::recent::Source,
}

impl std::fmt::Debug for Listing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Listing")
            .field("shown", &self.shown)
            .field("generation", &self.generation)
            .finish()
    }
}

impl Default for Listing {
    fn default() -> Listing {
        Listing {
            shown: Shown::Nothing,
            generation: 0,
            cancel: None,
            scope: None,
            source: trash::system_source(),
            recent: crate::recent::system_source(),
        }
    }
}

impl Siderita {
    /// Replaces where the Trash is read from (tests).
    pub fn set_trash_source(&mut self, source: trash::Source) {
        self.listing.source = source;
    }

    /// Replaces where Recientes is read from (tests).
    pub fn set_recent_source(&mut self, source: crate::recent::Source) {
        self.listing.recent = source;
    }

    /// Follows the window into and out of the Trash and a search: entering
    /// the Trash reads it, leaving either ends what was running for it.
    /// Idempotent; called after every event that may have moved the window.
    pub(super) fn sync_listing(&mut self) {
        // An emptied search field ends the search at once.
        if matches!(self.window.location, Location::Search { .. })
            && self.window.search.text.is_empty()
            && !self.window.search.pending()
        {
            self.window.leave();
        }
        let want = match self.window.location {
            Location::Trash => Shown::Trash,
            Location::Recent => Shown::Recent,
            Location::Search { .. } => Shown::Search,
            _ => Shown::Nothing,
        };
        if want == self.listing.shown {
            return;
        }
        if let Some(token) = self.listing.cancel.take() {
            token.cancel();
        }
        self.listing.generation += 1;
        self.listing.shown = want;
        if matches!(want, Shown::Trash | Shown::Recent) {
            self.window.entries.clear();
            self.window.direct_size = None;
        }
        match want {
            Shown::Trash => self.read_trash(),
            Shown::Recent => self.read_recent(),
            Shown::Search | Shown::Nothing => {}
        }
        self.effects.redraw = true;
    }

    /// Reads the Trash on a worker for the listing now asked.
    fn read_trash(&mut self) {
        self.listing.generation += 1;
        let generation = self.listing.generation;
        let source = self.listing.source.clone();
        let offset = self.window.utc_offset;
        let work: crate::ops::Work = Box::new(move |emit| {
            emit(OpEvent::Trash(generation, trash::read(&source, offset)));
        });
        if let Err(error) = self.ops.runner.run(work, None) {
            self.start_failed(&error);
        }
    }

    /// Reads the desktop's recently-used list on a worker.
    fn read_recent(&mut self) {
        self.listing.generation += 1;
        let generation = self.listing.generation;
        let source = self.listing.recent.clone();
        let work: crate::ops::Work = Box::new(move |emit| {
            emit(OpEvent::Recent(generation, crate::recent::rows(&source())));
        });
        if let Err(error) = self.ops.runner.run(work, None) {
            self.start_failed(&error);
        }
    }

    /// Recientes was read.
    pub(super) fn recent_read(&mut self, generation: u64, entries: Vec<Entry>) {
        if generation != self.listing.generation || self.listing.shown != Shown::Recent {
            return;
        }
        self.window.entries = entries;
        self.effects.redraw = true;
    }

    /// Reads the Trash again when it is on screen (after a restore or a purge).
    pub(super) fn reload_listing(&mut self) {
        if self.listing.shown == Shown::Trash {
            self.read_trash();
        }
    }

    /// The Trash was read.
    pub(super) fn trash_read(&mut self, generation: u64, read: Result<Vec<Entry>, String>) {
        if generation != self.listing.generation || self.listing.shown != Shown::Trash {
            return;
        }
        match read {
            Ok(entries) => {
                self.window
                    .selected
                    .retain(|path| entries.iter().any(|e| &e.path == path));
                self.window.entries = entries;
            }
            Err(line) => self.notice(line, NoticeKind::Error, "circle-alert"),
        }
        self.effects.redraw = true;
    }

    /// What the Trash's header asked: restore everything listed, or, on the
    /// second press, purge it.
    pub(super) fn trash_asked(&mut self, ask: TrashAsk) {
        let all: Vec<PathBuf> = self.window.entries.iter().map(|e| e.path.clone()).collect();
        if all.is_empty() {
            return;
        }
        match ask {
            TrashAsk::RestoreAll => self.pending.push(Request::Write(WriteOp::Restore(all))),
            TrashAsk::Empty => self.confirmed.push(Confirmed::Purge(all)),
        }
        self.perform();
    }

    /// The query the search field settled on starts a search of the folder
    /// the tab reads, if there is one.
    pub fn run_search_query(&mut self) {
        if let Some(query) = self.window.search_query.take() {
            self.search(&query);
        }
    }

    /// Walks the tab's folder for names containing `query`, on a worker.
    pub fn search(&mut self, query: &str) {
        let query = query.trim().to_owned();
        let root = self
            .window
            .tab(self.window.active_tab_id())
            .and_then(|tab| tab.folder.location())
            .map(std::path::Path::to_path_buf);
        let Some(root) = root.filter(|_| !query.is_empty()) else {
            return;
        };
        if let Some(token) = self.listing.cancel.take() {
            token.cancel();
        }
        self.window.navigate(Location::Search {
            query: query.clone(),
        });
        self.listing.shown = Shown::Search;
        self.listing.generation += 1;
        let generation = self.listing.generation;
        let token = CancellationToken::new();
        self.listing.cancel = Some(token.clone());
        self.listing.scope = Some(root.clone());
        self.window.search_status = SearchStatus {
            running: true,
            ..SearchStatus::default()
        };
        let walker = token.clone();
        let work: crate::ops::Work = Box::new(move |emit| {
            let outcome = search::search(&root, &query, SEARCH_LIMIT, &walker);
            emit(OpEvent::Searched(generation, Box::new(outcome)));
        });
        if let Err(error) = self.ops.runner.run(work, Some(token)) {
            self.window.search_status.running = false;
            self.start_failed(&error);
        }
        self.effects.redraw = true;
    }

    /// Stops the walk; what it found is still listed, as a search stopped.
    pub fn stop_search(&mut self) {
        if let Some(token) = self.listing.cancel.take() {
            token.cancel();
        }
    }

    /// A search ended (finished, stopped or capped).
    pub(super) fn searched(&mut self, generation: u64, outcome: SearchOutcome) {
        if generation != self.listing.generation || self.listing.shown != Shown::Search {
            return;
        }
        self.listing.cancel = None;
        let scope = self.listing.scope.clone();
        let entries = search::hit_entries(&outcome, scope.as_deref());
        self.window.search_status = SearchStatus {
            running: false,
            hits: entries.len(),
            folders: outcome.dirs_scanned,
            end: if outcome.cancelled {
                SearchEnd::Stopped
            } else if outcome.truncated {
                SearchEnd::Capped
            } else {
                SearchEnd::Done
            },
        };
        self.window.entries = entries;
        self.window.selected.clear();
        self.window.list = celestina_app::list::ListState::new();
        self.effects.redraw = true;
    }

    /// The debounce rests: the query runs, or the empty field ends the search.
    pub(super) fn search_due(&mut self, _now: Instant) {
        self.run_search_query();
        self.sync_listing();
    }
}

#[cfg(test)]
mod tests;
