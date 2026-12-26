//! The application: one window, the side list of nine sections, the top bar and the page of the
//! selected section, read from Calisto's areas.

use std::time::Duration;

use calisto_client::{Area, AreaState, Link};
use celestina_app::{
    nav::{self, Section as NavSection},
    topbar, App, AppCx, Key, Notice, NoticeAction, NoticeKind, Shortcut, TickCx, UiEvent, View,
    ViewCx, WindowOptions,
};
use celestina_core::activation::ActivationName;
use celestina_paint::{IconThemes, Theme};
use celestina_tokens::generated::{size, spacing};
use celestina_ui::view;
use taffy::LengthPercentage;

use crate::{
    activation,
    args::Open,
    connections::{self, Connections},
    copy,
    drift::{self, Call, Drift, Feedback},
    listeners::Listeners,
    permissions::{self, Permissions},
    reviews::{self, Reviews},
    sensors::Sensors,
    services::{self, Services},
    source::{Acted, Env},
    states,
    summary::Summary,
    vulnerabilities::Vulnerabilities,
};

/// The prefix of the keys the toolkit's side list and top bar give their nodes.
const PREFIX: &str = "barita";

/// The pages of the window, in the order of the side list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Summary,
    Vulnerabilities,
    Sensors,
    Permissions,
    Reviews,
    Connections,
    Listeners,
    Services,
    Drift,
}

impl Section {
    /// Every section in the order of the side list and of Ctrl+1 to Ctrl+9.
    pub const ALL: [Section; 9] = [
        Section::Summary,
        Section::Vulnerabilities,
        Section::Sensors,
        Section::Permissions,
        Section::Reviews,
        Section::Connections,
        Section::Listeners,
        Section::Services,
        Section::Drift,
    ];

    /// Where the section stands in [`Section::ALL`].
    pub const fn index(self) -> usize {
        match self {
            Section::Summary => 0,
            Section::Vulnerabilities => 1,
            Section::Sensors => 2,
            Section::Permissions => 3,
            Section::Reviews => 4,
            Section::Connections => 5,
            Section::Listeners => 6,
            Section::Services => 7,
            Section::Drift => 8,
        }
    }

    /// The title the side list, the top bar and the page show.
    pub const fn title(self) -> &'static str {
        match self {
            Section::Summary => copy::section::SUMMARY,
            Section::Vulnerabilities => copy::section::VULNERABILITIES,
            Section::Sensors => copy::section::SENSORS,
            Section::Permissions => copy::section::PERMISSIONS,
            Section::Reviews => copy::section::REVIEWS,
            Section::Connections => copy::section::CONNECTIONS,
            Section::Listeners => copy::section::LISTENERS,
            Section::Services => copy::section::SERVICES,
            Section::Drift => copy::section::DRIFT,
        }
    }

    /// An English identifier: the `--log-sections` line.
    pub const fn slug(self) -> &'static str {
        match self {
            Section::Summary => "summary",
            Section::Vulnerabilities => "vulnerabilities",
            Section::Sensors => "sensors",
            Section::Permissions => "permissions",
            Section::Reviews => "reviews",
            Section::Connections => "connections",
            Section::Listeners => "listeners",
            Section::Services => "services",
            Section::Drift => "drift",
        }
    }

    /// The area the page reads first: what must be ready before the page shows.
    pub const fn area(self) -> Area {
        match self {
            Section::Summary => Area::Overview,
            Section::Vulnerabilities => Area::Vulnerabilities,
            Section::Sensors => Area::Sensors,
            Section::Permissions => Area::Permissions,
            Section::Reviews => Area::Reviews,
            Section::Connections => Area::Connections,
            Section::Listeners => Area::Listeners,
            Section::Services => Area::Services,
            Section::Drift => Area::Drift,
        }
    }

    /// The number of Ctrl+n, from 1.
    pub const fn shortcut_id(self) -> u16 {
        self.index() as u16 + 1
    }

    /// The section a `--page` word names: its slug, or `aur` for the AUR page.
    pub fn from_name(name: &str) -> Option<Section> {
        if name == "aur" {
            return Some(Section::Reviews);
        }
        Section::ALL
            .into_iter()
            .find(|section| section.slug() == name)
    }

    pub fn from_shortcut(id: u16) -> Option<Section> {
        usize::from(id)
            .checked_sub(1)
            .and_then(|index| Section::ALL.get(index).copied())
    }
}

impl NavSection for Section {
    const LIST: &'static [Section] = &Section::ALL;
    const MARKER_KEY: &'static str = "barita-section-marker";

    fn title(self) -> &'static str {
        Section::title(self)
    }

    /// The semantic icon of the side list (`celestina-style/icons`).
    fn icon(self) -> &'static str {
        match self {
            Section::Summary => "shield",
            Section::Vulnerabilities => "circle-alert",
            Section::Sensors => "camera",
            Section::Permissions => "key",
            Section::Reviews => "package",
            Section::Connections => "wifi",
            Section::Listeners => "globe",
            Section::Services => "power",
            Section::Drift => "clock-arrow-up",
        }
    }
}

/// The section whose item of the side list is keyed `key`.
pub fn nav_section(key: Key) -> Option<Section> {
    nav::section_of(PREFIX, &Section::ALL, key)
}

/// What the client, the workers and the hand-off send to the loop.
#[derive(Debug)]
pub enum Message {
    /// A second launch asked this window to come forward.
    Activate,
    /// A second launch (`--page`, `--app` or `--pkg`) or the notice's «Ver» asks for a place: a
    /// page, Conexiones on one application, or the review sheet of one package.
    Open(Open),
    /// Calisto's link or an area changed.
    Changed,
    /// A worker's answer to an `act` or an `undo`.
    Acted(Acted),
    /// The answer of the call that raises Hematita.
    Hematita(Result<(), String>),
    /// The answer of the call that opens a package's folder.
    Folder(Result<(), String>),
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

/// Ctrl+1 to Ctrl+9, one per section; Ctrl only.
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
    services: Services,
    drift: Drift,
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
            services: Services::new(),
            drift: Drift::new(),
        }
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

    /// Selects `section`; true when it was another one.
    pub fn select(&mut self, section: Section) -> bool {
        if section == self.section {
            return false;
        }
        if self.section == Section::Connections {
            self.connections.leave(&self.env);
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

    /// Goes where a launch asked.
    pub fn open(&mut self, target: Open) {
        match target {
            Open::Page(section) => {
                self.select(section);
            }
            Open::App(key) => self.open_app(key),
            Open::Pkg(base) => self.open_pkg(base),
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
        if !self.readable() || self.env.source.area(section.area()).state != AreaState::Ready {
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
            Section::Permissions => Permissions::status(env),
            Section::Reviews => Reviews::status(env),
            Section::Connections => Connections::status(env),
            Section::Listeners => Listeners::status(env),
            Section::Services => Services::status(env),
            Section::Drift => Drift::status(env),
        }
    }

    /// The whole window for `size`, with `page` as the content of the selected section and `status`
    /// after the title. A page fills the room beside the list.
    pub fn frame(&self, theme: &Theme, size: (f32, f32), page: View, status: Option<&str>) -> View {
        let mode = nav::mode(size.0);
        let body_height = (size.1 - spacing::TOP_BAR_HEIGHT).max(0.0);
        let main_width = (size.0 - nav::width(mode)).max(0.0);
        let mut main = view::col(main_key())
            .size(main_width, body_height)
            .padding_sides(0.0, size::WINDOW_MARGIN, size::WINDOW_MARGIN)
            .child(nav::section_page(PREFIX, self.section.index(), page.grow()).grow());
        main.style.padding.left = LengthPercentage::length(spacing::SM);
        let body = view::row(Key::named("barita-body"))
            .height(body_height)
            .child(nav::side_list_with_badges(
                theme,
                PREFIX,
                &Section::ALL,
                self.section,
                size.0,
                |section| self.badge(section),
            ))
            .child(main);
        view::col(Key::named("barita-root"))
            .size(size.0, size.1)
            .child(topbar::top_bar(
                theme,
                PREFIX,
                copy::APP_NAME,
                self.section.title(),
                status.map(|status| topbar::status_line(theme, PREFIX, status)),
                size.0,
            ))
            .child(body)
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
            Section::Services => self.services.view(env, cx),
            Section::Drift => self.drift.view(env, cx),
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
                cx.copy(copy::states::STOPPED_COMMAND.to_owned());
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
        if matches!(ev, UiEvent::NoticeAction(id) if *id == connections::UNDO) {
            return self.connections.event(ev, &env, cx);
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
            Section::Connections => self.connections.event(ev, &env, cx),
            Section::Listeners => self.listeners.event(ev, &env),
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
        let board = if self.section == Section::Connections {
            connections::states::board(&self.env, cx)
        } else {
            states::board(&self.env, self.section, cx)
        };
        let status = if board.is_some() { None } else { self.status() };
        let page = board.unwrap_or_else(|| self.page(cx));
        self.frame(cx.theme, cx.size, page, status.as_deref())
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
            Message::Changed => {}
            Message::Acted(acted) => match acted.section {
                Section::Drift => {
                    let feedback = self.drift.acted(acted);
                    tell(cx, feedback);
                }
                Section::Permissions => self.permissions.acted(acted, cx),
                Section::Connections => self.connections.acted(acted, cx),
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
            Message::Folder(result) => Reviews::folder_opened(result, cx),
        }
        cx.redraw();
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        match self.section {
            Section::Summary => self.summary.tick(cx),
            Section::Vulnerabilities => self.vulnerabilities.tick(cx),
            Section::Sensors => self.sensors.tick(cx),
            Section::Permissions => self.permissions.tick(cx),
            Section::Reviews => self.reviews.tick(cx),
            Section::Connections => self.connections.tick(cx),
            Section::Listeners => self.listeners.tick(cx),
            Section::Services => self.services.tick(cx),
            Section::Drift => self.drift.tick(cx),
        }
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        if self.services.dialog_open() {
            return self.services.modal(&self.env, cx);
        }
        match self.section {
            Section::Permissions => self.permissions.modal(&self.env, cx),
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
        if self.section == Section::Permissions && self.permissions.modal_dismissed(cx) {
            cx.redraw();
        }
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if self.shortcut_selects(id) {
            cx.redraw();
        }
    }
}

/// The bus name the window claims, for the binary.
pub const NAME: ActivationName = activation::NAME;
