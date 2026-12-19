//! The library's state and rules: the configured folders and the selected
//! scope, the catalogue as last published, the rows of the gallery and the
//! music list, the search with its debounce and the selection. Pure: it asks
//! for work as [`Effect`]s and takes the answers as [`Event`]s, so the loop
//! (`app`) starts the threads (`workers`) and these rules run without any.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use celestina_app::list::ListState;
use celestina_media::grid::GridState;
use celestina_ui::Key;
use fluorita_core::{Catalogue, Query, SourceId, SourceScope, SourceSet};

use crate::copy;
use crate::gallery::cell_key;

pub mod detail;
pub mod project;

use project::{census, GalleryRow, LibrarySnapshot, MusicRow, Phase, SourceRow};

/// How long a keystroke waits for the next one before the search runs.
pub const SEARCH_DEBOUNCE: Duration = Duration::from_millis(150);

/// What the workers tell the loop.
pub enum Event {
    /// A walk published: the stored library, the refreshed one or a failure.
    Applied {
        generation: u64,
        snapshot: Box<LibrarySnapshot>,
    },
    /// A projection finished, for the request numbered `ticket`.
    Projected {
        ticket: u64,
        snapshot: Box<LibrarySnapshot>,
        total: usize,
    },
    /// The watch folded changes into the catalogue.
    CatalogueChanged {
        generation: u64,
        catalogue: Arc<Catalogue>,
        configured: SourceSet,
    },
    /// The poster pass put new entries in the cache.
    PostersProduced,
    /// The poster pass ended, finished or cancelled.
    PostersFinished { generation: u64 },
    /// The folder chooser answered; `chosen` is none for a dismissed dialog.
    FolderChosen {
        chosen: Option<PathBuf>,
        notice: String,
    },
    /// The Trash move of `path` ended; a notice means the file stayed.
    Trashed { path: PathBuf, notice: String },
    /// The thread of a projection did not start; the rows on screen stay.
    ProjectionFailed,
    /// A picture decoded: the window wants a frame to upload it.
    PicturesReady,
}

/// One projection to run off the loop thread.
#[derive(Clone)]
pub struct ProjectJob {
    pub ticket: u64,
    pub catalogue: Arc<Catalogue>,
    pub configured: SourceSet,
    pub scope: SourceScope,
    pub truncated: bool,
    pub phase: Phase,
    pub text: String,
}

impl PartialEq for ProjectJob {
    fn eq(&self, other: &ProjectJob) -> bool {
        self.ticket == other.ticket && self.text == other.text
    }
}

impl std::fmt::Debug for ProjectJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProjectJob")
            .field("ticket", &self.ticket)
            .field("text", &self.text)
            .finish()
    }
}

/// What the model asks the loop to start or show.
#[derive(Clone, Debug)]
pub enum Effect {
    /// Walk the roots (the stored configuration when `configured` is none),
    /// then watch them.
    Scan {
        generation: u64,
        configured: Option<SourceSet>,
        scope: SourceScope,
    },
    Project(ProjectJob),
    /// Produce the missing posters and covers of the catalogue.
    Posters {
        generation: u64,
        catalogue: Arc<Catalogue>,
    },
    CancelPosters,
    /// Open the folder chooser, at `start` when given.
    ChooseFolder(Option<PathBuf>),
    /// Move the file to the Trash.
    Trash(PathBuf),
    /// A click or Enter opened this item.
    Open(PathBuf),
}

/// Effects are equal when they ask for the same work: a walk by its number
/// and the folders it was given, a catalogue by its size.
impl PartialEq for Effect {
    fn eq(&self, other: &Effect) -> bool {
        let roots = |set: &Option<SourceSet>| {
            set.as_ref().map(|set| {
                set.sources()
                    .iter()
                    .map(|source| source.id())
                    .collect::<Vec<_>>()
            })
        };
        match (self, other) {
            (
                Effect::Scan {
                    generation,
                    configured,
                    scope,
                },
                Effect::Scan {
                    generation: other_generation,
                    configured: other_configured,
                    scope: other_scope,
                },
            ) => {
                generation == other_generation
                    && scope == other_scope
                    && roots(configured) == roots(other_configured)
            }
            (Effect::Project(a), Effect::Project(b)) => a == b,
            (
                Effect::Posters {
                    generation,
                    catalogue,
                },
                Effect::Posters {
                    generation: other_generation,
                    catalogue: other_catalogue,
                },
            ) => generation == other_generation && Arc::ptr_eq(catalogue, other_catalogue),
            (Effect::CancelPosters, Effect::CancelPosters) => true,
            (Effect::ChooseFolder(a), Effect::ChooseFolder(b)) => a == b,
            (Effect::Trash(a), Effect::Trash(b)) | (Effect::Open(a), Effect::Open(b)) => a == b,
            _ => false,
        }
    }
}

/// What Escape cleared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Escaped {
    Nothing,
    Query,
    Selection,
}

/// The search text typed and not yet applied.
struct Typed {
    text: String,
    at: Instant,
}

/// The library as the window shows it.
pub struct Library {
    phase: Phase,
    summary: String,
    truncated: bool,
    counts: (usize, usize, usize),
    sources: Vec<SourceRow>,
    selected: Option<SourceId>,
    gallery: Vec<GalleryRow>,
    music: Vec<MusicRow>,
    hidden_by_query: usize,
    query: String,
    typed: Option<Typed>,
    catalogue: Arc<Catalogue>,
    configured: SourceSet,
    generation: u64,
    ticket: u64,
    projecting: bool,
    choosing_folder: bool,
    folder_notice: Option<String>,
    item_notice: Option<String>,
    trashing: bool,
    posters_running: bool,
    posters_again: bool,
    selection: HashSet<PathBuf>,
    playing: Option<PathBuf>,
    cells: HashMap<Key, usize>,
    /// The gallery's cursor and scroll.
    pub grid: GridState,
    /// The music list's cursor and scroll.
    pub list: ListState,
}

impl Default for Library {
    fn default() -> Library {
        Library::new()
    }
}

impl Library {
    pub fn new() -> Library {
        Library {
            phase: Phase::Empty,
            summary: String::new(),
            truncated: false,
            counts: (0, 0, 0),
            sources: Vec::new(),
            selected: None,
            gallery: Vec::new(),
            music: Vec::new(),
            hidden_by_query: 0,
            query: String::new(),
            typed: None,
            catalogue: Arc::new(Catalogue::new()),
            configured: SourceSet::new(),
            generation: 0,
            ticket: 0,
            projecting: false,
            choosing_folder: false,
            folder_notice: None,
            item_notice: None,
            trashing: false,
            posters_running: false,
            posters_again: false,
            selection: HashSet::new(),
            playing: None,
            cells: HashMap::new(),
            grid: GridState::new(),
            list: ListState::new(),
        }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn summary(&self) -> &str {
        &self.summary
    }

    pub fn truncated(&self) -> bool {
        self.truncated
    }

    /// Images, films and tracks shown.
    pub fn counts(&self) -> (usize, usize, usize) {
        self.counts
    }

    pub fn sources(&self) -> &[SourceRow] {
        &self.sources
    }

    pub fn selected(&self) -> Option<SourceId> {
        self.selected
    }

    /// The name of the selected folder, or none for every folder.
    pub fn selected_name(&self) -> Option<&str> {
        let id = self.selected?;
        self.sources
            .iter()
            .find(|source| source.id == id)
            .map(|source| source.name.as_str())
    }

    pub fn gallery(&self) -> &[GalleryRow] {
        &self.gallery
    }

    pub fn music(&self) -> &[MusicRow] {
        &self.music
    }

    /// How many items the query hid.
    pub fn hidden_by_query(&self) -> usize {
        self.hidden_by_query
    }

    /// The search that is applied.
    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn catalogue(&self) -> &Arc<Catalogue> {
        &self.catalogue
    }

    pub fn configured(&self) -> &SourceSet {
        &self.configured
    }

    /// The number of the walk whose results count.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn choosing_folder(&self) -> bool {
        self.choosing_folder
    }

    pub fn folder_notice(&self) -> Option<&str> {
        self.folder_notice.as_deref()
    }

    pub fn item_notice(&self) -> Option<&str> {
        self.item_notice.as_deref()
    }

    pub fn selection_count(&self) -> usize {
        self.selection.len()
    }

    pub fn is_selected(&self, path: &Path) -> bool {
        self.selection.contains(path)
    }

    /// The selected paths, in the gallery's order.
    pub fn selected_paths(&self) -> Vec<PathBuf> {
        self.gallery
            .iter()
            .filter(|row| self.selection.contains(&row.path))
            .map(|row| row.path.clone())
            .collect()
    }

    pub fn playing(&self) -> Option<&Path> {
        self.playing.as_deref()
    }

    /// The row of the track the engine reports playing, or none.
    pub fn set_playing(&mut self, path: Option<PathBuf>) {
        self.playing = path;
    }

    /// The gallery index of the cell keyed `key`, or of the cell whose
    /// checkbox is.
    pub fn cell_of(&self, key: Key) -> Option<usize> {
        self.cells.get(&key).copied()
    }

    /// The scope the content is projected under.
    pub fn scope(&self) -> SourceScope {
        self.selected.map_or(SourceScope::All, SourceScope::One)
    }

    // Walks and folders

    /// Starts a walk, under `configured` when the person just changed the
    /// folders (the worker stores that set first) or under the stored one.
    pub fn start_scan(&mut self, configured: Option<SourceSet>) -> Vec<Effect> {
        self.generation += 1;
        self.phase = Phase::Scanning;
        self.summary = copy::SCANNING.to_owned();
        // A projection still running describes the library as it was before
        // this walk; moving the ticket makes it stale.
        self.ticket += 1;
        if let Some(set) = &configured {
            self.configured = set.clone();
        }
        self.posters_again = false;
        vec![
            Effect::CancelPosters,
            Effect::Scan {
                generation: self.generation,
                configured,
                scope: self.scope(),
            },
        ]
    }

    /// Shows one folder, or every folder: a projection of the catalogue in
    /// hand, never a walk.
    pub fn select_source(&mut self, source: Option<SourceId>) -> Vec<Effect> {
        if self.selected == source {
            return Vec::new();
        }
        self.selected = source;
        self.selection.clear();
        self.grid.set_cursor(None);
        self.list.set_cursor(None);
        self.request_projection()
    }

    /// Asks for the folder chooser; one at a time.
    pub fn add_folder(&mut self, start: Option<PathBuf>) -> Vec<Effect> {
        if self.choosing_folder {
            if start.is_some() {
                self.folder_notice = Some(copy::CHOOSER_BUSY.to_owned());
            }
            return Vec::new();
        }
        self.choosing_folder = true;
        self.folder_notice = None;
        vec![Effect::ChooseFolder(start)]
    }

    /// Stops reading a folder. Its catalogue entries go with it on the walk
    /// that follows; not one of its files is touched.
    pub fn remove_folder(&mut self, source: SourceId) -> Vec<Effect> {
        let mut configured = self.configured.clone();
        if !configured.remove(source) {
            return Vec::new();
        }
        if self.selected == Some(source) {
            self.selected = None;
        }
        self.start_scan(Some(configured))
    }

    // Search

    /// The search field's text changed at `now`.
    pub fn type_query(&mut self, text: &str, now: Instant) {
        self.typed = (text != self.query).then(|| Typed {
            text: text.to_owned(),
            at: now,
        });
    }

    /// Applies the typed search once it waited [`SEARCH_DEBOUNCE`].
    pub fn tick(&mut self, now: Instant) -> Vec<Effect> {
        let due = self
            .typed
            .as_ref()
            .is_some_and(|typed| now.saturating_duration_since(typed.at) >= SEARCH_DEBOUNCE);
        if !due {
            return Vec::new();
        }
        let text = self
            .typed
            .take()
            .map(|typed| typed.text)
            .unwrap_or_default();
        self.search(&text)
    }

    /// How long until the typed search is due, for the next frame's timer.
    pub fn wake_in(&self, now: Instant) -> Option<Duration> {
        let typed = self.typed.as_ref()?;
        Some(SEARCH_DEBOUNCE.saturating_sub(now.saturating_duration_since(typed.at)))
    }

    /// Whether a search is typed and waiting.
    pub fn typing(&self) -> bool {
        self.typed.is_some()
    }

    fn search(&mut self, text: &str) -> Vec<Effect> {
        if text == self.query {
            return Vec::new();
        }
        self.query = text.to_owned();
        self.grid.set_cursor(None);
        self.request_projection()
    }

    /// Escape: the search first, then the selection.
    pub fn escape(&mut self) -> (Escaped, Vec<Effect>) {
        if self.typed.take().is_some() || !self.query.is_empty() {
            let effects = self.search("");
            return (Escaped::Query, effects);
        }
        if !self.selection.is_empty() {
            self.selection.clear();
            return (Escaped::Selection, Vec::new());
        }
        (Escaped::Nothing, Vec::new())
    }

    // Selection and opening

    /// A click or Enter on gallery cell `index`: a selection in progress, or
    /// Ctrl, toggles it; otherwise it opens.
    pub fn cell_clicked(&mut self, index: usize, ctrl: bool) -> Vec<Effect> {
        let Some(row) = self.gallery.get(index) else {
            return Vec::new();
        };
        self.grid.set_cursor(Some(index));
        if ctrl || !self.selection.is_empty() {
            self.toggle(index);
            return Vec::new();
        }
        vec![Effect::Open(row.path.clone())]
    }

    /// Drops the whole selection.
    pub fn clear_selection(&mut self) {
        self.selection.clear();
    }

    /// Selects or deselects gallery cell `index`.
    pub fn toggle(&mut self, index: usize) {
        let Some(row) = self.gallery.get(index) else {
            return;
        };
        if !self.selection.remove(&row.path) {
            self.selection.insert(row.path.clone());
        }
    }

    /// A click or Enter on a track: it opens.
    pub fn track_clicked(&mut self, index: usize) -> Vec<Effect> {
        self.music
            .get(index)
            .map(|row| vec![Effect::Open(row.path.clone())])
            .unwrap_or_default()
    }

    /// Asks for one item to go to the Trash; one move at a time.
    pub fn trash(&mut self, path: &Path) -> Vec<Effect> {
        if self.trashing {
            return Vec::new();
        }
        // A path this library does not hold names no item here, and guessing
        // would send a file nobody pointed at to the Trash.
        if self.catalogue.find_by_path(path).is_none() {
            self.item_notice = Some(copy::ITEM_GONE.to_owned());
            return Vec::new();
        }
        self.item_notice = None;
        self.trashing = true;
        vec![Effect::Trash(path.to_path_buf())]
    }

    // Events

    pub fn on_event(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::Applied {
                generation,
                snapshot,
            } if generation == self.generation => self.apply(*snapshot),
            Event::Applied { .. } => Vec::new(),
            Event::Projected {
                ticket,
                snapshot,
                total,
            } => self.finish_projection(ticket, *snapshot, total),
            Event::CatalogueChanged {
                generation,
                catalogue,
                configured,
            } if generation == self.generation => {
                self.catalogue = catalogue;
                self.configured = configured;
                let mut effects = self.request_projection();
                effects.extend(self.request_posters());
                effects
            }
            Event::CatalogueChanged { .. } => Vec::new(),
            Event::PostersProduced => self.request_projection(),
            Event::PostersFinished { generation } => {
                if generation != self.poster_generation() {
                    return Vec::new();
                }
                self.posters_running = false;
                if self.posters_again {
                    return self.request_posters();
                }
                Vec::new()
            }
            Event::FolderChosen { chosen, notice } => self.folder_chosen(chosen, notice),
            Event::Trashed { path, notice } => self.item_trashed(&path, notice),
            Event::ProjectionFailed => {
                self.projecting = false;
                Vec::new()
            }
            Event::PicturesReady => Vec::new(),
        }
    }

    /// Posters are numbered with the walk they were asked under.
    fn poster_generation(&self) -> u64 {
        self.generation
    }

    fn folder_chosen(&mut self, chosen: Option<PathBuf>, notice: String) -> Vec<Effect> {
        self.choosing_folder = false;
        self.folder_notice = (!notice.is_empty()).then_some(notice);
        let Some(chosen) = chosen else {
            return Vec::new();
        };
        let mut configured = self.configured.clone();
        // Everything supported inside it: a kind filter nobody was asked
        // about would hide files that are plainly there.
        match configured.add(chosen, fluorita_core::KindSet::all()) {
            Ok(added) => {
                self.selected = Some(added);
                self.start_scan(Some(configured))
            }
            Err(rejection) => {
                self.folder_notice = Some(copy::rejected(rejection).to_owned());
                Vec::new()
            }
        }
    }

    /// The record goes only when the move is confirmed: dropping it on
    /// request would show the item gone while it was still on disk.
    fn item_trashed(&mut self, path: &Path, notice: String) -> Vec<Effect> {
        self.trashing = false;
        if !notice.is_empty() {
            self.item_notice = Some(notice);
            return Vec::new();
        }
        self.item_notice = None;
        let id = self
            .catalogue
            .find_by_path(path)
            .map(|record| record.id().clone());
        if let Some(id) = id {
            Catalogue::forget(Arc::make_mut(&mut self.catalogue), &id);
        }
        self.request_projection()
    }

    /// A published walk. The walk projected unfiltered under the scope
    /// selected when it began; a query typed or a folder picked since, or a
    /// projection still running, projects the new catalogue again.
    fn apply(&mut self, snapshot: LibrarySnapshot) -> Vec<Effect> {
        let reproject = !self.query.is_empty() || snapshot.scope != self.scope() || self.projecting;
        // The walk has settled: the catalogue the posters are made for.
        let settled = snapshot.state == Phase::Ready;
        self.hidden_by_query = 0;
        self.publish(snapshot);
        let mut effects = Vec::new();
        if reproject {
            effects.extend(self.request_projection());
        }
        if settled {
            effects.extend(self.request_posters());
        }
        effects
    }

    fn finish_projection(
        &mut self,
        ticket: u64,
        snapshot: LibrarySnapshot,
        total: usize,
    ) -> Vec<Effect> {
        self.projecting = false;
        if ticket != self.ticket {
            // While a walk runs its own publication comes next.
            if self.phase != Phase::Scanning {
                return self.start_projection();
            }
            return Vec::new();
        }
        let shown = snapshot.gallery.len() + snapshot.music.len();
        self.hidden_by_query = total.saturating_sub(shown);
        self.publish(snapshot);
        Vec::new()
    }

    fn request_projection(&mut self) -> Vec<Effect> {
        self.ticket += 1;
        // One in flight at a time: the one running finds its ticket stale
        // when it lands and starts again from whatever is current then.
        if self.projecting {
            return Vec::new();
        }
        self.start_projection()
    }

    fn start_projection(&mut self) -> Vec<Effect> {
        self.projecting = true;
        vec![Effect::Project(ProjectJob {
            ticket: self.ticket,
            catalogue: Arc::clone(&self.catalogue),
            configured: self.configured.clone(),
            scope: self.scope(),
            truncated: self.truncated,
            phase: self.phase,
            text: self.query.clone(),
        })]
    }

    fn request_posters(&mut self) -> Vec<Effect> {
        if self.posters_running {
            self.posters_again = true;
            return Vec::new();
        }
        self.posters_running = true;
        self.posters_again = false;
        vec![Effect::Posters {
            generation: self.generation,
            catalogue: Arc::clone(&self.catalogue),
        }]
    }

    /// Puts one finished projection on screen.
    fn publish(&mut self, snapshot: LibrarySnapshot) {
        self.summary = snapshot.summary;
        self.truncated = snapshot.truncated;
        self.counts = (
            snapshot.image_count,
            snapshot.video_count,
            snapshot.track_count,
        );
        self.sources = snapshot.sources;
        self.gallery = snapshot.gallery;
        self.music = snapshot.music;
        self.catalogue = snapshot.catalogue;
        self.configured = snapshot.configured;
        // A selection whose root is gone would scope the content to nothing
        // while the side list shows no row selected.
        if self
            .selected
            .is_some_and(|id| self.configured.get(id).is_none())
        {
            self.selected = None;
        }
        let present: HashSet<&Path> = self.gallery.iter().map(|row| row.path.as_path()).collect();
        self.selection
            .retain(|path| present.contains(path.as_path()));
        self.cells = self
            .gallery
            .iter()
            .enumerate()
            .flat_map(|(index, row)| {
                let key = cell_key(&row.path);
                [
                    (key, index),
                    (celestina_media::media_cell::check_key(key), index),
                ]
            })
            .collect();
        self.phase = snapshot.state;
    }

    /// The census of the scope, for a surface that wants the whole count.
    pub fn total(&self) -> usize {
        census(&self.catalogue, self.scope())
    }

    /// A query that matches nothing is the query as the domain reads it.
    pub fn query_parsed(&self) -> Query {
        Query::new(&self.query)
    }
}
