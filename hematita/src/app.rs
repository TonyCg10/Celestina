//! The application: one window, the section list, the top bar and the page of
//! the selected section, fed by the one sampler subscription.

use celestina_app::nav::Section as _;
use std::{path::PathBuf, sync::Arc};

use std::time::Duration;

use celestina_app::{
    nav, topbar, App, AppCx, Key, Shortcut, TickCx, UiEvent, View, ViewCx, WindowOptions,
};
use celestina_app_pieces::{self as pieces, search_button_key, search_shortcut, Frame};
use celestina_paint::IconThemes;
use hematita_engine::{publish, sampler::Snapshot};

use crate::{
    actions::Actions,
    applications, copy,
    fake::Mode,
    performance::Performance,
    processes,
    section::{Section, SectionMessage, SectionView},
    sensors::Sensors,
    services::Services,
    storage::Storage,
    worker::Workers,
};

/// The prefix of the keys the toolkit's side list and top bar give their nodes.
const PREFIX: &str = "hematita";

/// The section whose item of the side list is keyed `key`.
pub fn nav_section(key: Key) -> Option<Section> {
    nav::section_of(PREFIX, &Section::ALL, key)
}

/// What the sampler, the workers and the hand-off send to the loop.
#[derive(Debug)]
pub enum Message {
    /// A second launch asked this window to come forward.
    Activate,
    /// The sampler's (or the script's) newest reading of the machine.
    Snapshot(Arc<Snapshot>),
    /// A worker's result for a section.
    Section(SectionMessage),
    /// A folder to browse in Almacenamiento: the command line's, or one a
    /// second launch handed over.
    Open(PathBuf),
}

/// The size the window opens at, and the smallest it takes. Token
/// candidates: no token names a window size.
const OPEN_SIZE: (u32, u32) = (1000, 680);
const MIN_SIZE: (u32, u32) = (640, 420);

/// How the window opens. It looks names up in the user's icon theme as well
/// as the suite's icons: Aplicaciones shows each application's own icon, as
/// the Qt build does.
pub fn window_options(exit_after: Option<Duration>, metrics: bool) -> WindowOptions {
    WindowOptions {
        app_id: crate::activation::NAME.0,
        title: crate::copy::APP_NAME.to_owned(),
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

/// The xkb keysym of the digit `n` (1 to 6): the keys are their ASCII codes.
const KEYSYM_DIGIT_ZERO: u32 = 0x30;

/// The id of Ctrl+F, after the six sections'.
pub const SEARCH_SHORTCUT: u16 = 7;

/// Ctrl+1 to Ctrl+6, one per section, and Ctrl+F for the search.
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

/// The one `App` value of the window.
pub struct Hematita {
    section: Section,
    /// One page per section, in the order of [`Section::ALL`].
    pages: [Box<dyn SectionView>; 6],
    /// The newest snapshot applied; an older one that arrives late is dropped.
    snapshot: Option<Arc<Snapshot>>,
    actions: Actions,
    workers: Workers,
    log_sections: bool,
    /// The person opened the search where the title band only has room for its
    /// button.
    search_open: bool,
}

impl Hematita {
    /// A window on the first section over `mode`'s actions, every page not
    /// yet written a placeholder.
    pub fn new(mode: Mode) -> Hematita {
        let actions = Actions::of(mode);
        let workers = Workers::new();
        Hematita {
            section: Section::Performance,
            pages: Section::ALL.map(|section| page_of(section, &actions, &workers)),
            snapshot: None,
            actions,
            workers,
            log_sections: false,
            search_open: false,
        }
    }

    /// Says on stderr which section is shown whenever it changes.
    #[must_use]
    pub fn logging_sections(mut self, on: bool) -> Hematita {
        self.log_sections = on;
        self
    }

    /// The handle the sections start their workers with; `run`'s setup
    /// connects it to the loop.
    pub fn workers(&self) -> Workers {
        self.workers.clone()
    }

    /// The door to signals, unit and storage actions the sections use.
    pub fn actions(&self) -> &Actions {
        &self.actions
    }

    /// The selected section.
    pub fn section(&self) -> Section {
        self.section
    }

    /// The newest snapshot applied.
    pub fn snapshot(&self) -> Option<&Arc<Snapshot>> {
        self.snapshot.as_ref()
    }

    /// Selects `section`; true when it was another one.
    pub fn select(&mut self, section: Section) -> bool {
        if section == self.section {
            return false;
        }
        // Its field goes with the page: the word must not stay filtering.
        self.pages[self.section.index()].clear_search();
        self.section = section;
        self.search_open = false;
        self.pages[section.index()].shown();
        if self.log_sections {
            eprintln!("hematita: section {}", section.slug());
        }
        true
    }

    /// Ctrl+`n`: true when it selected another section.
    pub fn shortcut_selects(&mut self, id: u16) -> bool {
        Section::from_shortcut(id).is_some_and(|section| self.select(section))
    }

    /// Opens Almacenamiento browsing `path`, as a folder argument or a
    /// hand-off asks; true when the page took it (a folder).
    pub fn open_folder(&mut self, path: PathBuf) -> bool {
        self.select(Section::Storage);
        self.pages[Section::Storage.index()].open_folder(path)
    }

    /// Applies `snapshot` when it is newer than the one held (the engine's
    /// `publish::accepts`) and hands it to every page; true when a page
    /// changed. A stale one is dropped.
    pub fn apply(&mut self, snapshot: Arc<Snapshot>) -> bool {
        let last = self.snapshot.as_ref().map_or(0, |held| held.generation);
        if !publish::accepts(snapshot.generation, last) {
            return false;
        }
        let mut changed = false;
        for page in &mut self.pages {
            changed |= page.snapshot(&snapshot);
        }
        self.snapshot = Some(snapshot);
        changed
    }

    /// What the window itself does with an event; true when it asks for a
    /// new frame.
    pub fn handle(&mut self, ev: &UiEvent) -> bool {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                nav_section(*key).is_some_and(|section| self.select(section))
            }
            _ => false,
        }
    }

    /// The whole window of `cx.size` in the suite's page frame, with `page` as
    /// the content of the selected section, `search` in the title bar and
    /// `status` after the title. A page fills the room beside the list and
    /// scrolls its own lists.
    pub fn frame(
        &self,
        page: View,
        search: Option<View>,
        status: Option<&str>,
        cx: &ViewCx<'_>,
    ) -> View {
        let theme = cx.theme;
        let spec = Frame {
            brand: Some(copy::APP_NAME),
            leading: None,
            title: self.section.title(),
            search,
            search_open: self.search_open,
            trailing: status.map(|status| topbar::status_line(theme, PREFIX, status)),
            trailing_width: 0.0,
            nav: Some(nav::side_list(
                theme,
                PREFIX,
                &Section::ALL,
                self.section,
                cx.size.0,
            )),
            content: nav::section_page(PREFIX, self.section.index(), page.grow()).grow(),
        };
        pieces::frame(PREFIX, spec, cx)
    }

    /// Whether the search took the title's place in a narrow band.
    pub fn search_open(&self) -> bool {
        self.search_open
    }

    /// Ctrl+F or the search button: the field takes the focus. False where the
    /// section has none.
    fn open_search(&mut self, cx: &mut AppCx<'_>) -> bool {
        let Some(key) = self.pages[self.section.index()].search_field_key() else {
            return false;
        };
        self.search_open = true;
        cx.focus(key);
        cx.redraw();
        true
    }

    fn page_mut(&mut self) -> &mut dyn SectionView {
        &mut *self.pages[self.section.index()]
    }
}

/// The page of `section`.
fn page_of(section: Section, actions: &Actions, workers: &Workers) -> Box<dyn SectionView> {
    match section {
        Section::Performance => Box::new(Performance::new()),
        Section::Processes => Box::new(processes::page(actions.clone(), workers.clone())),
        Section::Applications => Box::new(applications::page(actions.clone(), workers.clone())),
        Section::Sensors => Box::new(Sensors::new()),
        Section::Services => Box::new(Services::new(actions.clone(), workers.clone())),
        Section::Storage => Box::new(Storage::new(actions.clone(), workers.clone())),
    }
}

/// The key of the area a page fills.
pub fn main_key() -> Key {
    Key::named("hematita/content")
}

impl App for Hematita {
    type Message = Message;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        let page = &self.pages[self.section.index()];
        let status = page.status();
        self.frame(page.view(cx), page.search(cx), status.as_deref(), cx)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) if key == search_button_key(PREFIX) => {
                self.open_search(cx);
                return;
            }
            UiEvent::Escape if self.search_open => {
                self.search_open = false;
                if let Some(field) = self.page_mut().clear_search() {
                    cx.set_field_text(field, "");
                }
                cx.redraw();
                return;
            }
            _ => {}
        }
        if self.handle(&ev) || self.page_mut().event(ev, cx) {
            cx.redraw();
        }
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        match msg {
            Message::Activate => cx.activate(),
            Message::Snapshot(snapshot) => {
                if self.apply(snapshot) {
                    cx.redraw();
                }
            }
            Message::Open(path) => {
                self.open_folder(path);
                if let Some(key) = self.pages[Section::Storage.index()].focus_key() {
                    cx.focus(key);
                }
                cx.activate();
                cx.redraw();
            }
            Message::Section(msg) => {
                let at = msg.section().index();
                if let Some(page) = self.pages.get_mut(at) {
                    page.message(msg, cx);
                }
                cx.redraw();
            }
        }
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        for page in &mut self.pages {
            page.tick(cx);
        }
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        self.pages[self.section.index()].modal(cx)
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        if self.page_mut().modal_dismissed(cx) {
            cx.redraw();
        }
    }

    fn menu_picked(&mut self, anchor: Key, index: usize, cx: &mut AppCx<'_>) {
        if self.page_mut().menu_picked(anchor, index, cx) {
            cx.redraw();
        }
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if id == SEARCH_SHORTCUT {
            self.open_search(cx);
            return;
        }
        if self.shortcut_selects(id) {
            cx.redraw();
        }
    }
}
