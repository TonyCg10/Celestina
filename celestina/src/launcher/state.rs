//! The launcher's pure state: the query, the rows it answers and the
//! selected one (design §5.5, Launcher).
//!
//! A query that starts with `/` lists the shell's switches
//! ([`super::commands::commands_for`]); any other query ranks the desktop
//! index with `celestina_shell::launcher_search` (words in any order, one
//! typo, aliases), and within equal scores the application used more comes
//! first ([`super::usage`]). An empty query, or one of only separators,
//! answers from the [`Tab`]: the recent applications, the whole index by
//! name, or one group. Every answer is a row: the view scrolls the list
//! ([`celestina_ui::scrolling`]) or lays it out as a grid.
//!
//! The default search also answers open windows and the switches by name
//! ([`super::search::windows`], [`super::search::actions`]), merged among
//! the applications by match tier. A command's letter and a space (`/p `)
//! enter a [`Mode`]: the rows are then that mode's alone, and the query is
//! what was typed after the command.
//!
//! The `Mod+K` selector is the same state over the bubbles [`Source`]: its
//! rows are Melibea's minimised windows ([`super::selector`]), and no query
//! is a command there.

use std::collections::HashMap;

use celestina_core::desktop_entry::{DesktopEntry, Locale};
use celestina_shell::calc;
use celestina_shell::launcher::{fold, score, Match};
use celestina_shell::launcher_search::{search, Prepared};
use celestina_ui::Field;

use super::commands::{commands_for, Switch};
use super::groups::{self, Group};
use super::search::{
    self,
    actions::{self, ActionHit},
    clip::{self, ClipHit},
    emoji::{self, EmojiHit},
    files::FileHit,
    web,
    windows::{self, WindowHit},
    Mode,
};
use super::selector;
use crate::{bubbles::Bubbles, clipboard::ClipboardState, copy, providers::niri::NiriModel};

/// What the launcher's sources read besides the desktop index, borrowed from
/// the app for one answer.
#[derive(Clone, Copy, Debug)]
pub struct Context<'a> {
    /// The compositor's windows and workspaces, when known.
    pub model: Option<&'a NiriModel>,
    /// The minimised windows.
    pub bubbles: &'a Bubbles,
    /// The clipboard's published rows.
    pub clipboard: &'a ClipboardState,
    /// Whether the clipboard duty is on in the settings.
    pub clipboard_on: bool,
}

#[cfg(test)]
impl Context<'static> {
    /// No model, no minimised windows and the clipboard off.
    pub fn empty() -> Context<'static> {
        Context {
            model: None,
            bubbles: Box::leak(Box::default()),
            clipboard: Box::leak(Box::default()),
            clipboard_on: false,
        }
    }
}

/// An application row: the entry and the texts the row shows (the localized
/// name and generic name when the locale has them).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppRow {
    pub entry: DesktopEntry,
    pub name: String,
    pub detail: String,
}

/// One row of the launcher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    /// An application, boxed: the entry is large beside a switch.
    App(Box<AppRow>),
    Switch(Switch),
    /// The calculator: the query is an expression and `result` its value as
    /// shown (a comma for the decimal point). Always the first row.
    Calc {
        result: String,
    },
    /// A minimised window of the selector: Melibea's id, its title and
    /// application id (bounded, empty when it has none) and its icon name.
    Bubble {
        window_id: u64,
        title: String,
        app_id: String,
        icon: Option<String>,
    },
    /// An open window the default search found.
    Window(WindowHit),
    /// A switch the default search found by its name.
    Action(Switch),
    /// A search mode a `/` query names; choosing it enters the mode.
    Mode(Mode),
    /// The web mode's one row: the query the browser will search.
    Web {
        query: String,
    },
    /// A clipboard entry of the clipboard mode.
    Clip(ClipHit),
    /// A file or folder of the files mode.
    File(FileHit),
    /// An emoji of the emoji mode.
    Emoji(EmojiHit),
}

/// Where the files mode's answer is (CEL-I-031).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FilesPhase {
    /// Nothing is pending.
    #[default]
    Idle,
    /// A query was asked less than [`super::lookup::SEARCHING_AFTER`] ago.
    Waiting,
    /// The answer takes longer: the pill turns a loader and a list with no
    /// row says that it is searching.
    Searching,
    /// No answer came within [`super::lookup::GIVE_UP_AFTER`].
    GaveUp,
    /// The mode has no home directory to search.
    Unavailable,
}

/// What answering again did ([`LauncherState::refresh`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refresh {
    /// The same rows and the same note.
    Same,
    /// The rows or the note changed; the selection is on the row it was on,
    /// wherever that row is now.
    Changed,
    /// The rows changed and the selected row is gone: the first is selected.
    Lost,
}

/// What the overlay's rows answer from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// The launcher: the desktop index and the `/` switches.
    #[default]
    Apps,
    /// The selector: the minimised windows as last seen.
    Bubbles(Bubbles),
}

/// What an empty query lists (design §5.2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    /// The applications launched before, the most used first.
    #[default]
    Recent,
    /// Every application, by name.
    All,
    /// The applications of one group, by name.
    Group(Group),
}

/// How the rows are laid out (design §5.5): the choice `shell.json` keeps.
pub use celestina_settings::shell_file::LauncherView as ListView;

/// The most applications the Recent tab lists.
pub const RECENT_LIMIT: usize = 50;

/// The cells of a grid line.
pub const GRID_COLUMNS: usize = 6;

/// The query, the rows it answers and the selected row.
#[derive(Debug, Default)]
pub struct LauncherState {
    /// What was typed; the launcher copies its field's text here.
    pub query: Field,
    /// The selected row's index in `rows` (0 when there are none).
    pub selected: usize,
    pub rows: Vec<Row>,
    /// The use score of each launched desktop-file id.
    scores: HashMap<String, u64>,
    /// The locale the names are shown in.
    locale: Option<Locale>,
    /// The index, folded once; rebuilt when the index changes.
    prepared: Vec<Prepared>,
    /// Where the rows come from.
    pub source: Source,
    /// The calculator row's result was just copied: the row says so.
    pub copied: bool,
    /// What an empty query lists.
    pub tab: Tab,
    /// How the rows are laid out.
    pub view: ListView,
    /// The group of each prepared entry, built with `prepared`.
    entry_groups: Vec<Group>,
    /// The search mode a command entered; `None` for the default search.
    pub mode: Option<Mode>,
    /// The line the mode shows instead of rows, set with each answer.
    mode_note: Option<&'static str>,
    /// The snapshot of the clipboard rows the last answer read: what a
    /// [`Row::Clip`] is chosen with.
    pub clip_snapshot: u64,
    /// The textures the launcher uploaded for the clipboard images' thumbnails,
    /// by [`Thumb::identity`](crate::clipboard::thumb::Thumb::identity): the
    /// view draws a thumbnail only once it is here.
    pub thumbs: HashMap<usize, celestina_paint::PixmapId>,
    /// The hits of the files mode's last answer; the rows while the query
    /// waits for the next one.
    file_hits: Vec<FileHit>,
    /// Where the files mode's answer is.
    files: FilesPhase,
    /// How far the search glyph's loader has turned, in degrees, while it
    /// replaces the glyph.
    pub loader: Option<f32>,
}

impl LauncherState {
    /// An empty query over the use `scores` and the `locale` of the names.
    #[must_use]
    pub fn new(scores: HashMap<String, u64>, locale: Option<Locale>) -> LauncherState {
        LauncherState {
            scores,
            locale,
            ..LauncherState::default()
        }
    }

    /// The selector over `bubbles`, its query empty and its first row (the
    /// most recently minimised window) selected.
    #[must_use]
    pub fn selector(bubbles: Bubbles) -> LauncherState {
        let mut state = LauncherState {
            source: Source::Bubbles(bubbles),
            ..LauncherState::default()
        };
        state.refresh_selector();
        state
    }

    /// Whether this is the selector's state.
    #[must_use]
    pub fn is_selector(&self) -> bool {
        matches!(self.source, Source::Bubbles(_))
    }

    /// The selector's windows changed to `bubbles`: the query is answered
    /// again and the selection follows its window ([`selector::relocate`]).
    /// Returns whether anything changed: the windows changed, so the rows
    /// or the note may have (a note changes with no row, absent to empty).
    /// The launcher's own state ignores it and returns `false`.
    pub fn set_bubbles(&mut self, bubbles: &Bubbles) -> bool {
        let Source::Bubbles(current) = &mut self.source else {
            return false;
        };
        if current == bubbles {
            return false;
        }
        current.clone_from(bubbles);
        self.refresh_selector();
        true
    }

    /// Answers the selector's query from its own windows, the selection on
    /// the window it was on ([`selector::relocate`]).
    fn refresh_selector(&mut self) {
        let Source::Bubbles(bubbles) = &self.source else {
            return;
        };
        let rows = selector::rows(bubbles, self.query.text());
        self.selected = selector::relocate(&self.rows, self.selected, &rows);
        self.rows = rows;
    }

    /// Replaces the query with `text` and answers it from `index` and `cx`,
    /// the selection back on the first row. In the launcher's default
    /// search a command's letter and a space at the start of `text` enter
    /// that mode instead, and the query becomes what follows them
    /// ([`search::enter`]). Returns whether the text or the mode changed.
    pub fn set_query(&mut self, text: &str, index: &[DesktopEntry], cx: &Context<'_>) -> bool {
        if matches!(self.source, Source::Apps) && self.mode.is_none() {
            if let Some((mode, rest)) = search::enter(text) {
                self.enter_mode(mode, rest, index, cx);
                return true;
            }
        }
        if self.query.text() == text {
            return false;
        }
        self.query.set_text(text);
        self.answer_from_top(index, cx);
        true
    }

    /// Answers the query again with the selection on the first row.
    fn answer_from_top(&mut self, index: &[DesktopEntry], cx: &Context<'_>) {
        self.rows = self.answer(index, cx);
        self.selected = 0;
        self.copied = false;
    }

    /// Enters `mode` with `rest` as its query. The selector has no modes.
    pub fn enter_mode(&mut self, mode: Mode, rest: &str, index: &[DesktopEntry], cx: &Context<'_>) {
        if !matches!(self.source, Source::Apps) {
            return;
        }
        self.mode = Some(mode);
        self.query.set_text(rest);
        self.answer_from_top(index, cx);
    }

    /// Leaves the mode: the query becomes its command (`/p`), which lists
    /// the mode's row again. Returns the command's letter, `None` when no
    /// mode was open.
    pub fn leave_mode(&mut self, index: &[DesktopEntry], cx: &Context<'_>) -> Option<char> {
        let letter = self.mode.take()?.letter();
        self.query.set_text(&format!("/{letter}"));
        self.answer_from_top(index, cx);
        Some(letter)
    }

    /// Opens the mode `delta` places from the open one, wrapping; the query
    /// is kept. Nothing outside a mode.
    pub fn step_mode(&mut self, delta: i32, index: &[DesktopEntry], cx: &Context<'_>) {
        let Some(at) = self
            .mode
            .and_then(|open| Mode::ALL.iter().position(|mode| *mode == open))
        else {
            return;
        };
        self.mode = Mode::ALL.get(wrapped(at, delta, Mode::ALL.len())).copied();
        self.answer_from_top(index, cx);
    }

    /// The one line the area shows instead of rows, when there is one: the
    /// selector's ([`selector::note`]) or the open mode's.
    #[must_use]
    pub fn note(&self) -> Option<&'static str> {
        match &self.source {
            Source::Bubbles(bubbles) => selector::note(bubbles),
            Source::Apps => self.mode.and(self.mode_note),
        }
    }

    /// Answers the current query from `index` and `cx` again (a new index
    /// arrived, or what `cx` lends changed); the selection stays where it
    /// was when it still names a row. The selector answers from its own
    /// windows and keeps the selected window ([`selector::relocate`]).
    pub fn update(&mut self, index: &[DesktopEntry], cx: &Context<'_>) {
        if self.is_selector() {
            self.refresh_selector();
            return;
        }
        // A new index may keep every id and change what an entry says (a
        // rename, a translation added), so it is prepared again whole.
        self.prepared.clear();
        self.entry_groups.clear();
        let mut fell_back = false;
        self.sync(index);
        if let Tab::Group(group) = self.tab {
            if !self.visible_tabs().contains(&Tab::Group(group)) {
                self.tab = Tab::All;
                fell_back = true;
            }
        }
        let rows = self.answer(index, cx);
        if fell_back || self.selected >= rows.len() {
            self.selected = 0;
        }
        self.rows = rows;
    }

    /// Answers the current query again because what `cx` lends changed (the
    /// windows, the minimised windows, the clipboard's rows). The prepared
    /// index is kept: `index` must be the one last given to
    /// [`LauncherState::update`]. The selection follows its row
    /// ([`same_row`]), or goes to the first row when that row is gone. The
    /// selector has its own windows and answers [`Refresh::Same`].
    pub fn refresh(&mut self, index: &[DesktopEntry], cx: &Context<'_>) -> Refresh {
        if self.is_selector() {
            return Refresh::Same;
        }
        let note = self.note();
        let rows = self.answer(index, cx);
        self.adopt(note, rows)
    }

    /// Takes `rows` as the answer, the selection staying on its row
    /// ([`same_row`]); `note` is what the area said before.
    fn adopt(&mut self, note: Option<&'static str>, rows: Vec<Row>) -> Refresh {
        if rows == self.rows && note == self.note() {
            return Refresh::Same;
        }
        let kept = match self.rows.get(self.selected) {
            Some(was) => rows.iter().position(|row| same_row(was, row)),
            // There was no row to keep.
            None => Some(0),
        };
        self.rows = rows;
        self.selected = kept.unwrap_or(0);
        if kept.is_some() {
            Refresh::Changed
        } else {
            Refresh::Lost
        }
    }

    /// Whether the search or the `/` commands answer the query, not the
    /// tab: the view dims the tab row meanwhile.
    #[must_use]
    pub fn searching(&self) -> bool {
        matches!(self.source, Source::Apps) && {
            let query = self.query.text();
            commands_for(query).is_some() || has_match_chars(query)
        }
    }

    /// The tabs to show: Recent, All, then each group with an application
    /// in the last index.
    #[must_use]
    pub fn visible_tabs(&self) -> Vec<Tab> {
        let mut tabs = vec![Tab::Recent, Tab::All];
        tabs.extend(
            Group::ALL
                .into_iter()
                .filter(|group| self.entry_groups.contains(group))
                .map(Tab::Group),
        );
        tabs
    }

    /// Where the open tab sits among [`LauncherState::visible_tabs`].
    #[must_use]
    pub fn tab_position(&self) -> usize {
        self.visible_tabs()
            .iter()
            .position(|t| *t == self.tab)
            .unwrap_or(0)
    }

    /// Shows `tab`: any mode is left, the query is emptied and the
    /// selection goes to the first row.
    pub fn set_tab(&mut self, tab: Tab, index: &[DesktopEntry], cx: &Context<'_>) {
        self.tab = tab;
        self.mode = None;
        self.query.set_text("");
        self.answer_from_top(index, cx);
    }

    /// The rows the current query names.
    fn answer(&mut self, index: &[DesktopEntry], cx: &Context<'_>) -> Vec<Row> {
        let query = self.query.text().to_owned();
        let query = query.as_str();
        if let Source::Bubbles(bubbles) = &self.source {
            return selector::rows(bubbles, query);
        }
        self.mode_note = None;
        if let Some(mode) = self.mode {
            return self.mode_rows(mode, query, cx);
        }
        match commands_for(query) {
            Some(switches) => search::modes_for(query)
                .into_iter()
                .map(Row::Mode)
                .chain(switches.into_iter().map(Row::Switch))
                .collect(),
            None => {
                self.sync(index);
                let mut rows = self.ranked(index, query);
                if has_match_chars(query) {
                    let mut found = windows::hits(cx.model, cx.bubbles, query);
                    found.retain(|hit| {
                        plainly_answers(hit.quality, query, &[&hit.title, &hit.app_id])
                    });
                    // Cut after the filter: a window that answers plainly
                    // is not pushed out by four that do not.
                    found.truncate(windows::MAX_WINDOWS);
                    let mut named = actions::hits(query, &Switch::name);
                    named.retain(|hit| plainly_answers(hit.quality, query, &[hit.switch.name()]));
                    named.truncate(actions::MAX_ACTIONS);
                    rows = self.merged(rows, found, &named, query);
                }
                if let Some(result) = calc::evaluate(query) {
                    // First: the row at the top is the one Enter copies.
                    rows.insert(0, Row::Calc { result });
                }
                rows
            }
        }
    }

    /// The rows of `mode` for `query`, and the note it shows without rows.
    fn mode_rows(&mut self, mode: Mode, query: &str, cx: &Context<'_>) -> Vec<Row> {
        match mode {
            Mode::Files => self.files_rows(),
            Mode::Emoji => emoji::hits(query).into_iter().map(Row::Emoji).collect(),
            Mode::Web => {
                if web::url(query).is_none() {
                    self.mode_note = Some(copy::LAUNCHER_NOTE_WEB);
                    return Vec::new();
                }
                vec![Row::Web {
                    query: search::bounded(query.trim()),
                }]
            }
            Mode::Clipboard => {
                let state = cx.clipboard;
                self.mode_note = if !cx.clipboard_on {
                    Some(copy::LAUNCHER_NOTE_CLIPBOARD_OFF)
                } else if state.unavailable().is_some() {
                    Some(copy::CLIPBOARD_UNAVAILABLE)
                } else if state.paused() {
                    Some(copy::LAUNCHER_NOTE_CLIPBOARD_PAUSED)
                } else if state.rows().is_empty() {
                    Some(copy::LAUNCHER_NOTE_CLIPBOARD_EMPTY)
                } else {
                    None
                };
                if self.mode_note.is_some() {
                    return Vec::new();
                }
                self.clip_snapshot = state.snapshot();
                clip::hits(state.rows(), query)
                    .into_iter()
                    .map(Row::Clip)
                    .collect()
            }
        }
    }

    /// The files mode's rows: the last answer's hits, once the query has a
    /// term to look for. Without rows the note says what is going on.
    fn files_rows(&mut self) -> Vec<Row> {
        self.mode_note = Some(copy::LAUNCHER_NOTE_FILES);
        if self.files == FilesPhase::Unavailable {
            self.mode_note = Some(copy::LAUNCHER_NOTE_FILES_UNAVAILABLE);
            return Vec::new();
        }
        if search::terms(self.query.text()).is_empty() {
            return Vec::new();
        }
        let rows: Vec<Row> = self.file_hits.iter().cloned().map(Row::File).collect();
        if rows.is_empty() {
            self.mode_note = match self.files {
                // No flash of "no results" before the first answer.
                FilesPhase::Waiting => Some(""),
                FilesPhase::Searching => Some(copy::LAUNCHER_NOTE_SEARCHING),
                _ => None,
            };
        } else {
            self.mode_note = None;
        }
        rows
    }

    /// The files mode's phase changed. Returns whether the note did.
    pub fn set_files_phase(&mut self, phase: FilesPhase) -> bool {
        if self.files == phase {
            return false;
        }
        self.files = phase;
        if self.mode != Some(Mode::Files) || self.is_selector() {
            return false;
        }
        let note = self.note();
        self.files_rows();
        note != self.note()
    }

    /// The files mode's last answer is `hits`: the rows are answered again
    /// and the selection stays on its row ([`same_row`]) when that row is
    /// still there.
    pub fn set_file_hits(&mut self, hits: Vec<FileHit>) -> Refresh {
        self.file_hits = hits;
        if self.mode != Some(Mode::Files) || self.is_selector() {
            return Refresh::Same;
        }
        let note = self.note();
        let rows = self.files_rows();
        self.adopt(note, rows)
    }

    /// The hits of the last answer that the current query still names: every
    /// term in the folded name, at most [`search::files::MAX_HITS`].
    #[must_use]
    pub fn narrowed_file_hits(&self) -> Vec<FileHit> {
        let terms = search::terms(self.query.text());
        self.file_hits
            .iter()
            .filter(|hit| search::has_terms(&fold(&hit.name), &terms))
            .take(search::files::MAX_HITS)
            .cloned()
            .collect()
    }

    /// The files mode is left: its answer goes.
    pub fn clear_files(&mut self) {
        self.file_hits.clear();
        self.files = FilesPhase::Idle;
        self.loader = None;
    }

    /// The applications `apps` with the windows `found` and the switches
    /// `named` among them (design §5.1 of the global search): each is placed
    /// before the first application whose match tier is strictly lower than
    /// its own, windows before switches. In the grid they all lead, since
    /// only leading rows are full-width there.
    fn merged(
        &self,
        apps: Vec<Row>,
        found: Vec<WindowHit>,
        named: &[ActionHit],
        query: &str,
    ) -> Vec<Row> {
        let mut extras: Vec<(Match, Row)> = found
            .into_iter()
            .map(|hit| (hit.quality, Row::Window(hit)))
            .chain(
                named
                    .iter()
                    .map(|hit| (hit.quality, Row::Action(hit.switch))),
            )
            .collect();
        if extras.is_empty() {
            return apps;
        }
        let mut rows = Vec::with_capacity(apps.len() + extras.len());
        if self.view == ListView::Grid {
            rows.extend(extras.into_iter().map(|(_, row)| row));
            rows.extend(apps);
            return rows;
        }
        for app in apps {
            if !extras.is_empty() {
                let tier = app_tier(&app, query);
                let (before, after): (Vec<_>, Vec<_>) = extras
                    .into_iter()
                    .partition(|(quality, _)| Some(*quality) > tier);
                rows.extend(before.into_iter().map(|(_, row)| row));
                extras = after;
            }
            rows.push(app);
        }
        rows.extend(extras.into_iter().map(|(_, row)| row));
        rows
    }

    /// Prepares `index` again when its length or ids differ from the last
    /// build.
    fn sync(&mut self, index: &[DesktopEntry]) {
        let same = self.prepared.len() == index.len()
            && self.prepared.iter().zip(index).all(|(p, e)| p.id == e.id);
        if same {
            return;
        }
        self.entry_groups = index
            .iter()
            .map(|entry| groups::group_of(&entry.categories))
            .collect();
        self.prepared = index
            .iter()
            .map(|entry| {
                let aliases = groups::aliases(&entry.categories);
                Prepared::new(entry, self.locale.as_ref(), &aliases)
            })
            .collect();
    }

    /// The rows of `query` over the prepared `index`: every answer.
    fn ranked(&self, index: &[DesktopEntry], query: &str) -> Vec<Row> {
        let score = |id: &str| self.scores.get(id).copied().unwrap_or(0);
        let hits: Vec<usize> = if has_match_chars(query) {
            search(&self.prepared, query, &score)
        } else {
            self.listed_by_tab(&score)
        };
        hits.into_iter()
            .map(|i| {
                Row::App(Box::new(AppRow {
                    entry: index[i].clone(),
                    name: self.prepared[i].display.clone(),
                    detail: self.prepared[i].detail.clone(),
                }))
            })
            .collect()
    }

    /// The prepared entries the current tab lists, in order.
    fn listed_by_tab(&self, score: &dyn Fn(&str) -> u64) -> Vec<usize> {
        let mut listed: Vec<(std::cmp::Reverse<u64>, String, &str, usize)> = self
            .prepared
            .iter()
            .enumerate()
            .filter(|&(i, p)| match self.tab {
                Tab::Recent => score(&p.id) > 0,
                Tab::All => true,
                Tab::Group(group) => self.entry_groups.get(i) == Some(&group),
            })
            .map(|(i, p)| {
                let used = if self.tab == Tab::Recent {
                    score(&p.id)
                } else {
                    0
                };
                (std::cmp::Reverse(used), fold(&p.display), p.id.as_str(), i)
            })
            .collect();
        listed.sort();
        if self.tab == Tab::Recent {
            listed.truncate(RECENT_LIMIT);
        }
        listed.into_iter().map(|(_, _, _, i)| i).collect()
    }

    /// The grid line and the column of row `i`: each leading row is a line
    /// of one, then the applications run in lines of [`GRID_COLUMNS`].
    #[must_use]
    pub fn grid_line(&self, i: usize) -> (usize, usize) {
        let lead = self.grid_lead();
        if i < lead {
            return (i, 0);
        }
        let cell = i - lead;
        (lead + cell / GRID_COLUMNS, cell % GRID_COLUMNS)
    }

    /// How many rows lead the applications: the calculator's, the windows
    /// and the switches answered by name. Each is a grid line of its own.
    #[must_use]
    pub fn grid_lead(&self) -> usize {
        self.rows
            .iter()
            .take_while(|row| !matches!(row, Row::App(_)))
            .count()
    }

    /// Moves the selection through the grid: `dx` cells along the rows,
    /// `dy` lines down, to the same column clamped to the line, both
    /// wrapping at the ends.
    pub fn move_grid(&mut self, dx: i32, dy: i32) {
        let count = self.rows.len();
        if count == 0 {
            self.selected = 0;
            return;
        }
        let lead = self.grid_lead();
        let mut at = wrapped(self.selected.min(count - 1), dx, count);
        if dy != 0 {
            let (line, column) = self.grid_line(at);
            let lines = lead + (count - lead).div_ceil(GRID_COLUMNS);
            let line = wrapped(line, dy, lines);
            at = if line < lead {
                line
            } else {
                let start = lead + (line - lead) * GRID_COLUMNS;
                let len = (count - start).min(GRID_COLUMNS);
                start + column.min(len - 1)
            };
        }
        self.selected = at;
    }

    /// Moves the selection `delta` rows, wrapping at both ends.
    pub fn move_selection(&mut self, delta: i32) {
        let count = self.rows.len();
        if count == 0 {
            self.selected = 0;
            return;
        }
        self.selected = wrapped(self.selected, delta, count);
    }

    /// The selected row, which Enter chooses.
    #[must_use]
    pub fn chosen(&self) -> Option<&Row> {
        self.rows.get(self.selected)
    }
}

/// `at` moved `delta` places among `count`, wrapping at both ends; 0 when
/// there are none.
pub fn wrapped(at: usize, delta: i32, count: usize) -> usize {
    let Ok(count) = i64::try_from(count) else {
        return 0;
    };
    if count == 0 {
        return 0;
    }
    let at = i64::try_from(at).unwrap_or(0);
    usize::try_from((at + i64::from(delta)).rem_euclid(count)).unwrap_or(0)
}

/// How well the application of `row` answers `query` by the tiers a window
/// or a switch is ranked with: the better of its entry and its shown name.
/// `None` for an application the search found another way (a typo, an
/// alias), which every window and switch precedes.
fn app_tier(row: &Row, query: &str) -> Option<Match> {
    let Row::App(app) = row else {
        return None;
    };
    let by_entry = score(&app.entry, query);
    if app.name == app.entry.name {
        return by_entry;
    }
    let shown = DesktopEntry {
        name: app.name.clone(),
        ..DesktopEntry::default()
    };
    by_entry.max(score(&shown, query))
}

/// Whether `now` is the row `was` after the rows were answered again: the
/// same window, application or switch, the same clipboard entry (a text by
/// its preview, an image by its size and thumbnail; its index moves with
/// the history), the same file by its path, the same emoji by its glyph, or
/// the one row of its kind.
fn same_row(was: &Row, now: &Row) -> bool {
    match (was, now) {
        (Row::App(a), Row::App(b)) => a.entry.id == b.entry.id,
        (Row::Window(a), Row::Window(b)) => a.id == b.id,
        (Row::Bubble { window_id: a, .. }, Row::Bubble { window_id: b, .. }) => a == b,
        (Row::Action(a), Row::Action(b)) | (Row::Switch(a), Row::Switch(b)) => a == b,
        (Row::Mode(a), Row::Mode(b)) => a == b,
        (Row::Web { .. }, Row::Web { .. }) | (Row::Calc { .. }, Row::Calc { .. }) => true,
        (Row::File(a), Row::File(b)) => a.path == b.path,
        (Row::Emoji(a), Row::Emoji(b)) => a.glyph == b.glyph,
        (
            Row::Clip(ClipHit::Text { preview: a, .. }),
            Row::Clip(ClipHit::Text { preview: b, .. }),
        ) => a == b,
        (
            Row::Clip(ClipHit::Image {
                bytes: a,
                thumb: thumb_a,
                ..
            }),
            Row::Clip(ClipHit::Image {
                bytes: b,
                thumb: thumb_b,
                ..
            }),
        ) => a == b && thumb_a == thumb_b,
        _ => false,
    }
}

/// The fewest characters a query needs to answer a window or a switch
/// loosely.
const LOOSE_MIN_CHARS: usize = 3;

/// Whether a window or a switch found with `quality` belongs in the default
/// search: a word of it starts with the query, or the query has at least
/// [`LOOSE_MIN_CHARS`] characters and one of `texts` holds it whole. A
/// scattered subsequence, which the matcher's loose tier also accepts, would
/// list a window for almost any letter typed at an application.
fn plainly_answers(quality: Match, query: &str, texts: &[&str]) -> bool {
    if quality > Match::Loose {
        return true;
    }
    let query = fold(query.trim());
    query.chars().count() >= LOOSE_MIN_CHARS && texts.iter().any(|text| fold(text).contains(&query))
}

/// Whether `query` has anything the search can match.
fn has_match_chars(query: &str) -> bool {
    query.chars().any(|c| c.is_alphanumeric() || c == '+')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loose_window_or_switch_needs_three_letters_held_whole() {
        // A word starts with the query: always.
        assert!(plainly_answers(Match::WordStart, "k", &["kitty"]));
        // Two letters scattered or even together: not enough.
        assert!(!plainly_answers(Match::Loose, "tt", &["kitty"]));
        // Three letters held whole, case and accents folded.
        assert!(plainly_answers(Match::Loose, "ITT", &["htop", "kitty"]));
        // Three letters only as a scattered subsequence.
        assert!(!plainly_answers(Match::Loose, "kty", &["kitty"]));
    }

    fn entry(id: &str, name: &str) -> DesktopEntry {
        DesktopEntry {
            id: format!("{id}.desktop"),
            name: name.to_owned(),
            exec: id.to_owned(),
            is_application: true,
            ..DesktopEntry::default()
        }
    }

    fn ids(state: &LauncherState) -> Vec<String> {
        state
            .rows
            .iter()
            .map(|row| match row {
                Row::App(a) => a.entry.id.clone(),
                Row::Switch(s) => s.command().to_owned(),
                Row::Calc { result } => format!("={result}"),
                Row::Bubble { window_id, .. } => window_id.to_string(),
                Row::Window(hit) => format!("w{}", hit.id),
                Row::Action(switch) => format!("!{}", switch.command()),
                Row::Mode(mode) => format!("/{}", mode.letter()),
                Row::Web { query } => format!("?{query}"),
                Row::Clip(ClipHit::Text { index, .. } | ClipHit::Image { index, .. }) => {
                    format!("c{index}")
                }
                Row::File(hit) => format!("f{}", hit.name),
                Row::Emoji(hit) => format!("e{}", hit.glyph),
            })
            .collect()
    }

    fn typed(text: &str, index: &[DesktopEntry], scores: &[(&str, u64)]) -> LauncherState {
        let mut state = LauncherState::new(
            scores
                .iter()
                .map(|(id, n)| ((*id).to_owned(), *n))
                .collect(),
            None,
        );
        state.update(index, &Context::empty());
        state.set_query(text, index, &Context::empty());
        state
    }

    fn app_row(entry: &DesktopEntry) -> Row {
        Row::App(Box::new(AppRow {
            entry: entry.clone(),
            name: entry.name.clone(),
            detail: entry.generic_name.clone(),
        }))
    }

    #[test]
    fn ranking_orders_exact_prefix_word_then_subsequence() {
        let index = [
            entry("loose", "Text Remarks"),  // t..e..r..m: letters in order
            entry("word", "GNOME Terminal"), // a word starts with it
            entry("prefix", "Terminology"),  // the name starts with it
            entry("other", "Calculator"),    // no answer
            entry("exact", "Term"),          // the whole name
        ];
        let want = [
            "exact.desktop",
            "prefix.desktop",
            "word.desktop",
            "loose.desktop",
        ];
        assert_eq!(ids(&typed("term", &index, &[])), want);
        // Every answer is a row, past eight: the view scrolls.
        let many: Vec<_> = (0..20)
            .map(|i| entry(&format!("t{i:02}"), &format!("Tool {i:02}")))
            .collect();
        // (A switch whose name holds the letter answers too: not counted.)
        let tools = typed("t", &many, &[]);
        let apps = tools.rows.iter().filter(|r| matches!(r, Row::App(_)));
        assert_eq!(apps.count(), 20);
        let mut all = typed("", &many, &[]);
        all.set_tab(Tab::All, &many, &Context::empty());
        assert_eq!(all.rows.len(), 20);
    }

    #[test]
    fn use_score_lifts_an_entry_within_equal_scores_only() {
        let index = [entry("aa", "Gg"), entry("ab", "Gh"), entry("b", "Hgh")];
        assert_eq!(
            ids(&typed("g", &index, &[])),
            ["aa.desktop", "ab.desktop", "b.desktop"]
        );
        // Between two prefix hits, the one used more comes first...
        assert_eq!(
            ids(&typed("g", &index, &[("ab.desktop", 100)])),
            ["ab.desktop", "aa.desktop", "b.desktop"]
        );
        // ...but use never lifts a weaker match over a stronger one.
        assert_eq!(
            ids(&typed("g", &index, &[("b.desktop", 900)])),
            ["aa.desktop", "ab.desktop", "b.desktop"]
        );
        // With nothing typed, Recent lists the used ones, the most used first.
        assert_eq!(
            ids(&typed(
                "",
                &index,
                &[("b.desktop", 200), ("ab.desktop", 100)]
            )),
            ["b.desktop", "ab.desktop"]
        );
    }

    #[test]
    fn a_query_of_only_separators_lists_the_index_like_an_empty_one() {
        let index = [entry("aa", "Aa"), entry("b", "Bb")];
        let scores = [("b.desktop", 5)];
        let empty = ids(&typed("", &index, &scores));
        assert_eq!(empty, ["b.desktop"]);
        assert_eq!(ids(&typed("  ", &index, &scores)), empty);
        assert_eq!(ids(&typed(" - . ", &index, &scores)), empty);
    }

    #[test]
    fn a_localized_name_is_shown_and_matched() {
        let mut named = entry("files", "Files");
        named.name_l10n = vec![("es".to_owned(), "Archivos".to_owned())];
        let index = [named];
        let locale = Locale::parse("es_ES.UTF-8");
        let mut state = LauncherState::new(HashMap::new(), locale);
        state.set_query("archi", &index, &Context::empty());
        let Some(Row::App(row)) = state.rows.first() else {
            panic!("the localized name answers: {:?}", state.rows);
        };
        assert_eq!(
            (row.name.as_str(), row.entry.name.as_str()),
            ("Archivos", "Files")
        );
    }

    #[test]
    fn a_new_index_with_other_ids_is_prepared_again() {
        let first = [entry("aa", "Aa")];
        let second = [entry("bb", "Bb")];
        let mut state = typed("", &first, &[]);
        state.set_tab(Tab::All, &first, &Context::empty());
        assert_eq!(ids(&state), ["aa.desktop"]);
        state.update(&second, &Context::empty());
        assert_eq!(ids(&state), ["bb.desktop"]);
    }

    #[test]
    fn a_new_index_with_the_same_ids_and_new_names_is_prepared_again() {
        let first = [entry("aa", "Aa")];
        let mut renamed = entry("aa", "Aa");
        renamed.name_l10n = vec![("es".to_owned(), "Zz".to_owned())];
        let mut state = LauncherState::new(HashMap::new(), Locale::parse("es"));
        state.update(&first, &Context::empty());
        state.set_query("zz", &first, &Context::empty());
        assert!(state.rows.is_empty());
        state.update(std::slice::from_ref(&renamed), &Context::empty());
        assert_eq!(ids(&state), ["aa.desktop"], "the new name answers");
    }

    #[test]
    fn slash_unknown_lists_nothing_and_chooses_nothing() {
        let index = [entry("zed", "Zed"), entry("z", "zzz")];
        let state = typed("/zzz", &index, &[]);
        assert!(state.rows.is_empty(), "no switch and no application");
        assert_eq!(state.chosen(), None);
        let all = typed("/", &index, &[]);
        let listed: Vec<Row> = Mode::ALL
            .map(Row::Mode)
            .into_iter()
            .chain(Switch::ALL.map(Row::Switch))
            .collect();
        assert_eq!(
            all.rows, listed,
            "a slash lists the modes and the switches, never applications"
        );
        assert_eq!(all.chosen(), Some(&Row::Mode(Mode::Files)));
    }

    #[test]
    fn arrows_wrap_within_the_rows() {
        let index = [entry("a", "Ga"), entry("b", "Gb"), entry("c", "Gc")];
        let mut state = typed("g", &index, &[]);
        assert_eq!(state.selected, 0);
        state.move_selection(-1);
        assert_eq!(state.selected, 2, "up from the first is the last");
        state.move_selection(1);
        assert_eq!(state.selected, 0, "down from the last is the first");
        state.move_selection(1);
        state.move_selection(1);
        assert_eq!(state.chosen(), Some(&app_row(&index[2])));
        state.move_selection(7);
        assert_eq!(state.selected, 0);
        // Typing starts again from the first row; no rows, no selection.
        state.set_query("gb", &index, &Context::empty());
        assert_eq!(state.selected, 0);
        state.set_query("zz", &index, &Context::empty());
        state.move_selection(1);
        assert_eq!((state.selected, state.chosen()), (0, None));
    }

    #[test]
    fn a_new_index_keeps_a_selection_that_still_names_a_row() {
        let index = [entry("a", "Ga"), entry("b", "Gb")];
        let mut state = typed("g", &index, &[]);
        state.move_selection(1);
        state.update(&index, &Context::empty());
        assert_eq!(state.selected, 1);
        state.update(&index[..1], &Context::empty());
        assert_eq!(state.selected, 0);
    }

    fn window(id: u64, title: &str) -> celestina_shell::melibea::Window {
        celestina_shell::melibea::Window {
            id,
            app_id: Some("app".to_owned()),
            title: Some(title.to_owned()),
            icon_name: None,
        }
    }

    fn live(ids: &[u64]) -> Bubbles {
        Bubbles {
            windows: ids
                .iter()
                .map(|&id| window(id, &format!("w{id}")))
                .collect(),
            link: crate::bubbles::Link::Live,
        }
    }

    #[test]
    fn the_selector_starts_on_the_most_recent_window_and_wraps() {
        let mut state = LauncherState::selector(live(&[4, 2, 9]));
        assert!(state.is_selector());
        assert_eq!(ids(&state), ["4", "2", "9"]);
        assert_eq!(state.selected, 0, "Mod+K, Enter restores the newest");
        state.move_selection(-1);
        assert_eq!(ids(&state)[state.selected], "9");
        state.move_selection(1);
        assert_eq!(state.selected, 0);
        // A slash is no command in the selector: it is a title like any.
        let mut slashed = LauncherState::selector(Bubbles {
            windows: vec![window(1, "/tmp"), window(2, "other")],
            link: crate::bubbles::Link::Live,
        });
        slashed.set_query("/", &[], &Context::empty());
        assert_eq!(ids(&slashed), ["1"]);
        // The desktop index answers nothing in the selector.
        let index = [entry("a", "w4")];
        slashed.set_query("", &index, &Context::empty());
        assert_eq!(ids(&slashed), ["1", "2"]);
    }

    #[test]
    fn typing_filters_the_windows_and_selects_the_first_answer() {
        let mut state = LauncherState::selector(live(&[1, 2, 3]));
        state.move_selection(2);
        assert!(state.set_query("w2", &[], &Context::empty()));
        assert_eq!((ids(&state), state.selected), (vec!["2".to_owned()], 0));
        assert!(state.set_query("zz", &[], &Context::empty()));
        assert!(state.rows.is_empty());
        state.move_selection(1);
        assert_eq!((state.selected, state.chosen()), (0, None));
    }

    #[test]
    fn a_new_projection_keeps_the_selected_window_or_the_row_in_its_place() {
        let mut state = LauncherState::selector(live(&[1, 2, 3]));
        state.move_selection(1);
        // A window minimised meanwhile goes first; the selection stays on 2.
        assert!(state.set_bubbles(&live(&[7, 1, 2, 3])));
        assert_eq!(ids(&state)[state.selected], "2");
        assert!(!state.set_bubbles(&live(&[7, 1, 2, 3])), "the same windows");
        // The selected window left: the one now in its place.
        assert!(state.set_bubbles(&live(&[7, 1, 3])));
        assert_eq!(ids(&state)[state.selected], "3");
        // The last one left: the new last.
        assert!(state.set_bubbles(&live(&[7, 1])));
        assert_eq!(ids(&state)[state.selected], "1");
        // All gone, then Melibea lost: no rows, no selection.
        assert!(state.set_bubbles(&live(&[])));
        assert_eq!((state.rows.len(), state.selected), (0, 0));
        assert!(state.set_bubbles(&Bubbles::default()));
        assert!(state.rows.is_empty());
        // The launcher's own state takes no windows.
        let mut apps = LauncherState::new(HashMap::new(), None);
        assert!(!apps.set_bubbles(&live(&[1])));
        assert!(!apps.is_selector() && apps.rows.is_empty());
    }

    #[test]
    fn an_expression_puts_the_calculator_row_first_and_selects_it() {
        let index = [entry("aa", "Aa")];
        let state = typed("2*(3+4)^2", &index, &[]);
        assert_eq!(
            state.rows.first(),
            Some(&Row::Calc {
                result: "98".to_owned()
            })
        );
        assert_eq!(state.selected, 0);
        // A half-typed expression has no row; the applications answer.
        assert!(typed("2*", &index, &[])
            .rows
            .iter()
            .all(|r| !matches!(r, Row::Calc { .. })));
        // The switches' command list never shows it.
        assert_eq!(
            typed("/2+2", &index, &[]).rows,
            Vec::<Row>::new(),
            "no switch is named 2+2"
        );
        // The row leads the whole list.
        let many: Vec<_> = (0..20)
            .map(|i| entry(&format!("t{i:02}"), &format!("2+2 Tool {i:02}")))
            .collect();
        let full = typed("2+2", &many, &[]);
        assert_eq!(full.rows.len(), 21, "the 20 tools and the result");
        assert!(matches!(full.rows[0], Row::Calc { .. }));
    }

    #[test]
    fn the_selector_never_shows_the_calculator_row() {
        let mut state = LauncherState::selector(Bubbles::default());
        state.set_query("2+2", &[], &Context::empty());
        assert!(state.rows.is_empty());
    }

    fn with_cats(id: &str, name: &str, cats: &str) -> DesktopEntry {
        DesktopEntry {
            categories: cats.split(';').map(str::to_owned).collect(),
            ..entry(id, name)
        }
    }

    fn mixed() -> Vec<DesktopEntry> {
        vec![
            with_cats("zed", "Zed", "Development"),
            with_cats("fox", "Firefox", "Network;WebBrowser"),
            with_cats("chess", "Chess", "Game"),
            with_cats("code", "Code", "Development"),
        ]
    }

    fn scored(index: &[DesktopEntry], scores: &[(&str, u64)]) -> LauncherState {
        typed("", index, scores)
    }

    #[test]
    fn recent_lists_used_entries_best_first_capped_and_empty_with_no_scores() {
        let index = mixed();
        assert!(scored(&index, &[]).rows.is_empty());
        let state = scored(
            &index,
            &[("fox.desktop", 3), ("zed.desktop", 9), ("code.desktop", 3)],
        );
        assert_eq!(ids(&state), ["zed.desktop", "code.desktop", "fox.desktop"]);
        let many: Vec<_> = (0..60)
            .map(|i| entry(&format!("t{i:02}"), &format!("T {i:02}")))
            .collect();
        let scores: Vec<(String, u64)> = (0..60)
            .map(|i| (format!("t{i:02}.desktop"), 1 + i))
            .collect();
        let refs: Vec<(&str, u64)> = scores.iter().map(|(k, v)| (k.as_str(), *v)).collect();
        let state = scored(&many, &refs);
        assert_eq!(state.rows.len(), RECENT_LIMIT);
        assert_eq!(ids(&state)[0], "t59.desktop");
    }

    #[test]
    fn all_lists_by_folded_name_and_a_group_filters_by_group_of() {
        let index = mixed();
        let mut state = scored(&index, &[]);
        state.set_tab(Tab::All, &index, &Context::empty());
        assert_eq!(
            ids(&state),
            [
                "chess.desktop",
                "code.desktop",
                "fox.desktop",
                "zed.desktop"
            ]
        );
        state.set_tab(Tab::Group(Group::Development), &index, &Context::empty());
        assert_eq!(ids(&state), ["code.desktop", "zed.desktop"]);
        state.set_tab(Tab::Group(Group::Games), &index, &Context::empty());
        assert_eq!(ids(&state), ["chess.desktop"]);
        // Whitespace answers from the tab too; the search ignores it.
        state.set_query("  ", &index, &Context::empty());
        assert_eq!(ids(&state), ["chess.desktop"]);
        assert!(!state.searching());
        state.set_query("zed", &index, &Context::empty());
        assert_eq!(ids(&state), ["zed.desktop"]);
        assert!(state.searching());
        state.set_query("/", &index, &Context::empty());
        assert!(state.searching());
    }

    #[test]
    fn visible_tabs_hide_an_empty_group() {
        let index = mixed();
        let state = scored(&index, &[]);
        assert_eq!(
            state.visible_tabs(),
            [
                Tab::Recent,
                Tab::All,
                Tab::Group(Group::Internet),
                Tab::Group(Group::Games),
                Tab::Group(Group::Development),
            ]
        );
    }

    #[test]
    fn an_empty_index_hides_every_group() {
        let index = mixed();
        let mut state = scored(&index, &[]);
        state.update(&[], &Context::empty());
        assert_eq!(state.visible_tabs(), [Tab::Recent, Tab::All]);
    }

    #[test]
    fn set_tab_clears_the_query_and_selects_the_first_row() {
        let index = mixed();
        let mut state = typed("zed", &index, &[]);
        state.move_selection(0);
        state.copied = true;
        state.set_tab(Tab::All, &index, &Context::empty());
        assert_eq!(state.query.text(), "");
        assert_eq!(
            (state.selected, state.copied, state.tab),
            (0, false, Tab::All)
        );
        assert_eq!(state.rows.len(), 4);
    }

    #[test]
    fn a_group_that_leaves_the_index_falls_back_to_all() {
        let index = mixed();
        let mut state = scored(&index, &[]);
        state.set_tab(Tab::Group(Group::Games), &index, &Context::empty());
        state.update(&index, &Context::empty());
        assert_eq!(state.tab, Tab::Group(Group::Games));
        let without = &index[..1];
        state.update(without, &Context::empty());
        assert_eq!((state.tab, state.selected), (Tab::All, 0));
        assert_eq!(ids(&state), ["zed.desktop"]);
    }

    fn grid(n: usize, calc: bool) -> LauncherState {
        let index: Vec<_> = (0..n)
            .map(|i| entry(&format!("t{i:02}"), &format!("T {i:02}")))
            .collect();
        let mut state = LauncherState::new(HashMap::new(), None);
        state.update(&index, &Context::empty());
        state.set_tab(Tab::All, &index, &Context::empty());
        if calc {
            state.rows.insert(
                0,
                Row::Calc {
                    result: "4".to_owned(),
                },
            );
        }
        state
    }

    #[test]
    fn the_grid_moves_by_lines_of_six_and_wraps() {
        let mut state = grid(14, false); // lines of 6, 6, 2
        state.move_grid(1, 0);
        assert_eq!(state.selected, 1);
        state.move_grid(0, 1);
        assert_eq!(state.selected, 7);
        state.move_grid(0, 1);
        assert_eq!(state.selected, 13, "column 1 of a line of two");
        state.move_grid(0, 1);
        assert_eq!(state.selected, 1, "the last line wraps to the first");
        state.move_grid(0, -1);
        assert_eq!(state.selected, 13, "the first line wraps to the last");
        state.move_grid(1, 0);
        assert_eq!(state.selected, 0, "right from the last wraps");
        state.move_grid(-1, 0);
        assert_eq!(state.selected, 13);
        state.move_grid(0, -1);
        assert_eq!(state.selected, 7);
        // Clamp to a short last line.
        state.selected = 5;
        state.move_grid(0, 2);
        assert_eq!(state.selected, 13);
        assert_eq!(state.grid_line(13), (2, 1));
    }

    #[test]
    fn the_calculator_row_is_a_line_of_one() {
        let mut state = grid(8, true);
        assert_eq!(state.selected, 0);
        state.move_grid(0, 1);
        assert_eq!(
            state.selected, 1,
            "down from the calculator is the first cell"
        );
        state.move_grid(0, 1);
        assert_eq!(state.selected, 7);
        state.move_grid(0, -1);
        assert_eq!(state.selected, 1);
        state.selected = 4;
        state.move_grid(0, -1);
        assert_eq!(
            state.selected, 0,
            "up from the first cell line is the calculator"
        );
        state.move_grid(0, -1);
        assert_eq!(state.selected, 7, "the calculator wraps to the last line");
        state.move_grid(1, 0);
        assert_eq!(state.selected, 8);
        state.move_grid(1, 0);
        assert_eq!(state.selected, 0);
        assert_eq!(
            (state.grid_line(0), state.grid_line(1), state.grid_line(7)),
            ((0, 0), (1, 0), (2, 0))
        );
        let mut empty = grid(0, false);
        empty.move_grid(1, 1);
        assert_eq!(empty.selected, 0);
    }

    fn niri_window(
        id: u64,
        workspace_id: u64,
        title: &str,
        app_id: &str,
    ) -> crate::providers::niri::Window {
        crate::providers::niri::Window {
            id,
            title: Some(title.to_owned()),
            app_id: Some(app_id.to_owned()),
            workspace_id: Some(workspace_id),
            ..Default::default()
        }
    }

    fn model(windows: Vec<crate::providers::niri::Window>) -> NiriModel {
        NiriModel {
            workspaces: vec![crate::providers::niri::Workspace {
                id: 10,
                idx: 1,
                name: None,
                output: None,
                is_active: false,
                is_focused: false,
                columns: 0,
            }],
            windows,
            ..NiriModel::default()
        }
    }

    /// The default search of `text` over `index` and the windows of `model`.
    fn searched(text: &str, index: &[DesktopEntry], model: &NiriModel) -> LauncherState {
        let cx = Context {
            model: Some(model),
            ..Context::empty()
        };
        let mut state = LauncherState::new(HashMap::new(), None);
        state.update(index, &cx);
        state.set_query(text, index, &cx);
        state
    }

    fn clipboard(texts: &[&str]) -> ClipboardState {
        use crate::clipboard::worker::{ClipboardEvent, Preview, Row as ClipRow};
        let mut state = ClipboardState::default();
        state.apply(ClipboardEvent::Changed {
            rows: texts
                .iter()
                .enumerate()
                .map(|(index, text)| ClipRow {
                    index,
                    preview: Preview::Text((*text).to_owned()),
                })
                .collect(),
            total: texts.len(),
            snapshot: 7,
        });
        state
    }

    #[test]
    fn windows_follow_an_application_of_the_same_tier() {
        let index = [entry("kitty", "kitty")];
        let m = model(vec![
            niri_window(1, 10, "kitty", "kitty"),
            niri_window(2, 10, "kitty", "kitty"),
        ]);
        let state = searched("kitty", &index, &m);
        assert_eq!(ids(&state), ["kitty.desktop", "w1", "w2"]);
    }

    #[test]
    fn a_window_that_starts_with_the_query_precedes_a_loose_application() {
        // "pug" is a prefix of the window's title and only a subsequence of
        // the second application's name.
        let index = [entry("loose", "Popup Gx"), entry("exact", "Pug")];
        let m = model(vec![niri_window(5, 10, "Pug walk", "editor")]);
        let state = searched("pug", &index, &m);
        assert_eq!(ids(&state), ["exact.desktop", "w5", "loose.desktop"]);
    }

    #[test]
    fn five_matching_windows_give_four_rows() {
        let m = model(
            (0..5)
                .map(|i| niri_window(i, 10, &format!("Doc {i}"), "app"))
                .collect(),
        );
        let state = searched("doc", &[], &m);
        assert_eq!(ids(&state), ["w0", "w1", "w2", "w3"]);
    }

    #[test]
    fn a_switch_answers_by_its_name_after_the_windows() {
        let state = typed("no molestar", &[], &[]);
        assert_eq!(state.rows, [Row::Action(Switch::NoMolestar)]);
        let m = model(vec![niri_window(3, 10, "Bandeja de entrada", "mail")]);
        let both = searched("bandeja", &[], &m);
        assert_eq!(ids(&both), ["w3", "!/bandeja"]);
    }

    #[test]
    fn in_the_grid_windows_and_switches_lead_the_applications() {
        let index = [entry("exact", "Pug"), entry("loose", "Popup Gx")];
        let m = model(vec![niri_window(5, 10, "Pug walk", "editor")]);
        let cx = Context {
            model: Some(&m),
            ..Context::empty()
        };
        let mut state = LauncherState::new(HashMap::new(), None);
        state.view = ListView::Grid;
        state.set_query("pug", &index, &cx);
        assert_eq!(ids(&state), ["w5", "exact.desktop", "loose.desktop"]);
        assert_eq!(state.grid_lead(), 1);
        assert_eq!((state.grid_line(0), state.grid_line(1)), ((0, 0), (1, 0)));
    }

    #[test]
    fn a_slash_and_a_letter_list_the_mode_then_the_switches_that_start_so() {
        assert_eq!(
            typed("/b", &[], &[]).rows,
            [Row::Mode(Mode::Files), Row::Switch(Switch::Bandeja)]
        );
        assert_eq!(typed("/B", &[], &[]).rows.len(), 2, "the letter folds");
    }

    #[test]
    fn a_command_and_a_space_enter_the_mode_and_leaving_gives_the_command_back() {
        let cx = Context::empty();
        let mut state = typed("/p cargo", &[], &[]);
        assert_eq!(state.mode, Some(Mode::Clipboard));
        assert_eq!(state.query.text(), "cargo");
        // Inside a mode a command is text like any other.
        state.set_query("/n x", &[], &cx);
        assert_eq!(
            (state.mode, state.query.text()),
            (Some(Mode::Clipboard), "/n x")
        );
        assert_eq!(state.leave_mode(&[], &cx), Some('p'));
        assert_eq!((state.mode, state.query.text()), (None, "/p"));
        assert_eq!(state.rows, [Row::Mode(Mode::Clipboard)]);
        assert_eq!(state.leave_mode(&[], &cx), None);
        // An upper-case letter and a pasted rest enter too.
        let pasted = typed("/B informe final", &[], &[]);
        assert_eq!(
            (pasted.mode, pasted.query.text()),
            (Some(Mode::Files), "informe final")
        );
        // A tab leaves the mode.
        let mut tabbed = typed("/n rust", &[], &[]);
        tabbed.set_tab(Tab::All, &[], &cx);
        assert_eq!((tabbed.mode, tabbed.query.text()), (None, ""));
    }

    #[test]
    fn stepping_the_mode_keeps_the_query_and_wraps() {
        let cx = Context::empty();
        let mut state = typed("/p cargo", &[], &[]);
        state.step_mode(1, &[], &cx);
        assert_eq!(
            (state.mode, state.query.text()),
            (Some(Mode::Emoji), "cargo")
        );
        state.step_mode(1, &[], &cx);
        assert_eq!(state.mode, Some(Mode::Files), "the last wraps to the first");
        state.step_mode(-1, &[], &cx);
        assert_eq!(state.mode, Some(Mode::Emoji));
        let mut none = typed("cargo", &[], &[]);
        none.step_mode(1, &[], &cx);
        assert_eq!(none.mode, None);
    }

    #[test]
    fn the_selector_never_enters_a_mode() {
        let cx = Context::empty();
        let mut state = LauncherState::selector(live(&[1]));
        assert!(state.set_query("/b ", &[], &cx));
        assert_eq!((state.mode, state.query.text()), (None, "/b "));
        state.enter_mode(Mode::Files, "", &[], &cx);
        assert_eq!(state.mode, None);
    }

    #[test]
    fn the_web_mode_has_one_row_once_something_is_typed() {
        let cx = Context::empty();
        let mut state = typed("/n ", &[], &[]);
        assert!(state.rows.is_empty());
        assert_eq!(state.note(), Some(copy::LAUNCHER_NOTE_WEB));
        state.set_query(" rust lifetimes ", &[], &cx);
        assert_eq!(
            state.rows,
            [Row::Web {
                query: "rust lifetimes".to_owned()
            }]
        );
        assert_eq!(state.note(), None);
    }

    #[test]
    fn the_clipboard_mode_says_why_it_has_no_rows() {
        let filled = clipboard(&["cargo build", "other"]);
        let off = Context {
            clipboard: &filled,
            ..Context::empty()
        };
        let mut state = LauncherState::new(HashMap::new(), None);
        state.set_query("/p ", &[], &off);
        assert!(state.rows.is_empty(), "the duty is off: nothing is shown");
        assert_eq!(state.note(), Some(copy::LAUNCHER_NOTE_CLIPBOARD_OFF));

        let on = Context {
            clipboard_on: true,
            ..off
        };
        state.update(&[], &on);
        assert_eq!(ids(&state), ["c0", "c1"]);
        assert_eq!((state.note(), state.clip_snapshot), (None, 7));
        state.set_query("CARGO", &[], &on);
        assert_eq!(ids(&state), ["c0"]);
        state.set_query("absent", &[], &on);
        assert_eq!((state.rows.len(), state.note()), (0, None));

        let mut paused = filled.clone();
        paused.apply(crate::clipboard::worker::ClipboardEvent::Paused(true));
        state.update(
            &[],
            &Context {
                clipboard: &paused,
                ..on
            },
        );
        assert_eq!(state.note(), Some(copy::LAUNCHER_NOTE_CLIPBOARD_PAUSED));
        assert!(state.rows.is_empty());

        let empty = ClipboardState::default();
        state.update(
            &[],
            &Context {
                clipboard: &empty,
                ..on
            },
        );
        assert_eq!(state.note(), Some(copy::LAUNCHER_NOTE_CLIPBOARD_EMPTY));
    }

    fn file(name: &str) -> FileHit {
        FileHit {
            path: std::path::PathBuf::from("/home/test").join(name),
            name: name.to_owned(),
            parent: "~".to_owned(),
            kind: search::files::Kind::Other,
        }
    }

    fn files_state(query: &str) -> LauncherState {
        let mut state = LauncherState::new(HashMap::new(), None);
        state.enter_mode(Mode::Files, query, &[], &Context::empty());
        state
    }

    fn paths(state: &LauncherState) -> Vec<&str> {
        state
            .rows
            .iter()
            .filter_map(|row| match row {
                Row::File(hit) => Some(hit.name.as_str()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_files_mode_without_a_term_shows_its_help_and_no_rows() {
        let mut state = files_state("");
        assert_eq!(state.note(), Some(copy::LAUNCHER_NOTE_FILES));
        // An earlier answer never shows for a query with nothing to find.
        state.set_file_hits(vec![file("a")]);
        assert!(state.rows.is_empty());
        assert_eq!(state.note(), Some(copy::LAUNCHER_NOTE_FILES));
    }

    #[test]
    fn the_files_mode_says_what_a_query_with_no_row_waits_for() {
        let mut state = files_state("informe");
        assert_eq!(state.note(), None, "no phase: the plain no-results line");
        assert!(state.set_files_phase(FilesPhase::Waiting));
        assert_eq!(state.note(), Some(""), "nothing flashes before 150 ms");
        assert!(state.set_files_phase(FilesPhase::Searching));
        assert_eq!(state.note(), Some(copy::LAUNCHER_NOTE_SEARCHING));
        assert!(!state.set_files_phase(FilesPhase::Searching));
        assert!(state.set_files_phase(FilesPhase::GaveUp));
        assert_eq!(state.note(), None, "given up: the plain line");
        assert!(state.set_files_phase(FilesPhase::Unavailable));
        assert_eq!(state.note(), Some(copy::LAUNCHER_NOTE_FILES_UNAVAILABLE));
        // Rows, when there are, say nothing.
        state.set_files_phase(FilesPhase::Searching);
        state.set_file_hits(vec![file("informe.txt")]);
        assert_eq!(paths(&state), ["informe.txt"]);
        assert_eq!(state.note(), None);
    }

    #[test]
    fn arriving_file_rows_keep_the_selected_row_wherever_it_is() {
        let mut state = files_state("a");
        state.set_file_hits(vec![file("one"), file("two"), file("three")]);
        state.selected = 1;
        assert_eq!(
            state.set_file_hits(vec![file("zero"), file("one"), file("two")]),
            Refresh::Changed
        );
        assert_eq!((state.selected, paths(&state)[state.selected]), (2, "two"));
        // The same rows change nothing.
        assert_eq!(
            state.set_file_hits(vec![file("zero"), file("one"), file("two")]),
            Refresh::Same
        );
        // The row left: the first is selected.
        assert_eq!(state.set_file_hits(vec![file("nine")]), Refresh::Lost);
        assert_eq!(state.selected, 0);
    }

    #[test]
    fn a_file_is_the_same_row_by_its_path_and_an_emoji_by_its_glyph() {
        let mut moved = file("one");
        moved.parent = "~/elsewhere".to_owned();
        assert!(same_row(&Row::File(file("one")), &Row::File(moved)));
        assert!(!same_row(&Row::File(file("one")), &Row::File(file("two"))));
        let hits = emoji::hits("corazon");
        assert!(hits.len() > 2);
        assert!(same_row(&Row::Emoji(hits[0]), &Row::Emoji(hits[0])));
        assert!(!same_row(&Row::Emoji(hits[0]), &Row::Emoji(hits[1])));
        assert!(!same_row(&Row::File(file("one")), &Row::Emoji(hits[0])));
    }

    #[test]
    fn the_emoji_mode_lists_the_table_and_a_query_keeps_what_it_names() {
        let all = typed("/e ", &[], &[]);
        assert_eq!(all.rows.len(), emoji::hits("").len());
        assert!(all.rows.len() > 1000);
        assert_eq!(all.note(), None);
        let found = typed("/e corazon", &[], &[]);
        assert!(found.rows.iter().all(|row| matches!(row, Row::Emoji(_))));
        assert!(found
            .rows
            .iter()
            .any(|row| matches!(row, Row::Emoji(hit) if hit.glyph == "\u{2764}\u{fe0f}")));
        let none = typed("/e zzqqzz", &[], &[]);
        assert!(none.rows.is_empty());
        assert_eq!(none.note(), None, "the plain no-results line");
        // Outside a mode there is no note.
        assert_eq!(typed("zzz", &[], &[]).note(), None);
    }

    #[test]
    fn the_windows_are_cut_to_four_after_the_scattered_ones_are_dropped() {
        // Four titles hold "pug" only as scattered letters, then one holds
        // it whole inside a word: only that one belongs in the search.
        let mut windows: Vec<_> = (0..4)
            .map(|i| niri_window(i, 10, &format!("apxuxg {i}"), "app"))
            .collect();
        windows.push(niri_window(9, 10, "xpugx", "app"));
        let state = searched("pug", &[], &model(windows));
        assert_eq!(ids(&state), ["w9"]);
        // Six that answer plainly are still cut to four.
        let many = model(
            (0..6)
                .map(|i| niri_window(i, 10, &format!("xpugx {i}"), "app"))
                .collect(),
        );
        assert_eq!(searched("pug", &[], &many).rows.len(), windows::MAX_WINDOWS);
        // Three switch names start with "n" or have a word that does; two
        // are listed.
        let named = typed("o", &[], &[]);
        assert!(named.rows.is_empty(), "no switch has a word starting so");
        let named = typed("n", &[], &[]);
        assert_eq!(named.rows.len(), actions::MAX_ACTIONS);
    }

    #[test]
    fn a_refresh_keeps_the_selection_on_its_row() {
        // A window row appears above the selected application.
        let index = [entry("walker", "Pug walker")];
        let none = model(Vec::new());
        let mut state = searched("pug", &index, &none);
        assert_eq!(ids(&state), ["walker.desktop"]);
        let with = model(vec![niri_window(3, 10, "Pug", "app")]);
        let cx = Context {
            model: Some(&with),
            ..Context::empty()
        };
        let outcome = state.refresh(&index, &cx);
        assert_eq!(ids(&state), ["w3", "walker.desktop"]);
        assert_eq!((state.selected, outcome), (1, Refresh::Changed));
        // The same again changes nothing.
        assert_eq!(state.refresh(&index, &cx), Refresh::Same);
        // The selected window goes: the first row, and the caller is told.
        state.selected = 0;
        assert_eq!(state.refresh(&index, &Context::empty()), Refresh::Lost);
        assert_eq!(
            (ids(&state), state.selected),
            (vec!["walker.desktop".to_owned()], 0)
        );

        // The clipboard mode: a new entry on top moves the selected one down.
        let before = clipboard(&["first", "second"]);
        let on = Context {
            clipboard: &before,
            clipboard_on: true,
            ..Context::empty()
        };
        let mut clips = LauncherState::new(HashMap::new(), None);
        clips.set_query("/p ", &[], &on);
        clips.move_selection(1);
        let after = clipboard(&["zero", "first", "second"]);
        let outcome = clips.refresh(
            &[],
            &Context {
                clipboard: &after,
                ..on
            },
        );
        assert_eq!((clips.selected, outcome), (2, Refresh::Changed));
        assert!(matches!(
            clips.chosen(),
            Some(Row::Clip(ClipHit::Text { index: 2, preview })) if preview == "second"
        ));
    }

    #[test]
    fn a_refresh_answers_again_without_preparing_the_index_again() {
        let first = [entry("aa", "Gg")];
        let mut renamed = entry("aa", "Gg");
        renamed.name = "Hh".to_owned();
        let cx = Context::empty();
        let mut state = typed("g", &first, &[]);
        assert_eq!(ids(&state), ["aa.desktop"]);
        // The same ids: the prepared names stay, so the old name answers.
        state.refresh(std::slice::from_ref(&renamed), &cx);
        assert_eq!(ids(&state), ["aa.desktop"]);
        // A new index is prepared whole.
        state.update(std::slice::from_ref(&renamed), &cx);
        assert!(state.rows.is_empty());
    }
}
