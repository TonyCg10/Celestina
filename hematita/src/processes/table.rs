//! The table Procesos and Aplicaciones share (the Qt build's `ProcessTable.qml`):
//! a bar with the search and the two signals, the column titles over a virtual
//! list, and the confirm dialog. Flat it lists every process; grouped it puts
//! each application's row above its processes and folds them.
//!
//! The selection is a PID and the cursor a place in the list: after every
//! refresh the cursor goes back to the row of the selected PID, so a list that
//! re-sorts under the person's hand keeps what they picked. A signal is sent
//! only after [`Table`] checked, at the moment of the answer and not when the
//! dialog opened, that the listing still shows the process the dialog named
//! (same start time and owner) and that the engine's gate lets it through.

use std::{
    cell::Cell,
    collections::{hash_map::DefaultHasher, HashSet},
    hash::{Hash, Hasher},
    sync::Arc,
    time::{Duration, Instant},
};

use celestina_app::{
    controls::{text_field, tool_button, Label},
    list::{list, ListOutcome, ListState, Rows},
    table, AppCx, FieldId, Key, MenuItem, TickCx, UiEvent, View, ViewCx,
};
use celestina_app_pieces::{self as pieces, Confirm};
use celestina_paint::{IconKey, Role, TextStyle, Theme, Weight};
use celestina_tokens::generated::{icon, opacity, size};
use celestina_ui::{view, ListKey, Plate, ViewKind};
use hematita_core::process_view::{self, Group, ProcessRow, SortField};
use hematita_engine::{
    sampler::{ProcessSnapshot, Section, Snapshot},
    signal::{Refusal, Signal, SignalOutcome},
};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto};

use crate::{
    actions::{Actions, Target},
    app::Message,
    copy, marks,
    section::{SectionMessage, SectionView},
    worker::Workers,
};

/// How long a typed word waits for the next key before it filters (the Qt
/// build's debounce).
pub const DEBOUNCE: Duration = Duration::from_millis(150);

/// A process row's height and an application row's (the design's §5.2).
const PROCESS_ROW: f32 = size::CONTROL_HEIGHT_SM;
const GROUP_ROW: f32 = size::CONTROL_HEIGHT_XL;
/// The title row over the list.
const HEADER_HEIGHT: f32 = size::CONTROL_HEIGHT_SM;
/// The line under the bar says what the table has to say; its room is
/// reserved so the list does not jump when it appears. Token candidate.
const NOTE_HEIGHT: f32 = 20.0;
/// Under this width the read and write columns go (the Qt table's 760).
/// Token candidate.
const RATES_FROM_WIDTH: f32 = 760.0;
/// The fixed columns (the Qt table's): user, PID, CPU, memory, read, write.
const COLUMN_WIDTHS: [f32; 7] = [0.0, 90.0, 80.0, 80.0, 110.0, 110.0, 110.0];
/// The name column never gets narrower than this.
const NAME_FLOOR: f32 = 160.0;
/// The window's height before the first frame says its own.
const FIRST_VIEWPORT: f32 = 400.0;

const FIELDS: [SortField; 7] = [
    SortField::Name,
    SortField::User,
    SortField::Pid,
    SortField::Cpu,
    SortField::Memory,
    SortField::Read,
    SortField::Write,
];

/// Whether a column's first click sorts ascending (text and identifiers
/// read from the top; rates and sizes are asked largest first).
fn starts_ascending(field: SortField) -> bool {
    matches!(field, SortField::Name | SortField::Pid | SortField::User)
}

/// Which of the two pages a table is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layout {
    Flat,
    Grouped,
}

/// The key families of one page: two pages never share a key, so the
/// pending frame of one never lights up the other.
struct Names {
    list: &'static str,
    row: &'static str,
    cell: &'static str,
    header: &'static str,
    search: &'static str,
    terminate: &'static str,
    kill: &'static str,
    page: &'static str,
}

const PROCESS_NAMES: Names = Names {
    list: "hematita-processes-list",
    row: "hematita-processes-row",
    cell: "hematita-processes-cell",
    header: "hematita-processes-header",
    search: "hematita-processes-search",
    terminate: "hematita-processes-terminate",
    kill: "hematita-processes-kill",
    page: "hematita-processes-page",
};

const APPLICATION_NAMES: Names = Names {
    list: "hematita-applications-list",
    row: "hematita-applications-row",
    cell: "hematita-applications-cell",
    header: "hematita-applications-header",
    search: "hematita-applications-search",
    terminate: "hematita-applications-terminate",
    kill: "hematita-applications-kill",
    page: "hematita-applications-page",
};

/// The prefix of the dialog's keys (one dialog at a time, in its own tree).
const DIALOG: &str = "hematita-signal";

pub fn confirm_key() -> Key {
    pieces::confirm_key(DIALOG)
}

pub fn cancel_key() -> Key {
    pieces::cancel_key(DIALOG)
}

/// What a worker sends back after a signal.
#[derive(Debug)]
pub enum Msg {
    Sent(Sent),
}

/// A signal's result: whose, which, and how it went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sent {
    pub pid: u32,
    pub signal: Signal,
    pub outcome: SignalOutcome,
}

/// A signal on its way to a worker: what the gate let through, and the door.
pub struct Job {
    actions: Actions,
    target: Target,
    signal: Signal,
}

impl Job {
    /// Sends the signal. Blocks on a foreign process (`pkexec`): a worker's.
    pub fn run(self) -> Sent {
        Sent {
            pid: self.target.pid(),
            signal: self.signal,
            outcome: self.actions.send(self.target, self.signal),
        }
    }
}

/// The question the confirm dialog asks, about the process as the listing
/// showed it when the dialog opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dialog {
    pub pid: u32,
    pub start_ticks: u64,
    pub uid: u32,
    pub name: String,
    pub user: String,
    pub foreign: bool,
    pub signal: Signal,
}

/// The sentence under the bar about the last signal.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Answer {
    pid: u32,
    text: String,
    error: bool,
}

/// What the cursor stands on, by identity.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Cursor {
    Process(u32),
    Group(String),
}

/// What the table made of an event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handled {
    /// Not the table's.
    No,
    /// The table's: redraw.
    Yes,
    /// The table's, and the list takes the keyboard focus (a click on a row).
    Focus,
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

/// A row of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Entry {
    Group(usize),
    Process(usize),
}

/// Which columns show and how wide, for a table `width` wide.
struct Columns {
    shown: [bool; 7],
    widths: [f32; 7],
}

impl Columns {
    fn of(theme: &Theme, width: f32) -> Columns {
        let rates = width >= RATES_FROM_WIDTH;
        let shown = [true, true, true, true, true, rates, rates];
        let inner = width - 2.0 * theme.metrics.plate_padding;
        let kept: Vec<usize> = (0..shown.len()).filter(|&at| shown[at]).collect();
        let columns: Vec<table::Column> = kept
            .iter()
            .map(|&at| table::Column {
                id: at as u64,
                title: "",
                width: if at == 0 {
                    table::Width::Flex(NAME_FLOOR)
                } else {
                    table::Width::Fixed(COLUMN_WIDTHS[at])
                },
                align: table::Align::Start,
                sortable: true,
            })
            .collect();
        let mut widths = COLUMN_WIDTHS;
        for (at, width) in kept.iter().zip(table::widths(&columns, inner)) {
            widths[*at] = width;
        }
        Columns { shown, widths }
    }
}

/// The page's room: what the frame leaves beside the side list, from the
/// title's line, under the title band and inside the window margin.
pub fn page_area(theme: &Theme, window: (f32, f32)) -> (f32, f32) {
    let margin = theme.metrics.window_margin;
    let width = window.0 - celestina_app::page::content_start(theme, window.0) - margin;
    let height = window.1 - theme.metrics.title_band - margin;
    (width.max(0.0), height.max(0.0))
}

/// The list's viewport in a page `height` tall: the page less the bar, the
/// note, the two gaps, the card's inset, the titles and their rule.
fn list_viewport(theme: &Theme, height: f32) -> f32 {
    (height
        - bar_height(theme)
        - NOTE_HEIGHT
        - 2.0 * theme.spacing.sm
        - 2.0 * theme.metrics.plate_padding
        - HEADER_HEIGHT
        - 1.0)
        .max(0.0)
}

/// The height of a page's bar: the tool controls' height.
pub(crate) fn bar_height(theme: &Theme) -> f32 {
    theme.control.capsule_height
}

/// The table of one page.
pub struct Table {
    layout: Layout,
    names: &'static Names,
    field: FieldId,
    actions: Actions,
    workers: Workers,
    /// The newest snapshot that carried a readable process list.
    listing: Option<Arc<Snapshot>>,
    /// Why the list could not be read, while it could not.
    unreadable: Option<String>,
    rows: Vec<ProcessRow>,
    /// Per row: when it started, which with the PID is its identity.
    starts: Vec<u64>,
    /// The text in the search field, and the word that filters.
    search: String,
    applied: String,
    debounce: Option<Instant>,
    sort: SortField,
    ascending: bool,
    order: Vec<usize>,
    groups: Vec<Group>,
    /// Application ids the person opened: absent means folded.
    expanded: HashSet<String>,
    entries: Vec<Entry>,
    /// Prefix sums of the entries' heights (grouped).
    tops: Vec<f32>,
    list: ListState,
    cursor: Option<Cursor>,
    selected: Option<u32>,
    dialog: Option<Dialog>,
    answer: Option<Answer>,
    /// The list's height in the last frame, for the keys.
    viewport: Cell<f32>,
}

impl Table {
    /// The flat table of Procesos.
    pub fn processes(actions: Actions, workers: Workers) -> Table {
        Table::new(Layout::Flat, actions, workers)
    }

    /// The grouped table of Aplicaciones.
    pub fn applications(actions: Actions, workers: Workers) -> Table {
        Table::new(Layout::Grouped, actions, workers)
    }

    fn new(layout: Layout, actions: Actions, workers: Workers) -> Table {
        let (names, field) = match layout {
            Layout::Flat => (&PROCESS_NAMES, FieldId(0x6001)),
            Layout::Grouped => (&APPLICATION_NAMES, FieldId(0x6002)),
        };
        Table {
            layout,
            names,
            field,
            actions,
            workers,
            listing: None,
            unreadable: None,
            rows: Vec::new(),
            starts: Vec::new(),
            search: String::new(),
            applied: String::new(),
            debounce: None,
            sort: SortField::Cpu,
            ascending: false,
            order: Vec::new(),
            groups: Vec::new(),
            expanded: HashSet::new(),
            entries: Vec::new(),
            tops: vec![0.0],
            list: ListState::new(),
            cursor: None,
            selected: None,
            dialog: None,
            answer: None,
            viewport: Cell::new(FIRST_VIEWPORT),
        }
    }

    // ── What the table holds ───────────────────────────────────────────────

    fn processes_of(&self) -> Option<&ProcessSnapshot> {
        match self.listing.as_deref()?.processes.as_ref()? {
            Section::Available(listing) => Some(listing),
            Section::Unavailable(_) => None,
        }
    }

    /// The PID the actions apply to.
    pub fn selected(&self) -> Option<u32> {
        self.selected
    }

    /// The row the cursor stands on, by PID (`None` on an application row).
    pub fn cursor_pid(&self) -> Option<u32> {
        match self.cursor {
            Some(Cursor::Process(pid)) => Some(pid),
            _ => None,
        }
    }

    /// The dialog standing open, if any.
    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    /// How many rows the list has.
    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    /// How many processes the filter keeps, and how many there are.
    pub fn counts(&self) -> (usize, usize) {
        (self.order.len(), self.rows.len())
    }

    /// The PIDs of the processes shown, in the list's order (folded ones
    /// left out).
    pub fn shown_pids(&self) -> Vec<u32> {
        self.entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Process(index) => self.rows.get(*index).map(|row| row.pid),
                Entry::Group(_) => None,
            })
            .collect()
    }

    /// The ids of the applications, in the list's order.
    pub fn group_ids(&self) -> Vec<&str> {
        self.groups.iter().map(|group| group.id.as_str()).collect()
    }

    /// Whether the application `id` is open.
    pub fn is_open(&self, id: &str) -> bool {
        self.expanded.contains(id)
    }

    /// The sentence under the bar, and whether it is a failure.
    pub fn note(&self) -> Option<(String, bool)> {
        if let Some(reason) = &self.unreadable {
            return Some((copy::unreadable_list(reason), true));
        }
        let row = self.selected.and_then(|pid| self.row_of(pid));
        if let (Some(answer), Some(row)) = (&self.answer, row) {
            if answer.pid == row.pid {
                return Some((answer.text.clone(), answer.error));
            }
        }
        if let Some(row) = row {
            if !row.actionable {
                return Some((copy::foreign_note(row.pid, &self.user_of(row.uid)), false));
            }
        }
        self.answer
            .as_ref()
            .map(|answer| (answer.text.clone(), answer.error))
    }

    fn row_of(&self, pid: u32) -> Option<&ProcessRow> {
        self.rows.iter().find(|row| row.pid == pid)
    }

    fn user_of(&self, uid: u32) -> String {
        self.processes_of()
            .and_then(|listing| listing.users.get(&uid).cloned())
            .unwrap_or_else(|| uid.to_string())
    }

    // ── Snapshots, filter, sort, fold ───────────────────────────────────

    /// Takes the sampler's newest snapshot when it carries a process list;
    /// true when the table changed. Most ticks carry none: the table keeps
    /// the last one.
    pub fn snapshot(&mut self, snapshot: &Arc<Snapshot>) -> bool {
        match &snapshot.processes {
            None => false,
            Some(Section::Unavailable(reason)) => {
                self.unreadable = Some(reason.path.clone());
                true
            }
            Some(Section::Available(listing)) => {
                self.unreadable = None;
                self.rows = listing
                    .readings
                    .iter()
                    .map(|reading| ProcessRow {
                        pid: reading.pid,
                        name: reading.name.clone(),
                        uid: reading.uid,
                        cpu_percent: reading.cpu_percent.unwrap_or(0.0),
                        memory_kib: reading.memory_kib,
                        // A negative rate is "cannot be read".
                        read_rate: reading.io_rate.map_or(-1.0, |rate| rate[0]),
                        write_rate: reading.io_rate.map_or(-1.0, |rate| rate[1]),
                        application: reading.application.clone(),
                        actionable: reading.uid == listing.own_uid,
                    })
                    .collect();
                self.starts = listing
                    .readings
                    .iter()
                    .map(|reading| reading.start_ticks)
                    .collect();
                self.listing = Some(Arc::clone(snapshot));
                self.reproject();
                true
            }
        }
    }

    /// Filters, sorts, groups and lays the rows out again, then puts the
    /// cursor back on what it stood on. The scroll offset stays: a refresh
    /// does not take the person's place.
    fn reproject(&mut self) {
        self.order = process_view::project(&self.rows, &self.applied, self.sort, self.ascending);
        self.entries.clear();
        match self.layout {
            Layout::Flat => {
                self.groups.clear();
                self.entries
                    .extend(self.order.iter().map(|&index| Entry::Process(index)));
            }
            Layout::Grouped => {
                self.groups = process_view::group(&self.rows, &self.order);
                // An application that left the table takes its fold with it.
                let present: HashSet<&str> =
                    self.groups.iter().map(|group| group.id.as_str()).collect();
                self.expanded.retain(|id| present.contains(id.as_str()));
                for (at, group) in self.groups.iter().enumerate() {
                    self.entries.push(Entry::Group(at));
                    if self.expanded.contains(&group.id) {
                        self.entries.extend(
                            group
                                .member_indices
                                .iter()
                                .map(|&index| Entry::Process(index)),
                        );
                    }
                }
            }
        }
        self.tops = Rows::tops(self.entries.iter().map(|entry| match entry {
            Entry::Group(_) => GROUP_ROW,
            Entry::Process(_) => PROCESS_ROW,
        }));
        self.anchor();
    }

    /// The entry showing what the cursor stood on, or none.
    fn entry_of(&self, cursor: &Cursor) -> Option<usize> {
        self.entries.iter().position(|entry| match (entry, cursor) {
            (Entry::Process(index), Cursor::Process(pid)) => {
                self.rows.get(*index).is_some_and(|row| row.pid == *pid)
            }
            (Entry::Group(at), Cursor::Group(id)) => {
                self.groups.get(*at).is_some_and(|group| group.id == *id)
            }
            _ => false,
        })
    }

    fn anchor(&mut self) {
        let at = self
            .cursor
            .as_ref()
            .and_then(|cursor| self.entry_of(cursor));
        if at.is_none() {
            self.cursor = None;
        }
        self.list.set_cursor(at);
        // A selection whose row left the table is let go.
        if self
            .selected
            .is_some_and(|pid| !self.shown_rows().any(|row| row.pid == pid))
        {
            self.selected = None;
        }
    }

    fn shown_rows(&self) -> impl Iterator<Item = &ProcessRow> {
        self.order.iter().filter_map(|&index| self.rows.get(index))
    }

    /// The word in the search field changed at `now`: it filters once
    /// [`DEBOUNCE`] passes without another key.
    pub fn typed(&mut self, text: &str, now: Instant) {
        self.search = text.to_owned();
        self.debounce = Some(now + DEBOUNCE);
    }

    /// Return in the search field: the word filters at once.
    fn apply_now(&mut self) -> bool {
        self.debounce = None;
        if self.applied == self.search {
            return false;
        }
        self.applied = self.search.clone();
        self.reproject();
        true
    }

    /// Time passes: a typed word whose wait is over filters. True when the
    /// list changed.
    pub fn settle(&mut self, now: Instant) -> bool {
        match self.debounce {
            Some(at) if now >= at => self.apply_now(),
            _ => false,
        }
    }

    /// A click on a column title: sorts by it, or reverses the order when it
    /// already does.
    pub fn sort_by(&mut self, field: SortField) {
        if self.sort == field {
            self.ascending = !self.ascending;
        } else {
            self.sort = field;
            self.ascending = starts_ascending(field);
        }
        self.reproject();
    }

    /// The column sorted by, and whether ascending.
    pub fn sorted_by(&self) -> (SortField, bool) {
        (self.sort, self.ascending)
    }

    /// Opens (`Some(true)`), closes (`Some(false)`) or toggles (`None`) the
    /// application under the cursor. True when the cursor is on one, so the
    /// key is the table's even when nothing changed.
    pub fn fold_current(&mut self, open: Option<bool>) -> bool {
        let Some(Cursor::Group(id)) = self.cursor.clone() else {
            return false;
        };
        let now = self.expanded.contains(&id);
        let want = open.unwrap_or(!now);
        if want != now {
            if want {
                self.expanded.insert(id);
            } else {
                self.expanded.remove(&id);
            }
            self.reproject();
        }
        true
    }

    fn select(&mut self, pid: u32) {
        if self.selected != Some(pid) {
            self.answer = None;
        }
        self.selected = Some(pid);
    }

    /// The cursor goes to entry `at`; a process row is selected with it, an
    /// application row selects nothing and clears nothing.
    fn land(&mut self, at: usize) {
        self.list.set_cursor(Some(at));
        match self.entries.get(at).copied() {
            Some(Entry::Process(index)) => {
                if let Some(pid) = self.rows.get(index).map(|row| row.pid) {
                    self.cursor = Some(Cursor::Process(pid));
                    self.select(pid);
                }
            }
            Some(Entry::Group(at)) => {
                self.cursor = self
                    .groups
                    .get(at)
                    .map(|group| Cursor::Group(group.id.clone()));
            }
            None => {}
        }
    }

    // ── Signals ────────────────────────────────────────────────────────

    /// Opens the dialog for `signal` on the selected process, as the listing
    /// shows it now. Nothing is sent.
    pub fn ask(&mut self, signal: Signal) -> bool {
        let Some(pid) = self.selected else {
            return false;
        };
        let Some(at) = self.rows.iter().position(|row| row.pid == pid) else {
            return false;
        };
        let (Some(row), Some(start_ticks)) = (self.rows.get(at), self.starts.get(at)) else {
            return false;
        };
        self.dialog = Some(Dialog {
            pid,
            start_ticks: *start_ticks,
            uid: row.uid,
            name: row.name.clone(),
            user: self.user_of(row.uid),
            foreign: !row.actionable,
            signal,
        });
        true
    }

    /// Closes the dialog and sends nothing.
    pub fn cancel(&mut self) -> bool {
        self.dialog.take().is_some()
    }

    /// The answer to the dialog: closes it, and checks now, not as it opened,
    /// that the process is still the one it named: the listing must still
    /// show its PID with the same start time and owner, and the engine's
    /// gate (which reads `/proc` again) must let it through. A job comes back
    /// only then; otherwise the line under the bar says why, and nothing is
    /// signalled.
    pub fn confirm(&mut self) -> Option<Job> {
        let dialog = self.dialog.take()?;
        let verb = verb_of(dialog.signal);
        let refuse = |table: &mut Table, text: String| {
            table.answer = Some(Answer {
                pid: dialog.pid,
                text,
                error: true,
            });
        };
        let Some(listing) = self.processes_of() else {
            refuse(self, copy::signal_refused(verb, dialog.pid));
            return None;
        };
        let same = listing.readings.iter().any(|reading| {
            reading.pid == dialog.pid
                && reading.start_ticks == dialog.start_ticks
                && reading.uid == dialog.uid
        });
        if !same {
            refuse(self, copy::signal_not_the_same(verb, dialog.pid));
            return None;
        }
        let Ok(pid) = i32::try_from(dialog.pid) else {
            refuse(self, copy::signal_refused(verb, dialog.pid));
            return None;
        };
        match self.actions.gate(listing, pid) {
            Ok(target) => {
                if target.is_foreign() {
                    self.answer = Some(Answer {
                        pid: dialog.pid,
                        text: copy::signal_waiting(verb),
                        error: false,
                    });
                }
                Some(Job {
                    actions: self.actions.clone(),
                    target,
                    signal: dialog.signal,
                })
            }
            Err(Refusal::NotTheSameProcess) => {
                refuse(self, copy::signal_not_the_same(verb, dialog.pid));
                None
            }
            Err(Refusal::NotAllowed) => {
                refuse(self, copy::signal_refused(verb, dialog.pid));
                None
            }
        }
    }

    /// A worker's answer about a signal.
    pub fn sent(&mut self, sent: Sent) {
        let verb = verb_of(sent.signal);
        let (text, error) = match sent.outcome {
            SignalOutcome::Done => (copy::signal_done(verb, sent.pid), false),
            SignalOutcome::NoAgent => (copy::signal_no_agent(verb), true),
            SignalOutcome::Denied => (copy::signal_denied(verb), true),
            SignalOutcome::Refused => (copy::signal_refused(verb, sent.pid), true),
            SignalOutcome::Failed => (copy::signal_failed(verb, sent.pid), true),
        };
        self.answer = Some(Answer {
            pid: sent.pid,
            text,
            error,
        });
    }

    /// Hands `job` to a worker thread.
    fn start(&mut self, job: Job) {
        let wrap: fn(Sent) -> Message = match self.layout {
            Layout::Flat => |sent| Message::Section(SectionMessage::Processes(Msg::Sent(sent))),
            Layout::Grouped => {
                |sent| Message::Section(SectionMessage::Applications(Msg::Sent(sent)))
            }
        };
        let (pid, signal) = (job.target.pid(), job.signal);
        let started = self.workers.spawn(move || job.run(), wrap);
        if !matches!(started, Ok(true)) {
            self.sent(Sent {
                pid,
                signal,
                outcome: SignalOutcome::Failed,
            });
        }
    }

    // ── Events ──────────────────────────────────────────────────────────

    pub fn list_key(&self) -> Key {
        Key::named(self.names.list)
    }

    pub fn search_key(&self) -> Key {
        Key::named(self.names.search)
    }

    pub fn terminate_key(&self) -> Key {
        Key::named(self.names.terminate)
    }

    pub fn kill_key(&self) -> Key {
        Key::named(self.names.kill)
    }

    pub fn header_key(&self, column: usize) -> Key {
        Key::indexed(self.names.header, column as u64)
    }

    /// The key of the row showing the process `pid`.
    pub fn process_key(&self, pid: u32) -> Key {
        self.row_key(u64::from(pid))
    }

    /// The key of the row of the application `id`.
    pub fn group_key(&self, id: &str) -> Key {
        self.row_key(group_id(id))
    }

    fn row_key(&self, id: u64) -> Key {
        Key::indexed(self.names.row, id)
    }

    fn entry_key(&self, entry: Entry) -> Key {
        match entry {
            Entry::Process(index) => self.row_key(
                self.rows
                    .get(index)
                    .map_or(u64::MAX, |row| u64::from(row.pid)),
            ),
            Entry::Group(at) => self.row_key(
                self.groups
                    .get(at)
                    .map_or(u64::MAX - 1, |group| group_id(&group.id)),
            ),
        }
    }

    /// What the table does with an event. `text_of` reads a field's text (the
    /// window's `AppCx::field_text`).
    pub fn handle_event(
        &mut self,
        ev: &UiEvent,
        text_of: &dyn Fn(FieldId) -> Option<String>,
    ) -> Handled {
        match *ev {
            UiEvent::FieldChanged(id) if id == self.field => {
                self.typed(&text_of(id).unwrap_or_default(), Instant::now());
                Handled::Yes
            }
            UiEvent::Activate(key) if key == self.search_key() => {
                self.apply_now();
                Handled::Yes
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(key),
            UiEvent::Scroll(_, _, dy) => {
                self.list.scroll_mut().wheel(dy);
                Handled::Yes
            }
            UiEvent::Key(key, listkey, mods) if key == self.list_key() => {
                match listkey {
                    ListKey::Left | ListKey::Right => {
                        self.fold_current(Some(listkey == ListKey::Right));
                    }
                    _ => {
                        let viewport = self.viewport.get();
                        let rows = match self.layout {
                            Layout::Flat => Rows::Uniform {
                                count: self.entries.len(),
                                height: PROCESS_ROW,
                            },
                            Layout::Grouped => Rows::Varied(&self.tops),
                        };
                        if self.list.key(listkey, mods, rows, viewport) == ListOutcome::Moved {
                            if let Some(at) = self.list.cursor() {
                                self.land(at);
                            }
                        }
                    }
                }
                Handled::Yes
            }
            _ => Handled::No,
        }
    }

    /// A click or an activation on the node keyed `key`.
    fn pressed(&mut self, key: Key) -> Handled {
        if self.dialog.is_some() {
            if key == confirm_key() {
                if let Some(job) = self.confirm() {
                    self.start(job);
                }
                return Handled::Yes;
            }
            return if key == cancel_key() && self.cancel() {
                Handled::Yes
            } else {
                Handled::No
            };
        }
        if key == self.terminate_key() {
            return Handled::of(self.ask(Signal::Terminate));
        }
        if key == self.kill_key() {
            return Handled::of(self.ask(Signal::Kill));
        }
        if let Some(field) = (0..FIELDS.len())
            .find(|&i| self.header_key(i) == key)
            .and_then(|at| FIELDS.get(at))
        {
            self.sort_by(*field);
            return Handled::Yes;
        }
        if key == self.list_key() {
            // Enter or Space on the focused list: an application folds.
            return Handled::of(self.fold_current(None));
        }
        let at = self
            .entries
            .iter()
            .position(|entry| self.entry_key(*entry) == key);
        match at {
            Some(at) => {
                self.land(at);
                if matches!(self.entries.get(at), Some(Entry::Group(_))) {
                    self.fold_current(None);
                }
                Handled::Focus
            }
            None => Handled::No,
        }
    }

    /// Time passes (a frame): the debounce, the scroll's glide. True when
    /// another frame is due.
    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        let key = self.list_key();
        self.list.scroll_mut().follow(key, cx);
        if self.settle(cx.now()) || self.debounce.is_some() {
            cx.redraw();
        }
    }

    // ── Views ───────────────────────────────────────────────────────────

    /// The page for a window of `cx.size`.
    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        let (width, height) = page_area(theme, cx.size);
        let viewport = list_viewport(theme, height);
        self.viewport.set(viewport);
        let columns = Columns::of(theme, width);
        let selected = self.selected.is_some();

        let (shown, total) = self.counts();
        let count = view::text(
            Key::indexed(self.names.page, 1),
            &copy::process_count(shown, total),
            text_style(
                theme.type_scale.caption,
                Weight::Regular,
                true,
                Role::TextFaint,
            ),
        );
        let mut spacer = view::row(Key::indexed(self.names.page, 2)).grow();
        spacer.style.min_size.width = LengthPercentageAuto::length(0.0);
        let capsule = view::row(Key::indexed(self.names.page, 3))
            .gap(theme.spacing.sm)
            .children([
                tool_button(
                    Key::named(self.names.terminate),
                    "circle-stop",
                    Label::new(copy::labels::TERMINATE).off_because(copy::labels::PICK_PROCESS),
                    true,
                    selected,
                    cx,
                ),
                tool_button(
                    Key::named(self.names.kill),
                    "x",
                    Label::new(copy::labels::KILL).off_because(copy::labels::PICK_PROCESS),
                    true,
                    selected,
                    cx,
                ),
            ]);
        let mut bar = view::row(Key::indexed(self.names.page, 4))
            .height(bar_height(theme))
            .gap(theme.spacing.sm)
            .children([count, spacer, capsule]);
        bar.style.align_items = AlignItems::CENTER;

        let note = self.note_view(width, theme);
        let header = self.header_view(&columns, theme);
        let rule = view::col(Key::indexed(self.names.page, 5))
            .height(1.0)
            .fill(Role::Divider);
        let body = self.list_view(&columns, viewport, cx.lit(self.list_key()).focused, theme);
        let card = view::col(Key::indexed(self.names.page, 6))
            .fill(Role::Card)
            .glass_plate()
            .radius(cx.theme.radius_lg)
            .padding(theme.metrics.plate_padding)
            .children([header, rule, body]);
        view::col(Key::named(self.names.page))
            .size(width, height)
            .gap(theme.spacing.sm)
            .children([bar, note, card])
    }

    fn note_view(&self, width: f32, theme: &Theme) -> View {
        let (text, error) = self.note().unwrap_or_default();
        let role = if error { Role::Danger } else { Role::TextLo };
        let mut line = view::row(Key::indexed(self.names.page, 7)).height(NOTE_HEIGHT);
        line.style.align_items = AlignItems::CENTER;
        if !text.is_empty() {
            let words = view::text(
                Key::indexed(self.names.page, 8),
                &text,
                text_style(theme.type_scale.caption, Weight::Regular, false, role),
            );
            // The line may name a path: its end stays.
            line = line.child(words.elide_middle().max_width(width).min_width(0.0));
        }
        line
    }

    fn header_view(&self, columns: &Columns, theme: &Theme) -> View {
        let shown: Vec<(usize, f32)> = (0..FIELDS.len())
            .filter(|&at| columns.shown[at])
            .map(|at| (at, columns.widths[at]))
            .collect();
        let titles: Vec<table::Column> = shown
            .iter()
            .map(|&(at, width)| table::Column {
                id: at as u64,
                title: copy::COLUMN_TITLES.get(at).copied().unwrap_or_default(),
                width: table::Width::Fixed(width),
                align: if at >= 2 {
                    table::Align::End
                } else {
                    table::Align::Start
                },
                sortable: true,
            })
            .collect();
        let widths: Vec<f32> = shown.iter().map(|&(_, width)| width).collect();
        let sort = FIELDS
            .iter()
            .position(|field| *field == self.sort)
            .map(|at| table::Sort {
                column: at as u64,
                ascending: self.ascending,
            });
        table::head(
            table::HeadKeys {
                row: Key::indexed(self.names.page, 9),
                header: self.names.header,
                cell: self.names.cell,
            },
            &titles,
            &widths,
            sort,
            HEADER_HEIGHT,
            theme,
        )
    }

    /// The list in a window of `window` logical px, whose list has the
    /// keyboard focus when `focused`.
    pub fn body(&self, theme: &Theme, window: (f32, f32), focused: bool) -> View {
        let (width, height) = page_area(theme, window);
        let viewport = list_viewport(theme, height);
        self.viewport.set(viewport);
        self.list_view(&Columns::of(theme, width), viewport, focused, theme)
    }

    fn list_view(&self, columns: &Columns, viewport: f32, focused: bool, theme: &Theme) -> View {
        let rows = match self.layout {
            Layout::Flat => Rows::Uniform {
                count: self.entries.len(),
                height: PROCESS_ROW,
            },
            Layout::Grouped => Rows::Varied(&self.tops),
        };
        list(
            self.list_key(),
            &self.list,
            rows,
            viewport,
            |at| match self.entries.get(at).copied() {
                Some(Entry::Process(index)) => {
                    let row = self.process_row(index, columns, theme);
                    marks::menu_area(marks::menu_key(row.key), row)
                }
                Some(Entry::Group(group)) => {
                    let cursor = focused && self.list.cursor() == Some(at);
                    self.group_row(group, columns, cursor, theme)
                }
                None => view::row(Key::indexed(self.names.row, u64::MAX - 2)).height(PROCESS_ROW),
            },
        )
    }

    fn process_row(&self, index: usize, columns: &Columns, theme: &Theme) -> View {
        let Some(row) = self.rows.get(index) else {
            return view::row(Key::indexed(self.names.row, u64::MAX - 3)).height(PROCESS_ROW);
        };
        let id = u64::from(row.pid);
        let nested = self.layout == Layout::Grouped;
        let user = self.user_of(row.uid);
        let texts = [
            process_view::display_name(&row.name).to_owned(),
            user,
            row.pid.to_string(),
            percent_text(row.cpu_percent),
            size_text(row.memory_kib.saturating_mul(1024) as f64),
            rate_text(row.read_rate),
            rate_text(row.write_rate),
        ];
        let mut node = view::row(self.row_key(id))
            .height(PROCESS_ROW)
            .radius(theme.radius_md)
            .plate(Plate::Row)
            .interactive()
            .clip();
        node.style.align_items = AlignItems::CENTER;
        if nested {
            node.style.padding.left = taffy::LengthPercentage::length(theme.spacing.xxl);
        }
        if !row.actionable {
            node = node.opacity(opacity::MUTED_CONTENT);
        }
        for (at, text) in texts.iter().enumerate() {
            if !columns.shown[at] {
                continue;
            }
            let mut width = columns.widths[at];
            if nested && at == 0 {
                width = (width - theme.spacing.xxl).max(0.0);
            }
            let ink = if at == 0 { Role::TextHi } else { Role::TextLo };
            let style = text_style(theme.type_scale.body, Weight::Regular, true, ink);
            node = node.child(table::cell(
                theme,
                Key::indexed(self.names.cell, id * 8 + at as u64),
                Key::indexed(self.names.cell, 4_000_000_000 + id * 8 + at as u64),
                text,
                width,
                PROCESS_ROW,
                if at >= 2 {
                    table::Align::End
                } else {
                    table::Align::Start
                },
                style,
            ));
        }
        if self.selected == Some(row.pid) {
            node = marks::selected(node, theme);
        }
        node
    }

    fn group_row(&self, at: usize, columns: &Columns, cursor: bool, theme: &Theme) -> View {
        let Some(group) = self.groups.get(at) else {
            return view::row(Key::indexed(self.names.row, u64::MAX - 4)).height(GROUP_ROW);
        };
        let id = group_id(&group.id);
        let part = |n: u64| Key::indexed(self.names.cell, 6_000_000_000 + id % 1_000_000 * 8 + n);
        let application = self
            .processes_of()
            .and_then(|listing| listing.applications.get(&group.id));
        let name = application.map_or(group.id.as_str(), |known| known.name.as_str());
        let icon_key = application.and_then(|known| IconKey::desktop_icon(&known.icon));
        let open = self.expanded.contains(&group.id);
        let chevron = view::icon(
            part(0),
            if open {
                "chevron-down"
            } else {
                "chevron-right"
            },
            icon::SM,
        )
        .tint(Role::TextLo);
        let glyph = match icon_key {
            Some(key) => view::View::new(
                part(1),
                ViewKind::Icon {
                    key,
                    tint: None,
                    size: size::GLYPH_TILE,
                },
            )
            .size(size::GLYPH_TILE, size::GLYPH_TILE),
            None => view::icon(part(1), "app-window", size::GLYPH_TILE).tint(Role::TextLo),
        };
        // The lead spans the name, user and PID columns; CPU and memory sit
        // in their own columns, right-aligned as the process rows' cells, so
        // each total stands under its title.
        let lead_width: f32 = columns.widths[..3]
            .iter()
            .zip(columns.shown)
            .filter(|(_, s)| *s)
            .map(|(w, _)| w)
            .sum();
        let room =
            (lead_width - theme.spacing.sm - icon::SM - size::GLYPH_TILE - 3.0 * theme.spacing.md)
                .max(0.0);
        let title_style = text_style(
            theme.type_scale.row_title,
            Weight::Semibold,
            false,
            Role::TextHi,
        );
        let count_style = text_style(
            theme.type_scale.row_secondary,
            Weight::Regular,
            false,
            Role::TextLo,
        );
        let mut labels = view::col(Key::indexed(
            self.names.cell,
            6_000_000_000 + id % 1_000_000 * 8 + 2,
        ))
        .width(room)
        .clip();
        labels.style.justify_content = JustifyContent::CENTER;
        let labels = labels
            .child(view::text(part(3), name, title_style).elide())
            .child(view::text(
                part(4),
                &copy::application_processes(group.member_indices.len()),
                count_style,
            ));
        let mut lead = view::row(part(6))
            .width(lead_width)
            .height(GROUP_ROW)
            .gap(theme.spacing.md)
            .children([chevron, glyph, labels]);
        lead.style.align_items = AlignItems::CENTER;
        lead.style.padding.left = taffy::LengthPercentage::length(theme.spacing.sm);
        let total_style = text_style(theme.type_scale.body, Weight::Regular, true, Role::TextLo);
        let total = |n: u64, at: usize, text: String| {
            let mut cell = view::row(part(n))
                .size(columns.widths[at], GROUP_ROW)
                .clip();
            cell.style.align_items = AlignItems::CENTER;
            cell.style.justify_content = JustifyContent::FLEX_END;
            cell.style.padding.left = taffy::LengthPercentage::length(theme.spacing.sm);
            cell.style.padding.right = taffy::LengthPercentage::length(theme.spacing.sm);
            cell.child(view::text(
                Key::indexed(self.names.cell, 7_000_000_000 + id % 1_000_000 * 8 + n),
                &text,
                total_style,
            ))
        };
        let mut node = view::row(self.row_key(id))
            .height(GROUP_ROW)
            .radius(theme.radius_md)
            .plate(Plate::Row)
            .interactive()
            .clip()
            .child(lead)
            .child(total(5, 3, percent_text(group.cpu_percent)))
            .child(total(
                7,
                4,
                size_text(group.memory_kib.saturating_mul(1024) as f64),
            ));
        node.style.align_items = AlignItems::CENTER;
        if cursor {
            node = node.fill(Role::SurfaceHover);
        }
        node
    }

    /// The confirm dialog's content.
    pub fn dialog_view(&self, cx: &ViewCx<'_>) -> Option<View> {
        let dialog = self.dialog.as_ref()?;
        let owner = dialog.foreign.then_some(dialog.user.as_str());
        let name = process_view::display_name(&dialog.name);
        let (title, body, verb) = match dialog.signal {
            Signal::Terminate => (
                copy::terminate_title(name, dialog.pid),
                copy::terminate_body(owner),
                copy::TERMINATE,
            ),
            Signal::Kill => (
                copy::kill_title(name, dialog.pid),
                copy::kill_body(owner),
                copy::KILL,
            ),
        };
        let spec = Confirm {
            title: &title,
            body: Some(&body),
            verb,
            busy: false,
        };
        Some(pieces::confirm(DIALOG, spec, cx))
    }

    // ── Context menu ────────────────────────────────────────────────────

    /// A right press on the area keyed `area`: the cursor goes to its process
    /// and its actions come back. None for any other node.
    pub fn context(&mut self, area: Key) -> Option<Vec<MenuItem>> {
        if self.dialog.is_some() {
            return None;
        }
        let at = self.entries.iter().position(|entry| {
            matches!(entry, Entry::Process(_)) && marks::menu_key(self.entry_key(*entry)) == area
        })?;
        self.land(at);
        let item = |label: &str| MenuItem {
            label: label.to_owned(),
            ..MenuItem::default()
        };
        Some(vec![
            item(copy::labels::TERMINATE),
            item(copy::labels::KILL),
        ])
    }

    /// The item `index` of that menu: it asks, as the bar's buttons do.
    pub fn pick(&mut self, index: usize) -> bool {
        match index {
            0 => self.ask(Signal::Terminate),
            1 => self.ask(Signal::Kill),
            _ => false,
        }
    }
}

impl SectionView for Table {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        Table::view(self, cx)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) -> bool {
        if let Some(area) = marks::right_press(&ev) {
            let Some(items) = self.context(area) else {
                return false;
            };
            cx.focus(self.list_key());
            cx.open_menu_at_pointer(area, items);
            return true;
        }
        let handled = self.handle_event(&ev, &|id| cx.field_text(id).map(str::to_owned));
        if handled == Handled::Focus {
            cx.focus(self.list_key());
        }
        handled != Handled::No
    }

    fn message(&mut self, msg: SectionMessage, _cx: &mut AppCx<'_>) {
        if let SectionMessage::Processes(Msg::Sent(sent))
        | SectionMessage::Applications(Msg::Sent(sent)) = msg
        {
            self.sent(sent);
        }
    }

    fn snapshot(&mut self, snapshot: &Arc<Snapshot>) -> bool {
        Table::snapshot(self, snapshot)
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        Table::tick(self, cx);
    }

    fn search(&self, cx: &ViewCx<'_>) -> Option<View> {
        Some(text_field(
            self.search_key(),
            self.field,
            copy::SEARCH_PLACEHOLDER,
            None,
            true,
            cx,
        ))
    }

    fn search_field_key(&self) -> Option<Key> {
        Some(self.search_key())
    }

    fn clear_search(&mut self) -> Option<FieldId> {
        self.typed("", Instant::now());
        self.apply_now();
        Some(self.field)
    }

    fn menu_picked(&mut self, _anchor: Key, index: usize, _cx: &mut AppCx<'_>) -> bool {
        self.pick(index)
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        self.dialog_view(cx)
    }

    fn modal_dismissed(&mut self, _cx: &mut AppCx<'_>) -> bool {
        self.cancel()
    }
}

fn verb_of(signal: Signal) -> &'static str {
    match signal {
        Signal::Terminate => copy::TERMINATE,
        Signal::Kill => copy::KILL,
    }
}

fn group_id(id: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    id.hash(&mut hasher);
    hasher.finish() % 1_000_000_000_000
}

pub(crate) fn text_style(size: f32, weight: Weight, tabular: bool, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular,
        role,
    }
}

/// `7,8 GiB`, as the Qt build's `ByteUnits.size`.
pub fn size_text(bytes: f64) -> String {
    const KIB: f64 = 1024.0;
    let decimal = |value: f64, digits: usize| format!("{value:.digits$}").replace('.', ",");
    if bytes >= KIB * KIB * KIB * KIB {
        format!("{} TiB", decimal(bytes / (KIB * KIB * KIB * KIB), 1))
    } else if bytes >= KIB * KIB * KIB {
        format!("{} GiB", decimal(bytes / (KIB * KIB * KIB), 1))
    } else if bytes >= KIB * KIB {
        format!("{} MiB", decimal(bytes / (KIB * KIB), 1))
    } else if bytes >= KIB {
        format!("{} KiB", decimal(bytes / KIB, 0))
    } else {
        format!("{} B", bytes.round())
    }
}

/// A rate, or the dash for one that cannot be read.
pub fn rate_text(bytes_per_second: f64) -> String {
    if bytes_per_second < 0.0 {
        copy::UNREADABLE.to_owned()
    } else {
        format!("{}/s", size_text(bytes_per_second))
    }
}

fn percent_text(percent: f32) -> String {
    format!("{percent:.1} %").replace('.', ",")
}
