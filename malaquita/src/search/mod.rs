//! The results of the search field (or of a category): one mixed list, applications with a
//! card first, then packages, with the AUR joining when `paru` answers. The search runs on a
//! worker; only the newest ticket's answer is kept.

use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use celestina_app::{
    controls::{segment_key, segmented},
    list::{list, ListOutcome, ListState, Rows},
    wheel_key, TickCx, UiEvent, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key, View};
use malaquita_core::{
    aur::{self, AurError, AurRow},
    search::{self, Hit, Scope},
};

use crate::{
    copy,
    rows::{hit_row, row_key},
    source::{Library, Source},
    widgets::{blank, hint, style, TALL_ROW},
};

pub const ROW: &str = "malaquita-hit";
/// A word typed in the field searches once this long passes without another key.
pub const DEBOUNCE: Duration = Duration::from_millis(250);
/// The bar over the list (the switch and the count) and the room under it.
const BAR_HEIGHT: f32 = 38.0;

/// What the list shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Applications with a catalog card.
    Apps,
    /// Applications first, then every package and the AUR.
    All,
}

/// Where the AUR part of the answer stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AurState {
    /// No `paru`: the AUR is left out and a line says so.
    Hidden,
    /// Not asked for this query (the list shows apps only).
    Idle,
    Loading,
    Done,
    Failed,
}

/// The local answer of a search worker.
#[derive(Debug)]
pub struct Found {
    pub ticket: u64,
    pub hits: Vec<Hit>,
}

/// The AUR answer of a search worker.
#[derive(Debug)]
pub struct AurFound {
    pub ticket: u64,
    pub result: Result<Vec<AurRow>, AurFailure>,
}

/// Why the AUR rows are missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AurFailure {
    /// There is no `paru`.
    Missing,
    Failed,
}

/// What a started search hands the window to run on a worker.
#[derive(Clone, Debug)]
pub struct Begin {
    pub ticket: u64,
    pub latest: Arc<AtomicU64>,
    pub query: String,
    pub category: Option<&'static str>,
    /// The AUR answer is wanted too.
    pub aur: bool,
}

/// What a click on the results asks the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Open the card of this hit.
    OpenCard(String),
    /// Open the technical card of a package with no catalog entry.
    OpenPackage(String),
    /// The switch moved; true when the AUR rows must now be fetched.
    Mode { fetch_aur: bool },
}

/// A row without a catalog entry is a package: its name must not resolve through an
/// application that happens to share it.
fn open_action(hit: &Hit) -> Action {
    if hit.has_card {
        Action::OpenCard(hit.id.clone())
    } else {
        Action::OpenPackage(hit.id.clone())
    }
}

/// The page's state.
#[derive(Debug)]
pub struct Search {
    pub mode: Mode,
    pub aur: AurState,
    pub category: Option<&'static str>,
    query: String,
    typed: Option<(String, Instant)>,
    ticket: u64,
    latest: Arc<AtomicU64>,
    loading: bool,
    local: Vec<Hit>,
    aur_rows: Vec<AurRow>,
    merged: Vec<Hit>,
    apps: usize,
    list: ListState,
    aur_available: bool,
}

impl Search {
    pub fn new(aur_available: bool) -> Search {
        Search {
            mode: Mode::All,
            aur: if aur_available {
                AurState::Idle
            } else {
                AurState::Hidden
            },
            category: None,
            query: String::new(),
            typed: None,
            ticket: 0,
            latest: Arc::new(AtomicU64::new(0)),
            loading: false,
            local: Vec::new(),
            aur_rows: Vec::new(),
            merged: Vec::new(),
            apps: 0,
            list: ListState::new(),
            aur_available,
        }
    }

    /// The query the results are for.
    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn loading(&self) -> bool {
        self.loading
    }

    /// The rows the switch shows.
    pub fn shown(&self) -> &[Hit] {
        match self.mode {
            Mode::Apps => &self.merged[..self.apps.min(self.merged.len())],
            Mode::All => &self.merged,
        }
    }

    /// How many of the shown rows are applications with a card.
    pub fn app_count(&self) -> usize {
        self.apps
    }

    /// The title of the page: the category's name or the query.
    pub fn title(&self) -> String {
        match self.category {
            Some(key) => copy::category::title(key).to_owned(),
            None => copy::search::results_title(&self.query),
        }
    }

    /// The status line after the title.
    pub fn status(&self) -> String {
        if self.loading {
            return copy::search::SEARCHING.to_owned();
        }
        String::new()
    }

    /// A word was typed in the field at `now`.
    pub fn typed(&mut self, text: &str, now: Instant) {
        self.typed = Some((text.to_owned(), now + DEBOUNCE));
    }

    /// Return in the field: the typed word searches at once.
    pub fn take_typed(&mut self) -> Option<String> {
        self.typed.take().map(|(text, _)| text)
    }

    /// Time passes: a typed word whose wait is over is handed back to search.
    pub fn settle(&mut self, now: Instant) -> Option<String> {
        match &self.typed {
            Some((_, at)) if now >= *at => self.take_typed(),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn settle_for_test(&mut self, now: Instant) -> Option<String> {
        self.settle(now)
    }

    pub fn waiting(&self) -> bool {
        self.typed.is_some()
    }

    /// Starts a search for `query` (or the category's list): the answers of older tickets
    /// are dropped from here on.
    pub fn begin(&mut self, query: String, category: Option<&'static str>) -> Begin {
        self.ticket += 1;
        self.latest.store(self.ticket, Ordering::Relaxed);
        self.query = query.clone();
        self.category = category;
        if category.is_some() {
            self.mode = Mode::Apps;
        }
        self.loading = true;
        self.local.clear();
        self.aur_rows.clear();
        self.list = ListState::new();
        self.aur = if self.aur_available {
            AurState::Idle
        } else {
            AurState::Hidden
        };
        let aur = self.mode == Mode::All && self.aur_available && category.is_none();
        if aur {
            self.aur = AurState::Loading;
        }
        self.rebuild();
        Begin {
            ticket: self.ticket,
            latest: Arc::clone(&self.latest),
            query,
            category,
            aur,
        }
    }

    /// Asks the same search again without emptying it: rows, scroll and AUR answer stay
    /// until the new ones arrive.
    pub fn refresh(&mut self) -> Begin {
        self.ticket += 1;
        self.latest.store(self.ticket, Ordering::Relaxed);
        Begin {
            ticket: self.ticket,
            latest: Arc::clone(&self.latest),
            query: self.query.clone(),
            category: self.category,
            // An AUR answer still on its way now carries an old ticket.
            aur: self.aur == AurState::Loading,
        }
    }

    /// A worker's local answer; false when it was an older search's.
    pub fn found(&mut self, found: Found) -> bool {
        if found.ticket != self.ticket {
            return false;
        }
        self.local = found.hits;
        self.loading = false;
        self.rebuild();
        true
    }

    /// A worker's AUR answer; false when it was an older search's.
    pub fn aur_found(&mut self, found: AurFound) -> bool {
        if found.ticket != self.ticket {
            return false;
        }
        match found.result {
            Ok(rows) => {
                self.aur_rows = rows;
                self.aur = AurState::Done;
            }
            Err(AurFailure::Missing) => self.aur = AurState::Hidden,
            Err(AurFailure::Failed) => self.aur = AurState::Failed,
        }
        self.rebuild();
        true
    }

    /// The switch moved to `mode`; true when the AUR rows have to be fetched now.
    pub fn set_mode(&mut self, mode: Mode) -> bool {
        if mode == self.mode {
            return false;
        }
        self.mode = mode;
        self.list = ListState::new();
        let fetch = mode == Mode::All
            && self.aur == AurState::Idle
            && self.category.is_none()
            && !self.query.is_empty();
        if fetch {
            self.aur = AurState::Loading;
        }
        fetch
    }

    /// Leaves the search: its answers are dropped and nothing is shown for it.
    pub fn reset(&mut self) {
        self.ticket += 1;
        self.latest.store(self.ticket, Ordering::Relaxed);
        self.query.clear();
        self.typed = None;
        self.category = None;
        self.loading = false;
        self.local.clear();
        self.aur_rows.clear();
        self.merged.clear();
        self.apps = 0;
        self.list = ListState::new();
        self.aur = if self.aur_available {
            AurState::Idle
        } else {
            AurState::Hidden
        };
    }

    /// The search now on screen, as its workers run it; `aur` says the switch is on «Todos».
    pub fn current(&self) -> Begin {
        Begin {
            ticket: self.ticket,
            latest: Arc::clone(&self.latest),
            query: self.query.clone(),
            category: self.category,
            aur: self.mode == Mode::All && self.aur_available && self.category.is_none(),
        }
    }

    fn rebuild(&mut self) {
        let mut merged = self.local.clone();
        self.apps = merged.iter().filter(|hit| hit.has_card).count();
        aur::merge_rows(&mut merged, &self.aur_rows);
        self.merged = merged;
    }

    pub fn list_key() -> Key {
        Key::named("malaquita-search-list")
    }

    pub fn mode_key() -> Key {
        Key::named("malaquita-search-mode")
    }

    /// The wheel, the list's keys, a click on a row or on the switch.
    pub fn event(&mut self, ev: &UiEvent, viewport: f32) -> Option<Action> {
        match ev {
            UiEvent::Scroll(..) => {
                if let UiEvent::Scroll(_, _, dy) = ev {
                    self.list.scroll_mut().wheel(*dy);
                }
                None
            }
            UiEvent::Key(key, listkey, mods) if *key == Self::list_key() => {
                let rows = Rows::Uniform {
                    count: self.shown().len(),
                    height: TALL_ROW,
                };
                let _: ListOutcome = self.list.key(*listkey, *mods, rows, viewport);
                None
            }
            UiEvent::Activate(key) if *key == Self::list_key() => self
                .list
                .cursor()
                .and_then(|at| self.shown().get(at))
                .map(open_action),
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                if let Some(at) = (0..self.shown().len()).find(|at| row_key(ROW, *at) == *key) {
                    self.list.set_cursor(Some(at));
                    return self.shown().get(at).map(open_action);
                }
                for (index, mode) in [Mode::Apps, Mode::All].into_iter().enumerate() {
                    if *key == segment_key(&Self::mode_key(), index) {
                        return Some(Action::Mode {
                            fetch_aur: self.set_mode(mode),
                        });
                    }
                }
                None
            }
            _ => None,
        }
    }

    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.list.scroll_mut().follow(Self::list_key(), cx);
    }

    /// The key the keyboard belongs on when the results show.
    pub fn focus_key(&self) -> Key {
        Self::list_key()
    }

    /// The list's wheel key, for a window that routes the wheel by its node.
    pub fn wheel_key() -> Key {
        wheel_key(Self::list_key())
    }

    /// The viewport the list gets in a page `area_height` tall.
    pub fn viewport(&self, area_height: f32) -> f32 {
        let rows = self.shown().len() as f32 * TALL_ROW;
        let room = (area_height - BAR_HEIGHT - spacing::SM - 2.0 * spacing::CARD_INSET).max(0.0);
        rows.min(room)
    }

    /// The page for an area `area` px.
    pub fn view(&self, area: (f32, f32), cx: &ViewCx<'_>) -> View {
        let theme = cx.theme;
        if self.loading {
            return blank(
                "malaquita-search-loading",
                "loader-circle",
                copy::search::SEARCHING,
                copy::search::SEARCHING_TEXT,
                Vec::new(),
                area,
                theme,
            );
        }
        let shown = self.shown();
        let mut page = view::col(Key::named("malaquita-search-page")).gap(spacing::SM);
        if self.category.is_none() {
            let selected = usize::from(self.mode == Mode::All);
            let counts = copy::search::counts(self.apps, self.merged.len() - self.apps);
            let counts = if self.mode == Mode::All {
                counts
            } else {
                copy::explore::app_count(self.apps)
            };
            let mut bar = view::row(Key::named("malaquita-search-bar")).gap(spacing::MD);
            bar.style.align_items = taffy::AlignItems::CENTER;
            bar = bar
                .child(segmented(
                    Self::mode_key(),
                    &[copy::search::APPS, copy::search::ALL],
                    selected,
                    cx,
                ))
                .child(view::text(
                    Key::named("malaquita-search-count"),
                    &counts,
                    style(
                        theme.type_scale.row_secondary,
                        Weight::Regular,
                        false,
                        Role::TextLo,
                    ),
                ));
            page = page.child(bar.height(BAR_HEIGHT));
        } else {
            let count = copy::explore::app_count(shown.len());
            page = page.child(
                view::row(Key::named("malaquita-search-bar"))
                    .height(BAR_HEIGHT)
                    .child(view::text(
                        Key::named("malaquita-search-count"),
                        &count,
                        style(
                            theme.type_scale.row_secondary,
                            Weight::Regular,
                            false,
                            Role::TextLo,
                        ),
                    )),
            );
        }
        if shown.is_empty() {
            let (title, text) = if self.category.is_some() {
                (
                    copy::search::NOTHING_CATEGORY.to_owned(),
                    copy::search::TRY_OTHER.to_owned(),
                )
            } else {
                (
                    copy::search::nothing_for(&self.query),
                    if self.mode == Mode::Apps {
                        copy::search::TRY_ALL.to_owned()
                    } else {
                        copy::search::TRY_OTHER.to_owned()
                    },
                )
            };
            return page
                .child(blank(
                    "malaquita-search-empty",
                    "search",
                    &title,
                    &text,
                    Vec::new(),
                    (area.0, (area.1 - BAR_HEIGHT - spacing::SM).max(0.0)),
                    theme,
                ))
                .width(area.0);
        }
        let viewport = self.viewport(area.1);
        let inner = area.0 - 2.0 * spacing::CARD_INSET;
        let body = list(
            Self::list_key(),
            &self.list,
            Rows::Uniform {
                count: shown.len(),
                height: TALL_ROW,
            },
            viewport,
            |at| hit_row(ROW, at, &shown[at], inner, false, cx),
        );
        page = page.child(
            celestina_app::controls::card(Key::named("malaquita-search-card"), vec![body], cx)
                .width(area.0),
        );
        if self.mode == Mode::All && self.category.is_none() {
            let note = match self.aur {
                AurState::Hidden => Some(copy::search::NO_PARU),
                AurState::Failed => Some(copy::search::AUR_FAILED),
                AurState::Loading => Some(copy::search::AUR_LOADING),
                AurState::Idle | AurState::Done => None,
            };
            if let Some(note) = note {
                page = page.child(hint(
                    Key::named("malaquita-search-note"),
                    "info",
                    note,
                    area.0,
                    theme,
                ));
            }
        }
        page.width(area.0)
    }
}

/// The worker's job for the local rows: the catalog and the repositories, or the category's
/// applications. Blocks on the package database.
pub fn run_local(source: &dyn Source, library: Option<&Library>, begin: &Begin) -> Found {
    let stale = || begin.latest.load(Ordering::Relaxed) != begin.ticket;
    let empty = Found {
        ticket: begin.ticket,
        hits: Vec::new(),
    };
    let Some(library) = library else {
        return empty;
    };
    if stale() {
        return empty;
    }
    let db = match source.db() {
        Ok(db) => db,
        Err(error) => {
            eprintln!("malaquita: the package databases did not open: {error}");
            return empty;
        }
    };
    let hits = match begin.category {
        Some(key) => {
            let mut hits: Vec<Hit> = library
                .catalog
                .apps()
                .iter()
                .filter(|entry| entry.categories.iter().any(|c| c == key))
                .filter_map(|entry| malaquita_core::search::app_hit(entry, &*db))
                .collect();
            hits.sort_by_key(|hit| hit.name.to_lowercase());
            hits
        }
        None => search::search(&library.catalog, &*db, &begin.query, Scope::All),
    };
    Found {
        ticket: begin.ticket,
        hits,
    }
}

/// The worker's job for the AUR rows.
pub fn run_aur(source: &dyn Source, begin: &Begin) -> AurFound {
    if begin.latest.load(Ordering::Relaxed) != begin.ticket {
        return AurFound {
            ticket: begin.ticket,
            result: Ok(Vec::new()),
        };
    }
    let result = source
        .aur_search(&begin.query)
        .map_err(|error| match error {
            AurError::NoParu => AurFailure::Missing,
            other => {
                eprintln!("malaquita: the AUR search failed: {other}");
                AurFailure::Failed
            }
        });
    AurFound {
        ticket: begin.ticket,
        result,
    }
}

#[cfg(test)]
mod open_tests {
    use malaquita_core::search::Origin;

    use super::*;

    #[test]
    fn a_row_without_a_card_opens_the_package() {
        let origin = Origin::Repo {
            repo: "extra".into(),
        };
        let mut hit = Hit {
            id: "deluge".into(),
            name: "deluge".into(),
            summary: String::new(),
            icon: None,
            has_card: false,
            package: Some("deluge".into()),
            installed: true,
            origins: vec![origin.clone()],
            recommended: origin,
        };
        assert_eq!(open_action(&hit), Action::OpenPackage("deluge".into()));
        hit.has_card = true;
        assert_eq!(open_action(&hit), Action::OpenCard("deluge".into()));
    }
}
