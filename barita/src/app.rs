//! The application: one window, the side list of eleven sections, the top bar and the page of the
//! selected section, read from Calisto's areas.

use std::{cell::Cell, path::PathBuf, thread, time::Duration};

use calisto_client::{Area, AreaState, Link};
use celestina_app::{
    nav, topbar, App, AppCx, Key, Notice, NoticeAction, NoticeKind, Shortcut, TickCx, UiEvent,
    View, ViewCx, WindowOptions,
};
use celestina_app_pieces::{self as pieces, Frame};
use celestina_core::activation::ActivationName;
use celestina_paint::IconThemes;
use celestina_ui::view;

use crate::{
    activation,
    antivirus::{self, Antivirus},
    args::Open,
    blocks::{
        self,
        page::{status as rules_status, Lit, RulesPage, LIT_FOR},
        Blocks,
    },
    connections::{self, Connections, ShowRule},
    copy, copy_profiles,
    drift::{self, Call, Drift, Feedback},
    listeners::Listeners,
    panic,
    permissions::{self, Permissions},
    reviews::{self, Reviews},
    sensors::Sensors,
    services::{self, Services},
    source::Env,
    states,
    summary::Summary,
    vulnerabilities::Vulnerabilities,
    widgets::page_area,
};

/// The prefix of the keys the toolkit's side list and top bar give their nodes.
const PREFIX: &str = "barita";

pub use barita_parts::message::{Message, Section};

/// The section whose item of the side list is keyed `key`.
pub fn nav_section(key: Key) -> Option<Section> {
    nav::section_of(PREFIX, &Section::ALL, key)
}

/// The size the window opens at, and the smallest it takes. Token candidates: no token names a
/// window size.
const OPEN_SIZE: (u32, u32) = (1000, 680);
const MIN_SIZE: (u32, u32) = (640, 420);

/// How the window opens. It looks names up in the user's icon theme as well as the suite's icons:
/// Permisos shows each application's own icon.
pub fn window_options(exit_after: Option<Duration>, metrics: bool) -> WindowOptions {
    WindowOptions {
        app_id: activation::NAME.0,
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

/// Ctrl+F; above the sections' own ids.
pub const SEARCH_SHORTCUT: u16 = 100;

/// Ctrl+1 to Ctrl+9 and Ctrl+0, one per section of the first ten; Ctrl only.
pub fn shortcuts() -> Vec<Shortcut> {
    Section::ALL
        .into_iter()
        .filter_map(Section::shortcut_id)
        .map(|id| Shortcut {
            id,
            keysym: KEYSYM_DIGIT_ZERO + u32::from(id % 10),
            ctrl: true,
            shift: false,
            alt: false,
        })
        .chain([pieces::search_shortcut(SEARCH_SHORTCUT)])
        .collect()
}

/// The one `App` value of the window.
pub struct Barita {
    section: Section,
    env: Env,
    log_sections: bool,
    summary: Summary,
    vulnerabilities: Vulnerabilities,
    sensors: Sensors,
    permissions: Permissions,
    reviews: Reviews,
    connections: Connections,
    listeners: Listeners,
    antivirus: Antivirus,
    services: Services,
    drift: Drift,
    /// The block window and its calls, over every page.
    blocks: Blocks,
    /// The page «Bloqueos».
    rules: RulesPage,
    /// Lifting the panic flag waits for its answer.
    lifting_panic: bool,
    /// The search field the last view showed, for Ctrl+F: a focus asked for a
    /// node no view shows would wait and land later.
    shown_search: Cell<Option<Key>>,
}

impl Barita {
    /// A window on Resumen reading `env`'s source.
    pub fn new(env: Env) -> Barita {
        Barita {
            section: Section::Summary,
            env,
            log_sections: false,
            summary: Summary::new(),
            vulnerabilities: Vulnerabilities::new(),
            sensors: Sensors::new(),
            permissions: Permissions::new(),
            reviews: Reviews::new(),
            connections: Connections::new(),
            listeners: Listeners::new(),
            antivirus: Antivirus::new(),
            services: Services::new(),
            drift: Drift::new(),
            blocks: Blocks::new(),
            rules: RulesPage::new(),
            lifting_panic: false,
            shown_search: Cell::new(None),
        }
    }

    /// Reads the applications' desktop entries from disk to tell browsers apart. Without it the
    /// preview's data answers, which is what the fake and the tests want.
    #[must_use]
    pub fn reading_desktop_entries(mut self, on: bool) -> Barita {
        self.connections.read_desktop_entries(on);
        self
    }

    /// Says on stderr which section is shown whenever it changes.
    #[must_use]
    pub fn logging_sections(mut self, on: bool) -> Barita {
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

    /// The page for `section`, for the tests and the shortcuts.
    pub fn drift_page(&mut self) -> &mut Drift {
        &mut self.drift
    }

    /// The Antivirus page.
    pub fn antivirus_page(&mut self) -> &mut Antivirus {
        &mut self.antivirus
    }

    /// The network blocks: what pages ask for goes through [`Blocks::ask`].
    pub fn blocks(&mut self) -> &mut Blocks {
        &mut self.blocks
    }

    /// Selects `section`; true when it was another one.
    pub fn select(&mut self, section: Section) -> bool {
        if section == self.section {
            return false;
        }
        if self.section == Section::Connections {
            self.connections.leave(&self.env);
        }
        if self.section == Section::Antivirus {
            self.antivirus.leave();
        }
        if self.section == Section::Blocks {
            self.rules.leave();
        }
        if self.section == Section::Permissions {
            self.permissions.leave();
        }
        // The search field goes with its page, so its words must too.
        match self.section {
            Section::Vulnerabilities => self.vulnerabilities.clear_search(),
            Section::Permissions => self.permissions.clear_search(),
            Section::Services => self.services.clear_search(),
            _ => {}
        }
        self.section = section;
        if self.log_sections {
            eprintln!("barita: section {}", section.slug());
        }
        true
    }

    /// Opens Conexiones on application `key`: its detail under 720, and the selection waits for the
    /// item when Calisto has not sent it yet.
    pub fn open_app(&mut self, key: String) {
        self.select(Section::Connections);
        self.connections.open_app(key);
    }

    /// Opens Bloqueos on the rule a row of Conexiones asked for; `None` when there is no rule
    /// to highlight.
    pub(crate) fn go_to_rule(&mut self, show: &ShowRule) -> Option<Lit> {
        self.select(Section::Blocks);
        let id = show.0.as_deref()?;
        self.rules.light(id, &self.env)
    }

    fn show_rule(&mut self, show: &ShowRule, cx: &mut AppCx<'_>) {
        let Some(lit) = self.go_to_rule(show) else {
            return;
        };
        if lit.search_cleared {
            cx.set_field_text(blocks::page::SEARCH, "");
        }
        let turn = lit.turn;
        let started = self.env.workers.spawn(
            move || {
                thread::sleep(LIT_FOR);
                turn
            },
            Message::Unlight,
        );
        // Without its timer the highlight would never end.
        if !matches!(started, Ok(true)) {
            self.rules.unlight(turn);
        }
    }

    /// Opens Antivirus on its quarantine tab.
    pub fn open_quarantine(&mut self) {
        self.select(Section::Antivirus);
        self.antivirus.show(antivirus::Tab::Quarantine);
    }

    /// Goes where a launch asked.
    pub fn open(&mut self, target: Open) {
        match target {
            Open::Page(section) => {
                self.select(section);
            }
            Open::App(key) => self.open_app(key),
            Open::Pkg(base) => self.open_pkg(base),
            Open::Quarantine => self.open_quarantine(),
            Open::Profile(name) => {
                self.select(Section::Permissions);
                self.permissions.open_profile(name);
            }
        }
    }

    /// Opens the AUR page on the review sheet of package base `base`; a review that has not
    /// arrived yet is opened when it does, and one that is not there says so.
    pub fn open_pkg(&mut self, base: String) {
        self.select(Section::Reviews);
        self.reviews.open_pkg(base);
    }

    /// Ctrl+`n`: true when it selected another section.
    pub fn shortcut_selects(&mut self, id: u16) -> bool {
        Section::from_shortcut(id).is_some_and(|section| self.select(section))
    }

    /// What the window itself does with an event; true when it asks for a new frame.
    pub fn handle(&mut self, ev: &UiEvent) -> bool {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => nav_section(*key)
                .or_else(|| Summary::target(ev).filter(|_| self.section == Section::Summary))
                .or_else(|| {
                    let link = *key == connections::see_blocks_key();
                    (link && self.section == Section::Connections).then_some(Section::Blocks)
                })
                .is_some_and(|section| self.select(section)),
            _ => false,
        }
    }

    /// Whether the data of the areas can be read at all.
    fn readable(&self) -> bool {
        matches!(self.env.source.link(), Link::ReadOnly | Link::Ready)
    }

    /// The count on the side list's item: only what is live or new.
    pub fn badge(&self, section: Section) -> u32 {
        // Antivirus counts its quarantine, not the area its page reads first.
        let area = if section == Section::Antivirus {
            Area::Quarantine
        } else {
            section.area()
        };
        if !self.readable() || self.env.source.area(area).state != AreaState::Ready {
            return 0;
        }
        match section {
            Section::Vulnerabilities => {
                let area = self.env.source.area(Area::Vulnerabilities);
                crate::source::vulnerabilities(&area)
                    .iter()
                    .filter(|item| item.fixed.is_some())
                    .count() as u32
            }
            Section::Sensors => Sensors::in_use(&self.env),
            Section::Reviews => Reviews::pending(&self.env) + Reviews::waiting(&self.env),
            Section::Connections => Connections::new_count(&self.env),
            Section::Antivirus => Antivirus::count(&self.env),
            Section::Drift => Drift::count(&self.env),
            _ => 0,
        }
    }

    /// The top bar's line after the title for the selected page.
    pub fn status(&self) -> Option<String> {
        let env = &self.env;
        match self.section {
            Section::Summary => Some(
                if env.source.link() == Link::ReadOnly {
                    copy::summary::READ_ONLY
                } else {
                    copy::summary::READY
                }
                .to_owned(),
            ),
            Section::Vulnerabilities => Vulnerabilities::status(env),
            Section::Sensors => Sensors::status(env),
            Section::Permissions => self.permissions.status(env),
            Section::Reviews => Reviews::status(env),
            Section::Connections => Connections::status(env),
            Section::Listeners => Listeners::status(env),
            Section::Blocks => Some(rules_status(env)),
            Section::Antivirus => self.antivirus.status(env),
            Section::Services => Services::status(env),
            Section::Drift => Drift::status(env),
        }
    }

    /// The whole window, with `page` as the content of the selected section, `above` it the panic
    /// strip and `status` after the title. A page fills the room beside the list.
    pub fn frame(
        &self,
        above: Option<View>,
        page: View,
        status: Option<&str>,
        cx: &ViewCx<'_>,
    ) -> View {
        let theme = cx.theme;
        let (width, height) = cx.size;
        let body_height = (height - theme.metrics.title_band).max(0.0);
        let mut content = view::col(main_key()).grow().gap(theme.spacing.sm);
        if let Some(above) = above {
            content = content.child(above);
        }
        let content =
            content.child(nav::section_page(PREFIX, self.section.index(), page.grow()).grow());
        let spec = Frame {
            brand: Some(copy::APP_NAME),
            leading: None,
            title: self.section.title(),
            search: None,
            search_open: false,
            trailing: status.map(|status| topbar::status_line(theme, PREFIX, status)),
            trailing_width: 0.0,
            nav: Some(nav::side_list_fitted(
                theme,
                PREFIX,
                &Section::ALL,
                self.section,
                width,
                (body_height - theme.metrics.window_margin).max(0.0),
                |section| self.badge(section),
            )),
            content,
        };
        pieces::frame(PREFIX, spec, cx)
    }

    /// The search field of the page the last view showed, if it showed one.
    pub fn search_field(&self) -> Option<Key> {
        self.shown_search.get()
    }

    /// The key of the selected section's search field, shown or not.
    fn section_search(&self) -> Option<Key> {
        match self.section {
            Section::Vulnerabilities => Some(Vulnerabilities::search_key()),
            Section::Services => Some(Services::search_key()),
            Section::Permissions => Some(permissions::search_key()),
            Section::Connections => Some(connections::detail_search_key()),
            Section::Blocks => Some(blocks::page::search_key()),
            _ => None,
        }
    }

    /// The content of the selected section when its area can be read.
    fn page(&self, cx: &ViewCx<'_>) -> View {
        let env = &self.env;
        match self.section {
            Section::Summary => self.summary.view(env, cx),
            Section::Vulnerabilities => self.vulnerabilities.view(env, cx),
            Section::Sensors => self.sensors.view(env, cx),
            Section::Permissions => self.permissions.view(env, cx),
            Section::Reviews => self.reviews.view(env, cx),
            Section::Connections => self.connections.view(env, cx),
            Section::Listeners => self.listeners.view(env, cx),
            Section::Blocks => self.rules.view(env, self.blocks.busy(env), cx),
            Section::Antivirus => self.antivirus.view(env, cx),
            Section::Services => self.services.view(env, cx),
            Section::Drift => self.drift.view(env, cx),
        }
    }

    /// Lifts the panic flag on a worker; one call at a time.
    fn lift_panic(&mut self, cx: &mut AppCx<'_>) {
        if self.lifting_panic {
            return;
        }
        let job = panic::Lift::new(&self.env);
        let started = self
            .env
            .workers
            .spawn(move || job.run(), Message::PanicLifted);
        self.lifting_panic = matches!(started, Ok(true));
        if !self.lifting_panic {
            tell(
                cx,
                Feedback::Failed(calisto_client::copy::call_error(
                    &calisto_client::CallError::Dropped,
                )),
            );
        }
    }

    /// Starts `call` on a worker; the person is told when it cannot start.
    fn start(&mut self, call: Call, cx: &mut AppCx<'_>) {
        let job = self.drift.job(call, &self.env);
        let started = self.env.workers.spawn(move || job.run(), Message::Acted);
        if !matches!(started, Ok(true)) {
            tell(
                cx,
                Feedback::Failed(calisto_client::copy::call_error(
                    &calisto_client::CallError::Dropped,
                )),
            );
        }
    }

    fn page_event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) -> bool {
        let env = self.env.clone();
        if let UiEvent::Click(key) | UiEvent::Activate(key) = ev {
            if *key == states::copy_key() {
                let Some(command) = states::command(env.source.link()) else {
                    return true;
                };
                cx.copy(command.to_owned());
                cx.show_notice(Notice {
                    icon: "check",
                    text: copy::states::COPIED.to_owned(),
                    kind: NoticeKind::Info,
                });
                return true;
            }
        }
        if let UiEvent::Click(key) | UiEvent::Activate(key) = ev {
            if *key == connections::states::copy_key() {
                cx.copy(copy::connections::SERVICE_COMMAND.to_owned());
                cx.show_notice(Notice {
                    icon: "check",
                    text: copy::states::COPIED.to_owned(),
                    kind: NoticeKind::Info,
                });
                return true;
            }
        }
        if let UiEvent::Click(key) | UiEvent::Activate(key) = ev {
            if *key == panic::lift_key() {
                self.lift_panic(cx);
                return true;
            }
        }
        // The bar floats over every page, so its buttons are asked first.
        if self.blocks.event(ev, &env, cx) {
            return true;
        }
        if matches!(ev, UiEvent::NoticeAction(id) if *id == connections::UNDO) {
            return self.connections.event(ev, &env, &mut self.blocks, cx).0;
        }
        if matches!(ev, UiEvent::NoticeAction(id) if *id == antivirus::UNDO) {
            return self.antivirus.event(ev, &env, cx);
        }
        if let UiEvent::NoticeAction(id) = ev {
            if *id == drift::UNDO {
                if let Some(call) = self.drift.undo_call() {
                    self.start(call, cx);
                }
                return true;
            }
        }
        // A unit dialog is over the window whatever the page: its keys and the notice's «Deshacer».
        if (self.services.dialog_open()
            || matches!(ev, UiEvent::NoticeAction(id) if *id == services::UNDO))
            && self.services.act_event(ev, &env, cx)
        {
            return true;
        }
        if matches!(ev, UiEvent::NoticeAction(id) if *id == reviews::UNDO) {
            return self.reviews.event(ev, &env, cx);
        }
        if matches!(ev, UiEvent::NoticeAction(id) if *id == permissions::UNDO) {
            return self.permissions.event(ev, &env, cx);
        }
        match self.section {
            Section::Summary => self.summary.event(ev),
            Section::Vulnerabilities => self.vulnerabilities.event(ev, &env, cx),
            Section::Sensors => self.sensors.event(ev),
            Section::Permissions => self.permissions.event(ev, &env, cx),
            Section::Reviews => self.reviews.event(ev, &env, cx),
            Section::Connections => {
                let (taken, show) = self.connections.event(ev, &env, &mut self.blocks, cx);
                if let Some(show) = show {
                    self.show_rule(&show, cx);
                }
                taken
            }
            Section::Listeners => self.listeners.event(ev, &env),
            Section::Blocks => {
                let (taken, open_app) = self.rules.event(ev, &env, &mut self.blocks, cx);
                if let Some(key) = open_app {
                    self.open_app(key);
                }
                taken
            }
            Section::Antivirus => self.antivirus.event(ev, &env, cx),
            Section::Services => self.services.event(ev, &env, cx),
            Section::Drift => {
                if let UiEvent::Click(key) | UiEvent::Activate(key) = ev {
                    if let Some(call) = self.drift.call_for(*key, &env) {
                        self.start(call, cx);
                        return true;
                    }
                }
                self.drift.event(ev)
            }
        }
    }
}

/// Whether `view` or a node under it is keyed `key`.
fn holds(view: &View, key: Key) -> bool {
    view.key == key || view.children.iter().any(|child| holds(child, key))
}

/// Tells the person how a call went, with «Deshacer» when it can be undone.
fn tell(cx: &mut AppCx<'_>, feedback: Feedback) {
    match feedback {
        Feedback::Said { text, undoable } => {
            let notice = Notice {
                icon: "check",
                text,
                kind: NoticeKind::Info,
            };
            if undoable {
                cx.show_notice_with_action(
                    notice,
                    NoticeAction {
                        label: copy::drift::UNDO.to_owned(),
                        id: drift::UNDO,
                    },
                );
            } else {
                cx.show_notice(notice);
            }
        }
        Feedback::Failed(text) => cx.show_notice(Notice {
            icon: "circle-alert",
            text,
            kind: NoticeKind::Error,
        }),
    }
}

/// The key of the area a page fills.
pub fn main_key() -> Key {
    Key::named("barita-main")
}

impl App for Barita {
    type Message = Message;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        // The strip takes its room from the page under it.
        let strip = panic::on(&self.env).then(|| {
            let width = page_area(cx).0;
            panic::strip(&self.env, self.lifting_panic, width, cx)
        });
        let taken = strip
            .as_ref()
            .map_or(0.0, |(_, height)| height + cx.theme.spacing.sm);
        let window = cx;
        let cx = &ViewCx {
            size: (cx.size.0, cx.size.1 - taken),
            ..*cx
        };
        let board = match self.section {
            Section::Connections => connections::states::board(&self.env, cx),
            Section::Antivirus => antivirus::board(&self.env, cx),
            Section::Blocks => blocks::page::board(&self.env, cx),
            section => states::board(&self.env, section, cx),
        };
        let status = if board.is_some() { None } else { self.status() };
        let page = board.unwrap_or_else(|| self.page(cx));
        let strip = strip.map(|(view, _)| view);
        let root = self.frame(strip, page, status.as_deref(), window);
        self.shown_search
            .set(self.section_search().filter(|key| holds(&root, *key)));
        match self.blocks.bar_view(&self.env, window) {
            Some(bar) => root.child(bar),
            None => root,
        }
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if self.handle(&ev) || self.page_event(&ev, cx) {
            cx.redraw();
        }
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        match msg {
            Message::Activate => cx.activate(),
            Message::Open(target) => {
                self.open(target);
                Reviews::clear_field(cx);
                cx.activate();
            }
            Message::Changed => {
                let env = self.env.clone();
                self.antivirus.changed(&env, cx);
                self.blocks.changed(&env, cx);
                self.permissions.link_changed(&env);
            }
            Message::Found(answer) => self.permissions.found(answer),
            Message::Handed(answer) => self.permissions.handed(answer),
            Message::HandedTick(timer) => self.permissions.handed_timer(timer),
            Message::PanicLifted(result) => {
                self.lifting_panic = false;
                let feedback = match panic::said(&result) {
                    Ok(text) => Feedback::Said {
                        text,
                        undoable: false,
                    },
                    Err(text) => Feedback::Failed(text),
                };
                tell(cx, feedback);
            }
            Message::Net(done) => {
                let env = self.env.clone();
                self.blocks.done(done, &env, cx);
            }
            Message::Unlight(turn) => self.rules.unlight(turn),
            Message::Browser { key, browser } => self.connections.browser_known(key, browser),
            Message::Countdown => {
                let env = self.env.clone();
                self.blocks.countdown(&env, cx);
            }
            Message::Acted(acted) => match acted.section {
                Section::Drift => {
                    let feedback = self.drift.acted(acted);
                    tell(cx, feedback);
                }
                Section::Permissions => self.permissions.acted(acted, cx),
                Section::Connections => self.connections.acted(acted, cx),
                Section::Antivirus => self.antivirus.acted(acted, cx),
                Section::Services => self.services.acted(acted, cx),
                Section::Reviews => self.reviews.acted(acted, cx),
                _ => {}
            },
            Message::Hematita(Err(error)) => {
                eprintln!("barita: {error}");
                tell(
                    cx,
                    Feedback::Failed(copy::services::HEMATITA_FAILED.to_owned()),
                );
            }
            Message::Hematita(Ok(())) => {}
            Message::Malaquita(Err(error)) => {
                eprintln!("barita: {error}");
                tell(
                    cx,
                    Feedback::Failed(copy_profiles::MALAQUITA_FAILED.to_owned()),
                );
            }
            Message::Malaquita(Ok(())) => {}
            Message::Folder(result) => Reviews::folder_opened(result, cx),
        }
        cx.redraw();
    }

    fn chosen(&mut self, tag: u32, paths: Vec<PathBuf>, cx: &mut AppCx<'_>) {
        let env = self.env.clone();
        self.antivirus.chosen(tag, paths, &env, cx);
        cx.redraw();
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        match self.section {
            Section::Summary => self.summary.tick(cx),
            Section::Vulnerabilities => self.vulnerabilities.tick(cx),
            Section::Sensors => self.sensors.tick(cx),
            Section::Permissions => {
                self.permissions.tick(cx);
                if !self.services.dialog_open() {
                    let shown = Permissions::editor_shown(cx);
                    self.permissions.watch_handed(&self.env, shown);
                    self.permissions.spawn_handed(&self.env);
                }
            }
            Section::Reviews => self.reviews.tick(cx),
            Section::Connections => self.connections.tick(cx),
            Section::Listeners => self.listeners.tick(cx),
            Section::Blocks => self.rules.tick(cx),
            Section::Antivirus => self.antivirus.tick(cx),
            Section::Services => self.services.tick(cx),
            Section::Drift => self.drift.tick(cx),
        }
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        if self.services.dialog_open() {
            return self.services.modal(&self.env, cx);
        }
        match self.section {
            Section::Connections => self.connections.modal(&self.env, cx),
            Section::Permissions => self.permissions.modal(&self.env, cx),
            Section::Antivirus => self.antivirus.modal(&self.env, cx),
            Section::Blocks => self.rules.modal(&self.env, self.blocks.busy(&self.env), cx),
            _ => None,
        }
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        if self.services.dialog_open() {
            if self.services.modal_dismissed(cx) {
                cx.redraw();
            }
            return;
        }
        let env = self.env.clone();
        let closed = match self.section {
            Section::Connections => self.connections.modal_dismissed(cx),
            Section::Permissions => self.permissions.modal_dismissed(cx),
            Section::Antivirus => self.antivirus.modal_dismissed(&env, cx),
            Section::Blocks => self.rules.modal_dismissed(cx),
            _ => false,
        };
        if closed {
            cx.redraw();
        }
    }

    fn menu_picked(&mut self, anchor: Key, index: usize, cx: &mut AppCx<'_>) {
        if self.section == Section::Blocks && self.rules.menu_picked(anchor, index) {
            cx.redraw();
        }
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if id == SEARCH_SHORTCUT {
            if let Some(key) = self.search_field() {
                cx.focus(key);
                cx.redraw();
            }
        } else if self.shortcut_selects(id) {
            cx.redraw();
        }
    }
}

/// The bus name the window claims, for the binary.
pub const NAME: ActivationName = activation::NAME;
