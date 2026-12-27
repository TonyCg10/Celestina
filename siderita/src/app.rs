//! The application value: its window ([`crate::window`]), the folders its
//! tabs read ([`crate::folder`], [`crate::scan`], [`crate::watch`]), what a
//! second launch asks of it and how it opens.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use celestina_app::{
    worker::{run_worker, Posts},
    App, AppCx, ImageCx, MenuItem, Notice, NoticeKind, TickCx, UiEvent, View, ViewCx,
    WindowOptions, DROP_URI_LIST,
};
use celestina_paint::IconThemes;
use celestina_ui::{PointerButton, PointerPhase};
use siderita_core::ScanResult;

use crate::{
    activation, copy,
    folder::{Landing, ReadError, TabId},
    localzone::LocalZone,
    marks,
    navigation::{self, Go},
    scan::Scans,
    settings,
    view_options::{Arrangement, FolderViews},
    watch::{Notify, Watches},
    window::{bar, capsule, Outcome, Window},
};

pub use siderita_parts::message::Message;

mod choose;
mod context;
mod devices;
mod dialogs;
mod keys;
mod listing;
mod pick;
mod quick;
mod transfer;
mod writes;

/// How the window opens, and the smallest it may become.
const OPEN_SIZE: (u32, u32) = (1120, 720);
pub(crate) const MIN_SIZE: (u32, u32) = (680, 480);

/// How the window opens: the options of its first frame.
pub fn window_options(
    exit_after: Option<Duration>,
    metrics: bool,
    start_hidden: bool,
) -> WindowOptions {
    WindowOptions {
        app_id: activation::NAME.0,
        title: copy::APP_NAME.to_owned(),
        size: OPEN_SIZE,
        min_size: Some(MIN_SIZE),
        max_size: None,
        shortcuts: navigation::shortcuts(),
        exit_after,
        metrics,
        icon_themes: IconThemes::SuiteOnly,
        start_hidden,
        drop_mime: Some(DROP_URI_LIST),
    }
}

/// What a handler asks of the host, gathered so the logic runs without one.
#[derive(Debug, Default)]
pub struct Effects {
    pub notices: Vec<Notice>,
    pub redraw: bool,
    /// The menu to open: the node it hangs under and its items.
    pub menu: Option<(celestina_app::Key, Vec<MenuItem>)>,
    /// The menu is a right click's: it hangs at the pointer.
    pub menu_at_pointer: bool,
    /// The path field opened: focus it.
    pub focus_path: bool,
    /// A dialog opened: the node that takes the focus.
    pub focus: Option<celestina_app::Key>,
}

/// The application's state.
#[derive(Debug)]
pub struct Siderita {
    /// The paths asked to open, in order; each opens a tab.
    requested: Vec<PathBuf>,
    window: Window,
    home: PathBuf,
    posts: Posts<Message>,
    scans: Scans,
    watches: Watches,
    views: FolderViews,
    /// The window has not been shown: a process the bus started for
    /// `FileManager1` shows it at the first request that names a folder.
    hidden: bool,
    /// Counts the events since the last click on a lone selected entry: the
    /// rename its timer asks for happens only when none came.
    rename_serial: u64,
    /// Whether [`Message::Start`] reads the person's config and watches
    /// folders (never in tests).
    live: bool,
    effects: Effects,
    /// The context menu on screen, until its pick.
    open_menu: Option<context::OpenMenu>,
    clipboard: crate::actions::FileClipboard,
    /// Requests the window leaves to the operations and the dialogs.
    pending: Vec<crate::actions::Request>,
    /// The icon accents the person set, by path key.
    accents: std::collections::HashMap<String, crate::icons::IconAppearance>,
    /// The dialog over the window, one at a time.
    dialog: Option<crate::dialogs::Dialog>,
    /// Whether the open dialog's fields hold what it started with.
    dialog_filled: bool,
    /// What confirmed dialogs asked the operations for.
    confirmed: Vec<crate::dialogs::Confirmed>,
    /// The file operations: where they run, the jobs, undo.
    ops: crate::ops::Ops,
    /// Siderita's config folder the marks are written to; `None` keeps
    /// those writes pending (tests that name none).
    config: Option<PathBuf>,
    /// The volumes and phones, and the disk work on them.
    devices: devices::Devices,
    /// The Trash and the search the window lists.
    listing: listing::Listing,
    /// Entries to select once a tab's folder lands (`FileManager1.ShowItems`).
    select_after: Vec<(TabId, Vec<PathBuf>)>,
    /// The quick look (`Space`), the folder usage it and the properties of a
    /// folder share, the embedded editor and the phone's media dialog.
    quick: Option<crate::quicklook::QuickLook>,
    usage: crate::quicklook::usage::Usage,
    embedded: Option<crate::editor::Embedded>,
    /// Where the editor's worker answers when no loop runs (tests).
    editor_inbox: crate::editor::Inbox,
    /// The player of the quick look's tracks and films, the sheet's own
    /// pictures and the film's last frame.
    player: crate::quicklook::media::PlayerSlot,
    quick_pictures: siderita_parts::thumbnails::Pictures,
    quick_video: Option<celestina_app::controls::ImageHandle>,
    /// The film's own size, probed when its session opened.
    video_size: Option<(u32, u32)>,
    /// The id of the phone whose media dialog is open.
    phone: Option<String>,
    /// The clipboard, drags and drops shared with other apps.
    transfer: transfer::Transfer,
    /// The poster pass for the films and tracks the grid shows, and the files
    /// it was last started for.
    posters: siderita_parts::thumbnails::Posters,
    poster_files: Vec<PathBuf>,
    /// The portal file chooser's windows.
    pickers: crate::picker::Pickers,
    choosers: crate::chooser::Choosers,
}

impl Default for Siderita {
    fn default() -> Siderita {
        Siderita::new(Vec::new())
    }
}

impl Siderita {
    /// The window of a real run: scans on workers once the loop runs, the
    /// config read on [`Message::Start`].
    pub fn new(requested: Vec<PathBuf>) -> Siderita {
        let posts = Posts::new();
        let mut siderita = Siderita::with(
            requested,
            navigation::home_location(),
            Scans::workers(posts.clone()),
        );
        siderita.ops = crate::ops::Ops::workers(posts.clone());
        siderita.player = crate::quicklook::media::live_slot(posts.clone());
        siderita.pickers.io = crate::picker::Io::live(posts.clone());
        siderita.posts = posts;
        siderita.live = true;
        siderita.config = settings::config_dir();
        siderita
    }

    /// The window waits, hidden, for the first `FileManager1` request.
    pub fn hidden_until_shown(mut self) -> Siderita {
        self.hidden = true;
        self
    }

    /// A window that scans inline and reads no config: [`Siderita::pump`]
    /// lands its scans (tests).
    pub fn detached(home: PathBuf) -> Siderita {
        Siderita::with(Vec::new(), home, Scans::inline())
    }

    fn with(requested: Vec<PathBuf>, home: PathBuf, scans: Scans) -> Siderita {
        let mut window = Window::new();
        window.home = Some(home.clone());
        Siderita {
            requested,
            window,
            home,
            posts: Posts::new(),
            scans,
            watches: Watches::default(),
            views: FolderViews::in_memory(Arrangement::default()),
            hidden: false,
            live: false,
            rename_serial: 0,
            effects: Effects::default(),
            open_menu: None,
            clipboard: crate::actions::FileClipboard::default(),
            pending: Vec::new(),
            accents: std::collections::HashMap::new(),
            dialog: None,
            dialog_filled: false,
            confirmed: Vec::new(),
            ops: crate::ops::Ops::inline(),
            config: None,
            devices: devices::Devices::default(),
            listing: listing::Listing::default(),
            select_after: Vec::new(),
            quick: None,
            usage: crate::quicklook::usage::Usage::default(),
            embedded: None,
            editor_inbox: crate::editor::Inbox::default(),
            player: crate::quicklook::media::Slot::unavailable(),
            quick_pictures: crate::quicklook::media::pictures(),
            quick_video: None,
            video_size: None,
            phone: None,
            transfer: transfer::Transfer::default(),
            posters: siderita_parts::thumbnails::Posters::default(),
            poster_files: Vec::new(),
            pickers: crate::picker::Pickers::default(),
            choosers: crate::chooser::Choosers::default(),
        }
    }

    /// Writes the marks to `dir` rather than to no config (tests).
    pub fn set_config_dir(&mut self, dir: PathBuf) {
        self.config = Some(dir);
    }

    /// The write workers, for `main` to wait on after the loop.
    pub fn write_shutdown(&self) -> crate::ops::Shutdown {
        self.ops.runner.shutdown()
    }

    /// The way into the loop, for `run`'s setup to connect.
    pub fn posts(&self) -> Posts<Message> {
        self.posts.clone()
    }

    pub fn window(&self) -> &Window {
        &self.window
    }

    pub fn window_mut(&mut self) -> &mut Window {
        &mut self.window
    }

    pub fn requested(&self) -> &[PathBuf] {
        &self.requested
    }

    pub fn watches_mut(&mut self) -> &mut Watches {
        &mut self.watches
    }

    /// What the handlers asked of the host since the last take.
    pub fn take_effects(&mut self) -> Effects {
        std::mem::take(&mut self.effects)
    }

    /// Takes the paths another launch handed over; `false` when it gave none.
    pub fn open(&mut self, paths: Vec<PathBuf>) -> bool {
        if paths.is_empty() {
            return false;
        }
        self.requested = paths;
        true
    }

    /// The loop runs: the config is read (live only) and the first tab
    /// opens on the first path asked for, or home; every other path asked
    /// for opens a tab of its own.
    pub fn start(&mut self, now: Instant) {
        if self.live {
            self.read_config();
        }
        let first = navigation::initial_location(&self.requested, &self.home);
        let tab = self.window.active_tab_id();
        self.go(tab, Go::To(first), now);
        for path in self.requested.clone().into_iter().skip(1) {
            let tab = self.window.add_tab();
            self.go(tab, Go::To(path), now);
        }
    }

    fn read_config(&mut self) {
        let stored = settings::load();
        self.window.show_hidden = stored.show_hidden;
        self.devices.hidden = stored.hidden_devices.clone();
        self.start_devices();
        self.views = FolderViews::load(&stored);
        self.pickers.load_views(&stored.picker_views);
        self.window.side = marks::load(&self.home);
        self.accents = crate::icons::load();
        if let Some(delivery) = self.posts.delivery() {
            let delivery = std::sync::Arc::new(std::sync::Mutex::new(delivery));
            let wake = std::sync::Arc::clone(&delivery);
            self.window.pictures.set_wake(move || {
                if let Ok(delivery) = wake.lock() {
                    let _ = delivery(Message::PicturesReady);
                }
            });
            self.quick_pictures.set_wake(move || {
                if let Ok(delivery) = delivery.lock() {
                    let _ = delivery(Message::PicturesReady);
                }
            });
        }
        if let Some(delivery) = self.posts.delivery() {
            self.pickers.io.watch();
            match Notify::new(move |folder| delivery(Message::Changed(folder))) {
                Some(backend) => self.watches.set_backend(Box::new(backend)),
                None => eprintln!("siderita: no folder watch, folders do not refresh"),
            }
        }
        if let Some(delivery) = self.posts.delivery() {
            let started = run_worker(
                "siderita-zone",
                || i64::from(LocalZone.offset_at(std::time::SystemTime::now())),
                Message::UtcOffset,
                move |message| {
                    let _ = delivery(message);
                },
            );
            if let Err(error) = started {
                eprintln!("siderita: no local time zone, dates in UTC: {error}");
            }
        }
    }

    /// `tab` goes where `go` says, once the scan of it lands.
    pub fn go(&mut self, tab: TabId, go: Go, now: Instant) {
        let Some(folder) = self.window.tab_mut(tab).map(|t| &mut t.folder) else {
            return;
        };
        let Some(nav) = folder.plan(go, &self.home) else {
            return;
        };
        let destination = nav.destination().to_path_buf();
        let request = folder.go(nav, now);
        // Going somewhere ends what the window held listed.
        self.window.holds_listing = false;
        self.submit(tab, request, Some(destination));
    }

    /// The location typed in the path field.
    pub fn typed(&mut self, text: &str, now: Instant) {
        let tab = self.window.active_tab_id();
        let current = self
            .window
            .tab(tab)
            .and_then(|t| t.folder.location())
            .map(Path::to_path_buf);
        match navigation::resolve_location(text, current.as_deref(), &self.home) {
            Some(path) => {
                self.window.editing_path = false;
                self.go(tab, Go::To(path), now);
            }
            None => self.notice(copy::TYPE_A_PATH.to_owned(), NoticeKind::Info, "info"),
        }
        self.effects.redraw = true;
    }

    /// Hands a scan to `tab`'s worker. `loud` names the destination of a
    /// read a person asked for, whose loading notice is timed and whose
    /// failure to start is told.
    fn submit(
        &mut self,
        tab: TabId,
        request: Option<siderita_core::ScanRequest>,
        loud: Option<PathBuf>,
    ) {
        let Some(request) = request else {
            return;
        };
        if self.scans.submit(tab, request).is_err() {
            if let Some(folder) = self.window.tab_mut(tab).map(|t| &mut t.folder) {
                folder.abandon();
            }
            if let Some(location) = loud {
                self.read_failed(&ReadError {
                    location,
                    kind: std::io::ErrorKind::Other,
                    log: "no scan worker".to_owned(),
                });
            }
            return;
        }
        if loud.is_some() {
            self.scans.remind(tab);
        }
    }

    fn read_failed(&mut self, error: &ReadError) {
        eprintln!("siderita: {}", error.log);
        self.notice(error.notice_text(), NoticeKind::Error, "circle-alert");
    }

    fn notice(&mut self, text: String, kind: NoticeKind, icon: &'static str) {
        self.effects.notices.push(Notice { icon, text, kind });
        self.effects.redraw = true;
    }

    /// A scan of `tab` answered.
    pub fn scanned(&mut self, tab: TabId, result: ScanResult, now: Instant) {
        if self.pickers.owns(tab) {
            self.pickers.scanned(tab, result, Instant::now());
            self.effects.redraw = true;
            return;
        }
        let Some(folder) = self.window.tab_mut(tab).map(|t| &mut t.folder) else {
            return;
        };
        match folder.land(result) {
            Landing::Dropped | Landing::Quiet => {}
            Landing::Failed(error) => self.read_failed(&error),
            Landing::Shown { noticed } => {
                let location = folder.location().map(Path::to_path_buf);
                let replay = if folder.stale() {
                    folder.refresh_quiet(now)
                } else {
                    None
                };
                if let Some(location) = &location {
                    self.watches.follow(tab, location);
                }
                let arrangement = location
                    .as_deref()
                    .map(|path| self.views.for_folder(path))
                    .unwrap_or_default();
                self.window.show_landed(tab, arrangement);
                self.select_landed(tab);
                if noticed {
                    self.notice(copy::FOLDER_READ.to_owned(), NoticeKind::Info, "folder");
                }
                self.submit(tab, replay, None);
                self.effects.redraw = true;
            }
        }
    }

    /// `tab`'s loading-notice delay passed at `now`.
    pub fn reading(&mut self, tab: TabId, now: Instant) {
        let due = self
            .window
            .tab_mut(tab)
            .is_some_and(|t| t.folder.loading_due(now));
        if due {
            self.notice(copy::READING_FOLDER.to_owned(), NoticeKind::Info, "folder");
        }
    }

    /// A watched folder changed (`None`: the watch lost events, every
    /// watched folder is read again).
    pub fn changed(&mut self, folder: Option<PathBuf>, now: Instant) {
        let (folders, degraded) = match folder {
            Some(folder) => (vec![folder], false),
            None => (self.watches.folders(), true),
        };
        for folder in folders {
            for tab in self.watches.listeners(&folder) {
                let request = self
                    .window
                    .tab_mut(tab)
                    .and_then(|t| t.folder.changed(&folder, degraded, now));
                self.submit(tab, request, None);
            }
        }
    }

    /// Lands every inline scan, runs one round of the inline writes and
    /// lands the scans they asked for (tests).
    pub fn pump(&mut self, now: Instant) {
        self.land_inline(now);
        self.pump_writes(now);
        self.land_inline(now);
    }

    fn land_inline(&mut self, now: Instant) {
        while let Some((tab, result)) = self.scans.take_inline() {
            self.scanned(tab, result, now);
        }
    }

    /// One event of the window's tree.
    pub fn handle(&mut self, ev: &UiEvent, now: Instant) {
        if let UiEvent::Pointer(key, press) = ev {
            let right =
                press.phase == PointerPhase::Press && press.button == Some(PointerButton::Right);
            if right && self.context(*key) {
                return;
            }
        }
        if let UiEvent::MiddleClick(key) = ev {
            if self.open_in_background(*key, now) {
                return;
            }
        }
        if self.job_pressed(ev)
            || self.job_row_keys(ev)
            || self.delete_key(ev)
            || self.device_pressed(ev)
        {
            return;
        }
        let was_editing = self.window.editing_path;
        let was_searching = self.window.search.expanded;
        self.window.now = Some(now);
        let outcome = self.window.handle(ev);
        self.effects.focus_path |= self.window.editing_path && !was_editing;
        if self.window.search.expanded && !was_searching {
            self.effects.focus = Some(bar::search_field_key());
        }
        self.apply(outcome, now);
        self.sync_listing();
    }

    /// `FileManager1` asked to show `folders`: each opens in a tab of its
    /// own, the last one in front, and the entries named are selected once
    /// it lands.
    pub fn show(&mut self, folders: Vec<PathBuf>, select: Vec<PathBuf>, now: Instant) {
        let mut opened = None;
        // The first request of a window that was never shown takes its start
        // tab, so the person does not see a home folder beside it.
        let mut first = self.hidden;
        for folder in folders {
            let tab = if std::mem::take(&mut first) {
                self.window.active_tab_id()
            } else {
                self.window.add_tab()
            };
            let chosen: Vec<PathBuf> = select
                .iter()
                .filter(|path| path.parent() == Some(folder.as_path()))
                .cloned()
                .collect();
            if !chosen.is_empty() {
                self.select_after.push((tab, chosen));
            }
            self.go(tab, Go::To(folder), now);
            opened = Some(tab);
        }
        if let Some(tab) = opened {
            self.window.activate_tab(tab);
        }
        self.effects.redraw = true;
    }

    /// The tab's folder landed: the entries a `Show` named are selected.
    fn select_landed(&mut self, tab: TabId) {
        let Some(at) = self.select_after.iter().position(|(t, _)| *t == tab) else {
            return;
        };
        if self.window.active_tab_id() != tab {
            return;
        }
        let (_, paths) = self.select_after.remove(at);
        let present: Vec<PathBuf> = paths
            .into_iter()
            .filter(|path| self.window.entries.iter().any(|e| &e.path == path))
            .collect();
        if let Some(first) = present.first() {
            self.window.select_only(first);
            self.window.selected.extend(present);
        }
    }

    /// The view menu's pick `index`.
    pub fn picked(&mut self, index: usize, now: Instant) {
        if self.pick_context(index, now) {
            return;
        }
        let outcome = self.window.menu_picked(index);
        self.apply(outcome, now);
    }

    /// Starts the poster pass for the films and tracks among `wants` when
    /// they are not the ones it last ran for. The pass has a worker of its
    /// own and ends with the folder on screen.
    fn ask_posters(&mut self, wants: &[siderita_parts::thumbnails::Want]) {
        use siderita_parts::thumbnails::{is_poster_kind, Thumbs};
        let files: Vec<PathBuf> = wants
            .iter()
            .filter(|want| is_poster_kind(&want.path))
            .map(|want| want.path.clone())
            .collect();
        if files == self.poster_files {
            return;
        }
        self.poster_files.clone_from(&files);
        let (Some(thumbs), Some(delivery)) = (Thumbs::user(), self.posts.delivery()) else {
            return;
        };
        self.posters
            .start(&thumbs, files, move || delivery(Message::PostersMade));
    }

    /// A navigation shortcut.
    pub fn shortcut_pressed(&mut self, id: u16, now: Instant) {
        if self.file_key(id) {
            return;
        }
        if id == navigation::PICK_HIDDEN {
            self.window.show_hidden = !self.window.show_hidden;
            self.effects.redraw = true;
        } else if id == navigation::PICK_SEARCH {
            self.window.search.expanded = true;
            self.effects.focus = Some(bar::search_field_key());
            self.effects.redraw = true;
        } else if id == navigation::SELECT_ALL {
            self.window.select_all();
            self.effects.redraw = true;
        } else if id == navigation::REFRESH {
            let tab = self.window.active_tab_id();
            let request = self.window.tab_mut(tab).and_then(|t| t.folder.refresh(now));
            self.submit(tab, request, None);
        } else if id == navigation::EDIT_PATH {
            self.window.edit_path();
            self.effects.focus_path = true;
            self.effects.redraw = true;
        } else if let Some(go) = navigation::shortcut_go(id) {
            let tab = self.window.active_tab_id();
            self.go(tab, go, now);
        }
    }

    fn apply(&mut self, outcome: Outcome, now: Instant) {
        let active = self.window.active_tab_id();
        if let Some(go) = outcome.go {
            self.go(active, go, now);
        }
        if let Some(path) = outcome.open {
            self.launch(crate::actions::Launch::File(path));
        }
        if outcome.focus_list && self.effects.focus.is_none() {
            self.effects.focus = Some(crate::window::views::list_key());
        }
        if let Some(tab) = outcome.opened_tab {
            // A new tab opens on the folder of the tab it came from.
            let from = self
                .window
                .tab(active)
                .and_then(|t| t.folder.location())
                .map(Path::to_path_buf)
                .unwrap_or_else(|| self.home.clone());
            self.go(tab, Go::To(from), now);
        }
        if let Some(tab) = outcome.closed_tab {
            self.watches.release(tab);
            self.scans.close(tab);
        }
        if outcome.arranged {
            let shown = self
                .window
                .tab(active)
                .and_then(|t| t.folder.location())
                .map(Path::to_path_buf);
            if let Some(folder) = shown {
                self.views.remember(&folder, self.window.arrangement());
            }
        }
        if let Some(ask) = outcome.trash {
            self.trash_asked(ask);
        }
        if outcome.stop_search {
            self.stop_search();
        }
        if let Some(path) = outcome.slow_click {
            self.ask_slow_rename(&path);
        }
        if let Some(items) = outcome.menu {
            self.open_menu = None;
            self.effects.menu = Some((capsule::view_key(), items));
        }
        self.effects.redraw |= outcome.redraw;
    }

    fn flush(&mut self, cx: &mut AppCx<'_>) {
        self.sync_clipboard(cx);
        self.usage_follow();
        self.sheets_follow_location();
        let effects = self.take_effects();
        for notice in effects.notices {
            cx.show_notice(notice);
        }
        if let Some((anchor, items)) = effects.menu {
            if effects.menu_at_pointer {
                cx.open_menu_at_pointer(anchor, items);
            } else {
                cx.open_menu(anchor, items);
            }
        }
        if effects.focus_path {
            // The field opens holding the folder's path, all selected: it can
            // be edited, or a part of it selected with the pointer.
            // Only a field that is not open yet: Ctrl+L on an open one keeps
            // what was typed.
            if cx.field_text(bar::PATH_FIELD).is_none() {
                let path = self.window.path_text();
                cx.set_field_selected(bar::PATH_FIELD, &path, 0, path.len());
            }
            cx.focus(bar::path_field_key());
        }
        if let Some(key) = effects.focus {
            cx.focus(key);
        }
        if let Some(offers) = self.system_offers() {
            // Without a data device the file clipboard stays this window's.
            cx.copy_typed(offers);
        }
        if effects.redraw {
            cx.redraw();
        }
    }
}

impl App for Siderita {
    type Message = Message;

    fn claims_shortcut(
        &self,
        id: u16,
        _window: Option<celestina_app::WindowId>,
        _focused: Option<celestina_app::Key>,
        text_focused: bool,
    ) -> bool {
        !(id == navigation::SELECT_ALL && text_focused)
    }

    fn view(&self, cx: &ViewCx<'_>) -> View {
        self.window.view(cx)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if !matches!(ev, UiEvent::HoverChanged(..)) {
            self.rename_serial += 1;
        }
        let now = Instant::now();
        let held = cx.modifiers();
        self.window.held = celestina_ui::KeyMods {
            shift: held.shift,
            ctrl: held.ctrl,
        };
        self.sync_clipboard(cx);
        if self.transfer_event(&ev, cx) {
            self.flush(cx);
            return;
        }
        if self.space_quick(
            &ev,
            cx.key_pressed().map(|(keysym, _)| keysym),
            cx.field_focused(),
        ) {
            self.flush(cx);
            return;
        }
        let key = cx.key_pressed().map(|(keysym, mods)| (keysym, mods.ctrl));
        if self.quick_event(&ev, cx, key, now) {
            self.perform();
            self.flush(cx);
            return;
        }
        if self.dialog_event(&ev, cx) {
            self.perform();
            self.flush(cx);
            return;
        }
        match &ev {
            UiEvent::FieldChanged(id) if *id == bar::SEARCH_FIELD => {
                if let Some(text) = cx.field_text(*id) {
                    self.window.search_edited(text.to_owned(), now);
                }
            }
            UiEvent::Activate(key) if keys::rename_field(*key).is_some() => {
                let text = keys::rename_field(*key)
                    .and_then(|id| cx.field_text(id))
                    .unwrap_or_default()
                    .to_owned();
                self.rename_typed(&text);
                self.flush(cx);
                return;
            }
            UiEvent::Activate(key) if *key == bar::path_field_key() => {
                let text = cx
                    .field_text(bar::PATH_FIELD)
                    .unwrap_or_default()
                    .to_owned();
                self.typed(&text, now);
                self.flush(cx);
                return;
            }
            _ => {}
        }
        self.handle(&ev, now);
        self.flush(cx);
    }

    fn notice_area(&self, size: (f32, f32)) -> Option<celestina_app::Rect> {
        Some(crate::window::layout::notice_area(
            &self.window.layout(size),
        ))
    }

    fn dismissable(&self) -> Vec<celestina_app::Key> {
        let mut keys = Vec::new();
        if self.window.size_card_open {
            keys.push(capsule::card_key());
        }
        if self.window.editing_path {
            keys.push(bar::path_pill_key());
        }
        keys.extend(self.window.open_pill.map(crate::window::pills::key));
        keys.extend(self.rename_key());
        keys
    }

    fn pressed_outside(
        &mut self,
        key: celestina_app::Key,
        under: &[celestina_app::Key],
        cx: &mut AppCx<'_>,
    ) {
        // A press outside a name being edited finishes it as Enter does; the
        // press then does its own work on what it landed on.
        if let Some(id) = keys::rename_field(key) {
            let text = cx.field_text(id).unwrap_or_default().to_owned();
            self.rename_typed(&text);
            self.flush(cx);
            return;
        }
        self.window.pressed_outside(key, under);
        cx.redraw();
    }

    fn navigate(&mut self, forward: bool, cx: &mut AppCx<'_>) {
        if self.quick.is_some() || self.dialog.is_some() {
            return;
        }
        let now = Instant::now();
        // Back from a search, the recent files or the Trash leaves it, as
        // Escape does (`goBackOrLeave`).
        if !forward && self.window.context().is_some() {
            let outcome = self
                .window
                .handle(&UiEvent::Click(crate::window::card::back_key()));
            self.apply(outcome, now);
        } else {
            let tab = self.window.active_tab_id();
            self.go(tab, if forward { Go::Forward } else { Go::Back }, now);
        }
        self.flush(cx);
    }

    fn accepts_drop(&self, key: celestina_app::Key) -> bool {
        self.drop_over(key).is_some()
    }

    fn drop_moves(&self) -> bool {
        true
    }

    fn drag_finished(&mut self, action: Option<celestina_app::DropAction>, cx: &mut AppCx<'_>) {
        self.drag_finished(action);
        self.flush(cx);
    }

    fn pasted_typed(&mut self, mime: &str, bytes: Vec<u8>, cx: &mut AppCx<'_>) {
        self.pasted(mime, &bytes);
        self.flush(cx);
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        if let Some(id) = cx.window() {
            if self.choosers.owns(id) {
                self.choose_tick(id, cx);
            } else {
                self.pick_tick(id, cx);
            }
            return;
        }
        self.window.tick(cx);
        if self.transfer.waiting() {
            self.spring_open(Instant::now());
            cx.redraw();
        }
        if self.window.search_query.is_some() {
            self.search_due(Instant::now());
            if self.effects.redraw {
                self.effects.redraw = false;
                cx.redraw();
            }
        }
        if let Some(dialog) = self.dialog.as_mut() {
            dialog.follow(cx);
        }
        self.editor_tick(cx);
    }

    fn images(&mut self, cx: &mut ImageCx<'_>) {
        self.pickers.images(cx);
        let wants = self.window.wants();
        for handle in self.window.pictures.sync(&wants) {
            cx.release(handle);
        }
        self.window.pictures.poll(cx);
        self.ask_posters(&wants);
        self.quick_images(cx);
    }

    fn video(&mut self, cx: &mut celestina_app::VideoCx<'_>) {
        self.quick_video_step(cx);
    }

    fn window_view(&self, id: celestina_app::WindowId, cx: &ViewCx<'_>) -> Option<View> {
        self.pick_view(id, cx).or_else(|| self.choose_view(id, cx))
    }

    fn window_event(&mut self, id: celestina_app::WindowId, ev: UiEvent, cx: &mut AppCx<'_>) {
        if self.choosers.owns(id) {
            self.choose_event(id, ev, cx);
        } else {
            self.pick_event(id, ev, cx);
        }
    }

    fn window_close_requested(&mut self, id: celestina_app::WindowId, _cx: &mut AppCx<'_>) -> bool {
        if self.choosers.owns(id) {
            self.choose_close_requested(id);
            return true;
        }
        self.pick_close_requested(id)
    }

    fn window_closed(&mut self, id: celestina_app::WindowId, _cx: &mut AppCx<'_>) {
        self.pick_closed(id);
        self.choose_closed(id);
    }

    fn window_activated(
        &mut self,
        window: Option<celestina_app::WindowId>,
        activated: bool,
        cx: &mut AppCx<'_>,
    ) {
        if let (Some(id), true) = (window, activated) {
            self.choose_activated(id, cx);
        }
    }

    fn launch_token(&mut self, id: u64, token: Option<String>, cx: &mut AppCx<'_>) {
        self.choose_launch_token(id, token, cx);
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        if let Some(id) = cx.window() {
            return self.pick_modal(id, cx);
        }
        self.sheet_view(cx).or_else(|| self.dialog_view(cx))
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        if let Some(id) = cx.window() {
            self.pick_dismissed(id, cx);
            return;
        }
        if !self.sheet_dismissed(cx) {
            self.dialog_dismissed();
        }
        self.perform();
        self.flush(cx);
    }

    fn secret(&mut self, key: celestina_app::Key) -> Option<&mut celestina_app::SecretInput> {
        self.dialog.as_mut()?.secret(key)
    }

    fn secret_changed(&mut self, _key: celestina_app::Key, cx: &mut AppCx<'_>) {
        cx.redraw();
    }

    fn menu_picked(&mut self, anchor: celestina_app::Key, index: usize, cx: &mut AppCx<'_>) {
        if anchor
            == celestina_media::transport::streams_key(crate::quicklook::media::transport_key())
        {
            self.stream_picked(index);
            self.flush(cx);
            return;
        }
        if let Some(id) = cx.window() {
            self.pick_menu(id, index, cx);
            return;
        }
        let now = Instant::now();
        self.picked(index, now);
        self.open_dialogs();
        self.perform();
        self.sync_dialog_fields(cx);
        self.flush(cx);
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        let now = Instant::now();
        match msg {
            Message::Activate => cx.activate(),
            Message::Open(paths) => {
                if self.open(paths.clone()) {
                    for path in paths {
                        let tab = self.window.add_tab();
                        self.go(tab, Go::To(path), now);
                    }
                    cx.redraw();
                }
                cx.activate();
            }
            Message::Start => self.start(now),
            Message::Scanned(tab, result) => self.scanned(tab, *result, now),
            Message::RenameDue(serial) => self.slow_rename(serial, cx),
            Message::Reading(tab) => self.reading(tab, now),
            Message::Changed(folder) => self.changed(folder, now),
            Message::LaunchFailed(text) => self.launch_failed(text),
            Message::Choices(path, choices) => self.choices_arrived(&path, choices),
            Message::Properties(props) => self.properties_arrived(*props),
            Message::Editor(completion) => self.editor_completed(completion, cx),
            Message::Player(event) => self.player_event(event),
            Message::HematitaFailed => {
                self.usage.hematita_failed = true;
                self.effects.redraw = true;
            }
            Message::Op(event) => {
                self.op_event(*event, now);
                self.sync_dialog_fields(cx);
            }
            Message::Volumes(listed) => self.volumes_listed(listed),
            Message::Phones(phones) => self.phones_listed(phones),
            Message::Show { folders, select } => {
                if folders.is_empty() {
                    // Activated for a request that names no local folder:
                    // nothing to show, and holding the name hidden would stop
                    // any later activation.
                    if self.hidden {
                        eprintln!("siderita: FileManager1 request named no local folder; quitting");
                        cx.quit();
                    }
                } else {
                    self.show(folders, select, now);
                    if std::mem::take(&mut self.hidden) {
                        cx.show_window();
                    }
                    cx.activate();
                }
            }
            Message::Quit => cx.quit(),
            Message::Pick(request) => {
                self.pick_requested(*request, now);
                self.pick_flush(cx);
            }
            Message::PickWithdrawn(token) => {
                self.pick_withdrawn(&token);
                self.pick_flush(cx);
            }
            Message::PickListed(token, generation, read) => {
                self.pickers.listed(&token, generation, read);
                self.effects.redraw = true;
            }
            Message::PickSearched(token, generation, outcome) => {
                self.pickers.searched(&token, generation, &outcome);
                self.effects.redraw = true;
            }
            Message::PickChanged(folder) => {
                self.pickers.changed(folder, now);
                self.effects.redraw = true;
            }
            Message::Choose(request) => {
                self.choose_requested(*request, now);
                self.choose_flush(cx);
            }
            Message::ChooseUpdate { token, choices } => {
                self.choose_update(&token, choices, now);
            }
            Message::ChooseClose { token } => {
                self.choose_withdrawn(&token);
                self.choose_flush(cx);
            }
            Message::ChooserLoaded(loaded) => {
                self.choose_loaded(*loaded, now);
                self.choose_flush(cx);
                self.effects.redraw = true;
            }
            Message::ChooserFlush => self.choose_flush(cx),
            Message::PicturesReady => self.effects.redraw = true,
            Message::PostersMade => {
                self.window.pictures.retry_failed();
                self.effects.redraw = true;
            }
            Message::UtcOffset(offset) => {
                self.window.utc_offset = offset;
                self.effects.redraw = true;
            }
        }
        self.flush(cx);
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        self.rename_serial += 1;
        if let Some(window) = cx.window() {
            self.pick_shortcut(window, id, cx);
            return;
        }
        if id == navigation::PHONE_MEDIA {
            self.open_phone_media();
            self.flush(cx);
            return;
        }
        if id == navigation::PICK_HIDDEN && cx.field_focused() {
            return;
        }
        let bookmark = id == navigation::RENAME && self.rename_focused(cx.focused());
        let from_system = id == navigation::PASTE
            && !cx.field_focused()
            && cx
                .clipboard_types()
                .iter()
                .any(|mime| crate::ops::clipboard::is_file_type(mime));
        if from_system {
            cx.paste_typed(&crate::ops::clipboard::PREFER);
        } else if !bookmark && !keys::field_clipboard(id, cx) {
            self.shortcut_pressed(id, Instant::now());
        }
        self.flush(cx);
    }
}
