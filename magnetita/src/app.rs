//! The application: one window, the side list with the daemon's foot line,
//! the top bar and the page of the selected section.

use celestina_app::nav::Section as _;
use std::{io, sync::Arc, time::Duration};

use celestina_app::{
    nav, page, scroll_area, topbar,
    worker::{spawn_holding, Delivery, Posts},
    App, AppCx, ImageCx, Key, RawInput, ScrollState, Sender, Shortcut, TickCx, UiEvent, VideoCx,
    View, ViewCx, WindowId, WindowOptions, DROP_URI_LIST,
};
use celestina_app_pieces::{self as pieces, Frame};
use celestina_paint::{IconThemes, Theme};
use celestina_tokens::generated::control;
use celestina_ui::view;
use magnetita_client::lifecycle::{Owned, Reload};

use crate::{
    adb_pair::{self, AdbHandle},
    calls::CallsPage,
    copy,
    devices::DevicesPage,
    messages::MessagesPage,
    mirror::{Mirror, MirrorMessage},
    section::{Cx, Page, PageMessage, Section},
    settings::SettingsPage,
    source::{Action, Link, Reading, Source},
};

/// The app id the compositor matches the desktop entry and window rules with.
pub const APP_ID: &str = "org.celestina.Magnetita";

/// The prefix of the keys the toolkit's side list and top bar give their nodes.
pub(crate) const PREFIX: &str = "magnetita";

/// The size the window opens at, and the smallest it takes. Token
/// candidates: no token names a window size.
const OPEN_SIZE: (u32, u32) = (980, 800);
const MIN_SIZE: (u32, u32) = (420, 480);

/// Ctrl+F: the search of the page shown. The sections take 1 to 4.
pub const SEARCH_SHORTCUT: u16 = 5;

/// How much faster than the title what follows it gives way.
const TRAILING_SHRINK: f32 = 100.0;

/// The xkb keysym of the digit zero: the digit keys are their ASCII codes.
const KEYSYM_DIGIT_ZERO: u32 = 0x30;

/// The name of the threads that read the daemon.
const THREAD_NAME: &str = "magnetita-bus";

/// What the workers send to the loop.
#[derive(Debug)]
pub enum Message {
    /// The loop runs: the first read, and the page shown starts its own.
    Started,
    /// The daemon said something changed.
    Changed,
    /// A read of the devices finished.
    Devices(Reading),
    /// A worker's answer for a page.
    Page(PageMessage),
    /// The hosted mirror's workers.
    Mirror(MirrorMessage),
    /// A worker of the wireless-mirror pairing dialog.
    Adb(adb_pair::Msg),
}

/// How the window opens; `mirror` starts it hidden, as `--mirror` has no
/// main window.
pub fn window_options(mirror: bool, exit_after: Option<Duration>, metrics: bool) -> WindowOptions {
    WindowOptions {
        app_id: APP_ID,
        title: copy::APP_NAME.to_owned(),
        size: OPEN_SIZE,
        min_size: Some(MIN_SIZE),
        max_size: None,
        shortcuts: shortcuts(),
        exit_after,
        metrics,
        icon_themes: IconThemes::SuiteOnly,
        start_hidden: mirror,
        drop_mime: Some(DROP_URI_LIST),
    }
}

/// Ctrl+1 to Ctrl+4, one per section, and Ctrl+F for the search; Ctrl only.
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
        .chain([pieces::search_shortcut(SEARCH_SHORTCUT)])
        .collect()
}

/// The section whose item of the side list is keyed `key`.
pub fn nav_section(key: Key) -> Option<Section> {
    nav::section_of(PREFIX, &Section::ALL, key)
}

/// The way the app reaches the daemon off the loop: the source, the loop's
/// door and the owner of the watcher thread. Bus work never runs on the loop.
#[derive(Clone)]
pub struct Workers {
    posts: Posts<Message>,
    source: Arc<dyn Source>,
    owned: Arc<Owned>,
    /// The wireless-mirror pairing dialog every page may open.
    adb: AdbHandle,
}

impl Workers {
    pub fn new(source: Arc<dyn Source>) -> Workers {
        Workers {
            posts: Posts::new(),
            source,
            owned: Arc::default(),
            adb: AdbHandle::default(),
        }
    }

    /// The wireless-mirror pairing dialog.
    pub fn adb(&self) -> &AdbHandle {
        &self.adb
    }

    /// Called once by the setup of `run`.
    pub fn connect(&self, sender: Sender<Message>) {
        self.posts.connect(sender);
    }

    /// [`Workers::connect`] over any way of posting; for the tests.
    pub fn connect_with(&self, factory: impl Fn() -> Delivery<Message> + 'static) {
        self.posts.connect_with(factory);
    }

    /// A way to post to the loop for one worker; none before the loop runs.
    pub fn delivery(&self) -> Option<Delivery<Message>> {
        self.posts.delivery()
    }

    /// The source the pages read from.
    pub fn source(&self) -> &Arc<dyn Source> {
        &self.source
    }

    /// Starts the read of the devices numbered `seq` on a thread of its own;
    /// `Ok(false)` before the loop runs.
    ///
    /// # Errors
    ///
    /// The operating system refused the thread.
    pub fn read_devices(&self, seq: u64) -> io::Result<bool> {
        let Some(delivery) = self.posts.delivery() else {
            return Ok(false);
        };
        let source = Arc::clone(&self.source);
        spawn_holding(THREAD_NAME, (), delivery, move |post| {
            // A loop that is gone has nobody to tell.
            let _ = post(Message::Devices(Reading {
                seq,
                devices: source.devices(),
            }));
        })
        .map(|()| true)
    }

    /// Starts `work` on a thread of its own, over the source, and posts
    /// `wrap` of its result; false before the loop runs.
    pub fn spawn<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn Source) -> T + Send + 'static,
        wrap: fn(T) -> Message,
    ) -> bool {
        let Some(delivery) = self.posts.delivery() else {
            return false;
        };
        let source = Arc::clone(&self.source);
        let started = spawn_holding(THREAD_NAME, (), delivery, move |post| {
            // A loop that is gone has nobody to tell.
            let _ = post(wrap(work(&*source)));
        });
        if let Err(error) = &started {
            eprintln!("magnetita: no thread for the daemon: {error}");
        }
        started.is_ok()
    }

    /// Asks the daemon for `action` on a worker and posts `done` of the answer.
    pub fn act(&self, action: Action, done: fn(Result<(), String>) -> Message) -> bool {
        self.spawn(move |source| source.act(action), done)
    }

    /// Posts `make()` after `delay`, from a thread of its own.
    pub fn after(&self, delay: Duration, make: impl FnOnce() -> Message + Send + 'static) -> bool {
        let Some(delivery) = self.posts.delivery() else {
            return false;
        };
        spawn_holding(THREAD_NAME, (), delivery, move |post| {
            std::thread::sleep(delay);
            let _ = post(make());
        })
        .is_ok()
    }

    /// Posts `make()` every `period`, `times` times, until the loop is gone.
    pub fn every(
        &self,
        period: Duration,
        times: u32,
        make: impl Fn() -> Message + Send + 'static,
    ) -> bool {
        let Some(delivery) = self.posts.delivery() else {
            return false;
        };
        spawn_holding(THREAD_NAME, (), delivery, move |post| {
            for _ in 0..times {
                std::thread::sleep(period);
                if !post(make()) {
                    break;
                }
            }
        })
        .is_ok()
    }

    /// Starts the one watcher of the daemon's signals; every burst posts
    /// [`Message::Changed`]. False before the loop runs.
    pub fn watch(&self) -> bool {
        let Some(post) = self.posts.delivery() else {
            return false;
        };
        let source = Arc::clone(&self.source);
        self.owned.spawn(move |guard| {
            let result = source.watch(
                guard,
                Box::new(move || {
                    // A loop that is gone has nobody to tell.
                    let _ = post(Message::Changed);
                }),
            );
            if let Err(error) = result {
                eprintln!("magnetita: the daemon's signals are not watched: {error}");
            }
        });
        true
    }
}

/// The one `App` value of the window.
pub struct Magnetita {
    section: Section,
    /// One page per section, in the order of [`Section::ALL`].
    pages: [Box<dyn Page>; 4],
    link: Link,
    scroll: ScrollState,
    /// The newest read applied; an older one that arrives late is dropped.
    applied: u64,
    /// The number of the last read started.
    issued: u64,
    reload: Reload,
    workers: Workers,
    log_sections: bool,
    /// Frames left in which the page is scrolled to its end: the layout a
    /// change asked it for is a frame behind.
    end_frames: u8,
    /// The mirror's window, shown from this process; none in the tests.
    mirror: Option<Mirror>,
}

impl Magnetita {
    /// A window on the first section over `workers`' source, every page not
    /// yet written a placeholder.
    pub fn new(workers: Workers) -> Magnetita {
        Magnetita {
            section: Section::Devices,
            pages: Section::ALL.map(|section| page_of(section, &workers)),
            link: Link::Waiting,
            scroll: ScrollState::new(),
            applied: 0,
            issued: 0,
            reload: Reload::default(),
            end_frames: 0,
            workers,
            log_sections: false,
            mirror: None,
        }
    }

    /// Shows the daemon's stream in a second window of this process.
    #[must_use]
    pub fn hosting_mirror(mut self, mirror: Mirror) -> Magnetita {
        self.mirror = Some(mirror);
        self
    }

    /// With `on`, the Devices page opens the phone's app picker once a
    /// connected phone is listed and its adb answers (`--pick-app`).
    #[must_use]
    pub fn picking_app(mut self, on: bool) -> Magnetita {
        if on {
            self.pages[Section::Devices.index()].pick_app();
        }
        self
    }

    /// Says on stderr which section is shown whenever it changes.
    #[must_use]
    pub fn logging_sections(mut self, on: bool) -> Magnetita {
        self.log_sections = on;
        self
    }

    /// The selected section.
    pub fn section(&self) -> Section {
        self.section
    }

    /// What the window knows of the daemon.
    pub fn link(&self) -> &Link {
        &self.link
    }

    /// Frames left in which the page follows its end.
    pub fn end_frames(&self) -> u8 {
        self.end_frames
    }

    /// The scroll state of the page area.
    pub fn scroll_state(&mut self) -> &mut ScrollState {
        &mut self.scroll
    }

    /// Selects `section`; true when it was another one. Each page starts at
    /// its top.
    pub fn select(&mut self, section: Section, cx: &mut dyn Cx) -> bool {
        if section == self.section {
            return false;
        }
        self.pages[self.section.index()].hidden();
        self.section = section;
        self.scroll = ScrollState::new();
        self.end_frames = 0;
        self.pages[section.index()].shown(cx);
        self.follow_page();
        if self.log_sections {
            eprintln!("magnetita: section {}", section.slug());
        }
        true
    }

    /// Ctrl+`n`: true when it selected another section.
    pub fn shortcut_selects(&mut self, id: u16, cx: &mut dyn Cx) -> bool {
        Section::from_shortcut(id).is_some_and(|section| self.select(section, cx))
    }

    /// The device whose mirror window is open, or none: the Dispositivos
    /// page reads "Detener el espejo" while one is.
    pub fn set_mirror_open(&mut self, device: Option<String>) {
        for page in &mut self.pages {
            page.mirror_open(device.clone());
        }
    }

    /// Asks for a read of the devices; reads that arrive while one is in
    /// flight fold into one follow-up.
    pub fn refresh(&mut self) {
        if self.reload.request() {
            self.start_read();
        }
    }

    fn start_read(&mut self) {
        self.issued += 1;
        match self.workers.read_devices(self.issued) {
            Ok(true) => {}
            Ok(false) => self.abandon_read(),
            Err(error) => {
                eprintln!("magnetita: the devices were not read: {error}");
                self.abandon_read();
            }
        }
    }

    fn abandon_read(&mut self) {
        if self.reload.finish() {
            let _ = self.reload.finish();
        }
    }

    /// Applies a finished read when it is newer than the last one applied and
    /// hands the result to every page; true when the window changed. A stale
    /// one is dropped.
    pub fn apply(&mut self, reading: Reading, cx: &mut dyn Cx) -> bool {
        if reading.seq <= self.applied {
            return false;
        }
        self.applied = reading.seq;
        let link = match reading.devices {
            Ok(devices) => Link::Up(devices),
            Err(error) => Link::Down(error),
        };
        if link == self.link {
            return false;
        }
        self.link = link;
        for page in &mut self.pages {
            page.link(&self.link, cx);
        }
        true
    }

    /// What a worker or the daemon sent to the window.
    pub fn update(&mut self, msg: Message, cx: &mut dyn Cx) {
        match msg {
            // Handled by `App::message`, which has the window's host.
            Message::Mirror(_) => {}
            Message::Adb(msg) => {
                if self.workers.adb().message(msg, &self.workers) {
                    cx.redraw();
                }
            }
            Message::Started => {
                self.refresh();
                self.pages[self.section.index()].shown(cx);
                cx.redraw();
            }
            Message::Changed => {
                self.refresh();
                for page in &mut self.pages {
                    page.daemon_changed(cx);
                }
            }
            Message::Devices(reading) => {
                if self.apply(reading, cx) {
                    cx.redraw();
                }
                if self.reload.finish() {
                    self.start_read();
                }
            }
            Message::Page(msg) => {
                let at = msg.section().index();
                let changed = self.pages[at].message(msg, cx);
                if at == self.section.index() {
                    self.follow_page();
                }
                if changed {
                    cx.redraw();
                }
            }
        }
    }

    /// What the window itself does with an event, else the selected page;
    /// true when it asks for a new frame.
    pub fn on_event(&mut self, ev: &UiEvent, cx: &mut dyn Cx) -> bool {
        if let Some(changed) = self.workers.adb().event(ev, cx, &self.workers) {
            return changed;
        }
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) if nav_section(*key).is_some() => {
                nav_section(*key).is_some_and(|section| self.select(section, cx))
            }
            UiEvent::Scroll(key, _, dy)
                if nav_section(*key).is_none()
                    && !self.pages[self.section.index()].holds_wheel() =>
            {
                self.scroll.wheel(*dy)
            }
            _ => {
                let changed = self.pages[self.section.index()].event(ev, cx);
                self.follow_page();
                changed
            }
        }
    }

    /// Scrolls the shown page to its end or its top when it asks.
    fn follow_page(&mut self) {
        let page = &mut self.pages[self.section.index()];
        if page.pin_end() {
            self.end_frames = END_FRAMES;
        }
        if page.pin_start() {
            self.scroll = ScrollState::new();
            self.end_frames = 0;
        }
    }

    /// Ctrl+F: true when the page shown has a search and took it.
    pub fn find_shortcut(&mut self, id: u16, cx: &mut dyn Cx) -> bool {
        id == SEARCH_SHORTCUT && self.pages[self.section.index()].find(cx)
    }

    /// Item `index` of the menu opened on `anchor` was chosen.
    pub fn pick(&mut self, anchor: Key, index: usize, cx: &mut dyn Cx) -> bool {
        self.pages[self.section.index()].menu_picked(anchor, index, cx)
    }

    /// The dialog of the selected page, if any, was dismissed.
    pub fn dismiss_modal(&mut self, cx: &mut dyn Cx) -> bool {
        if self.workers.adb().close(&self.workers) {
            return true;
        }
        self.pages[self.section.index()].modal_dismissed(cx)
    }

    /// The whole window of `cx.size` in the suite's page frame, with `page` as
    /// the content of the selected section, `header` fixed above it and
    /// `trailing` after the title in the top bar. The page builds its own cards
    /// ([`celestina_app::page::cards`]); the header keeps their left line.
    pub fn frame(
        &self,
        page: View,
        header: Option<(View, f32)>,
        trailing: Option<View>,
        cx: &ViewCx<'_>,
    ) -> View {
        let theme = cx.theme;
        let (width, height) = cx.size;
        let body_height = (height - theme.metrics.title_band).max(0.0);
        let page_width = content_width(theme, width);
        // The page scrolls down to the window's edge, over the frame's bottom
        // margin, which the column keeps under its last card instead.
        let mut main = view::col(main_key())
            .size(page_width, body_height)
            .shrink(0.0);
        let mut scrolled = body_height;
        if let Some((header, header_height)) = header {
            let header_height = header_height + theme.spacing.md;
            scrolled = (scrolled - header_height).max(0.0);
            main = main.child(
                view::col(Key::named("magnetita-head"))
                    .width(page_width)
                    .height(header_height)
                    .child(single(theme, header, width)),
            );
        }
        // The scroll area lays its content out against the root's width, not
        // its parent's: the width is stated.
        let column = view::col(Key::named("magnetita-column"))
            .width(page_width)
            .padding_sides(0.0, 0.0, theme.metrics.window_margin)
            .child(nav::section_page(PREFIX, self.section.index(), page));
        let shown = &self.pages[self.section.index()];
        let spec = Frame {
            brand: Some(copy::APP_NAME),
            leading: None,
            title: self.section.title(),
            search: shown.search(cx),
            search_open: shown.search_open(),
            // What follows the title gives way before the title does.
            trailing: self
                .bar_trailing(theme, trailing)
                .map(|view| view.min_width(0.0).shrink(TRAILING_SHRINK)),
            nav: Some(nav::side_list_with_badges(
                theme,
                PREFIX,
                &Section::ALL,
                self.section,
                width,
                |section| self.pages[section.index()].badge(),
            )),
            content: main.child(scroll_area(scroll_key(), &self.scroll, scrolled, column)),
        };
        pieces::frame(PREFIX, spec, cx)
    }

    /// What follows the title: the service's state when the daemon is not
    /// there, then the page's own control.
    fn bar_trailing(&self, theme: &Theme, page: Option<View>) -> Option<View> {
        let status = service_line(&self.link).map(|line| {
            topbar::status_line(theme, PREFIX, &line)
                .elide()
                .min_width(0.0)
        });
        match (status, page) {
            (Some(status), Some(page)) => Some(
                view::row(Key::named("magnetita-bar-trailing"))
                    .gap(theme.spacing.md)
                    .min_width(0.0)
                    .child(status)
                    .child(page.shrink(0.0)),
            ),
            (status, page) => status.or(page),
        }
    }
}

/// What the bar says of the service and the phones: nothing before the first
/// answer, that the service is not there, or who is connected.
pub fn service_line(link: &Link) -> Option<String> {
    match link {
        Link::Waiting => None,
        Link::Down(_) => Some(copy::SERVICE_UNAVAILABLE.to_owned()),
        Link::Up(devices) => Some(match link.connected() {
            0 => copy::NONE_CONNECTED.to_owned(),
            1 => devices
                .iter()
                .find(|device| device.connected)
                .map_or_else(|| copy::connected_line(1), |device| device.name.clone()),
            count => copy::connected_line(count),
        }),
    }
}

/// The room a page has from the content line to the window margin on the
/// right, in a window `window_width` wide.
pub fn content_width(theme: &Theme, window_width: f32) -> f32 {
    let left = page::content_start(theme, window_width);
    (window_width - left - theme.metrics.window_margin).max(0.0)
}

/// How wide a card is on a page of several, in a window `window_width` wide:
/// the column's width, one or two.
pub fn card_width(theme: &Theme, window_width: f32) -> f32 {
    let room = content_width(theme, window_width);
    if room >= control::CONTENT_COLUMNS_FROM {
        ((room - control::CONTENT_COLUMN_GAP) / 2.0).min(control::CONTENT_COLUMN_MAX)
    } else {
        room.min(control::CONTENT_COLUMN_MAX)
    }
}

/// How wide a page that is always one column is (a list, a thread).
pub fn list_width(theme: &Theme, window_width: f32) -> f32 {
    content_width(theme, window_width).min(control::CONTENT_COLUMN_MAX)
}

/// `content` as the only card of its page: one column at every width.
pub fn single(theme: &Theme, content: View, window_width: f32) -> View {
    page::cards(
        "magnetita",
        content_width(theme, window_width),
        vec![(content, 1)],
    )
}

/// Ticks a thread's end is followed for after it grew.
const END_FRAMES: u8 = 3;

/// The key of the area the pages scroll in.
pub fn scroll_key() -> Key {
    Key::named("magnetita-scroll")
}

/// The page of `section`: a placeholder until its chunk lands.
fn page_of(section: Section, workers: &Workers) -> Box<dyn Page> {
    match section {
        Section::Devices => Box::new(DevicesPage::new(workers.clone())),
        Section::Calls => Box::new(CallsPage::new(workers.clone())),
        Section::Messages => Box::new(MessagesPage::new(workers.clone())),
        Section::Settings => Box::new(SettingsPage::new(workers.clone())),
    }
}

/// The key of the area a page fills.
pub fn main_key() -> Key {
    Key::named("magnetita-main")
}

impl App for Magnetita {
    type Message = Message;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        let page = &self.pages[self.section.index()];
        self.frame(page.view(cx), page.header(cx), page.trailing(cx), cx)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if self.on_event(&ev, cx) {
            cx.redraw();
        }
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        match msg {
            Message::Mirror(msg) => {
                if let Some(mirror) = &mut self.mirror {
                    mirror.message(msg, cx);
                }
            }
            msg => self.update(msg, cx),
        }
    }

    fn close_requested(&mut self, cx: &mut AppCx<'_>) {
        if self.mirror.as_mut().is_some_and(Mirror::outlive_main) {
            cx.hide_window();
        } else {
            cx.quit();
        }
    }

    fn video(&mut self, cx: &mut VideoCx<'_>) {
        if let Some(mirror) = &mut self.mirror {
            mirror.video(cx);
        }
    }

    fn window_view(&self, id: WindowId, cx: &ViewCx<'_>) -> Option<View> {
        self.mirror.as_ref()?.window_view(id, cx)
    }

    fn window_input(&mut self, id: WindowId, ev: RawInput, cx: &mut AppCx<'_>) {
        if let Some(mirror) = &mut self.mirror {
            mirror.window_input(id, ev, cx);
        }
    }

    fn window_closed(&mut self, id: WindowId, cx: &mut AppCx<'_>) {
        if let Some(mirror) = &mut self.mirror {
            mirror.window_closed(id, cx);
        }
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroll.follow(scroll_key(), cx);
        if self.end_frames > 0 {
            self.end_frames -= 1;
            self.scroll.scroll_to_end();
            cx.redraw();
        }
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if self.shortcut_selects(id, cx) || self.find_shortcut(id, cx) {
            cx.redraw();
        }
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        if self.workers.adb().is_open() {
            return Some(adb_pair::view(self.workers.adb(), cx));
        }
        self.pages[self.section.index()].modal(cx)
    }

    fn images(&mut self, cx: &mut ImageCx<'_>) {
        for page in &mut self.pages {
            page.images(cx);
        }
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        if self.dismiss_modal(cx) {
            cx.redraw();
        }
    }

    fn menu_picked(&mut self, anchor: Key, index: usize, cx: &mut AppCx<'_>) {
        if self.pick(anchor, index, cx) {
            cx.redraw();
        }
    }

    fn accepts_drop(&self, key: Key) -> bool {
        self.pages[self.section.index()].accepts_drop(key)
    }
}
