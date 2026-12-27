//! Almacenamiento (plan `2026-12-13-hematita-rust-plan.md`, unit H5; the Qt
//! build's `StoragePage.qml` over `analysis.rs` and `analysis_workers.rs`):
//! the mounted locations with how full each is, the folder being browsed
//! inside one of them, and, once scanned, what fills it as a size list beside
//! a treemap at 42/58, with the duplicate and empty-folder filters, marks and
//! the three actions on the marked entries.
//!
//! Every disk read runs on a named worker thread (`hematita-locations`,
//! `hematita-browse`, and the engine's scan, content check, graft and action
//! threads). Each request takes the next generation; an answer under an older
//! one is dropped, so a person clicking faster than the disk only ever sees
//! the folder they are in. The rules about node ids, the selection and what a
//! pruning or a graft changes are the engine's
//! ([`hematita_engine::analysis_session`]); this page holds the browsing state,
//! starts the workers and applies their answers. Every action on the disk
//! goes through [`Actions`], which fake mode replaces with a recorder.
//!
//! Nothing is trashed or deleted without a mark: Delete on the analysed list,
//! the map or the duplicate list moves the marked entries to the trash (more
//! than one asked first), Shift+Delete always opens the permanent-deletion
//! dialog, and a key on any other node (a crumb, a button) does neither. A
//! confirmation carries the selection revision it was asked under, and the
//! page refuses it when the selection changed since.

use std::{
    cell::Cell,
    io::{self, ErrorKind},
    path::PathBuf,
    sync::{mpsc, Arc},
    time::Instant,
};

use celestina_app::{
    list::{ListOutcome, ListState, Rows},
    AppCx, Key, MenuItem, TickCx, UiEvent, View, ViewCx,
};
use celestina_ui::{KeyMods, ListKey};
use hematita_core::usage::{
    tree::{NodeId, Tree},
    verdicts::Verdict,
    walk::{Progress, ScanError},
};
use hematita_engine::{
    analysis_session::{Analysed, Session},
    analysis_view::Findings,
    browse::{list_folder, Entry, EntryKind},
    locations::{read_locations, Location},
    publish,
    scan::{self, AnalysisEvent, WorkerHandle},
    storage_actions::{ActionKind, ActionReport, Item},
};

use crate::{
    actions::Actions,
    app::Message,
    copy::{self, storage as words},
    marks,
    section::{SectionMessage, SectionView},
    worker::Workers,
};

mod analysis;
mod browse;
mod locations;
#[cfg(test)]
pub(crate) mod tests;
mod view;

use analysis::duplicate_key;
pub use analysis::{DupRow, Ids};

/// What the page's workers answer.
#[derive(Debug)]
pub enum Msg {
    /// The mounted locations, read under `generation`.
    Locations {
        generation: u64,
        found: Vec<Location>,
    },
    /// The listing of `folder`, read under `generation`.
    Listed {
        generation: u64,
        folder: PathBuf,
        listed: io::Result<Vec<Entry>>,
    },
    /// A scan's, a content check's, a graft's or an action's answer.
    Analysis(AnalysisEvent),
}

/// Which zone the page shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Locations,
    Browsing,
    Scanning,
    Analysed,
}

/// A trash or deletion waiting for the person's answer, with the selection
/// it was asked about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dialog {
    pub kind: ActionKind,
    pub count: i32,
    pub bytes: f64,
    /// The selection revision the question was asked under.
    pub revision: i32,
}

/// The last action's typed outcome, as the line under the bar says it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Outcome {
    pub kind: ActionKind,
    /// The engine's token: done, partial, failed, refused or cancelled.
    pub token: &'static str,
    pub done: usize,
    pub total: usize,
    pub bytes: u64,
}

/// A confirmed action whose selection no longer matches what was asked.
const REFUSED: &str = "refused";

/// What the page made of an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handled {
    No,
    Yes,
    /// The page's, and the keyboard goes to this node.
    Focus(Key),
}

impl Handled {
    fn of(handled: bool) -> Handled {
        if handled {
            Handled::Yes
        } else {
            Handled::No
        }
    }
}

type Post = Box<dyn Fn(Msg) + Send>;

/// Where the page's workers post: the window's loop, or in a test a channel
/// the test drains.
#[derive(Clone, Debug)]
enum Posting {
    Window(Workers),
    Channel(mpsc::Sender<Msg>),
}

impl Posting {
    /// A way to post, or none before the loop runs.
    fn post(&self) -> Option<Post> {
        match self {
            Posting::Window(workers) => {
                let delivery = workers.delivery()?;
                Some(Box::new(move |msg| {
                    // A loop that is gone has nobody to tell.
                    let _ = delivery(Message::Section(SectionMessage::Storage(msg)));
                }))
            }
            Posting::Channel(tx) => {
                let tx = tx.clone();
                Some(Box::new(move |msg| {
                    let _ = tx.send(msg);
                }))
            }
        }
    }
}

/// The page of Almacenamiento.
pub struct Storage {
    actions: Actions,
    posting: Posting,
    mode: Mode,
    /// The token of the read being waited for.
    generation: u64,
    locations: Vec<Location>,
    /// The browsed path, root first, byte-exact.
    stack: Vec<PathBuf>,
    entries: Vec<Entry>,
    /// The folder `entries` lists, so a refresh of it keeps its rows.
    listed: Option<PathBuf>,
    browse_failed: bool,
    /// A locations or browse read is in flight.
    reading: bool,
    /// A worker thread could not be created.
    start_failed: bool,
    /// The last scan ended without a tree.
    scan_failed: bool,
    /// The running scan; dropping it cancels the walk.
    scan: Option<WorkerHandle>,
    progress: Progress,
    /// The analysed tree and everything keyed by its ids.
    session: Session,
    show_duplicates: bool,
    show_empty: bool,
    details_shown: bool,
    /// The analysed lists under the filters, rebuilt by every publication.
    analysed: Analysed,
    /// The analysed folder and filters `analysed` was last built for: a new
    /// one starts the list at its top.
    shown_for: Option<(NodeId, bool, bool)>,
    /// The analysed entry under the cursor, shared by the list and the map.
    current: Option<Ids>,
    outcome: Option<Outcome>,
    /// How many items of the running action are done.
    action_done: usize,
    action_total: usize,
    dialog: Option<Dialog>,
    /// The lists' row heights in the last frame, for the keys.
    row_heights: Cell<RowHeights>,
    /// The usage row under the pointer.
    hovered: Option<Key>,
    /// The acts of the context menu last opened, in its order.
    menu: Vec<MenuAct>,
    location_list: ListState,
    folder_list: ListState,
    usage_list: ListState,
    duplicate_list: ListState,
    /// The last click on a node, for its double click.
    clicks: celestina_ui::ClickPair,
    /// The height the shown list had at the last frame, for Page Up/Down.
    viewport: Cell<f32>,
}

impl Storage {
    pub fn new(actions: Actions, workers: Workers) -> Storage {
        Storage::with_posting(actions, Posting::Window(workers))
    }

    /// A page whose workers post to `tx` instead of a window's loop: the
    /// tests drain it and hand each answer to [`Storage::apply`].
    pub fn with_channel(actions: Actions, tx: mpsc::Sender<Msg>) -> Storage {
        Storage::with_posting(actions, Posting::Channel(tx))
    }

    fn with_posting(actions: Actions, posting: Posting) -> Storage {
        Storage {
            actions,
            posting,
            mode: Mode::Locations,
            generation: 0,
            locations: Vec::new(),
            stack: Vec::new(),
            entries: Vec::new(),
            listed: None,
            browse_failed: false,
            reading: false,
            start_failed: false,
            scan_failed: false,
            scan: None,
            progress: empty_progress(),
            session: Session::default(),
            show_duplicates: false,
            show_empty: false,
            details_shown: true,
            analysed: Analysed::default(),
            shown_for: None,
            current: None,
            outcome: None,
            action_done: 0,
            action_total: 0,
            dialog: None,
            row_heights: Cell::new(RowHeights::default()),
            hovered: None,
            menu: Vec::new(),
            location_list: ListState::new(),
            folder_list: ListState::new(),
            usage_list: ListState::new(),
            duplicate_list: ListState::new(),
            clicks: celestina_ui::ClickPair::default(),
            viewport: Cell::new(400.0),
        }
    }

    // ── What the page holds ─────────────────────────────────────────────

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The browsed path, root first.
    pub fn stack(&self) -> &[PathBuf] {
        &self.stack
    }

    pub fn locations(&self) -> &[Location] {
        &self.locations
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn progress(&self) -> &Progress {
        &self.progress
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn analysed(&self) -> &Analysed {
        &self.analysed
    }

    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    pub fn outcome(&self) -> Option<&Outcome> {
        self.outcome.as_ref()
    }

    pub fn filters(&self) -> (bool, bool) {
        (self.show_duplicates, self.show_empty)
    }

    pub fn current(&self) -> Option<Ids> {
        self.current
    }

    pub fn start_failed(&self) -> bool {
        self.start_failed
    }

    pub fn scan_failed(&self) -> bool {
        self.scan_failed
    }

    pub fn browse_failed(&self) -> bool {
        self.browse_failed
    }

    /// A content check, an action or a graft is running.
    pub fn busy(&self) -> bool {
        self.session.busy()
    }

    /// The selected ids.
    pub fn selection(&self) -> &[NodeId] {
        self.session.selection()
    }

    /// Whether the actions on the selection may run: the analysis is shown,
    /// something is marked and nothing else is changing the tree.
    pub fn can_act(&self) -> bool {
        self.mode == Mode::Analysed && !self.session.selection().is_empty() && !self.busy()
    }

    /// The list the keyboard belongs on in the zone shown.
    pub fn body_key(&self) -> Key {
        match self.mode {
            Mode::Locations => locations_key(),
            Mode::Browsing => folder_key(),
            Mode::Scanning => cancel_scan_key(),
            Mode::Analysed if self.show_duplicates => duplicates_key(),
            Mode::Analysed => usage_key(),
        }
    }

    fn next_generation(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    // ── Locations and browsing ──────────────────────────────────────────

    /// Shows the locations, reading them again on a worker thread.
    pub fn open(&mut self) {
        self.session.reset();
        self.scan = None;
        self.mode = Mode::Locations;
        self.stack.clear();
        self.entries.clear();
        self.listed = None;
        self.dialog = None;
        self.reading = true;
        self.publish();
        let generation = self.next_generation();
        let spawned = self.posting.post().map(|post| {
            std::thread::Builder::new()
                .name("hematita-locations".to_owned())
                .spawn(move || {
                    post(Msg::Locations {
                        generation,
                        found: read_locations(),
                    });
                })
        });
        if !matches!(spawned, Some(Ok(_))) {
            self.reading = false;
            self.start_failed = true;
        }
    }

    /// Enters the location or the folder at `index` of the list shown. A
    /// file, a link or an unreadable location is ignored.
    pub fn enter(&mut self, index: usize) -> bool {
        match self.mode {
            Mode::Locations => match self.locations.get(index) {
                Some(location) if location.readable => {
                    self.stack = vec![location.path.clone()];
                    self.browse();
                    true
                }
                _ => false,
            },
            Mode::Browsing => match (self.entries.get(index), self.stack.last()) {
                (Some(entry), Some(folder)) if entry.kind == EntryKind::Dir => {
                    let child = folder.join(&entry.name);
                    self.stack.push(child);
                    self.browse();
                    true
                }
                _ => false,
            },
            Mode::Scanning | Mode::Analysed => false,
        }
    }

    /// Browses `path` as a new stack of one folder, as a folder argument or a
    /// hand-off asks; false, changing nothing, when it is not a folder (one
    /// `stat`, as the Qt build's `openPath`).
    pub fn open_path(&mut self, path: PathBuf) -> bool {
        if !path.is_dir() {
            eprintln!("hematita: not a folder, ignored: {}", path.display());
            return false;
        }
        self.stack = vec![path];
        self.browse();
        true
    }

    /// The crumb at `index` (root first), or the locations for `None`.
    /// Within the analysis, a crumb at or below the scanned root moves inside
    /// the tree; one above it leaves the analysis for that folder.
    pub fn enter_crumb(&mut self, index: Option<usize>) {
        let Some(index) = index else {
            self.open();
            return;
        };
        let depth = self.stack.len();
        if self.mode == Mode::Analysed && depth > 0 && index + 1 >= depth {
            let below = index + 1 - depth;
            let target = if below == 0 {
                self.session.tree.as_ref().map(|tree| tree.root)
            } else {
                self.session.chain().get(below - 1).copied()
            };
            if let Some(target) = target {
                self.session.current = target;
                self.publish();
            }
            return;
        }
        if index < depth {
            self.stack.truncate(index + 1);
            self.browse();
        }
    }

    /// One folder up; from a location's root, back to the locations; while
    /// scanning, the scan stops.
    pub fn up(&mut self) {
        match self.mode {
            Mode::Locations => {}
            Mode::Scanning => self.cancel(),
            Mode::Analysed => match self.session.parent() {
                Some(parent) => {
                    self.session.current = parent;
                    self.publish();
                }
                None => self.browse(),
            },
            Mode::Browsing => {
                if self.stack.len() > 1 {
                    self.stack.pop();
                    self.browse();
                } else {
                    self.open();
                }
            }
        }
    }

    /// Reads what the page shows again.
    pub fn refresh(&mut self) {
        match self.mode {
            Mode::Locations => self.open(),
            Mode::Browsing => self.browse(),
            Mode::Scanning => {}
            Mode::Analysed => self.scan_here(),
        }
    }

    /// Lists the top of the stack on the `hematita-browse` thread. Another
    /// folder's rows are cleared at once, so an index sent before the new
    /// listing lands resolves against nothing; the same folder's rows stay
    /// until the fresh ones replace them. Leaves any analysis.
    fn browse(&mut self) {
        let Some(folder) = self.stack.last().cloned() else {
            self.open();
            return;
        };
        self.session.reset();
        self.scan = None;
        self.dialog = None;
        self.mode = Mode::Browsing;
        if self.listed.as_ref() != Some(&folder) {
            self.entries.clear();
            self.listed = None;
            self.folder_list = ListState::new();
        }
        self.browse_failed = false;
        self.reading = true;
        self.publish();
        let generation = self.next_generation();
        let spawned = self.posting.post().map(|post| {
            std::thread::Builder::new()
                .name("hematita-browse".to_owned())
                .spawn(move || {
                    let listed = list_folder(&folder);
                    post(Msg::Listed {
                        generation,
                        folder,
                        listed,
                    });
                })
        });
        if !matches!(spawned, Some(Ok(_))) {
            self.reading = false;
            self.browse_failed = true;
            self.start_failed = true;
        }
    }

    // ── Scan and analysis ───────────────────────────────────────────────

    /// Scans the browsed folder (or, analysed, the scanned one again).
    pub fn scan_here(&mut self) {
        if !matches!(self.mode, Mode::Browsing | Mode::Analysed) {
            return;
        }
        let Some(root) = self.stack.last().cloned() else {
            return;
        };
        // Cancels the content check, the action and every graft scan.
        self.session.reset();
        self.dialog = None;
        let generation = self.next_generation();
        self.mode = Mode::Scanning;
        self.progress = Progress {
            files: 0,
            bytes: 0,
            current: root.clone(),
        };
        self.outcome = None;
        self.scan_failed = false;
        self.publish();
        let started = self.posting.post().map(|post| {
            scan::spawn_scan(root, generation, move |event| post(Msg::Analysis(event)))
        });
        match started {
            Some(Ok(handle)) => self.scan = Some(handle),
            _ => {
                self.start_failed = true;
                self.browse();
            }
        }
    }

    /// Cancels the running scan, back to browsing, or the running content
    /// check, keeping what it verified.
    pub fn cancel(&mut self) {
        match self.mode {
            Mode::Scanning => {
                self.next_generation();
                self.browse();
            }
            Mode::Analysed if self.session.confirm.is_some() => self.session.stop_confirm(),
            _ => {}
        }
    }

    /// Turns the two filters on or off.
    pub fn set_filters(&mut self, duplicates: bool, empty: bool) {
        self.show_duplicates = duplicates;
        self.show_empty = empty;
        if self.mode == Mode::Analysed {
            self.publish();
        }
    }

    /// Enters the analysed folder `id`; false when it is no folder with
    /// something inside.
    pub fn enter_id(&mut self, id: NodeId) -> bool {
        if self.mode != Mode::Analysed || !self.session.enterable(id) {
            return false;
        }
        self.session.current = id;
        self.publish();
        true
    }

    /// The listed row `at`: a folder opens; the merged row of the entries
    /// past the list's cap lists another page of them.
    pub fn enter_row(&mut self, at: usize) -> bool {
        match self.row_ids(at) {
            Some(Ids::More) => self.show_more_rows(),
            Some(Ids::Node(id)) => self.enter_id(id),
            _ => false,
        }
    }

    pub fn show_more_rows(&mut self) -> bool {
        if self.mode != Mode::Analysed || !self.session.show_more_rows() {
            return false;
        }
        self.publish();
        true
    }

    /// Verifies the duplicate candidates by content, group by group.
    pub fn confirm_duplicates(&mut self) -> bool {
        if self.mode != Mode::Analysed || self.session.confirm.is_some() {
            return false;
        }
        let Some(tree) = self.session.tree.as_ref().map(Arc::downgrade) else {
            return false;
        };
        let pending = self.session.pending_groups();
        if pending.is_empty() {
            return false;
        }
        self.session.stop_confirm();
        let (generation, epoch) = (self.generation, self.session.confirm_epoch);
        let started = self.posting.post().map(|post| {
            scan::spawn_confirm(tree, pending, generation, epoch, move |event| {
                post(Msg::Analysis(event));
            })
        });
        match started {
            Some(Ok(handle)) => {
                self.session.set_confirm(handle);
                true
            }
            _ => {
                self.start_failed = true;
                false
            }
        }
    }

    /// Marks node `id` or takes its mark off.
    pub fn toggle_mark(&mut self, id: NodeId) -> bool {
        let Some(id) = i32::try_from(id.0)
            .ok()
            .and_then(|id| self.session.node_id(id))
        else {
            return false;
        };
        self.session.toggle(id);
        true
    }

    pub fn clear_marks(&mut self) {
        self.session.clear_selection();
    }

    /// Marks every copy of the verified duplicate set `group` but one.
    pub fn select_all_but_one(&mut self, group: usize) -> bool {
        self.session.select_all_but_one(group)
    }

    // ── Actions ─────────────────────────────────────────────────────────

    /// Delete: one marked entry goes to the trash at once (the trash keeps
    /// it), more are asked first. Nothing marked, nothing happens.
    pub fn request_trash(&mut self) -> bool {
        if !self.can_act() {
            return false;
        }
        let (count, bytes) = self.session.selected_totals();
        let revision = self.session.selection_revision();
        if count > 1 {
            self.dialog = Some(Dialog {
                kind: ActionKind::Trash,
                count,
                bytes,
                revision,
            });
            return true;
        }
        self.trash_selected(revision)
    }

    /// Shift+Delete and the delete button: always the dialog first.
    pub fn request_delete(&mut self) -> bool {
        if !self.can_act() {
            return false;
        }
        let (count, bytes) = self.session.selected_totals();
        self.dialog = Some(Dialog {
            kind: ActionKind::Delete,
            count,
            bytes,
            revision: self.session.selection_revision(),
        });
        true
    }

    pub fn cancel_dialog(&mut self) -> bool {
        self.dialog.take().is_some()
    }

    /// The person answered yes: the asked action runs, under the revision
    /// it was asked under.
    pub fn confirm_dialog(&mut self) -> bool {
        self.start_failed = false;
        let Some(dialog) = self.dialog.take() else {
            return false;
        };
        match dialog.kind {
            ActionKind::Trash => self.trash_selected(dialog.revision),
            ActionKind::Delete => self.delete_selected(dialog.revision),
            ActionKind::Open => false,
        }
    }

    /// Opens the first marked entry in Siderita.
    pub fn open_selected(&mut self) -> bool {
        if !self.can_act() {
            return false;
        }
        let Some(item) = self.session.action_items().into_iter().next() else {
            return false;
        };
        let epoch = self.begin_action(1);
        let generation = self.generation;
        let started = self.posting.post().map(|post| {
            self.actions
                .open(item.path, generation, epoch, move |event| {
                    post(Msg::Analysis(event));
                })
        });
        if !matches!(started, Some(Ok(()))) {
            self.start_failed = true;
            return false;
        }
        true
    }

    /// Clears the last outcome, sets the counts the action reports against
    /// and takes the next action epoch.
    fn begin_action(&mut self, total: usize) -> u64 {
        self.outcome = None;
        self.action_done = 0;
        self.action_total = total;
        self.session.next_action_epoch()
    }

    /// The items a confirmed trash or deletion acts on, or none: a selection
    /// changed since revision `asked` (even to another set of the same
    /// count) is refused, and the line says so.
    fn confirmed_items(&mut self, kind: ActionKind, asked: i32) -> Vec<Item> {
        if !self.can_act() {
            return Vec::new();
        }
        if self.session.selection_revision() != asked {
            let (live, _) = self.session.selected_totals();
            self.outcome = Some(Outcome {
                kind,
                token: REFUSED,
                done: 0,
                total: usize::try_from(live).unwrap_or(0),
                bytes: 0,
            });
            return Vec::new();
        }
        self.session.action_items()
    }

    fn trash_selected(&mut self, asked: i32) -> bool {
        let items = self.confirmed_items(ActionKind::Trash, asked);
        if items.is_empty() {
            return false;
        }
        let epoch = self.begin_action(items.len());
        let generation = self.generation;
        let started = self.posting.post().map(|post| {
            self.actions.trash(items, generation, epoch, move |event| {
                post(Msg::Analysis(event));
            })
        });
        self.started(started)
    }

    fn delete_selected(&mut self, asked: i32) -> bool {
        let items = self.confirmed_items(ActionKind::Delete, asked);
        let within = self.session.tree.as_ref().map(|tree| tree.path.clone());
        let Some(within) = within.filter(|_| !items.is_empty()) else {
            return false;
        };
        let epoch = self.begin_action(items.len());
        let generation = self.generation;
        let started = self.posting.post().map(|post| {
            self.actions
                .delete(items, within, generation, epoch, move |event| {
                    post(Msg::Analysis(event));
                })
        });
        self.started(started)
    }

    fn started(&mut self, started: Option<io::Result<WorkerHandle>>) -> bool {
        match started {
            Some(Ok(handle)) => {
                // A fake action answered already, through the loop: the
                // report lands after this, and finds the handle to drop.
                self.session.set_action(handle);
                true
            }
            _ => {
                self.start_failed = true;
                false
            }
        }
    }

    /// Stops a running trash or deletion; what it already removed is still
    /// reported and pruned.
    pub fn cancel_action(&mut self) -> bool {
        match self.session.action.as_ref() {
            Some(action) => {
                action.cancel();
                true
            }
            None => false,
        }
    }

    // ── Answers ─────────────────────────────────────────────────────────

    /// A worker's answer; true when the page changed.
    pub fn apply(&mut self, msg: Msg) -> bool {
        match msg {
            Msg::Locations { generation, found } => {
                if !publish::still_current(generation, self.generation) {
                    return false;
                }
                self.locations = found;
                self.reading = false;
                self.publish();
                true
            }
            Msg::Listed {
                generation,
                folder,
                listed,
            } => {
                if !publish::still_current(generation, self.generation) {
                    return false;
                }
                self.browse_failed = listed.is_err();
                self.entries = listed.unwrap_or_default();
                self.listed = Some(folder);
                self.reading = false;
                self.publish();
                true
            }
            Msg::Analysis(event) => self.apply_event(event),
        }
    }

    fn apply_event(&mut self, event: AnalysisEvent) -> bool {
        match event {
            AnalysisEvent::Progress {
                generation,
                progress,
            } => {
                let current = publish::still_current(generation, self.generation)
                    && self.mode == Mode::Scanning;
                if current {
                    self.progress = progress;
                }
                current
            }
            AnalysisEvent::Tree {
                generation,
                scanned,
            } => self.apply_tree(generation, scanned),
            AnalysisEvent::Graft {
                generation,
                id,
                scanned,
            } => self.apply_graft(generation, id, scanned),
            AnalysisEvent::Verdicts {
                generation,
                epoch,
                verdicts,
            } => self.apply_verdicts(generation, epoch, verdicts),
            AnalysisEvent::ConfirmFinished { generation, epoch } => {
                if !self.confirm_current(generation, epoch) {
                    return false;
                }
                self.session.confirm_done();
                true
            }
            AnalysisEvent::ActionProgress {
                generation,
                epoch,
                done,
            } => {
                let current = self.action_current(generation, epoch);
                if current {
                    self.action_done = done;
                }
                current
            }
            AnalysisEvent::Action {
                generation,
                epoch,
                report,
            } => self.apply_action(generation, epoch, report),
        }
    }

    fn apply_tree(
        &mut self,
        generation: u64,
        scanned: Result<(Tree, Findings), ScanError>,
    ) -> bool {
        if !publish::still_current(generation, self.generation) || self.mode != Mode::Scanning {
            return false;
        }
        self.scan = None;
        match scanned {
            Ok((tree, findings)) => {
                self.session.load(tree, findings);
                self.mode = Mode::Analysed;
                self.shown_for = None;
                self.publish();
            }
            Err(ScanError::Cancelled) => self.browse(),
            Err(_) => {
                // A scan that did not produce a tree: back to browsing.
                self.scan_failed = true;
                self.browse();
            }
        }
        true
    }

    fn confirm_current(&self, generation: u64, epoch: u64) -> bool {
        publish::still_current(generation, self.generation) && self.session.confirm_current(epoch)
    }

    fn apply_verdicts(
        &mut self,
        generation: u64,
        epoch: u64,
        verdicts: Vec<(usize, Verdict)>,
    ) -> bool {
        if !self.confirm_current(generation, epoch) || self.session.confirm.is_none() {
            return false;
        }
        if self.session.apply_verdicts(verdicts) {
            self.publish();
            return true;
        }
        false
    }

    fn action_current(&self, generation: u64, epoch: u64) -> bool {
        publish::still_current(generation, self.generation) && epoch == self.session.action_epoch
    }

    /// An action's report: its outcome, then the pruned tree, and for each
    /// item removed only in part a graft scan of what is left.
    fn apply_action(&mut self, generation: u64, epoch: u64, report: ActionReport) -> bool {
        if !self.action_current(generation, epoch) {
            return false;
        }
        self.session.action_done();
        let freed = report
            .removed
            .iter()
            .map(|(_, allocated)| *allocated)
            .fold(report.partial_bytes, u64::saturating_add);
        self.outcome = Some(Outcome {
            kind: report.kind,
            token: report.outcome,
            done: report.done,
            total: report.total,
            bytes: freed,
        });
        if self.mode != Mode::Analysed {
            return true;
        }
        if !report.removed.is_empty() {
            let removed: Vec<NodeId> = report.removed.iter().map(|(id, _)| *id).collect();
            self.session.prune(&removed);
        }
        for id in report.partial {
            self.spawn_graft(id);
        }
        self.publish();
        true
    }

    /// Scans the folder `id` again on a `hematita-graft` thread; a graft that
    /// cannot start leaves the stale subtree shown.
    fn spawn_graft(&mut self, id: NodeId) {
        let Some(path) = self
            .session
            .tree
            .as_ref()
            .filter(|tree| tree.is_live(id))
            .map(|tree| tree.path_of(id))
        else {
            return;
        };
        let generation = self.generation;
        let started = self.posting.post().map(|post| {
            scan::spawn_graft(path, id, generation, move |event| {
                post(Msg::Analysis(event));
            })
        });
        match started {
            Some(Ok(handle)) => self.session.start_graft(id, handle),
            _ => self.start_failed = true,
        }
    }

    /// A graft scan's answer: the fresh subtree takes the stale one's place,
    /// or, when the folder is gone, the stale one is pruned; any other
    /// failure leaves it as it was.
    fn apply_graft(
        &mut self,
        generation: u64,
        id: NodeId,
        scanned: Result<(Tree, Findings), ScanError>,
    ) -> bool {
        if !publish::still_current(generation, self.generation)
            || self.session.take_graft(id).is_none()
        {
            return false;
        }
        match scanned {
            Ok((fresh, found)) => {
                self.session.graft(id, fresh, &found);
            }
            Err(ScanError::NotADirectory { .. }) => self.session.prune(&[id]),
            Err(ScanError::Root { source, .. }) if source.kind() == ErrorKind::NotFound => {
                self.session.prune(&[id]);
            }
            Err(_) => {}
        }
        self.publish();
        true
    }

    /// Rebuilds the analysed lists from the session, keeping the cursor on
    /// the same entry; a new folder or filter starts at the top.
    fn publish(&mut self) {
        self.analysed = if self.mode == Mode::Analysed {
            self.session.view(self.show_duplicates, self.show_empty)
        } else {
            Analysed::default()
        };
        let shown_for = (self.mode == Mode::Analysed).then_some((
            self.session.current,
            self.show_duplicates,
            self.show_empty,
        ));
        if shown_for != self.shown_for {
            self.shown_for = shown_for;
            self.current = None;
            self.usage_list = ListState::new();
            self.duplicate_list = ListState::new();
        }
        let at = self.current.and_then(|current| {
            (0..self.row_count()).find(|&at| self.row_ids(at) == Some(current))
        });
        if at.is_none() {
            self.current = None;
        }
        self.usage_list.set_cursor(at);
    }

    // ── Rows of the analysed list ───────────────────────────────────────

    /// How many rows the analysed list has.
    pub fn row_count(&self) -> usize {
        self.analysed.ids.len()
    }

    /// The node row `at` of the analysed list stands for.
    pub fn row_ids(&self, at: usize) -> Option<Ids> {
        self.analysed.ids.get(at).map(|&id| Ids::of(id))
    }

    /// Puts the cursor on analysed row `at`.
    pub fn choose_row(&mut self, at: usize) {
        self.usage_list.set_cursor(Some(at));
        self.current = self.row_ids(at);
    }

    /// The tile `index` of the map: the list's cursor follows when it lists
    /// the same entry.
    pub fn choose_tile(&mut self, ids: Ids) {
        self.current = Some(ids);
        let at = (0..self.row_count()).find(|&at| self.row_ids(at) == Some(ids));
        self.usage_list.set_cursor(at);
    }

    /// Space on the analysed list: the entry under the cursor is marked or
    /// loses its mark; on the merged row, another page is listed (its row
    /// asks for Enter, and Enter is Space here).
    pub fn mark_current(&mut self) -> bool {
        match self.current {
            Some(Ids::Node(id)) => self.toggle_mark(id),
            Some(Ids::More) => self.show_more_rows(),
            _ => false,
        }
    }

    // ── Context menu ────────────────────────────────────────────────────

    /// A right press on the area keyed `area` (the analysed list or a
    /// duplicate copy): the cursor goes to the row and its actions come back.
    /// Open, trash and delete act on the marks, so only a marked row has them.
    pub fn context(&mut self, area: Key) -> Option<Vec<MenuItem>> {
        if self.dialog.is_some() || self.mode != Mode::Analysed {
            return None;
        }
        let mut acts = Vec::new();
        let id = if area == usage_menu_key() {
            let ids = self.usage_row_of(self.hovered?)?;
            let at = (0..self.row_count()).find(|&at| self.row_ids(at) == Some(ids))?;
            self.choose_row(at);
            let Ids::Node(id) = ids else { return None };
            if self.session.enterable(id) {
                acts.push((words::ENTER, MenuAct::Enter(at)));
            }
            id
        } else {
            let rows = self.duplicate_rows();
            let at = (0..rows.len()).find(|&at| marks::menu_key(duplicate_key(at)) == area)?;
            let DupRow::Member { id, .. } = rows.get(at)? else {
                return None;
            };
            self.duplicate_list.set_cursor(Some(at));
            *id
        };
        let marked = self.session.selection().contains(&id);
        let mark = if marked { words::UNMARK } else { words::MARK };
        acts.push((mark, MenuAct::Mark(id)));
        if marked && self.can_act() {
            acts.push((copy::labels::OPEN, MenuAct::Open));
            acts.push((copy::labels::TRASH, MenuAct::Trash));
            acts.push((copy::labels::DELETE, MenuAct::Delete));
        }
        self.menu = acts.iter().map(|&(_, act)| act).collect();
        Some(
            acts.iter()
                .map(|&(label, _)| MenuItem {
                    label: label.to_owned(),
                    ..MenuItem::default()
                })
                .collect(),
        )
    }

    /// The item `index` of that menu.
    pub fn pick(&mut self, index: usize) -> bool {
        match self.menu.get(index).copied() {
            Some(MenuAct::Enter(at)) => self.enter_row(at),
            Some(MenuAct::Mark(id)) => self.toggle_mark(id),
            Some(MenuAct::Open) => self.open_selected(),
            Some(MenuAct::Trash) => self.request_trash(),
            Some(MenuAct::Delete) => self.request_delete(),
            None => false,
        }
    }

    // ── Events ──────────────────────────────────────────────────────────

    /// Handles `ev` at `now`; what it did.
    pub fn handle_event(&mut self, ev: &UiEvent, now: Instant) -> Handled {
        if self.dialog.is_some() {
            return match *ev {
                UiEvent::Click(key) | UiEvent::Activate(key) if key == confirm_key() => {
                    Handled::of(self.confirm_dialog())
                }
                UiEvent::Click(key) | UiEvent::Activate(key) if key == cancel_key() => {
                    Handled::of(self.cancel_dialog())
                }
                _ => Handled::No,
            };
        }
        match *ev {
            // The usage list's rows are the toolkit's: the one under the
            // pointer is how a right press on the list knows its row.
            UiEvent::HoverChanged(key, on) => {
                if self.usage_row_of(key).is_some() {
                    self.hovered = on.then_some(key);
                }
                Handled::No
            }
            UiEvent::Click(key) => {
                let double = self.clicks.click(key, now);
                self.pressed(key, double)
            }
            UiEvent::Activate(key) => self.activated(key),
            UiEvent::Key(key, list_key, mods) => self.keyed(key, list_key, mods),
            UiEvent::Scroll(key, _, dy) => {
                if self.tile_of(key).is_some() || key == map_key() {
                    return Handled::No;
                }
                let list = match self.mode {
                    Mode::Locations => &mut self.location_list,
                    Mode::Browsing => &mut self.folder_list,
                    Mode::Analysed if self.show_duplicates => &mut self.duplicate_list,
                    Mode::Analysed => &mut self.usage_list,
                    Mode::Scanning => return Handled::No,
                };
                Handled::of(list.scroll_mut().wheel(dy))
            }
            _ => Handled::No,
        }
    }

    /// Enter or Space on a focused node.
    fn activated(&mut self, key: Key) -> Handled {
        if key == locations_key() {
            let entered = self.location_list.cursor().is_some_and(|at| self.enter(at));
            return self.moved(entered);
        }
        if key == folder_key() {
            let entered = self.folder_list.cursor().is_some_and(|at| self.enter(at));
            return self.moved(entered);
        }
        if key == usage_key() {
            return Handled::of(self.mark_current());
        }
        if key == duplicates_key() {
            return Handled::of(
                self.duplicate_list
                    .cursor()
                    .is_some_and(|at| self.activate_duplicate(at)),
            );
        }
        if let Some(Ids::Node(id)) = self.tile_of(key) {
            let entered = self.enter_id(id);
            return self.moved(entered);
        }
        self.pressed(key, false)
    }

    /// The keyboard goes to the zone's list after a move between zones.
    fn moved(&self, moved: bool) -> Handled {
        if moved {
            Handled::Focus(self.body_key())
        } else {
            Handled::No
        }
    }

    /// A list key the focused node did not use.
    fn keyed(&mut self, key: Key, list_key: ListKey, mods: KeyMods) -> Handled {
        self.start_failed = false;
        let viewport = self.viewport.get();
        if key == locations_key() {
            let rows = Rows::Uniform {
                count: self.locations.len(),
                height: self.row_heights.get().location,
            };
            return Handled::of(
                self.location_list.key(list_key, mods, rows, viewport) == ListOutcome::Moved,
            );
        }
        if key == folder_key() {
            if list_key == ListKey::Backspace {
                self.up();
                return Handled::Focus(self.body_key());
            }
            let rows = Rows::Uniform {
                count: self.entries.len(),
                height: self.row_heights.get().window,
            };
            return Handled::of(
                self.folder_list.key(list_key, mods, rows, viewport) == ListOutcome::Moved,
            );
        }
        if key == usage_key() {
            return match list_key {
                ListKey::Backspace => {
                    self.up();
                    Handled::Focus(self.body_key())
                }
                ListKey::Right => {
                    let entered = self
                        .usage_list
                        .cursor()
                        .is_some_and(|at| self.enter_row(at));
                    self.moved(entered)
                }
                ListKey::Delete => self.deleted(mods),
                _ => {
                    let rows = Rows::Uniform {
                        count: self.row_count(),
                        height: self.row_heights.get().window,
                    };
                    let moved =
                        self.usage_list.key(list_key, mods, rows, viewport) == ListOutcome::Moved;
                    if moved {
                        self.current = self.usage_list.cursor().and_then(|at| self.row_ids(at));
                    }
                    Handled::of(moved)
                }
            };
        }
        if key == duplicates_key() {
            if list_key == ListKey::Delete {
                return self.deleted(mods);
            }
            let rows = Rows::Uniform {
                count: self.duplicate_rows().len(),
                height: self.row_heights.get().duplicate,
            };
            return Handled::of(
                self.duplicate_list.key(list_key, mods, rows, viewport) == ListOutcome::Moved,
            );
        }
        if self.tile_of(key).is_some() {
            return match list_key {
                ListKey::Left | ListKey::Up => self.step_tile(-1),
                ListKey::Right | ListKey::Down => self.step_tile(1),
                ListKey::Backspace => {
                    self.up();
                    Handled::Focus(self.body_key())
                }
                ListKey::Delete => self.deleted(mods),
                _ => Handled::No,
            };
        }
        // A crumb, a button or any other node: Delete is not the page's.
        Handled::No
    }

    /// Delete on a list or the map: the trash, or with Shift the dialog of
    /// the permanent deletion.
    fn deleted(&mut self, mods: KeyMods) -> Handled {
        if mods.shift {
            Handled::of(self.request_delete())
        } else {
            Handled::of(self.request_trash())
        }
    }

    /// The map's cursor one tile on (`step` 1) or back (-1); the keyboard
    /// follows it, since the map's Tab stop is the cursor's tile.
    fn step_tile(&mut self, step: isize) -> Handled {
        let tiles = self.tile_ids();
        if tiles.is_empty() {
            return Handled::No;
        }
        let at = self
            .current
            .and_then(|current| tiles.iter().position(|&ids| ids == current));
        let last = tiles.len() - 1;
        let next = match at {
            None if step < 0 => last,
            None => 0,
            Some(at) => at.saturating_add_signed(step).min(last),
        };
        let Some(&ids) = tiles.get(next) else {
            return Handled::No;
        };
        self.choose_tile(ids);
        Handled::Focus(analysis::tile_key(ids))
    }

    /// The ids of the map's tiles that take the keyboard, in order.
    fn tile_ids(&self) -> Vec<Ids> {
        analysis::tile_ids(&self.analysed.rects)
            .into_iter()
            .filter(|ids| *ids != Ids::Remainder)
            .collect()
    }

    /// A click (`double` for the second of a double click) or an activation
    /// of anything but a list.
    fn pressed(&mut self, key: Key, double: bool) -> Handled {
        self.start_failed = false;
        if key == crumb_root_key() {
            self.enter_crumb(None);
            return Handled::Focus(self.body_key());
        }
        if let Some(index) = self.crumb_index(key) {
            self.enter_crumb(Some(index));
            return Handled::Focus(self.body_key());
        }
        let analysed = self.mode == Mode::Analysed;
        let handled = if key == duplicates_filter_key() {
            analysed && {
                self.set_filters(!self.show_duplicates, self.show_empty);
                true
            }
        } else if key == empty_filter_key() {
            analysed && {
                self.set_filters(self.show_duplicates, !self.show_empty);
                true
            }
        } else if key == scan_key() {
            let can = matches!(self.mode, Mode::Browsing | Mode::Analysed);
            if can {
                self.scan_here();
                return Handled::Focus(self.body_key());
            }
            false
        } else if key == open_key() {
            self.open_selected()
        } else if key == trash_key() {
            self.request_trash()
        } else if key == delete_key() {
            self.request_delete()
        } else if key == cancel_action_key() {
            self.cancel_action()
        } else if key == details_key() {
            analysed && {
                self.details_shown = !self.details_shown;
                true
            }
        } else if key == refresh_key() {
            self.refresh();
            true
        } else if key == cancel_scan_key() {
            self.cancel();
            return Handled::Focus(self.body_key());
        } else if self.check_group(key).is_some() {
            self.confirm_duplicates()
        } else if let Some(group) = self.all_but_one_group(key) {
            self.select_all_but_one(group)
        } else {
            return self.row_pressed(key, double);
        };
        Handled::of(handled)
    }

    /// A click on a row or a tile: the cursor goes there, and a double click
    /// enters it (a member of a duplicate set is marked instead).
    fn row_pressed(&mut self, key: Key, double: bool) -> Handled {
        if let Some(at) = self.location_row_of(key) {
            // A location enters on one click, as the preview's.
            self.location_list.set_cursor(Some(at));
            let entered = self.enter(at);
            return self.moved(entered);
        }
        if let Some(at) = self.folder_row_of(key) {
            self.folder_list.set_cursor(Some(at));
            if double {
                let entered = self.enter(at);
                return self.moved(entered);
            }
            return Handled::Focus(folder_key());
        }
        if let Some(ids) = self.usage_row_of(key) {
            let Some(at) = (0..self.row_count()).find(|&at| self.row_ids(at) == Some(ids)) else {
                return Handled::No;
            };
            self.choose_row(at);
            if double {
                let entered = self.enter_row(at);
                return self.moved(entered);
            }
            return Handled::Focus(usage_key());
        }
        if let Some(ids) = self.tile_of(key) {
            if ids == Ids::Remainder {
                return Handled::No;
            }
            self.choose_tile(ids);
            if let (true, Ids::Node(id)) = (double, ids) {
                let entered = self.enter_id(id);
                return self.moved(entered);
            }
            return Handled::Focus(key);
        }
        if let Some(at) = self.duplicate_row_of(key) {
            self.duplicate_list.set_cursor(Some(at));
            if double {
                if let Some(DupRow::Member { id, .. }) = self.duplicate_rows().get(at) {
                    let id = *id;
                    self.toggle_mark(id);
                }
            }
            return Handled::Focus(duplicates_key());
        }
        Handled::No
    }

    /// Enter or Space on a duplicate row: a copy is marked or unmarked; a
    /// verified set marks all its copies but one; an unchecked one starts the
    /// content check.
    fn activate_duplicate(&mut self, at: usize) -> bool {
        match self.duplicate_rows().get(at).cloned() {
            Some(DupRow::Member { id, .. }) => self.toggle_mark(id),
            Some(DupRow::Header {
                group,
                verified,
                unreadable,
                ..
            }) => {
                if verified && !unreadable {
                    self.select_all_but_one(group)
                } else if !self.busy() {
                    self.confirm_duplicates()
                } else {
                    false
                }
            }
            None => false,
        }
    }

    /// The duplicate list's rows: each set's header, then its copies.
    pub fn duplicate_rows(&self) -> Vec<DupRow> {
        analysis::duplicate_rows(&self.analysed)
    }

    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        let key = self.body_key();
        let list = match self.mode {
            Mode::Locations => &mut self.location_list,
            Mode::Browsing => &mut self.folder_list,
            Mode::Analysed if self.show_duplicates => &mut self.duplicate_list,
            Mode::Analysed => &mut self.usage_list,
            Mode::Scanning => return,
        };
        list.scroll_mut().follow(key, cx);
    }
}

/// A scan's progress before its first report.
fn empty_progress() -> Progress {
    Progress {
        files: 0,
        bytes: 0,
        current: PathBuf::new(),
    }
}

// ── Keys ────────────────────────────────────────────────────────────────────

pub fn locations_key() -> Key {
    Key::named("hematita-storage-locations")
}

pub fn folder_key() -> Key {
    Key::named("hematita-storage-folder")
}

pub fn usage_key() -> Key {
    Key::named("hematita-storage-usage")
}

pub fn duplicates_key() -> Key {
    Key::named("hematita-storage-duplicates")
}

pub fn map_key() -> Key {
    Key::named("hematita-storage-map")
}

pub fn crumb_root_key() -> Key {
    Key::named("hematita-storage-crumb-root")
}

pub fn crumb_key(index: usize) -> Key {
    Key::indexed("hematita-storage-crumb", index as u64)
}

pub fn duplicates_filter_key() -> Key {
    Key::named("hematita-storage-filter-duplicates")
}

pub fn empty_filter_key() -> Key {
    Key::named("hematita-storage-filter-empty")
}

pub fn scan_key() -> Key {
    Key::named("hematita-storage-scan")
}

pub fn open_key() -> Key {
    Key::named("hematita-storage-open")
}

pub fn trash_key() -> Key {
    Key::named("hematita-storage-trash")
}

pub fn delete_key() -> Key {
    Key::named("hematita-storage-delete")
}

pub fn cancel_action_key() -> Key {
    Key::named("hematita-storage-cancel-action")
}

pub fn details_key() -> Key {
    Key::named("hematita-storage-details")
}

pub fn refresh_key() -> Key {
    Key::named("hematita-storage-refresh")
}

pub fn cancel_scan_key() -> Key {
    Key::named("hematita-storage-cancel-scan")
}

/// The prefix of the dialog's keys.
const DIALOG: &str = "hematita-storage";

pub fn confirm_key() -> Key {
    celestina_app_pieces::confirm_key(DIALOG)
}

pub fn cancel_key() -> Key {
    celestina_app_pieces::cancel_key(DIALOG)
}

/// The right-click area over the analysed list.
pub fn usage_menu_key() -> Key {
    Key::named("hematita-storage-usage-menu")
}

/// The row heights of the page's lists.
#[derive(Clone, Copy, Debug)]
struct RowHeights {
    location: f32,
    /// A folder entry or a usage row.
    window: f32,
    duplicate: f32,
}

impl Default for RowHeights {
    /// Normal density's, before the first frame says the theme's.
    fn default() -> RowHeights {
        RowHeights {
            location: 52.0,
            window: 40.0,
            duplicate: 40.0,
        }
    }
}

/// What an item of a context menu does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MenuAct {
    Enter(usize),
    Mark(NodeId),
    Open,
    Trash,
    Delete,
}

impl SectionView for Storage {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        Storage::view(self, cx)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) -> bool {
        if let Some(area) = marks::right_press(&ev) {
            let Some(items) = self.context(area) else {
                return false;
            };
            cx.focus(self.body_key());
            cx.open_menu_at_pointer(area, items);
            return true;
        }
        match self.handle_event(&ev, Instant::now()) {
            Handled::No => false,
            Handled::Yes => true,
            Handled::Focus(key) => {
                cx.focus(key);
                true
            }
        }
    }

    fn message(&mut self, msg: SectionMessage, cx: &mut AppCx<'_>) {
        if let SectionMessage::Storage(msg) = msg {
            let before = self.mode;
            if self.apply(msg) && self.mode != before {
                cx.focus(self.body_key());
            }
        }
    }

    fn shown(&mut self) {
        // The mounts are read again when the page is shown on the locations,
        // so a disk plugged in since is there; a folder being browsed,
        // scanned or analysed is left as it was.
        if self.mode == Mode::Locations {
            self.open();
        }
    }

    fn open_folder(&mut self, path: PathBuf) -> bool {
        self.open_path(path)
    }

    fn focus_key(&self) -> Option<Key> {
        Some(self.body_key())
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        Storage::tick(self, cx);
    }

    fn menu_picked(&mut self, _anchor: Key, index: usize, cx: &mut AppCx<'_>) -> bool {
        let before = self.current;
        let done = self.pick(index);
        // Entering a folder leaves the keyboard on the zone's list.
        if done && before != self.current {
            cx.focus(self.body_key());
        }
        done
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        self.dialog_view(cx)
    }

    fn modal_dismissed(&mut self, _cx: &mut AppCx<'_>) -> bool {
        self.cancel_dialog()
    }
}
