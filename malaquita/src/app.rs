//! The application: one window, the side list of five sections, the top bar with the
//! always-there search field, and the page of the selected section or the screen over it
//! (the results of a search, an application's card).

use std::{
    cell::Cell,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use celestina_app::{
    controls::{text_field, tool_button, Label},
    nav::{self, Section as NavSection},
    topbar, App, AppCx, FieldId, FileFilter, Key, Notice, NoticeKind, Shortcut, TickCx, UiEvent,
    View, ViewCx, WindowOptions,
};
use celestina_app_pieces::{self as pieces, search_button_key, search_shortcut, Frame};
use celestina_paint::IconThemes;
use celestina_ui::view;
use malaquita_core::{install::HelperState, leftovers::Identity, run::RunEvent};

use crate::{
    appimage::sheet::{Answer, Calisto as SheetCalisto, Sheet, SheetEvent},
    appimage::{
        self,
        ficha::{self, Ficha, FichaEvent},
    },
    args::Open,
    card::{self, CardLoaded, CardPage},
    copy,
    dialogs::{Dialog, DialogAction, RemoveConfirm},
    explore::{self, Explore, ExploreData},
    installed::plan::removal_plan,
    jobs::{Job, JobError, Step},
    leftovers::{
        quit::{self, Listing, Quit, QuitEvent, What},
        section::{read_created, Created},
    },
    panel::{
        live::{self, Island, LiveNotice},
        run::{run_job, RunMsg},
        Panel, PanelAction, Started,
    },
    search::{self, AurFound, Found, Search},
    section::{PageRequest, Section, SectionMessage, SectionView},
    source::{Env, Library, Operate, OperateKind, Source},
    widgets::page_area,
};
use calisto_client::appimages::AppimageItem;
use calisto_client::{Action, ResultStatus};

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

/// The shortcut id of Ctrl+F; the sections take 1 to 5.
const SEARCH_SHORTCUT: u16 = 6;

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
    /// The install sheet of an `AppImage` file.
    Appimage,
    /// The card of one installed `AppImage`.
    Ficha,
    /// The page that removes an application.
    Quit,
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
    /// Calisto was asked to forget a failure.
    Dismissed(Result<(), String>),
    /// The browser or the terminal was asked to open.
    Launched(Result<(), String>),
    /// A worker's message for a page of a later chunk.
    Section(SectionMessage),
    /// A card's button asks for an operation.
    Operate(Operate),
    /// An inspection worker's answer for the sheet of `generation`.
    Inspected {
        generation: u64,
        answer: Box<Answer>,
    },
    /// The folders the page of `generation` lists.
    Leftovers {
        generation: u64,
        listing: Box<Listing>,
    },
    /// What the installed application of the card `ticket` has created.
    Created { ticket: u64, created: Box<Created> },
    /// The same for the card of the `AppImage` `name`.
    FichaCreated { name: String, created: Box<Created> },
    /// Folders were taken back from the Trash.
    Restored {
        generation: u64,
        infos: Vec<PathBuf>,
        failed: Option<String>,
    },
    /// Calisto's areas or link changed.
    CalistoChanged,
}

/// The tag of the file dialog that picks an `AppImage`.
const CHOOSE_APPIMAGE: u32 = 1;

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

/// Ctrl+1 to Ctrl+5, one per section, and Ctrl+F for the search; Ctrl only.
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
        .chain([search_shortcut(SEARCH_SHORTCUT)])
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
    /// The running job on the shell's Island; `None` keeps off the bus.
    live: Option<LiveNotice>,
    sheet: Option<Sheet>,
    ficha: Option<Ficha>,
    quit: Option<Quit>,
    /// Counts the sheets opened, so a late inspection is not taken for the current file.
    generation: u64,
    /// A page asked for the file dialog; the next handler with the loop's context opens it.
    choose: bool,
    /// The confirmation over the window, if any.
    dialog: Option<Dialog>,
    helper: Option<HelperState>,
    log_sections: bool,
    /// A notice a click raised where only `dispatch` runs.
    said: Option<Say>,
    /// The text the field has to show once it exists (a `--search` or the clearing).
    field: Option<String>,
    /// The search opened where the bar only has room for its button.
    search_open: bool,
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
            live: None,
            sheet: None,
            ficha: None,
            quit: None,
            generation: 0,
            choose: false,
            dialog: None,
            helper: None,
            library: None,
            log_sections: false,
            said: None,
            field: None,
            search_open: false,
            area: Cell::new((0.0, 0.0)),
        }
    }

    /// Says on stderr which section is shown whenever it changes.
    #[must_use]
    pub fn logging_sections(mut self, on: bool) -> Malaquita {
        self.log_sections = on;
        self
    }

    /// Publishes the running job as a live notice.
    pub fn publishing_live(mut self) -> Malaquita {
        self.live = Some(live::client());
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

    pub fn sheet(&self) -> Option<&Sheet> {
        self.sheet.as_ref()
    }

    /// The generation of the sheet on screen, for a test that answers as the worker would.
    #[cfg(test)]
    pub fn generation_for_test(&self) -> u64 {
        self.generation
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
        self.sheet = None;
        self.ficha = None;
        self.quit = None;
        self.search_open = false;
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
        if let Some(path) = &open.install {
            self.open_appimage(path.clone());
        }
    }

    /// Shows the sheet of the file at `path`, with nothing checked, and inspects it. A sheet
    /// already open is replaced; a running job is not touched.
    pub fn open_appimage(&mut self, path: PathBuf) {
        if self.screen != Screen::Appimage {
            self.select(Section::Installed);
            self.back.push(self.screen);
            self.screen = Screen::Appimage;
        }
        self.generation += 1;
        self.sheet = Some(Sheet::new(path, self.generation));
        self.inspect();
    }

    /// Shows the card of the installed `AppImage` `name`.
    pub fn open_ficha(&mut self, name: String) {
        if self.screen != Screen::Ficha {
            self.back.push(self.screen);
            self.screen = Screen::Ficha;
        }
        self.ficha = Some(Ficha::new(name.clone()));
        self.read_ficha_created(name);
    }

    /// Reads what the `AppImage` of the card on screen has created.
    fn read_ficha_created(&self, name: String) {
        let source = Arc::clone(&self.env.source);
        let calisto = Arc::clone(&self.env.calisto);
        if let Err(error) = self.env.workers.spawn(
            move || {
                let targets = [Identity::AppImage { name: name.clone() }];
                (name, read_created(&*source, &*calisto, &targets))
            },
            |(name, created)| Message::FichaCreated {
                name,
                created: Box::new(created),
            },
        ) {
            eprintln!("malaquita: no thread for the card's folders: {error}");
        }
    }

    /// Opens the page that removes the installed `AppImage` `name`.
    fn confirm_removal(&mut self, name: &str) {
        let Some(item) = ficha::item(&*self.env.calisto, name) else {
            return;
        };
        let job = Job::appimage(
            copy::appimage::remove_job(&item.name),
            Action::AppimageRemove {
                name: item.key.clone(),
            },
        );
        self.open_quit(What {
            name: item.name,
            targets: vec![Identity::AppImage {
                name: item.key.clone(),
            }],
            job,
            also: Vec::new(),
            dependents: 0,
            freed: 0,
            appimage: Some((item.key, item.profile)),
        });
    }

    /// Shows the removal page of `what` and reads what it leaves behind.
    fn open_quit(&mut self, what: What) {
        if self.screen != Screen::Quit {
            self.back.push(self.screen);
            self.screen = Screen::Quit;
        }
        self.generation += 1;
        self.quit = Some(Quit::new(what, self.generation));
        self.read_leftovers();
    }

    fn read_leftovers(&mut self) {
        let Some(quit) = &self.quit else {
            return;
        };
        let (generation, what) = (quit.generation, quit.what.clone());
        let source = Arc::clone(&self.env.source);
        let calisto = Arc::clone(&self.env.calisto);
        if let Err(error) = self.env.workers.spawn(
            move || (generation, quit::read(&*source, &*calisto, &what)),
            |(generation, listing)| Message::Leftovers {
                generation,
                listing: Box::new(listing),
            },
        ) {
            eprintln!("malaquita: no thread for the folders: {error}");
        }
    }

    pub fn quit(&self) -> Option<&Quit> {
        self.quit.as_ref()
    }

    /// Leaves the removal page: a finished removal has nothing to go back to.
    fn leave_quit(&mut self) {
        if self.quit.as_ref().is_some_and(Quit::is_done) {
            let section = self.section;
            self.select(section);
        } else {
            self.go_back();
        }
    }

    /// Queues `job` for the removal page, which follows it when it was accepted.
    fn queue_for_quit(&mut self, job: Job) {
        let before = self.panel.last_id();
        if let Some(say) = self.enqueue(job) {
            self.said = Some(say);
        }
        let id = self.panel.last_id();
        if id != before {
            if let Some(quit) = &mut self.quit {
                quit.started(id);
            }
        }
    }

    fn quit_event(&mut self, ev: &UiEvent) -> bool {
        match self.quit.as_mut().and_then(|quit| quit.event(ev)) {
            Some(QuitEvent::Back) => self.leave_quit(),
            Some(QuitEvent::Run(job) | QuitEvent::RetryWithdraw(job)) => self.queue_for_quit(job),
            Some(QuitEvent::Reload) => {
                self.generation += 1;
                if let Some(quit) = &mut self.quit {
                    quit.reload(self.generation);
                }
                self.read_leftovers();
            }
            Some(QuitEvent::Restore(infos)) => self.restore(infos),
            None => {}
        }
        matches!(
            ev,
            UiEvent::Click(_) | UiEvent::Activate(_) | UiEvent::Scroll(..)
        )
    }

    fn restore(&mut self, infos: Vec<PathBuf>) {
        let Some(generation) = self.quit.as_ref().map(|quit| quit.generation) else {
            return;
        };
        let source = Arc::clone(&self.env.source);
        if let Err(error) = self.env.workers.spawn(
            move || {
                let mut back = Vec::new();
                let mut failed = None;
                for info in infos {
                    match source.restore(&info) {
                        Ok(()) => back.push(info),
                        Err(error) => failed = Some(error),
                    }
                }
                (generation, back, failed)
            },
            |(generation, infos, failed)| Message::Restored {
                generation,
                infos,
                failed,
            },
        ) {
            eprintln!("malaquita: no thread for the restore: {error}");
        }
    }

    fn ficha_event(&mut self, ev: &UiEvent) -> bool {
        let calisto = Arc::clone(&self.env.calisto);
        let Some(ficha) = &mut self.ficha else {
            return false;
        };
        let asked = ficha.event(ev, &*calisto);
        let name = ficha.name().to_owned();
        match asked {
            Some(FichaEvent::Rollback) => {
                if let Some(item) = ficha::item(&*calisto, &name) {
                    let job = Job::appimage(
                        copy::appimage::rollback_job(&item.name),
                        Action::AppimageRollback { name },
                    );
                    return self.queue_from_sheet(job);
                }
            }
            Some(FichaEvent::Remove) => self.confirm_removal(&name),
            Some(FichaEvent::Barita(profile)) => {
                self.open_profile(profile);
            }
            Some(FichaEvent::Dismiss) => self.dismiss(name),
            None => {}
        }
        matches!(
            ev,
            UiEvent::Click(_) | UiEvent::Activate(_) | UiEvent::Scroll(..)
        )
    }

    /// Forgets an `AppImage`'s last failure; Calisto's area answers.
    fn dismiss(&mut self, name: String) {
        let calisto = Arc::clone(&self.env.calisto);
        if let Err(error) = self.env.workers.spawn(
            move || {
                let dismiss = Action::AppimageDismiss { name };
                match calisto.act(&[dismiss], false) {
                    Ok(result) => match result.status {
                        ResultStatus::Applied | ResultStatus::Already => Ok(()),
                        status => Err(format!("dismissal refused: {status:?}")),
                    },
                    Err(error) => Err(calisto_client::copy::call_error(&error)),
                }
            },
            Message::Dismissed,
        ) {
            eprintln!("malaquita: no thread for the dismissal: {error}");
        }
    }

    fn open_profile(&mut self, profile: String) {
        let source = Arc::clone(&self.env.source);
        if let Err(error) = self
            .env
            .workers
            .spawn(move || source.open_profile(&profile), Message::BaritaOpened)
        {
            eprintln!("malaquita: no thread for Barita: {error}");
        }
    }

    /// Calisto's areas moved: the pages read them again, and a card whose item is gone closes.
    fn calisto_changed(&mut self) {
        for page in &mut self.pages {
            page.calisto_changed();
        }
        // An area that is not read says nothing about what was removed.
        let ready = appimage::ready(&*self.env.calisto);
        if self.screen == Screen::Ficha && ready && self.ficha_item().is_none() {
            self.go_back();
        }
    }

    /// The installed program the card shows.
    fn ficha_item(&self) -> Option<AppimageItem> {
        ficha::item(&*self.env.calisto, self.ficha.as_ref()?.name())
    }

    fn inspect(&mut self) {
        let Some(sheet) = &self.sheet else {
            return;
        };
        let path = sheet.path().to_path_buf();
        let generation = self.generation;
        let calisto = Arc::clone(&self.env.calisto);
        if let Err(error) = self.env.workers.spawn(
            move || (generation, inspect(&*calisto, &path)),
            |(generation, answer)| Message::Inspected {
                generation,
                answer: Box::new(answer),
            },
        ) {
            eprintln!("malaquita: no thread for the inspection: {error}");
        }
    }

    fn sheet_event(&mut self, ev: &UiEvent) -> bool {
        let x11 = self.env.calisto.x11_support();
        match self.sheet.as_mut().and_then(|sheet| sheet.event(ev, x11)) {
            Some(SheetEvent::Cancel) => {
                self.sheet = None;
                self.go_back();
            }
            Some(SheetEvent::Retry) => {
                if let Some(path) = self.sheet.as_ref().map(|s| s.path().to_path_buf()) {
                    self.open_appimage(path);
                }
            }
            Some(SheetEvent::Install { title, action }) => {
                self.sheet = None;
                self.go_back();
                return self.queue_from_sheet(Job::appimage(title, action));
            }
            None => {}
        }
        matches!(
            ev,
            UiEvent::Click(_) | UiEvent::Activate(_) | UiEvent::Scroll(..)
        )
    }

    fn queue_from_sheet(&mut self, job: Job) -> bool {
        if let Some(say) = self.enqueue(job) {
            self.said = Some(say);
        }
        true
    }

    /// Back one screen: the card to the results, the results to the section.
    pub fn go_back(&mut self) -> bool {
        let Some(screen) = self.back.pop() else {
            return false;
        };
        if self.screen == Screen::Search && screen != Screen::Search {
            self.leave_search();
        }
        if self.screen == Screen::Appimage {
            self.sheet = None;
        }
        if self.screen == Screen::Ficha {
            self.ficha = None;
        }
        if self.screen == Screen::Quit {
            self.quit = None;
        }
        self.search_open = false;
        self.screen = screen;
        if screen == Screen::Section {
            let section = self.section;
            if let Some(page) = self.other_page_mut(section) {
                page.shown();
            }
        }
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

    /// Reads what the card's application has created, when it is installed.
    fn read_created(&self) {
        let Some(targets) = self.card.card().map(|card| card.installed_as.clone()) else {
            return;
        };
        if targets.is_empty() {
            return;
        }
        let ticket = self.card.ticket();
        let source = Arc::clone(&self.env.source);
        let calisto = Arc::clone(&self.env.calisto);
        if let Err(error) = self.env.workers.spawn(
            move || (ticket, read_created(&*source, &*calisto, &targets)),
            |(ticket, created)| Message::Created {
                ticket,
                created: Box::new(created),
            },
        ) {
            eprintln!("malaquita: no thread for the card's folders: {error}");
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
            let calisto = self
                .panel
                .current()
                .is_some_and(|c| matches!(c.job.steps.get(c.step), Some(Step::Appimage(_))));
            self.dialog = Some(if calisto {
                Dialog::CloseAppimage
            } else {
                Dialog::Close
            });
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
        let calisto = Arc::clone(&self.env.calisto);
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
            run_job(&*source, &*calisto, &job, &control, &mut |msg| {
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
                    PageRequest::ChooseAppimage => {
                        self.choose = true;
                        None
                    }
                    PageRequest::OpenAppimage(name) => {
                        self.open_ficha(name);
                        None
                    }
                    PageRequest::OpenProfile(profile) => {
                        self.open_profile(profile);
                        None
                    }
                    PageRequest::DismissAppimage(name) => {
                        self.dismiss(name);
                        None
                    }
                    PageRequest::RemoveAppimage(name) => {
                        self.confirm_removal(&name);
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
        for msg in &msgs {
            if let Some(quit) = &mut self.quit {
                quit.report(id, msg);
            }
            if let RunMsg::Trashed(report) = msg {
                for page in &mut self.pages {
                    page.trashed(report);
                }
            }
        }
        let applied = self.panel.apply(id, msgs);
        if let Some(client) = &self.live {
            match live::notice(id, self.panel.current()) {
                Island::Show(face) => client.show(id, face),
                Island::End => client.end(id),
            }
        }
        let finished = applied.finished?;
        if let Some(quit) = &mut self.quit {
            quit.finished(id, finished == malaquita_proto::Outcome::Done);
        }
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
                (DialogAction::Confirm, Dialog::Close | Dialog::CloseAppimage) => {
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
            Screen::Appimage => self
                .sheet
                .as_ref()
                .map_or_else(|| copy::appimage::TITLE.to_owned(), Sheet::title),
            Screen::Ficha => self
                .ficha_item()
                .map_or_else(|| copy::appimage::LABEL.to_owned(), |item| item.name),
            Screen::Quit => self.quit.as_ref().map(Quit::title).unwrap_or_default(),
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
            Screen::Ficha => self.ficha_item().map(|item| match &item.version {
                Some(version) => format!("{} · {version}", copy::appimage::LABEL),
                None => copy::appimage::LABEL.to_owned(),
            }),
            Screen::Quit => self.quit.as_ref().map(Quit::status),
            Screen::Card | Screen::Appimage => None,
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

    /// The whole window of `cx.size` in the suite's page frame, with `page` as the content
    /// of the selected section and `status` after the title.
    pub fn frame(&self, cx: &ViewCx<'_>, page: View, title: &str, status: Option<&str>) -> View {
        let theme = cx.theme;
        let screen_index = match self.screen {
            Screen::Section => self.section.index(),
            Screen::Search => Section::ALL.len(),
            Screen::Card => Section::ALL.len() + 1,
            Screen::Appimage => Section::ALL.len() + 2,
            Screen::Ficha => Section::ALL.len() + 3,
            Screen::Quit => Section::ALL.len() + 4,
        };
        let mut main = view::col(main_key())
            .grow()
            .child(nav::section_page(PREFIX, screen_index, page.grow()).grow());
        if let Some(dock) = self.panel.view(page_area(theme, cx.size).0, cx) {
            main = main.gap(theme.spacing.sm).child(dock);
        }
        let back = (self.screen != Screen::Section).then(|| {
            tool_button(
                back_key(),
                "chevron-left",
                Label::new(copy::bar::BACK),
                true,
                true,
                cx,
            )
        });
        let field = text_field(
            search_key(),
            SEARCH,
            copy::bar::SEARCH_PLACEHOLDER,
            None,
            true,
            cx,
        );
        let spec = Frame {
            brand: Some(copy::APP_NAME),
            leading: back,
            title,
            search: Some(field),
            search_open: self.search_open,
            trailing: status.map(|text| topbar::status_line(theme, PREFIX, text)),
            trailing_width: 0.0,
            nav: Some(nav::side_list_with_badges(
                theme,
                PREFIX,
                &Section::ALL,
                self.section,
                cx.size.0,
                |section| self.badge(section),
            )),
            content: main,
        };
        pieces::frame(PREFIX, spec, cx)
    }

    /// The content of the current screen.
    fn content(&self, cx: &ViewCx<'_>) -> View {
        let mut area = page_area(cx.theme, cx.size);
        if self.panel.current().is_some() {
            area.1 = (area.1 - self.panel.height(cx.theme) - cx.theme.spacing.sm).max(0.0);
        }
        self.area.set(area);
        match self.screen {
            Screen::Search => self.search.view(area, cx),
            Screen::Card => self.card.view(area, cx),
            Screen::Appimage => self.sheet.as_ref().map_or_else(
                || crate::section::placeholder_page(self.section, cx.theme),
                |sheet| {
                    let calisto = &self.env.calisto;
                    let busy = calisto.appimages().iter().any(|a| a.job.is_some());
                    let state = SheetCalisto {
                        panic: calisto.panic_on() == Some(true),
                        busy,
                        x11: calisto.x11_support(),
                    };
                    sheet.view(area, state, cx)
                },
            ),
            Screen::Ficha => self.ficha.as_ref().map_or_else(
                || crate::section::placeholder_page(self.section, cx.theme),
                |f| f.view(area, &*self.env.calisto, cx),
            ),
            Screen::Quit => self.quit.as_ref().map_or_else(
                || crate::section::placeholder_page(self.section, cx.theme),
                |quit| quit.view(area, cx),
            ),
            Screen::Section => match self.section {
                Section::Explore => self.explore.view(area, cx),
                other => self.other_page(other).map_or_else(
                    || crate::section::placeholder_page(other, cx.theme),
                    |page| page.view(area, cx),
                ),
            },
        }
    }

    /// Puts the field in the title's place of a bar that only has room for its button.
    pub fn open_search(&mut self) {
        self.search_open = true;
    }

    fn focus_search(&mut self, cx: &mut AppCx<'_>) {
        self.open_search();
        cx.focus(search_key());
        cx.redraw();
    }

    /// Whether the narrow bar shows the field in the title's place.
    pub fn search_open(&self) -> bool {
        self.search_open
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
            Screen::Search => match self.search.event(ev) {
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
            },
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
            Screen::Appimage => self.sheet_event(ev),
            Screen::Ficha => self.ficha_event(ev),
            Screen::Quit => self.quit_event(ev),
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
            Message::Activate
            | Message::BaritaOpened(Ok(()))
            | Message::Launched(Ok(()))
            | Message::Dismissed(Ok(())) => {}
            Message::Open(open) => self.open(&open),
            Message::Loaded(loaded) => self.loaded(*loaded),
            Message::Found(found) => {
                self.search.found(found);
            }
            Message::AurFound(found) => {
                self.search.aur_found(found);
            }
            Message::Card(loaded) => {
                if self.card.loaded(loaded) {
                    self.read_created();
                }
            }
            Message::Created { ticket, created } => self.card.created(ticket, *created),
            Message::FichaCreated { name, created } => {
                if let Some(ficha) = self.ficha.as_mut().filter(|f| f.name() == name) {
                    ficha.created(*created);
                }
            }
            Message::Operate(request) => self.operate(request),
            Message::Inspected { generation, answer } => {
                if let Some(sheet) = &mut self.sheet {
                    sheet.answer(generation, *answer);
                }
            }
            Message::CalistoChanged => self.calisto_changed(),
            Message::Resolved(Ok(Resolved::Job(job))) => return self.enqueue(job),
            Message::Resolved(Ok(Resolved::Plan(plan))) => self.open_quit(What::software(plan)),
            Message::Leftovers {
                generation,
                listing,
            } => {
                if let Some(quit) = &mut self.quit {
                    quit.loaded(generation, *listing);
                }
            }
            Message::Restored {
                generation,
                infos,
                failed,
            } => {
                if let Some(quit) = &mut self.quit {
                    quit.restored(generation, &infos);
                }
                return match failed {
                    None => Say::info(copy::leftovers::RESTORED),
                    Some(error) => {
                        eprintln!("malaquita: {error}");
                        Say::error(copy::leftovers::RESTORE_FAILED)
                    }
                };
            }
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
            Message::Dismissed(Err(error)) => {
                eprintln!("malaquita: {error}");
                return Say::error(copy::notice::DISMISS_FAILED);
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

/// What Calisto says of the file, or the words for why it could not be asked.
pub(crate) fn inspect(calisto: &dyn calisto_client::Source, path: &std::path::Path) -> Answer {
    use calisto_client::Reason;
    let Some(text) = path.to_str() else {
        return Err(copy::appimage::BAD_NAME.to_owned());
    };
    match calisto.appimage_inspect(text) {
        Ok(Err(Reason::NotAppimage | Reason::InvalidTarget)) if !path.exists() => {
            Err(copy::appimage::MISSING.to_owned())
        }
        Ok(answer) => Ok(answer),
        Err(error) => Err(calisto_client::copy::call_error(&error)),
    }
}

impl Malaquita {
    fn open_chooser(&mut self, cx: &mut AppCx<'_>) {
        if std::mem::take(&mut self.choose) {
            let filter = FileFilter {
                name: copy::appimage::FILTER.to_owned(),
                globs: vec!["*.AppImage".to_owned(), "*.appimage".to_owned()],
            };
            cx.choose_open_filtered(false, filter, CHOOSE_APPIMAGE);
        }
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
                id: request.id.clone(),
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
            UiEvent::Click(key) | UiEvent::Activate(key) if *key == search_button_key(PREFIX) => {
                self.focus_search(cx);
                true
            }
            UiEvent::Escape if self.search_open => {
                self.search_open = false;
                true
            }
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
        if let Some(say) = self.drain_requests().or_else(|| self.said.take()) {
            tell(cx, &say);
        }
        self.open_chooser(cx);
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
            Screen::Appimage => {
                if let Some(sheet) = &mut self.sheet {
                    sheet.tick(cx);
                }
            }
            Screen::Ficha => {
                if let Some(ficha) = &mut self.ficha {
                    ficha.tick(cx);
                }
            }
            Screen::Quit => {
                if let Some(quit) = &mut self.quit {
                    quit.tick(cx);
                }
            }
        }
    }

    fn chosen(&mut self, tag: u32, paths: Vec<PathBuf>, cx: &mut AppCx<'_>) {
        if tag == CHOOSE_APPIMAGE {
            if let Some(path) = paths.into_iter().next() {
                self.open_appimage(path);
                cx.redraw();
            }
        }
    }

    fn menu_picked(&mut self, anchor: Key, index: usize, cx: &mut AppCx<'_>) {
        let section = self.section;
        if self
            .other_page_mut(section)
            .is_some_and(|page| page.menu_picked(anchor, index))
        {
            if let Some(say) = self.drain_requests() {
                tell(cx, &say);
            }
            self.open_chooser(cx);
            cx.redraw();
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
        if id == SEARCH_SHORTCUT {
            self.focus_search(cx);
        } else if self.shortcut_selects(id) {
            self.sync_field(cx);
            cx.redraw();
        }
    }
}
