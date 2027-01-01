//! One picker window: the state of a request (folder on screen, filter,
//! selection, name, overwrite question), what its events do and the view it
//! draws (`siderita-qt-batch3.md` §A). No host: effects come back as [`Fx`].

use std::{
    cell::Cell,
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::Instant,
};

use celestina_app::controls::with_field_states;
use celestina_app::{
    controls::{button, ButtonKind},
    list::{ListOutcome, ListState, Rows},
    FieldId, Glide, Key, MenuItem, MenuItemKind, Rect, ScrollState, TickCx, UiEvent, View, ViewCx,
    WindowId,
};
use celestina_app_kit::type_ahead::TypeAhead;
use celestina_app_pieces::{dialog, state, Actions, State};
use celestina_core::CancellationToken;
use celestina_media::grid::GridState;
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::motion as motion_ms;
use celestina_tokens::Metrics;
use celestina_ui::{view, KeyMods, ListKey, Plate};
use siderita_core::ScanResult;
use siderita_model::search::SearchOutcome;
use siderita_parts::{
    folder::{self, Folder, Landing, ReadError, TabId},
    message::Message,
    pick::{
        choices::{Choosing, Press},
        Filter, Mode, Picked, Request,
    },
    thumbnails::{has_art, is_poster_kind, media_kind, Pictures, Want},
};

use super::{
    rows::{self, Body},
    Io,
};
use crate::{
    copy,
    navigation::{self, Go},
    recent, search, trash,
    window::{
        bar::{self, BarInput, SearchPill},
        card,
        layout::{search_width, Layout, LayoutInput, PATH_MIN},
        root_key,
        side::{self, Section, SideData},
        views::{self, Entry, ViewMode},
        Frame, Location, Tone,
    },
};

/// What the content shows: the folder, a virtual list, or a search of the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    Folder,
    Recent,
    Trash,
    Search(String),
}

/// The save-name field.
pub const NAME_FIELD: FieldId = FieldId(0x5344_0010);

/// Window size and minimum (`§A.1`).
pub const OPEN_SIZE: (u32, u32) = (780, 560);
pub const MIN_SIZE: (u32, u32) = (520, 380);

/// Gap around the boxes, the side panel's width and the width it shows from
const SIDE_WIDTH: f32 = 190.0;
const SIDE_MIN_WINDOW: f32 = 560.0;
const PILL: f32 = 42.0;
const NAME_HEIGHT: f32 = 38.0;
const BOTTOM: f32 = 38.0;
const SMALL_BUTTON: f32 = 34.0;
const FILTER_MAX: f32 = 300.0;

pub fn accept_key() -> Key {
    Key::named("sidp-accept")
}
pub fn cancel_key() -> Key {
    Key::named("sidp-cancel")
}
pub fn hidden_key() -> Key {
    Key::named("sidp-hidden")
}
pub fn view_key() -> Key {
    Key::named("sidp-view")
}
pub fn filter_key() -> Key {
    Key::named("sidp-filter")
}
pub fn name_key() -> Key {
    Key::named("sidp-name")
}
pub fn overwrite_cancel_key() -> Key {
    Key::named("sidp-overwrite-cancel")
}
pub fn overwrite_confirm_key() -> Key {
    Key::named("sidp-overwrite-confirm")
}

/// What an event asks of the host.
#[derive(Debug, Default)]
pub struct Fx {
    pub redraw: bool,
    /// The filter menu: its anchor and rows.
    pub menu: Option<(Key, Vec<MenuItem>)>,
    /// The request is answered: close the window.
    pub closes: bool,
    /// The list or grid choice changed.
    pub view_changed: bool,
    /// A node the host should focus.
    pub focus: Option<Key>,
    /// The device node of an unmounted volume to mount.
    pub mount: Option<String>,
    /// The search field should be emptied.
    pub clear_search: bool,
}

impl Fx {
    fn redraw() -> Fx {
        Fx {
            redraw: true,
            ..Fx::default()
        }
    }
}

/// Where each box sits in a window `size` wide and tall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub side: Option<Rect>,
    pub card: Rect,
    pub path: Rect,
    pub name: Option<Rect>,
    pub list: Rect,
    /// The caller's extra controls; no height without them.
    pub choices: Rect,
    pub bottom: Rect,
}

#[derive(Debug)]
pub struct Picker {
    pub request: Request,
    pub tab: TabId,
    pub window: Option<WindowId>,
    home: PathBuf,
    folder: Folder,
    entries: Vec<Entry>,
    error: Option<ReadError>,
    pub show_hidden: bool,
    pub mode: ViewMode,
    /// `Todos los archivos` first, then the caller's.
    pub filters: Vec<Filter>,
    pub filter: usize,
    choosing: Choosing,
    /// The choice whose drop-down is open; `None` when the menu is the filters'.
    menu_of: Option<usize>,
    pub selected: BTreeSet<PathBuf>,
    anchor: Option<PathBuf>,
    /// The last click on an entry, for its double click.
    clicks: celestina_ui::ClickPair,
    pub name: String,
    /// Text the name field has yet to take (a file clicked, the suggestion).
    pub name_pending: Option<String>,
    /// The name whose replacement is being asked.
    pub overwrite: Option<String>,
    pub focus_pending: bool,
    list: ListState,
    grid: GridState,
    type_ahead: TypeAhead,
    side: SideData,
    side_scroll: ScrollState,
    collapsed: BTreeSet<Section>,
    pictures: Pictures,
    pub held: KeyMods,
    size: Cell<(f32, f32)>,
    /// The theme's metrics as of the last view.
    metrics: Cell<Metrics>,
    answered: bool,
    pub shown: Shown,
    generation: u64,
    cancel: Option<CancellationToken>,
    scope: Option<PathBuf>,
    searching: bool,
    listing_pending: bool,
    listing_error: Option<String>,
    pub search: SearchPill,
    search_hold: bar::SearchHold,
    pub editing_path: bool,
    want_volume: Option<String>,
}

impl Picker {
    pub fn new(
        request: Request,
        tab: TabId,
        home: PathBuf,
        mut side: SideData,
        mode: ViewMode,
        show_hidden: bool,
    ) -> Picker {
        Picker::shape_side(&mut side);
        let mut filters = vec![Filter::all()];
        filters.extend(request.filters.iter().cloned());
        let current = request.current_filter.as_ref();
        let filter = current
            .and_then(|current| filters.iter().skip(1).position(|f| f == current))
            .map_or(usize::from(filters.len() > 1), |at| at + 1);
        let name = if request.mode == Mode::Save {
            // The file saved again names itself; a name that is not UTF-8
            // would be saved as another, so the caller's suggestion stays.
            let own = request.current_file.as_deref().and_then(Path::file_name);
            own.and_then(|own| own.to_str())
                .unwrap_or(&request.current_name)
                .to_owned()
        } else {
            String::new()
        };
        Picker {
            tab,
            window: None,
            home,
            folder: Folder::default(),
            entries: Vec::new(),
            error: None,
            show_hidden,
            mode,
            filters,
            filter,
            choosing: Choosing::new(request.choices.clone()),
            menu_of: None,
            selected: BTreeSet::new(),
            anchor: None,
            clicks: celestina_ui::ClickPair::default(),
            name_pending: (!name.is_empty()).then(|| name.clone()),
            name,
            overwrite: None,
            focus_pending: true,
            list: ListState::new(),
            grid: GridState::new(),
            type_ahead: TypeAhead::default(),
            side,
            side_scroll: ScrollState::new(),
            collapsed: BTreeSet::new(),
            pictures: Pictures::new(),
            held: KeyMods::default(),
            size: Cell::new((OPEN_SIZE.0 as f32, OPEN_SIZE.1 as f32)),
            metrics: Cell::new(Metrics::of(Default::default(), Default::default())),
            answered: false,
            shown: Shown::Folder,
            generation: 0,
            cancel: None,
            scope: None,
            searching: false,
            listing_pending: false,
            listing_error: None,
            search: SearchPill::default(),
            search_hold: bar::SearchHold::default(),
            editing_path: false,
            want_volume: None,
            request,
        }
    }

    /// The panel the picker shows: no phones, no eject buttons.
    fn shape_side(side: &mut SideData) {
        side.phones.clear();
        side.no_eject = true;
    }

    /// The window's panel changed (volumes, bookmarks): take it, and open a
    /// volume that was asked to mount once it is.
    pub fn set_side(&mut self, mut side: SideData, io: &mut Io, now: Instant) {
        Picker::shape_side(&mut side);
        self.side = side;
        let Some(device) = self.want_volume.clone() else {
            return;
        };
        let target = self
            .side
            .volumes
            .iter()
            .find(|v| v.device == device && v.mounted)
            .map(|v| v.row.target.clone());
        if let Some(target) = target {
            self.want_volume = None;
            self.show(target, io, now);
        }
    }

    /// Reads the first folder: the one the caller named if it is one, else home.
    pub fn start(&mut self, io: &mut Io, now: Instant) {
        let saved = (self.request.mode == Mode::Save)
            .then(|| self.request.current_file.as_deref()?.parent())
            .flatten();
        let first = [saved, self.request.current_folder.as_deref()]
            .into_iter()
            .flatten()
            .find(|path| path.is_dir())
            .map(Path::to_path_buf)
            .unwrap_or_else(|| self.home.clone());
        self.go(first, io, now);
    }

    pub fn answered(&self) -> bool {
        self.answered
    }

    pub fn location(&self) -> Option<&Path> {
        self.folder.location()
    }

    pub fn side_places(&self) -> Vec<Location> {
        self.side.places.iter().map(|r| r.target.clone()).collect()
    }

    pub fn side_target(&self, key: Key) -> Option<Location> {
        side::target_of(&self.side, key)
    }

    /// Where the window says it is.
    pub fn place(&self) -> Location {
        match &self.shown {
            Shown::Recent => Location::Recent,
            Shown::Trash => Location::Trash,
            Shown::Search(query) => Location::Search {
                query: query.clone(),
            },
            Shown::Folder => self
                .folder
                .location()
                .map_or(Location::Home, |p| Location::Folder(p.to_path_buf())),
        }
    }

    pub fn loading(&self) -> bool {
        self.searching
            || (self.shown == Shown::Folder && self.folder.pending().is_some())
            || self.listing_pending
    }

    pub fn error(&self) -> Option<&ReadError> {
        self.error.as_ref()
    }

    pub fn listed(&self) -> Vec<&Entry> {
        let filter = self.filters.get(self.filter).unwrap_or(&self.filters[0]);
        rows::listed(&self.entries, filter, self.show_hidden)
    }

    fn grid_shown(&self) -> bool {
        self.mode == ViewMode::Grid
    }

    // ----- reading folders

    /// Ends what a listing or a search was doing: its answer is dropped.
    fn leave_listing(&mut self) {
        if let Some(token) = self.cancel.take() {
            token.cancel();
        }
        self.generation += 1;
        self.searching = false;
        self.listing_pending = false;
        self.listing_error = None;
        self.search = SearchPill::default();
        self.shown = Shown::Folder;
        self.reset_view();
    }

    fn reset_view(&mut self) {
        self.selected.clear();
        self.anchor = None;
        self.list = ListState::new();
        self.grid = GridState::new();
        self.type_ahead = TypeAhead::default();
    }

    /// Back to the folder the tab holds, from a search or a list.
    fn back_to_folder(&mut self) {
        self.leave_listing();
        self.entries = self
            .folder
            .snapshot()
            .map(folder::entries)
            .unwrap_or_default();
    }

    /// Goes where a side row, a crumb or a typed path says.
    pub fn show(&mut self, place: Location, io: &mut Io, now: Instant) {
        match place {
            Location::Folder(path) => self.go(path, io, now),
            Location::Home => self.go(self.home.clone(), io, now),
            Location::Recent => self.start_listing(Shown::Recent, io),
            Location::Trash => self.start_listing(Shown::Trash, io),
            Location::Search { .. } => {}
        }
    }

    fn go(&mut self, path: PathBuf, io: &mut Io, now: Instant) {
        if self.shown != Shown::Folder {
            self.leave_listing();
            self.entries.clear();
        }
        self.editing_path = false;
        self.navigate(Go::To(path), io, now);
    }

    fn navigate(&mut self, go: Go, io: &mut Io, now: Instant) {
        let Some(nav) = self.folder.plan(go, &self.home) else {
            return;
        };
        let Some(request) = self.folder.go(nav, now) else {
            return;
        };
        self.submit(request, io);
    }

    fn submit(&mut self, request: siderita_core::ScanRequest, io: &mut Io) {
        if io.scans.submit(self.tab, request).is_err() {
            self.folder.abandon();
            self.error = Some(ReadError {
                location: self.home.clone(),
                kind: std::io::ErrorKind::Other,
                log: "no scan worker".to_owned(),
            });
        }
    }

    /// The Trash or Recientes, read on a worker.
    pub(super) fn start_listing(&mut self, shown: Shown, io: &mut Io) {
        self.leave_listing();
        self.entries.clear();
        io.watches.release(self.tab);
        self.shown = shown.clone();
        self.listing_pending = true;
        let (generation, token) = (self.generation, self.request.token.clone());
        if shown == Shown::Trash {
            let (source, offset) = (io.trash.clone(), io.offset);
            io.spawn(
                "siderita-pick-trash",
                move || trash::read(&source, offset),
                move |read| Message::PickListed(token, generation, read),
            );
        } else {
            let source = io.recent.clone();
            io.spawn(
                "siderita-pick-recent",
                move || Ok(recent::rows(&source())),
                move |read| Message::PickListed(token, generation, read),
            );
        }
    }

    /// The Trash or Recientes was read.
    pub fn listed_arrived(&mut self, generation: u64, read: Result<Vec<Entry>, String>) {
        if generation != self.generation || !self.listing_pending {
            return;
        }
        self.listing_pending = false;
        match read {
            Ok(entries) => self.entries = entries,
            Err(line) => self.listing_error = Some(line),
        }
    }

    /// A recursive search of the folder on screen, on a worker.
    pub(super) fn start_search(&mut self, query: String, io: &mut Io) {
        let Some(root) = self.folder.location().map(Path::to_path_buf) else {
            return;
        };
        if let Some(token) = self.cancel.take() {
            token.cancel();
        }
        self.generation += 1;
        self.reset_view();
        self.entries.clear();
        self.listing_error = None;
        self.shown = Shown::Search(query.clone());
        self.searching = true;
        self.scope = Some(root.clone());
        let walker = CancellationToken::new();
        self.cancel = Some(walker.clone());
        let (generation, token) = (self.generation, self.request.token.clone());
        io.spawn(
            "siderita-pick-search",
            move || search::search(&root, &query, search::SEARCH_LIMIT, &walker),
            move |outcome| Message::PickSearched(token, generation, Box::new(outcome)),
        );
    }

    /// A search ended.
    pub fn searched(&mut self, generation: u64, outcome: &SearchOutcome) {
        if generation != self.generation || !self.searching {
            return;
        }
        self.searching = false;
        self.cancel = None;
        self.entries = search::hit_entries(outcome, self.scope.as_deref());
    }

    /// The search field's text changed.
    pub fn search_edited(&mut self, text: String, now: Instant) {
        let empty = text.trim().is_empty();
        self.search.edit(text, now);
        if empty && matches!(self.shown, Shown::Search(_)) {
            self.back_to_folder();
            self.search.expanded = true;
        }
    }

    /// The scan of this picker's folder answered.
    pub fn scanned(&mut self, result: ScanResult, io: &mut Io, now: Instant) {
        let before = self.folder.location().map(Path::to_path_buf);
        match self.folder.land(result) {
            Landing::Dropped | Landing::Quiet => {}
            Landing::Failed(error) => {
                eprintln!("siderita: {}", error.log);
                if self.shown == Shown::Folder {
                    self.entries.clear();
                    self.selected.clear();
                }
                self.error = Some(error);
            }
            Landing::Shown { .. } => {
                self.error = None;
                let here = self.folder.location().map(Path::to_path_buf);
                if let Some(here) = &here {
                    io.watches.follow(self.tab, here);
                }
                if self.shown == Shown::Folder {
                    self.entries = self
                        .folder
                        .snapshot()
                        .map(folder::entries)
                        .unwrap_or_default();
                    if before == here {
                        let entries = &self.entries;
                        self.selected
                            .retain(|p| entries.iter().any(|e| &e.path == p));
                    } else {
                        self.reset_view();
                    }
                }
                if self.folder.stale() {
                    if let Some(request) = self.folder.refresh_quiet(now) {
                        self.submit(request, io);
                    }
                }
            }
        }
    }

    /// A folder this picker watches changed.
    pub fn changed(&mut self, folder: &Path, degraded: bool, io: &mut Io, now: Instant) {
        if let Some(request) = self.folder.changed(folder, degraded, now) {
            self.submit(request, io);
        }
    }

    /// The path field's text, entered.
    pub fn typed(&mut self, text: &str, io: &mut Io, now: Instant) -> Fx {
        let current = self.folder.location().map(Path::to_path_buf);
        match navigation::resolve_location(text, current.as_deref(), &self.home) {
            Some(path) => {
                self.editing_path = false;
                self.go(path, io, now);
                Fx::redraw()
            }
            None => Fx::default(),
        }
    }

    // ----- what to answer

    /// The choice as paths: the selected entries, or the folder on screen in
    /// folder mode with nothing selected, or folder plus typed name when saving.
    pub fn answer_paths(&self) -> Vec<PathBuf> {
        let here = self
            .folder
            .location()
            .filter(|_| self.shown == Shown::Folder);
        if self.request.mode == Mode::Save {
            let Some(here) = here else {
                return Vec::new();
            };
            // A name that is a folder here is no file to save over.
            let target = here.join(self.name.trim());
            return if rows::valid_name(&self.name) && !target.is_dir() {
                vec![target]
            } else {
                Vec::new()
            };
        }
        let chosen: Vec<PathBuf> = self
            .listed()
            .into_iter()
            .filter(|e| self.selected.contains(&e.path))
            .map(|e| e.path.clone())
            .collect();
        match here {
            Some(here)
                if chosen.is_empty()
                    && (self.request.directory || self.request.mode == Mode::Saves) =>
            {
                vec![here.to_path_buf()]
            }
            _ => chosen,
        }
    }

    pub fn can_accept(&self) -> bool {
        !self.answered && !self.answer_paths().is_empty()
    }

    pub fn accept_label(&self) -> &str {
        if !self.request.accept_label.is_empty() {
            &self.request.accept_label
        } else if self.request.mode != Mode::Open {
            copy::PICK_ACCEPT_SAVE
        } else if self.request.directory {
            copy::PICK_ACCEPT_FOLDER
        } else {
            copy::PICK_ACCEPT_OPEN
        }
    }

    pub fn accept(&mut self) -> Fx {
        if !self.can_accept() || self.overwrite.is_some() {
            return Fx::default();
        }
        if self.request.mode == Mode::Save {
            let exists = self
                .answer_paths()
                .first()
                .is_some_and(|path| std::fs::symlink_metadata(path).is_ok());
            if exists {
                self.overwrite = Some(self.name.trim().to_owned());
                return Fx::redraw();
            }
        }
        self.finish()
    }

    fn finish(&mut self) -> Fx {
        let paths = self.answer_paths();
        self.answered = true;
        self.request.picked.send(Picked {
            choices: self.choosing.picked(),
            filter: self.filter.checked_sub(1),
        });
        self.request.answer.send(Some(paths));
        Fx {
            redraw: true,
            closes: true,
            ..Fx::default()
        }
    }

    pub fn cancel(&mut self) -> Fx {
        self.answered = true;
        self.request.answer.send(None);
        Fx {
            redraw: true,
            closes: true,
            ..Fx::default()
        }
    }

    pub fn confirm_overwrite(&mut self) -> Fx {
        if self.overwrite.take().is_none() {
            return Fx::default();
        }
        self.finish()
    }

    pub fn set_name(&mut self, text: &str) {
        self.name = text.to_owned();
    }

    // ----- selection

    fn put_cursor(&mut self, path: &Path) {
        let (index, item) = {
            let listed = self.listed();
            let index = listed.iter().position(|e| e.path == path);
            let item = index.and_then(|i| {
                views::list_items(&listed)
                    .iter()
                    .position(|item| *item == Some(i))
            });
            (index, item)
        };
        self.list.set_cursor(item);
        self.grid.set_cursor(index);
    }

    fn copy_name(&mut self, path: &Path) {
        if self.request.mode != Mode::Save {
            return;
        }
        if let Some(entry) = self.entries.iter().find(|e| e.path == path) {
            if !entry.is_folder() {
                let name = entry.name();
                self.name = name.clone();
                self.name_pending = Some(name);
            }
        }
    }

    /// A click on the entry at `path` with `mods` held: plain chooses it
    /// alone; with several allowed, Ctrl toggles and Shift ranges from the
    /// anchor. What cannot be chosen only clears the selection.
    pub fn click_entry(&mut self, path: &Path, mods: KeyMods) {
        let order: Vec<(PathBuf, bool)> = self
            .listed()
            .into_iter()
            .map(|e| (e.path.clone(), rows::choosable(&self.request, e)))
            .collect();
        let Some(to) = order.iter().position(|(p, _)| p == path) else {
            return;
        };
        self.put_cursor(path);
        if !order[to].1 {
            self.selected.clear();
            return;
        }
        let multiple = self.request.multiple;
        let from = self
            .anchor
            .as_ref()
            .and_then(|a| order.iter().position(|(p, _)| p == a));
        match from {
            Some(from) if multiple && mods.shift => {
                let range = order[from.min(to)..=from.max(to)]
                    .iter()
                    .filter(|(_, ok)| *ok)
                    .map(|(p, _)| p.clone());
                if mods.ctrl {
                    self.selected.extend(range);
                } else {
                    self.selected = range.collect();
                }
            }
            _ if multiple && mods.ctrl => {
                if !self.selected.remove(path) {
                    self.selected.insert(path.to_path_buf());
                }
                self.anchor = Some(path.to_path_buf());
            }
            _ => {
                self.selected = BTreeSet::from([path.to_path_buf()]);
                self.anchor = Some(path.to_path_buf());
            }
        }
        self.copy_name(path);
    }

    /// Enter or a double click on `path`: a folder opens; a file answers
    /// when opening, fills the name when saving, does nothing in folder mode.
    fn open_entry(&mut self, path: &Path, io: &mut Io, now: Instant) -> Fx {
        let Some(entry) = self.entries.iter().find(|e| e.path == path).cloned() else {
            return Fx::default();
        };
        if entry.is_folder() {
            self.go(entry.path, io, now);
            return Fx::redraw();
        }
        match self.request.mode {
            Mode::Open if !self.request.directory => {
                self.selected = BTreeSet::from([entry.path]);
                self.finish()
            }
            Mode::Save => {
                self.click_entry(path, KeyMods::default());
                Fx::redraw()
            }
            _ => Fx::default(),
        }
    }

    fn cursor_entry(&self) -> Option<&Entry> {
        let listed = self.listed();
        if self.grid_shown() {
            return listed.get(self.grid.cursor()?).copied();
        }
        let items = views::list_items(&listed);
        let at = self.list.cursor()?;
        let index = items.get(at..)?.iter().find_map(|item| *item)?;
        listed.get(index).copied()
    }

    fn list_key(&mut self, key: ListKey, mods: KeyMods, io: &mut Io, now: Instant) -> Fx {
        if let ListKey::Char(c) = key {
            if c == ' ' && !self.type_ahead.typing(now) {
                return self.open_cursor(io, now);
            }
            return self.type_to(c, now);
        }
        if key == ListKey::Backspace {
            if self.shown == Shown::Folder {
                self.navigate(Go::Up, io, now);
            }
            return Fx::redraw();
        }
        let area = self.geometry(self.size.get()).list;
        let count = self.listed().len();
        let moved = if self.grid_shown() {
            let layout = views::GRID;
            self.grid
                .key(key, layout.columns(area.w), count, area.h, &layout, area.w)
        } else {
            let tops = views::item_tops(
                &views::list_items(&self.listed()),
                self.metrics.get().large_row,
            );
            self.list.key(key, mods, Rows::Varied(&tops), area.h)
        };
        if moved == ListOutcome::Unused {
            return Fx::default();
        }
        if !mods.ctrl {
            if let Some(path) = self.cursor_entry().map(|e| e.path.clone()) {
                self.click_entry(
                    &path,
                    KeyMods {
                        shift: mods.shift,
                        ctrl: false,
                    },
                );
            }
        }
        Fx::redraw()
    }

    fn open_cursor(&mut self, io: &mut Io, now: Instant) -> Fx {
        match self.cursor_entry().map(|e| e.path.clone()) {
            Some(path) => self.open_entry(&path, io, now),
            None => Fx::default(),
        }
    }

    /// Type-ahead: puts the cursor on the entry the characters typed name,
    /// as the arrows do, and shows it.
    fn type_to(&mut self, c: char, now: Instant) -> Fx {
        // The cursor, not the selection: a folder in a file request takes
        // the cursor and is never selected.
        let at = self.cursor_entry().map(|e| e.path.clone());
        let listed = self.listed();
        let names: Vec<_> = listed.iter().map(|e| e.name()).collect();
        let at = listed.iter().position(|e| Some(&e.path) == at.as_ref());
        let paths: Vec<_> = listed.into_iter().map(|e| e.path.clone()).collect();
        let Some(to) = self.type_ahead.typed(c, now, at, &names) else {
            return Fx::default();
        };
        self.click_entry(&paths[to], KeyMods::default());
        let area = self.geometry(self.size.get()).list;
        if self.grid_shown() {
            let (grid, width) = (views::GRID, area.w);
            self.grid
                .reveal_cursor(grid.columns(width), paths.len(), area.h, &grid, width);
        } else {
            let items = views::list_items(&self.listed());
            let tops = views::item_tops(&items, self.metrics.get().large_row);
            self.list.reveal_cursor(Rows::Varied(&tops), area.h);
        }
        Fx::redraw()
    }

    // ----- events

    /// One event of the window's tree.
    pub fn event(&mut self, ev: &UiEvent, io: &mut Io, now: Instant) -> Fx {
        if self.answered {
            return Fx::default();
        }
        if self.overwrite.is_some() {
            return match ev {
                UiEvent::Click(key) | UiEvent::Activate(key) if *key == overwrite_confirm_key() => {
                    self.confirm_overwrite()
                }
                UiEvent::Click(key) | UiEvent::Activate(key) if *key == overwrite_cancel_key() => {
                    self.dismiss_overwrite()
                }
                UiEvent::Escape => self.dismiss_overwrite(),
                _ => Fx::default(),
            };
        }
        match ev {
            UiEvent::Escape => self.escape(),
            UiEvent::Scroll(key, _, dy) if side::owns(&self.side, *key) => Fx {
                redraw: self.side_scroll.wheel(*dy),
                ..Fx::default()
            },
            UiEvent::Scroll(key, _, dy) => {
                if let Some(redraw) = self.choosing.wheel(*key, *dy) {
                    return Fx {
                        redraw,
                        ..Fx::default()
                    };
                }
                let moved = if self.grid_shown() {
                    self.grid.scroll_mut().wheel(*dy)
                } else {
                    self.list.scroll_mut().wheel(*dy)
                };
                Fx {
                    redraw: moved,
                    ..Fx::default()
                }
            }
            UiEvent::Key(key, list_key, mods) if *key == views::list_key() => {
                self.list_key(*list_key, *mods, io, now)
            }
            UiEvent::Activate(key) if *key == views::list_key() => self.open_cursor(io, now),
            UiEvent::Activate(key) if *key == name_key() => self.accept(),
            UiEvent::Activate(key) => self.press_choice(*key).unwrap_or_default(),
            UiEvent::Click(key) => self.click(*key, io, now),
            _ => Fx::default(),
        }
    }

    /// Escape: the path field closes, the search clears then folds, then the
    /// whole request is cancelled.
    fn escape(&mut self) -> Fx {
        if self.editing_path {
            self.editing_path = false;
            return Fx::redraw();
        }
        if self.search.expanded {
            let had_text = !self.search.text.is_empty();
            self.search.escape();
            if had_text && matches!(self.shown, Shown::Search(_)) {
                self.back_to_folder();
                self.search.expanded = true;
            }
            return Fx {
                redraw: true,
                clear_search: had_text,
                ..Fx::default()
            };
        }
        self.cancel()
    }

    /// A shortcut of the window (`navigation::PICK_*`, `EDIT_PATH`). None
    /// act while the question is up or once answered.
    pub fn shortcut(&mut self, id: u16) -> Fx {
        if self.answered || self.overwrite.is_some() {
            return Fx::default();
        }
        match id {
            navigation::EDIT_PATH if self.shown == Shown::Folder => {
                self.editing_path = true;
                Fx {
                    redraw: true,
                    focus: Some(bar::path_field_key()),
                    ..Fx::default()
                }
            }
            navigation::PICK_SEARCH => {
                self.search.expanded = true;
                Fx {
                    redraw: true,
                    focus: Some(bar::search_field_key()),
                    ..Fx::default()
                }
            }
            navigation::PICK_HIDDEN => {
                self.show_hidden = !self.show_hidden;
                Fx::redraw()
            }
            _ => Fx::default(),
        }
    }

    fn dismiss_overwrite(&mut self) -> Fx {
        self.overwrite = None;
        Fx::redraw()
    }

    /// Escape or a click on the scrim over the question.
    pub fn dismissed(&mut self) -> Fx {
        if self.overwrite.is_some() {
            self.dismiss_overwrite()
        } else {
            Fx::default()
        }
    }

    /// The search pill's clear button: empties the text, folds when empty.
    fn escape_search(&mut self) -> Fx {
        let had_text = !self.search.text.is_empty();
        self.search.escape();
        if had_text && matches!(self.shown, Shown::Search(_)) {
            self.back_to_folder();
            self.search.expanded = true;
        }
        Fx {
            redraw: true,
            clear_search: had_text,
            ..Fx::default()
        }
    }

    fn press_choice(&mut self, key: Key) -> Option<Fx> {
        Some(match self.choosing.press(key)? {
            Press::Toggled => Fx::redraw(),
            Press::Menu(i, items) => {
                self.menu_of = Some(i);
                Fx {
                    menu: Some((key, items)),
                    ..Fx::default()
                }
            }
        })
    }

    fn click(&mut self, key: Key, io: &mut Io, now: Instant) -> Fx {
        if let Some(fx) = self.press_choice(key) {
            return fx;
        }
        if key == accept_key() {
            return self.accept();
        }
        if key == cancel_key() {
            return self.cancel();
        }
        if key == hidden_key() {
            self.show_hidden = !self.show_hidden;
            return Fx::redraw();
        }
        if key == view_key() {
            self.mode = if self.mode == ViewMode::Grid {
                ViewMode::List
            } else {
                ViewMode::Grid
            };
            return Fx {
                redraw: true,
                view_changed: true,
                ..Fx::default()
            };
        }
        if key == bar::search_button_key() {
            self.search.expanded = !(self.search.expanded && self.search.text.is_empty());
            return Fx {
                redraw: true,
                focus: self.search.expanded.then(bar::search_field_key),
                ..Fx::default()
            };
        }
        if key == bar::search_clear_key() {
            return self.escape_search();
        }
        if key == filter_key() {
            let items = self
                .filters
                .iter()
                .enumerate()
                .map(|(i, f)| MenuItem {
                    label: f.name.clone(),
                    kind: MenuItemKind::Choice {
                        current: i == self.filter,
                    },
                    ..MenuItem::default()
                })
                .collect();
            self.menu_of = None;
            return Fx {
                menu: Some((filter_key(), items)),
                ..Fx::default()
            };
        }
        if let Some(section) = Section::ALL
            .into_iter()
            .find(|s| s.collapsible() && side::section_key(*s) == key)
        {
            if !self.collapsed.remove(&section) {
                self.collapsed.insert(section);
            }
            return Fx::redraw();
        }
        match side::device_press(&self.side, key) {
            Some(side::DevicePress::Volume(i)) => {
                let Some(volume) = self.side.volumes.get(i) else {
                    return Fx::default();
                };
                if volume.mounted {
                    let target = volume.row.target.clone();
                    self.show(target, io, now);
                    return Fx::redraw();
                }
                self.want_volume = Some(volume.device.clone());
                return Fx {
                    mount: Some(volume.device.clone()),
                    ..Fx::default()
                };
            }
            Some(_) => return Fx::default(),
            None => {}
        }
        if let Some(target) = side::target_of(&self.side, key) {
            self.show(target, io, now);
            return Fx::redraw();
        }
        if key == bar::path_pill_key() {
            if self.shown != Shown::Folder {
                return Fx::default();
            }
            self.editing_path = true;
            return Fx {
                redraw: true,
                focus: Some(bar::path_field_key()),
                ..Fx::default()
            };
        }
        let crumbs = bar::crumbs(&self.place());
        if let Some(i) = (0..crumbs.len()).find(|i| bar::crumb_key(*i) == key) {
            if self.shown != Shown::Folder {
                return Fx::default();
            }
            if i + 1 == crumbs.len() {
                self.editing_path = true;
                return Fx {
                    redraw: true,
                    focus: Some(bar::path_field_key()),
                    ..Fx::default()
                };
            }
            let path: PathBuf = self
                .folder
                .location()
                .map(|here| here.components().take(i + 1).collect())
                .unwrap_or_default();
            self.go(path, io, now);
            return Fx::redraw();
        }
        let hit = self
            .listed()
            .into_iter()
            .find(|e| views::entry_key(&e.path) == key)
            .map(|e| e.path.clone());
        match hit {
            Some(path) => {
                if self.clicks.click(key, now) {
                    return self.open_entry(&path, io, now);
                }
                self.click_entry(&path, self.held);
                // The keys follow the click from wherever they were.
                Fx {
                    focus: Some(views::list_key()),
                    ..Fx::redraw()
                }
            }
            None if key == card::card_key() => {
                self.selected.clear();
                Fx::redraw()
            }
            None => Fx::default(),
        }
    }

    /// The item `index` of the open menu (the filters' or a choice's) was
    /// picked.
    pub fn menu_picked(&mut self, index: usize) -> Fx {
        if let Some(choice) = self.menu_of.take() {
            self.choosing.picked_option(choice, index);
            return Fx::redraw();
        }
        if index >= self.filters.len() {
            return Fx::default();
        }
        self.filter = index;
        self.selected.clear();
        self.anchor = None;
        Fx::redraw()
    }

    /// Advances the scrolls of the frame about to be built.
    pub fn tick(&mut self, cx: &mut TickCx<'_>, io: &mut Io) {
        if let Some(query) = self.search.take_due(cx.now()) {
            if !query.trim().is_empty() {
                self.start_search(query.trim().to_owned(), io);
            }
        }
        let leave = cx.ladder().ms(motion_ms::SWAP_OUT_MS);
        if self.search.pending() || self.search_hold.step(self.search.expanded, cx.now(), leave) {
            cx.redraw();
        }
        if self.grid_shown() {
            self.grid.scroll_mut().follow(views::list_key(), cx);
        } else {
            self.list.scroll_mut().follow(views::list_key(), cx);
        }
        self.side_scroll.follow(side::scroll_key(), cx);
        self.choosing.follow(cx);
    }

    // ----- view

    /// The pictures the visible cells and rows want: in the grid, images and
    /// files with a picture of their own; in the list, the latter only.
    pub fn wants(&self) -> Vec<Want> {
        let area = self.geometry(self.size.get()).list;
        let listed = self.listed();
        let grid = self.grid_shown();
        let offset = if grid {
            self.grid.scroll().offset()
        } else {
            self.list.scroll().offset()
        };
        let seen = views::cells_in_view(&listed, grid, area, offset, self.metrics.get().large_row);
        let shown = |path: &Path| {
            has_art(path) || (grid && media_kind(path).is_some() && !is_poster_kind(path))
        };
        seen.into_iter()
            .map(|at| listed[at])
            .filter(|e| !e.is_folder() && shown(&e.path))
            .map(|e| Want {
                key: views::picture_key(&e.path),
                path: e.path.clone(),
                target: (views::THUMB_SIDE, views::THUMB_SIDE),
            })
            .collect()
    }

    /// Syncs the pictures with what is visible, answering the handles to
    /// release; then uploads what decoded.
    pub fn images(&mut self, cx: &mut celestina_app::ImageCx<'_>) {
        let wants = self.wants();
        for handle in self.pictures.sync(&wants) {
            cx.release(handle);
        }
        self.pictures.poll(cx);
    }

    /// Stops a search still walking.
    pub fn cancel_work(&mut self) {
        if let Some(token) = self.cancel.take() {
            token.cancel();
        }
    }

    /// Wakes `wake` when a picture is ready.
    pub fn set_wake(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        self.pictures.set_wake(wake);
    }

    /// The picture handles held, for the host to release.
    pub fn drain_pictures(&mut self) -> Vec<celestina_app::controls::ImageHandle> {
        self.pictures.drain()
    }

    pub fn geometry(&self, size: (f32, f32)) -> Geometry {
        let (w, h) = size;
        let margin = self.metrics.get().window_margin;
        let side = (w >= SIDE_MIN_WINDOW).then_some(Rect {
            x: margin,
            y: margin,
            w: SIDE_WIDTH,
            h: (h - 2.0 * margin).max(0.0),
        });
        let x = side.map_or(margin, |s| s.x + s.w + margin);
        let card = Rect {
            x,
            y: margin,
            w: (w - x - margin).max(0.0),
            h: (h - 2.0 * margin).max(0.0),
        };
        let saving = self.request.mode == Mode::Save;
        let top = if saving { 116.0 } else { 70.0 };
        // The rows take at most half of what the list would have.
        let row = self.metrics.get().window_row;
        let extra = self.choosing.height(row, (card.h - top - 72.0) / 2.0); // style: allow fixed geometry
        Geometry {
            side,
            card,
            path: Rect {
                x: card.x + margin,
                y: card.y + margin,
                w: (card.w - 2.0 * margin).max(0.0),
                h: PILL,
            },
            name: saving.then_some(Rect {
                x: card.x + margin,
                y: card.y + margin + PILL + 8.0,
                w: (card.w - 2.0 * margin).max(0.0),
                h: NAME_HEIGHT,
            }),
            list: Rect {
                x: card.x + 10.0,
                y: card.y + top,
                w: (card.w - 20.0).max(0.0),
                h: (card.h - top - 72.0 - extra).max(0.0),
            },
            choices: Rect {
                x: card.x + margin,
                y: card.y + card.h - margin - BOTTOM - extra,
                w: (card.w - 2.0 * margin).max(0.0),
                h: extra,
            },
            bottom: Rect {
                x: card.x + margin,
                y: card.y + card.h - margin - BOTTOM,
                w: (card.w - 2.0 * margin).max(0.0),
                h: BOTTOM,
            },
        }
    }

    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        self.size.set(cx.size);
        self.metrics.set(cx.theme.metrics);
        let geo = self.geometry(cx.size);
        let layout = Layout::new(LayoutInput {
            size: cx.size,
            metrics: cx.theme.metrics,
            tabs: false,
            context: false,
            details: false,
            info_height: 0.0,
            search_expanded: false,
            search_shown: None,
        });
        let frame = Frame::new(cx, &layout);
        let here = self.place();
        let mut root = frame
            .relative(view::col(root_key()))
            .size(cx.size.0, cx.size.1);
        if let Some(rect) = geo.side {
            root = root.child(side::panel(
                &frame,
                &self.side,
                &self.collapsed,
                &here,
                &self.side_scroll,
                rect,
                None,
            ));
        }
        root = root.child(card::card(&frame, geo.card));
        let listed = self.listed();
        root = root.child(if listed.is_empty() {
            self.empty(&frame, geo.list)
        } else {
            rows::body(
                &frame,
                &Body {
                    request: &self.request,
                    listed: &listed,
                    selected: &self.selected,
                    mode: self.mode,
                    list: &self.list,
                    grid: &self.grid,
                    pictures: &self.pictures,
                },
                geo.list,
            )
        });
        let crumbs = bar::crumbs(&here);
        let bar_rect = geo.path;
        let search_w = cx.glide(
            bar::search_pill_key(),
            0,
            search_width(
                bar_rect.w,
                self.search_hold.open_width(self.search.expanded),
                bar_rect.h,
            ),
            Glide::standard(cx.theme.motion.normal_time()),
        );
        let search_rect = Rect {
            x: bar_rect.x + bar_rect.w - search_w,
            y: bar_rect.y,
            w: search_w,
            h: bar_rect.h,
        };
        let path_rect = Rect {
            w: PATH_MIN.max(search_rect.x - cx.theme.spacing.sm - bar_rect.x),
            ..bar_rect
        };
        let hint = self
            .folder
            .location()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let [path_pill, search_pill] = bar::pills(
            &frame,
            &BarInput {
                crumbs: &crumbs,
                editing: self.editing_path,
                path_hint: &hint,
                search: &self.search,
                search_active: matches!(self.shown, Shown::Search(_)),
            },
            path_rect,
            search_rect,
        );
        root = root.child(path_pill).child(search_pill);
        if let Some(rect) = geo.name {
            root = root.child(self.name_field(&frame, rect));
        }
        if !self.choosing.is_empty() {
            let row = cx.theme.metrics.window_row;
            root = root.child(self.choosing.view(geo.choices, row, cx));
        }
        root.child(self.bottom(&frame, geo.bottom))
    }

    fn name_field(&self, frame: &Frame<'_, '_>, rect: Rect) -> View {
        let body = frame.cx.theme.type_scale.body;
        let pill = frame
            .middle(view::row(Key::named("sidp-name-pill")))
            .size(rect.w, rect.h)
            .radius(frame.cx.theme.radius_sm)
            .fill(Role::InputFill)
            .padding_xy(14.0, 0.0) // style: allow off the spacing ladder
            .absolute(rect.x, rect.y);
        with_field_states(
            pill,
            Key::named("sidp-name-pill"),
            (
                frame.cx.lit(name_key()).hovered,
                frame.cx.lit(name_key()).focused,
                false,
            ),
            frame.cx.theme.radius_sm,
            frame.cx,
        )
        .child(
            view::field(
                name_key(),
                NAME_FIELD,
                copy::PICK_NAME_HINT,
                TextStyle {
                    size: body,
                    weight: Weight::Regular,
                    tabular: false,
                    role: Role::TextHi,
                },
            )
            .width((rect.w - 28.0).max(0.0)) // style: allow fixed geometry
            .stretched(),
        )
    }

    fn bottom(&self, frame: &Frame<'_, '_>, rect: Rect) -> View {
        let cx = frame.cx;
        let caption = TextStyle {
            size: cx.theme.type_scale.caption,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextLo,
        };
        let status = if self.loading() {
            copy::PICK_LOADING.to_owned()
        } else if self.request.multiple && self.selected.len() > 1 {
            copy::pick_selected(self.selected.len())
        } else {
            String::new()
        };
        let mut row = frame
            .middle(view::row(Key::named("sidp-bottom")))
            .size(rect.w, rect.h)
            .gap(frame.cx.theme.spacing.sm)
            .absolute(rect.x, rect.y)
            .child(
                frame.button(
                    hidden_key(),
                    if self.show_hidden { "eye" } else { "eye-off" },
                    if self.show_hidden {
                        copy::TIP_HIDE_HIDDEN
                    } else {
                        copy::TIP_SHOW_HIDDEN
                    }
                    .to_owned(),
                    SMALL_BUTTON,
                    if self.show_hidden {
                        Tone::Selected
                    } else {
                        Tone::Ghost
                    },
                    true,
                ),
            )
            .child(
                frame.ghost_button(
                    view_key(),
                    if self.grid_shown() {
                        "view-list"
                    } else {
                        "view-grid"
                    },
                    if self.grid_shown() {
                        copy::PICK_VIEW_TO_LIST
                    } else {
                        copy::PICK_VIEW_TO_GRID
                    }
                    .to_owned(),
                    SMALL_BUTTON,
                    false,
                ),
            );
        if self.filters.len() > 1 {
            let label = &self.filters[self.filter].name;
            row = row.child(
                frame
                    .centre(view::row(filter_key()))
                    .height(SMALL_BUTTON)
                    .radius(SMALL_BUTTON / 2.0)
                    .plate(Plate::Row)
                    .ring_outside(2.0)
                    .label(copy::PICK_FILTER_HELP.to_owned())
                    .fill(Role::ControlFill)
                    .padding_xy(18.0, 0.0) // style: allow off the spacing ladder
                    .interactive()
                    .focusable()
                    .child(
                        view::text(
                            Key::named("sidp-filter-text"),
                            label,
                            TextStyle {
                                size: cx.theme.type_scale.row_secondary,
                                weight: Weight::Semibold,
                                tabular: false,
                                role: Role::TextHi,
                            },
                        )
                        .max_width(FILTER_MAX - 36.0) // style: allow fixed geometry
                        .elide(),
                    ),
            );
        }
        row.child(
            view::row(Key::named("sidp-status"))
                .grow()
                .padding_xy(cx.theme.spacing.md, 0.0)
                .child(view::text(Key::named("sidp-status-text"), &status, caption)),
        )
        .child(button(
            cancel_key(),
            copy::DIALOG_CANCEL,
            ButtonKind::Normal,
            true,
            cx,
        ))
        .child(button(
            accept_key(),
            self.accept_label(),
            ButtonKind::Main,
            self.can_accept(),
            cx,
        ))
    }

    /// The content when nothing is listed: why.
    fn empty(&self, frame: &Frame<'_, '_>, area: Rect) -> View {
        let (title, hint): (&str, Option<String>) = if let Some(error) = &self.error {
            (copy::PICK_ERROR_TITLE, Some(error.notice_text()))
        } else if let Some(line) = &self.listing_error {
            (copy::PICK_ERROR_TITLE, Some(line.clone()))
        } else if self.loading() {
            (copy::PICK_LOADING, None)
        } else if !self.show_hidden && self.entries.iter().any(Entry::hidden) && self.filter == 0 {
            (
                copy::PICK_HIDDEN_ONLY,
                Some(copy::PICK_HIDDEN_ONLY_HINT.to_owned()),
            )
        } else if self.filter > 0 {
            (copy::PICK_FILTER_EMPTY, None)
        } else {
            (copy::PICK_EMPTY, None)
        };
        let failed = self.error.is_some() || self.listing_error.is_some();
        let shown = State {
            icon: if failed { "circle-alert" } else { "folder" },
            busy: !failed && self.loading(),
            phrase: title,
            explanation: hint.as_deref(),
            action: None,
        };
        view::col(Key::named("sidp-empty"))
            .size(area.w, area.h)
            .absolute(area.x, area.y)
            .child(state("sidp-empty", shown, frame.cx))
    }

    /// The overwrite question, when one is asked.
    pub fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        let name = self.overwrite.as_deref()?;
        let style = TextStyle {
            size: cx.theme.type_scale.row_secondary,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextLo,
        };
        let body = view::text(
            Key::named("sidp-overwrite-body"),
            &copy::pick_exists_body(name),
            style,
        )
        .wrap()
        .min_width(0.0);
        let actions = Actions {
            apart: None,
            end: vec![
                button(
                    overwrite_cancel_key(),
                    copy::DIALOG_CANCEL,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ),
                button(
                    overwrite_confirm_key(),
                    copy::CONFLICT_REPLACE,
                    ButtonKind::Main,
                    true,
                    cx,
                ),
            ],
        };
        Some(dialog(
            "sidp-overwrite",
            copy::CONFLICT_TITLE,
            body,
            actions,
            cx,
        ))
    }
}
