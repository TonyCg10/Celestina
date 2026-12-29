//! What the picker lets a person choose, and the order and look of its
//! rows: the rules of `siderita-qt-batch3.md` §A.5 over the main window's
//! rows (`window::views`).

use std::{collections::BTreeSet, path::PathBuf};

use celestina_app::{list::ListState, Rect, View};
use celestina_media::grid::GridState;
use siderita_parts::{
    pick::{Filter, Mode, Request},
    thumbnails::Pictures,
};

use crate::window::{
    views::{self, Entry, RowMarks, Sort, ViewMode},
    Frame,
};

/// Whether `entry` can be the choice: files to open, folders in folder mode
/// and for `SaveFiles`, files in save mode (their name fills the field).
pub fn choosable(request: &Request, entry: &Entry) -> bool {
    match request.mode {
        Mode::Open if !request.directory => !entry.is_folder(),
        Mode::Save => !entry.is_folder(),
        _ => entry.is_folder(),
    }
}

/// A file the request cannot take at all (folder mode): drawn dim and inert.
/// A folder in a file request stays enterable, so it is never dim.
pub fn dimmed(request: &Request, entry: &Entry) -> bool {
    !entry.is_folder() && !choosable(request, entry)
}

/// The entries shown, in the list's order: hidden ones only when asked and
/// files only when the filter passes them (folders always pass).
pub fn listed<'a>(entries: &'a [Entry], filter: &Filter, show_hidden: bool) -> Vec<&'a Entry> {
    views::order(entries, Sort::default(), show_hidden)
        .into_iter()
        .map(|i| &entries[i])
        .filter(|e| e.is_folder() || filter.matches(&e.name()))
        .collect()
}

/// A name that can be a new file's: no separator, not `.` or `..`, not empty.
pub fn valid_name(name: &str) -> bool {
    let name = name.trim();
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\0'])
}

/// The rows or the cells over `listed` at `viewport`.
pub struct Body<'a> {
    pub request: &'a Request,
    pub listed: &'a [&'a Entry],
    pub selected: &'a BTreeSet<PathBuf>,
    pub mode: ViewMode,
    pub list: &'a ListState,
    pub grid: &'a GridState,
    pub pictures: &'a Pictures,
}

pub fn body(frame: &Frame<'_, '_>, body: &Body<'_>, viewport: Rect) -> View {
    let dim: BTreeSet<PathBuf> = body
        .listed
        .iter()
        .filter(|e| dimmed(body.request, e))
        .map(|e| e.path.clone())
        .collect();
    let marks = RowMarks {
        selected: body.selected,
        cut: &BTreeSet::new(),
        dim: &dim,
        renaming: None,
        drop: None,
        starred: &BTreeSet::new(),
    };
    if body.mode == ViewMode::Grid {
        views::grid_body(
            frame,
            body.listed,
            marks,
            body.grid,
            body.pictures,
            viewport,
        )
    } else {
        views::body(
            frame,
            body.listed,
            marks,
            ViewMode::List,
            body.list,
            body.pictures,
            viewport,
            0,
        )
    }
}
