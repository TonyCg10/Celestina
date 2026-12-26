//! The application: one window, the side list of five sections, the top bar with the
//! always-there search field, and the page of the selected section or the screen over it
//! (the results of a search, an application's card).

use std::{
    cell::Cell,
    sync::Arc,
    time::{Duration, Instant},
};

use celestina_app::{
    controls::{icon_button, text_field, Label},
    nav::{self, Section as NavSection},
    topbar, App, AppCx, FieldId, Key, Notice, NoticeKind, Shortcut, TickCx, UiEvent, View, ViewCx,
    WindowOptions,
};
use celestina_paint::IconThemes;
use celestina_tokens::generated::{size, spacing};
use celestina_ui::view;
use malaquita_core::{install::HelperState, run::RunEvent};
use taffy::{AlignItems, LengthPercentage};

use crate::{
    args::Open,
    card::{self, CardLoaded, CardPage},
    copy,
    dialogs::{Dialog, DialogAction, RemoveConfirm},
    explore::{self, Explore, ExploreData},
    installed::plan::removal_plan,
    jobs::{Job, JobError},
    panel::{
        run::{run_job, RunMsg},
        Panel, PanelAction, Started,
    },
    search::{self, AurFound, Found, Search},
    section::{PageRequest, Section, SectionMessage, SectionView},
    source::{Env, Library, Operate, OperateKind, Source},
    widgets::page_area,
};

/// How long progress lines are held back so a burst is one redraw.
const POST_EVERY: Duration = Duration::from_millis(60);

/// A line over the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Say {
    pub text: String,
    pub kind: NoticeKind,
}

impl Say {
    fn error(text: impl Into<String>) -> Option<Say> {
        Some(Say {
            text: text.into(),
            kind: NoticeKind::Error,
        })
    }

    fn info(text: impl Into<String>) -> Option<Say> {
        Some(Say {
            text: text.into(),
            kind: NoticeKind::Info,
        })
    }
}

/// What a card's or a row's request becomes.
#[derive(Debug)]
pub enum Resolved {
    Job(Job),
    Plan(RemoveConfirm),
}

/// The prefix of the keys the toolkit's side list and top bar give their nodes.
const PREFIX: &str = "malaquita";

/// The search field of the top bar.
pub const SEARCH: FieldId = FieldId(0x6d61);

/// The widest the search field gets, and the narrowest.
const FIELD_MAX: f32 = 300.0;
const FIELD_MIN: f32 = 170.0;

/// The section whose item of the side list is keyed `key`.
pub fn nav_section(key: Key) -> Option<Section> {
    nav::section_of(PREFIX, &Section::ALL, key)
}

/// What the screen over the selected section shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// The selected section's own page.
    Section,
    /// The results of the search field, or of a category.
    Search,
    /// An application's or package's card.
    Card,
}

/// What the workers, the loop's setup and the hand-off send to the window.
#[derive(Debug)]
pub enum Message {
    /// The loop runs: read the catalog.
    Start,
    /// A second launch asked this window to come forward.
    Activate,
    /// A second launch (or the command line) asked for a page or a search.
    Open(Open),
    /// The catalog and Explorar's data are read.
    Loaded(Box<Loaded>),
    /// A search worker's local answer.
    Found(Found),
    /// A search worker's AUR answer.
    AurFound(AurFound),
    /// A card worker's answer.
    Card(CardLoaded),
    /// A request became a job or a removal plan, or failed to.
    Resolved(Result<Resolved, String>),
    /// What a running job reports.
    Run { id: u64, msgs: Vec<RunMsg> },
    /// The helper was checked.
    Helper(HelperState),
    /// Barita was asked to open.
    BaritaOpened(Result<(), String>),
    /// The browser or the terminal was asked to open.
    Launched(Result<(), String>),
    /// A worker's message for a page of a later chunk.
    Section(SectionMessage),
    /// A card's button asks for an operation.
    Operate(Operate),
}

/// What the load worker brings.
#[derive(Debug)]
pub struct Loaded {
    pub library: Arc<Library>,
    pub explore: ExploreData,
}

/// The size the window opens at, and the smallest it takes. Token candidates: no token names a
/// window size.
const OPEN_SIZE: (u32, u32) = (1000, 680);
const MIN_SIZE: (u32, u32) = (640, 420);

/// How the window opens. It looks names up in the user's icon theme as well as the suite's
/// icons: the cards show each application's own icon.
pub fn window_options(exit_after: Option<Duration>, metrics: bool) -> WindowOptions {
    WindowOptions {
        app_id: crate::activation::NAME.0,
        title: copy::APP_NAME.to_owned(),
        size: OPEN_SIZE,
        min_size: Some(MIN_SIZE),
        max_size: None,
        shortcuts: shortcuts(),
        exit_after,
        metrics,
        icon_themes: IconThemes::System,
        start_hidden: false,
        drop_mime: None,
    }
}

/// The xkb keysym of the digit `0`: the digits' keysyms are their ASCII codes.
const KEYSYM_DIGIT_ZERO: u32 = 0x30;

/// Ctrl+1 to Ctrl+5, one per section; Ctrl only.
pub fn shortcuts() -> Vec<Shortcut> {
    Section::ALL
        .into_iter()
        .map(|section| Shortcut {
            id: section.shortcut_id(),
            keysym: KEYSYM_DIGIT_ZERO + u32::from(section.shortcut_id()),
            ctrl: true,
            shift: false,
            alt: false,
        })
        .collect()
}

/// The key of the top bar's back button.
pub fn back_key() -> Key {
    Key::named("malaquita-back")
}

/// The key of the search field's node.
pub fn search_key() -> Key {
    Key::named("malaquita-search")
}

/// The area a page fills.
pub fn main_key() -> Key {
    Key::named("malaquita-main")
}

/// The one `App` value of the window.
pub struct Malaquita {
    section: Section,
    screen: Screen,
    /// Where Back goes, most recent last.
    back: Vec<Screen>,
    env: Env,
    library: Option<Arc<Library>>,
    explore: Explore,
    search: Search,
    card: CardPage,
    /// Installed, Updates, Maintenance, History.
    pages: [Box<dyn SectionView>; 4],
    panel: Panel,
    /// The confirmation over the window, if any.
    dialog: Option<Dialog>,
    helper: Option<HelperState>,
    log_sections: bool,
    /// The text the field has to show once it exists (a `--search` or the clearing).
    field: Option<String>,
    /// The page area of the last frame, for the list's keys.
    area: Cell<(f32, f32)>,
}

impl Malaquita {
    /// A window on Explorar reading `env`'s source.
    pub fn new(env: Env) -> Malaquita {
        let aur = env.source.aur_available();
        Malaquita {
            section: Section::Explore,
            screen: Screen::Section,
            back: Vec::new(),
            explore: Explore::new(),
            search: Search::new(aur),
            card: CardPage::new(),
            pages: [
                crate::installed::page(&env),
                crate::updates::page(&env),
                crate::maintenance::page(&env),
                crate::history::page(&env),
            ],
            env,
            panel: Panel::new(),
            dialog: None,
            helper: None,
            library: None,
            log_sections: false,
            field: None,
            area: Cell::new((0.0, 0.0)),
        }
    }

    /// Says on stderr which section is shown whenever it changes.
    #[must_use]
    pub fn logging_sections(mut self, on: bool) -> Malaquita {
        self.log_sections = on;
        self
    }

    pub fn env(&self) -> &Env {
        &self.env
    }

    /// The selected section.
    pub fn section(&self) -> Section {
        self.section
    }

    /// What the window shows over the section.
    pub fn screen(&self) -> Screen {
        self.screen
    }

    pub fn search(&self) -> &Search {
        &self.search
    }

    pub fn card(&self) -> &CardPage {
        &self.card
    }

    /// Moves the results' switch without a click: for the tests' set-up.
    #[cfg(test)]
    pub fn search_mode_for_test(&mut self, mode: search::Mode) {
        self.search.set_mode(mode);
    }

    #[cfg(test)]
    pub fn search_settle_for_test(&mut self, now: std::time::Instant) -> Option<String> {
        self.search.settle_for_test(now)
    }

    pub fn explore(&self) -> &Explore {
        &self.explore
    }

    fn other_page(&self, section: Section) -> Option<&dyn SectionView> {
        section
            .index()
            .checked_sub(1)
            .and_then(|at| self.pages.get(at))
            .map(|page| &**page)
    }

    fn other_page_mut(&mut self, section: Section) -> Option<&mut Box<dyn SectionView>> {
        section
            .index()
            .checked_sub(1)
            .and_then(|at| self.pages.get_mut(at))
    }

    /// Selects `section` and leaves any search or card; true when something changed.
    pub fn select(&mut self, section: Section) -> bool {
        let moved = section != self.section || self.screen != Screen::Section;
        if !moved {
            return false;
        }
        if section != self.section && self.log_sections {
            eprintln!("malaquita: section {}", section.slug());
        }
        self.section = section;
        self.screen = Screen::Section;
        self.back.clear();
        self.leave_search();
        if let Some(page) = self.other_page_mut(section) {
            page.shown();
        }
        true
    }

    /// Ctrl+`n`: true when it selected another section.
    pub fn shortcut_selects(&mut self, id: u16) -> bool {
        Section::from_shortcut(id).is_some_and(|section| self.select(section))
    }

    /// The search is over: its answers are dropped and the field empties.
    fn leave_search(&mut self) {
        if !self.search.query().is_empty()
            || self.search.category.is_some()
            || self.search.waiting()
        {
            self.search.reset();
            self.field = Some(String::new());
        }
    }

    /// The page and search a hand-off or the command line asks for.
    pub fn open(&mut self, open: &Open) {
        if let Some(section) = open.page {
            self.select(section);
        }
        if let Some(text) = &open.search {
            self.field = Some(text.clone());
            self.start_search(text.trim().to_owned());
        }
    }

    /// Back one screen: the card to the results, the results to the section.
    pub fn go_back(&mut self) -> bool {
        let Some(screen) = self.back.pop() else {
            return false;
        };
        if self.screen == Screen::Search && screen != Screen::Search {
            self.leave_search();
        }
        self.screen = screen;
        true
    }

    /// The words of the field changed (or Enter): searches now or after the wait.
    pub fn typed(&mut self, text: &str, now: std::time::Instant, at_once: bool) {
        let text = text.trim();
        if text.is_empty() {
            self.search.take_typed();
            if self.screen == Screen::Search && self.search.category.is_none() {
                self.go_back();
            }
            return;
        }
        self.search.typed(text, now);
        if at_once {
            if let Some(query) = self.search.take_typed() {
                self.start_search(query);
            }
        }
    }

    /// Shows the results for `query`, starting the workers.
    pub fn start_search(&mut self, query: String) {
        if self.screen != Screen::Search {
            self.back.push(self.screen);
            self.screen = Screen::Search;
        }
        let begin = self.search.begin(query, None);
        self.spawn_search(begin);
    }

    fn spawn_search(&mut self, begin: search::Begin) {
        let Some(library) = self.library.clone() else {
            // The catalog is still loading: `Loaded` restarts the search.
            return;
        };
        let source = Arc::clone(&self.env.source);
        let local = begin.clone();
        if let Err(error) = self.env.workers.spawn(
            move || search::run_local(&*source, Some(&library), &local),
            Message::Found,
        ) {
            eprintln!("malaquita: no thread for the search: {error}");
        }
        if begin.aur {
            self.spawn_aur(begin);
        }
    }

    fn spawn_aur(&mut self, begin: search::Begin) {
        let source = Arc::clone(&self.env.source);
        if let Err(error) = self
            .env
            .workers
            .spawn(move || search::run_aur(&*source, &begin), Message::AurFound)
        {
            eprintln!("malaquita: no thread for the AUR search: {error}");
        }
    }

    /// Lists the applications of the category `key`.
    pub fn open_category(&mut self, key: &'static str) {
        if self.screen != Screen::Search {
            self.back.push(self.screen);
            self.screen = Screen::Search;
        }
        let begin = self.search.begin(String::new(), Some(key));
        self.spawn_search(begin);
    }

    /// Shows the card of `id`, reading it on a worker.
    pub fn open_card(&mut self, id: &str) {
        self.show_card(id, false);
    }

    /// Shows the card of the package `name`, even when an application has the same id.
    pub fn open_package(&mut self, name: &str) {
        self.show_card(name, true);
    }

    fn show_card(&mut self, id: &str, package: bool) {
        if self.screen != Screen::Card {
            self.back.push(self.screen);
            self.screen = Screen::Card;
        }
        self.card.package = package;
        let ticket = self.card.begin(id);
        self.read_card(ticket, id);
    }

    /// Reads the open card again, keeping what the person chose on it: a job changed it.
    fn reload_card(&mut self) {
        if (self.screen != Screen::Card && !self.back.contains(&Screen::Card))
            || self.card.id.is_empty()
        {
            return;
        }
        let ticket = self.card.reload();
        let id = self.card.id.clone();
        self.read_card(ticket, &id);
    }

    fn read_card(&self, ticket: u64, id: &str) {
        let source = Arc::clone(&self.env.source);
        let library = if self.card.package {
            None
        } else {
            self.library.clone()
        };
        let id = id.to_owned();
        if let Err(error) = self.env.workers.spawn(
            move || CardLoaded {
                ticket,
                card: card::load(&*source, library.as_deref(), &id).map(Box::new),
            },
            Message::Card,
        ) {
            eprintln!("malaquita: no thread for the card: {error}");
        }
    }

    /// Runs the search on screen again: a job changed which results are installed.
    fn refresh_search(&mut self) {
        if self.screen != Screen::Search && !self.back.contains(&Screen::Search) {
            return;
        }
        let current = self.search.current();
        if current.query.is_empty() && current.category.is_none() {
            return;
        }
        let begin = self.search.refresh();
        self.spawn_search(begin);
    }

    /// A running operation: the window asks before it closes. True when it did.
    pub fn ask_close(&mut self) -> bool {
        let running = self.panel.running();
        if running {
            self.dialog = Some(Dialog::Close);
        }
        running
    }

    pub fn panel(&self) -> &Panel {
        &self.panel
    }

    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    pub fn helper(&self) -> Option<&HelperState> {
        self.helper.as_ref()
    }

    /// Works out what `request` needs (the package of an application, the plan of a removal)
    /// on a worker; the answer is a [`Message::Resolved`].
    pub fn operate(&mut self, request: Operate) {
        let source = Arc::clone(&self.env.source);
        let library = self.library.clone();
        if let Err(error) = self.env.workers.spawn(
            move || resolve(&*source, library.as_deref(), &request),
            Message::Resolved,
        ) {
            eprintln!("malaquita: no thread for the operation: {error}");
        }
    }

    /// Queues `job`, or says why it cannot run: the helper is not there or not safe.
    pub fn enqueue(&mut self, job: Job) -> Option<Say> {
        if job.needs_helper() {
            if let Some(text) = self.helper.as_ref().and_then(copy::helper::note) {
                return Say::error(text);
            }
        }
        let queued = self.panel.current().is_some();
        if let Some(started) = self.panel.enqueue(job) {
            self.spawn_run(started);
        } else if queued {
            return Say::info(copy::notice::QUEUED);
        }
        None
    }

    /// Runs a started job on a worker, its messages batched.
    fn spawn_run(&mut self, started: Started) {
        let source = Arc::clone(&self.env.source);
        let Started { id, job, control } = started;
        let result = self.env.workers.spawn_stream(move |post| {
            let mut held: Vec<RunMsg> = Vec::new();
            let mut last = Instant::now();
            let send = |msg: RunMsg, held: &mut Vec<RunMsg>, last: &mut Instant| {
                let urgent = !matches!(
                    &msg,
                    RunMsg::Event(RunEvent::Event(
                        malaquita_proto::Event::Progress { .. }
                            | malaquita_proto::Event::Log { .. }
                    ))
                );
                held.push(msg);
                if urgent || last.elapsed() >= POST_EVERY {
                    let _ = post(Message::Run {
                        id,
                        msgs: std::mem::take(held),
                    });
                    *last = Instant::now();
                }
            };
            run_job(&*source, &job, &control, &mut |msg| {
                send(msg, &mut held, &mut last)
            });
            if !held.is_empty() {
                let _ = post(Message::Run { id, msgs: held });
            }
        });
        if !matches!(result, Ok(true)) {
            eprintln!("malaquita: no thread for the operation: {result:?}");
        }
    }

    fn launch(&mut self, work: impl FnOnce(&dyn Source) -> Result<(), String> + Send + 'static) {
        let source = Arc::clone(&self.env.source);
        if let Err(error) = self
            .env
            .workers
            .spawn(move || work(&*source), Message::Launched)
        {
            eprintln!("malaquita: no thread for the launch: {error}");
        }
    }

    fn open_review(&mut self, pkgbase: String) {
        let source = Arc::clone(&self.env.source);
        if let Err(error) = self
            .env
            .workers
            .spawn(move || source.open_review(&pkgbase), Message::BaritaOpened)
        {
            eprintln!("malaquita: no thread for the review: {error}");
        }
    }

    /// What the pages asked for since the last call.
    fn drain_requests(&mut self) -> Option<Say> {
        let mut said = None;
        for at in 0..self.pages.len() {
            for request in self.pages[at].take_requests() {
                let say = match request {
                    PageRequest::Remove(op) => {
                        self.operate(op);
                        None
                    }
                    PageRequest::Run(job) => self.enqueue(job),
                    PageRequest::Confirm(dialog) => {
                        self.dialog = Some(*dialog);
                        None
                    }
                    PageRequest::OpenCard(id) => {
                        self.open_card(&id);
                        None
                    }
                    PageRequest::OpenPackage(name) => {
                        self.open_package(&name);
                        None
                    }
                    PageRequest::OpenUrl(url) => {
                        self.launch(move |source| source.open_url(&url));
                        None
                    }
                    PageRequest::TerminalUpdate => {
                        self.launch(|source| source.terminal_update());
                        None
                    }
                };
                said = said.or(say);
            }
        }
        said
    }

    /// A job reported: the panel moves, and what it changed is read again once it ends.
    fn run_messages(&mut self, id: u64, msgs: Vec<RunMsg>) -> Option<Say> {
        let title = self
            .panel
            .current()
            .filter(|c| c.id == id)
            .map(|c| c.job.title.clone());
        let applied = self.panel.apply(id, msgs);
        let finished = applied.finished?;
        for page in &mut self.pages {
            page.invalidate();
        }
        self.reload_card();
        self.refresh_search();
        if self.screen == Screen::Section {
            let section = self.section;
            if let Some(page) = self.other_page_mut(section) {
                page.shown();
            }
        }
        // The updates count on the side list stays true.
        if self.section != Section::Updates {
            self.pages[Section::Updates.index() - 1].warm();
        }
        if let Some(started) = applied.next {
            self.spawn_run(started);
        }
        (finished == malaquita_proto::Outcome::Done)
            .then(|| title.and_then(|t| Say::info(copy::notice::done(&t))))
            .flatten()
    }

    /// The panel's or a dialog's button; true when it was theirs.
    fn chrome_event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) -> Option<Option<Say>> {
        if self.panel.question().is_some() {
            if matches!(ev, UiEvent::Escape) {
                self.panel.dismiss_question();
                return Some(None);
            }
            return self.panel.answer_event(ev).then_some(None);
        }
        if self.dialog.is_some() {
            let action = Dialog::action(ev)?;
            let dialog = self.dialog.take()?;
            return Some(match (action, dialog) {
                (DialogAction::Cancel, _) => None,
                (DialogAction::Confirm, Dialog::Close) => {
                    cx.quit();
                    None
                }
                (DialogAction::Confirm, other) => {
                    other.job().cloned().and_then(|job| self.enqueue(job))
                }
            });
        }
        match self.panel.event(ev)? {
            PanelAction::Start(started) => {
                self.spawn_run(started);
                Some(None)
            }
            PanelAction::OpenReview(base) => {
                self.open_review(base);
                Some(None)
            }
            PanelAction::Retry(job) => Some(self.enqueue(job)),
            PanelAction::UpgradeAndInstall(names) => {
                Some(self.enqueue(Job::upgrade_and_install(names)))
            }
        }
    }

    fn check_helper(&mut self) {
        let source = Arc::clone(&self.env.source);
        if let Err(error) = self
            .env
            .workers
            .spawn(move || source.helper_state(), Message::Helper)
        {
            eprintln!("malaquita: no thread for the helper check: {error}");
        }
    }

    fn open_barita(&mut self, app_id: String) {
        let source = Arc::clone(&self.env.source);
        if let Err(error) = self.env.workers.spawn(
            move || source.open_in_barita(&app_id),
            Message::BaritaOpened,
        ) {
            eprintln!("malaquita: no thread for Barita: {error}");
        }
    }

    fn start_loading(&mut self) {
        let source = Arc::clone(&self.env.source);
        if let Err(error) = self.env.workers.spawn(
            move || {
                let library = source.load();
                let explore = match source.db() {
                    Ok(db) => explore::build(&library, &*db),
                    Err(error) => {
                        eprintln!("malaquita: the package databases did not open: {error}");
                        ExploreData::default()
                    }
                };
                Loaded {
                    library: Arc::new(library),
                    explore,
                }
            },
            |loaded| Message::Loaded(Box::new(loaded)),
        ) {
            eprintln!("malaquita: no thread for the catalog: {error}");
        }
    }

    /// The catalog arrived: Explorar fills and a waiting search starts.
    pub fn loaded(&mut self, loaded: Loaded) {
        self.library = Some(loaded.library);
        self.explore.loaded(loaded.explore);
        if self.search.loading() {
            let query = self.search.query().to_owned();
            let category = self.search.category;
            let begin = self.search.begin(query, category);
            self.spawn_search(begin);
        }
    }

    /// The title the top bar shows.
    pub fn title(&self) -> String {
        match self.screen {
            Screen::Section => self.section.title().to_owned(),
            Screen::Search => self.search.title(),
            Screen::Card => self.card.title(),
        }
    }

    /// The status line after the title.
    pub fn status(&self) -> Option<String> {
        let text = match self.screen {
            Screen::Section => match self.section {
                Section::Explore => self.explore.status(),
                other => self.other_page(other).and_then(SectionView::status),
            },
            Screen::Search => Some(self.search.status()),
            Screen::Card => None,
        };
        text.filter(|text| !text.is_empty())
    }

    /// The count on the side list's item.
    pub fn badge(&self, section: Section) -> u32 {
        self.other_page(section).map_or(0, SectionView::badge)
    }

    /// What the window itself does with an event; true when it asks for a new frame.
    pub fn handle(&mut self, ev: &UiEvent) -> bool {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                if *key == back_key() {
                    return self.go_back();
                }
                nav_section(*key).is_some_and(|section| self.select(section))
            }
            _ => false,
        }
    }

    /// The whole window for `size`, with `page` as the content of the selected section and `status`
    /// after the title.
    pub fn frame(&self, cx: &ViewCx<'_>, page: View, title: &str, status: Option<&str>) -> View {
        let theme = cx.theme;
        let size_ = cx.size;
        let mode = nav::mode(size_.0);
        let body_height = (size_.1 - spacing::TOP_BAR_HEIGHT).max(0.0);
        let main_width = (size_.0 - nav::width(mode)).max(0.0);
        let screen_index = match self.screen {
            Screen::Section => self.section.index(),
            Screen::Search => Section::ALL.len(),
            Screen::Card => Section::ALL.len() + 1,
        };
        let mut main = view::col(main_key())
            .size(main_width, body_height)
            .padding_sides(0.0, size::WINDOW_MARGIN, size::WINDOW_MARGIN)
            .child(nav::section_page(PREFIX, screen_index, page.grow()).grow());
        if let Some(dock) = self.panel.view(page_area(size_).0, cx) {
            main = main.gap(spacing::SM).child(dock);
        }
        main.style.padding.left = LengthPercentage::length(spacing::SM);
        let body = view::row(Key::named("malaquita-body"))
            .height(body_height)
            .child(nav::side_list_with_badges(
                theme,
                PREFIX,
                &Section::ALL,
                self.section,
                size_.0,
                |section| self.badge(section),
            ))
            .child(main);
        view::col(Key::named("malaquita-root"))
            .size(size_.0, size_.1)
            .child(self.bar(cx, title, status))
            .child(body)
    }

    /// The top bar: the name over the list, the back button and the title with its status, and the
    /// search field at the end.
    fn bar(&self, cx: &ViewCx<'_>, title: &str, status: Option<&str>) -> View {
        let theme = cx.theme;
        let width = cx.size.0;
        let mode = nav::mode(width);
        let mut name = view::row(Key::named("malaquita-brand")).width(nav::width(mode));
        name.style.align_items = AlignItems::CENTER;
        if mode == nav::NavMode::List {
            name.style.padding.left = LengthPercentage::length(size::WINDOW_MARGIN + 12.0);
            name = name.child(view::text(
                Key::named("malaquita-brand-name"),
                copy::APP_NAME,
                celestina_paint::TextStyle {
                    size: theme.type_scale.body,
                    weight: celestina_paint::Weight::Semibold,
                    tabular: false,
                    role: celestina_paint::Role::TextLo,
                },
            ));
        }
        let status = status.map(|text| topbar::status_line(theme, PREFIX, text));
        let mut heading = view::row(Key::named("malaquita-heading-row")).gap(spacing::SM);
        heading.style.align_items = AlignItems::CENTER;
        if self.screen != Screen::Section {
            heading = heading.child(icon_button(
                back_key(),
                "chevron-left",
                Label::new(copy::bar::BACK),
                true,
                cx,
            ));
        }
        heading = heading.child(topbar::title(theme, PREFIX, title, status));
        // The field takes what the title leaves, between its two widths.
        let room = width - nav::width(mode) - 2.0 * spacing::LG - 240.0;
        let field_width = room.clamp(FIELD_MIN, FIELD_MAX);
        let mut spacer = view::row(Key::named("malaquita-bar-spacer")).grow();
        spacer.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
        let field = text_field(
            search_key(),
            SEARCH,
            copy::bar::SEARCH_PLACEHOLDER,
            None,
            true,
            cx,
        )
        .width(field_width);
        let mut bar = view::row(Key::named("malaquita-topbar"))
            .height(spacing::TOP_BAR_HEIGHT)
            .child(name)
            .child(heading)
            .child(spacer)
            .child(field);
        bar.style.align_items = AlignItems::CENTER;
        bar.style.padding.right = LengthPercentage::length(celestina_app_kit::size::corner_inset(
            theme.material.radius_window,
        ));
        bar
    }

    /// The content of the current screen.
    fn content(&self, cx: &ViewCx<'_>) -> View {
        let mut area = page_area(cx.size);
        if self.panel.current().is_some() {
            area.1 = (area.1 - self.panel.height() - spacing::SM).max(0.0);
        }
        self.area.set(area);
        match self.screen {
            Screen::Search => self.search.view(area, cx),
            Screen::Card => self.card.view(area, cx),
            Screen::Section => match self.section {
                Section::Explore => self.explore.view(area, cx),
                other => self.other_page(other).map_or_else(
                    || crate::section::placeholder_page(other, cx.theme),
                    |page| page.view(area, cx),
                ),
            },
        }
    }

    /// Puts the field's text where the window wants it, once the field exists.
    fn sync_field(&mut self, cx: &mut AppCx<'_>) {
        use celestina_app::Fields;
        if let Some(text) = self.field.take() {
            if !cx.set_text(SEARCH, &text) {
                self.field = Some(text);
            }
        }
    }

    /// What the window and its own screens (Explorar, the results, the card) do with an event;
    /// true when it was theirs and asks for a new frame.
    pub fn dispatch(&mut self, ev: &UiEvent) -> bool {
        if self.handle(ev) {
            return true;
        }
        match self.screen {
            Screen::Section => match self.section {
                Section::Explore => match self.explore.event(ev) {
                    Some(explore::Action::OpenCard(id)) => {
                        self.open_card(&id);
                        true
                    }
                    Some(explore::Action::OpenCategory(key)) => {
                        self.open_category(key);
                        true
                    }
                    None => matches!(ev, UiEvent::Scroll(..)),
                },
                _ => false,
            },
            Screen::Search => {
                let viewport = self.search.viewport(self.area.get().1);
                match self.search.event(ev, viewport) {
                    Some(search::Action::OpenCard(id)) => {
                        self.open_card(&id);
                        true
                    }
                    Some(search::Action::OpenPackage(name)) => {
                        self.open_package(&name);
                        true
                    }
                    Some(search::Action::Mode { fetch_aur }) => {
                        if fetch_aur {
                            let begin = self.search.current();
                            self.spawn_aur(begin);
                        }
                        true
                    }
                    None => matches!(ev, UiEvent::Scroll(..)),
                }
            }
            Screen::Card => match self.card.event(ev) {
                Some(card::Action::Operate(request)) => {
                    self.operate(request);
                    true
                }
                Some(card::Action::OpenBarita(id)) => {
                    self.open_barita(id);
                    true
                }
                None => matches!(
                    ev,
                    UiEvent::Click(_) | UiEvent::Activate(_) | UiEvent::Scroll(..)
                ),
            },
        }
    }

    /// An event for the page of a section the later chunk writes.
    fn page_event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) -> bool {
        if self.screen != Screen::Section || self.section == Section::Explore {
            return false;
        }
        let section = self.section;
        self.other_page_mut(section)
            .is_some_and(|page| page.event(ev, cx))
    }

    /// A worker's or the loop's message, apart from what needs the window's context; the text of
    /// a notice when one is due.
    pub fn apply(&mut self, msg: Message) -> Option<Say> {
        match msg {
            Message::Start => {
                self.start_loading();
                self.check_helper();
                self.pages[Section::Updates.index() - 1].warm();
            }
            Message::Activate | Message::BaritaOpened(Ok(())) | Message::Launched(Ok(())) => {}
            Message::Open(open) => self.open(&open),
            Message::Loaded(loaded) => self.loaded(*loaded),
            Message::Found(found) => {
                self.search.found(found);
            }
            Message::AurFound(found) => {
                self.search.aur_found(found);
            }
            Message::Card(loaded) => {
                self.card.loaded(loaded);
            }
            Message::Operate(request) => self.operate(request),
            Message::Resolved(Ok(Resolved::Job(job))) => return self.enqueue(job),
            Message::Resolved(Ok(Resolved::Plan(plan))) => self.dialog = Some(Dialog::Remove(plan)),
            Message::Resolved(Err(error)) => {
                eprintln!("malaquita: {error}");
                return Say::error(copy::notice::OPERATION_UNAVAILABLE);
            }
            Message::Run { id, msgs } => return self.run_messages(id, msgs),
            Message::Helper(state) => {
                for page in &mut self.pages {
                    page.set_helper(&state);
                }
                self.helper = Some(state);
            }
            Message::BaritaOpened(Err(error)) => {
                eprintln!("malaquita: {error}");
                return Say::error(copy::notice::BARITA_FAILED);
            }
            Message::Launched(Err(error)) => {
                eprintln!("malaquita: {error}");
                return Say::error(copy::notice::URL_FAILED);
            }
            Message::Section(_) => {}
        }
        None
    }
}

fn tell(cx: &mut AppCx<'_>, say: &Say) {
    cx.show_notice(Notice {
        icon: if say.kind == NoticeKind::Error {
            "circle-alert"
        } else {
            "check"
        },
        text: say.text.clone(),
        kind: say.kind,
    });
}

/// The package of an application's repository origin, from the catalog and the databases.
fn package_of(source: &dyn Source, library: Option<&Library>, id: &str) -> Option<String> {
    let db = source.db().ok()?;
    let from_catalog = library
        .and_then(|library| library.entry(id))
        .and_then(|entry| malaquita_core::search::app_hit(entry, &*db))
        .and_then(|hit| hit.package);
    from_catalog.or_else(|| db.info(id).map(|info| info.name))
}

/// What `request` becomes: a job to queue, or a removal to confirm first.
pub(crate) fn resolve(
    source: &dyn Source,
    library: Option<&Library>,
    request: &Operate,
) -> Result<Resolved, String> {
    use malaquita_core::search::Origin;
    let library = if request.package { None } else { library };
    let fail = |error: JobError| error.to_string();
    match (&request.origin, request.kind) {
        (Origin::Flathub { .. }, OperateKind::Remove) => {
            let job = Job::from_operate(request, None).map_err(fail)?;
            Ok(Resolved::Plan(RemoveConfirm {
                name: request.name.clone(),
                flatpak: true,
                dependents: Vec::new(),
                deps: Vec::new(),
                freed: 0,
                job,
            }))
        }
        (Origin::Repo { .. } | Origin::Aur, OperateKind::Remove) => {
            let db = source.db()?;
            let name = if library.is_some_and(|l| l.entry(&request.id).is_some()) {
                package_of(source, library, &request.id).unwrap_or_else(|| request.id.clone())
            } else {
                request.id.clone()
            };
            let subtitle = crate::rows::origin_label(&request.origin);
            match removal_plan(&*db, &name, &subtitle).map_err(fail)? {
                Some(plan) => Ok(Resolved::Plan(plan)),
                None => Err(format!("{name} is not installed")),
            }
        }
        (Origin::Repo { .. }, _) => {
            let package = package_of(source, library, &request.id);
            Job::from_operate(request, package.as_deref())
                .map(Resolved::Job)
                .map_err(fail)
        }
        _ => Job::from_operate(request, None)
            .map(Resolved::Job)
            .map_err(fail),
    }
}

impl App for Malaquita {
    type Message = Message;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        let page = self.content(cx);
        let title = self.title();
        let status = self.status();
        self.frame(cx, page, &title, status.as_deref())
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        self.sync_field(cx);
        if let Some(say) = self.chrome_event(&ev, cx) {
            if let Some(say) = say {
                tell(cx, &say);
            }
            cx.redraw();
            return;
        }
        let redraw = match &ev {
            UiEvent::FieldChanged(id) if *id == SEARCH => {
                let text = cx.field_text(SEARCH).map(str::to_owned).unwrap_or_default();
                self.typed(&text, std::time::Instant::now(), false);
                true
            }
            UiEvent::Activate(key) if *key == search_key() => {
                let text = cx.field_text(SEARCH).map(str::to_owned).unwrap_or_default();
                self.typed(&text, std::time::Instant::now(), true);
                true
            }
            _ => self.dispatch(&ev) || self.page_event(&ev, cx),
        };
        if let Some(say) = self.drain_requests() {
            tell(cx, &say);
        }
        self.sync_field(cx);
        if redraw {
            cx.redraw();
        }
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        match msg {
            Message::Activate | Message::Open(_) => cx.activate(),
            Message::Section(msg) => {
                let section = msg.section();
                if let Some(page) = self.other_page_mut(section) {
                    page.message(msg, cx);
                }
                if let Some(say) = self.drain_requests() {
                    tell(cx, &say);
                }
                self.sync_field(cx);
                cx.redraw();
                return;
            }
            _ => {}
        }
        if let Some(say) = self.apply(msg) {
            tell(cx, &say);
        }
        self.sync_field(cx);
        cx.redraw();
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        if let Some(query) = self.search.settle(cx.now()) {
            self.start_search(query);
            cx.redraw();
        } else if self.search.waiting() {
            cx.redraw();
        }
        match self.screen {
            Screen::Section => match self.section {
                Section::Explore => self.explore.tick(cx),
                other => {
                    if let Some(page) = self.other_page_mut(other) {
                        page.tick(cx);
                    }
                }
            },
            Screen::Search => self.search.tick(cx),
            Screen::Card => self.card.tick(cx),
        }
    }

    fn close_requested(&mut self, cx: &mut AppCx<'_>) {
        if self.ask_close() {
            cx.activate();
            cx.redraw();
        } else {
            cx.quit();
        }
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        self.panel
            .question_dialog(cx)
            .or_else(|| self.dialog.as_ref().map(|dialog| dialog.view(cx)))
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        if !self.panel.dismiss_question() {
            self.dialog = None;
        }
        cx.redraw();
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if self.shortcut_selects(id) {
            self.sync_field(cx);
            cx.redraw();
        }
    }
}
