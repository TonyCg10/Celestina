//! The browser window on `celestina-app`: one profile's tabs, the page area
//! that forwards seat input to the engine, the engine's frames adopted as
//! pictures, and the pump driven by CEF's schedule. The sidebar and the
//! sheets build on this.

use std::{
    collections::HashMap,
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use berilo_core::{
    download::Class, import::Imported, Bookmarks, History, HistoryEntry, Profile, SidebarLayout,
    TabId, TabState,
};
use berilo_engine::{CdpCall, EngineEvent, InputEvent, SecureDns, ViewId, ViewSize};
use berilo_session_io::icons::{self, IconCache};
use celestina_app::{
    App, AppCx, AreaInput, ImageCx, Key, Sender, TickCx, UiEvent, VideoCx, View, ViewCx, WindowId,
    WindowOptions,
};
use celestina_paint::Rect;
use celestina_ui::view;

use crate::{
    blocker::{
        lists, shorteners,
        update::{self, Updater},
        Blocker,
    },
    dark::Dark,
    downloads,
    guard::{self, Guard, Loaded, ReserveJob, SheetId, SheetKind, Task},
    host::{Host, PumpClock},
    page_input::{self, PagePointer},
    prompts::{Choice, PromptKind},
    session_io,
    tabs::Lifecycle,
    ui::{
        self,
        import::{self as import_card, Found},
        safety::{self, SheetChoice},
        Effect, Shortcut, Ui,
    },
};

/// The session is written at most this often, and only when it changed.
const SAVE_EVERY: Duration = Duration::from_secs(2);
/// A print whose DevTools result never came stops blocking the next one after this.
const PRINT_WAIT: Duration = Duration::from_secs(60);

/// Default window size (preview: 1248×768).
pub const OPEN_SIZE: (u32, u32) = (1248, 768);
pub const MIN_SIZE: (u32, u32) = (640, 420);
/// From a notice to the window's lower right corner.
const NOTICE_INSET: f32 = 24.0;
pub use ui::window::{PAGE_INSET, PAGE_RADIUS};

pub fn page_key() -> Key {
    Key::named("page")
}

mod page_menu;
mod panes;
mod profiles;
mod settings_flow;
mod windows;

/// What reaches the window from other threads.
#[derive(Debug)]
pub enum Message {
    /// CEF asked for work after this many ms (from any CEF thread).
    Schedule(i64),
    /// The pump clock fired.
    Pump,
    /// The pump clock, started once the loop's sender exists.
    Clock(PumpClock),
    /// The loop's own sender, for the workers that read and write history.
    Link(Sender<Message>),
    /// History and bookmarks, read off the interface thread.
    Library(Box<Library>),
    /// Filter lists to fetch again (indices into `lists::SOURCES`).
    ListsDue(Vec<usize>),
    /// A file for a download was reserved (`None`: it could not be).
    Reserved(ReserveJob, Option<PathBuf>),
    /// A finished download was classified.
    Classified(PathBuf, Class),
    /// A worker ended or a timer ran out: look at the sheets again.
    Wake,
    /// The vault's worker answered.
    Vault(crate::vault::control::Done),
    /// The first-fill record, read at start.
    VaultSeen(crate::vault::fill::Seen),
    /// logind: the session locked or the machine goes to sleep.
    VaultLock,
    /// Another launch handed this address over (empty: just show the window).
    Open(String),
    /// Time to look again at which filter lists are due.
    ListsCheck,
    /// A screen share's capture moved.
    Share(ViewId, crate::screenshare::capture::Event),
    /// The session file was written (or the attempt ended).
    Saved,
    /// What Zen and Floorp hold, counted off the interface thread.
    ImportFound(Vec<Found>),
    /// The browsers the person chose, read for the merge.
    ImportDone(Vec<Imported>),
    /// What the settings page shows, read when it opened.
    SettingsRead {
        default_browser: Option<bool>,
        engine_weeks: Option<u32>,
    },
    /// Whether Berilo is the default browser after the person asked for it.
    DefaultBrowser(Option<bool>),
    /// The profile's packages, read and checked against their pinned hashes.
    PackagesLoaded(Box<settings_flow::LoadedPackages>),
    /// A package picked in the dialog, checked (`true`: a development folder).
    PackageStaged(
        Box<Result<crate::packages::store::Pending, berilo_core::package::PackageError>>,
        bool,
    ),
    /// An install, update or removal ended.
    PackagesChanged,
    /// A profile's delete ended (`done`: its folders and entries are gone).
    ProfileDeleted {
        id: berilo_core::ProfileId,
        name: String,
        done: bool,
    },
}

/// What the profile keeps for the address bar's suggestions.
#[derive(Debug)]
pub struct Library {
    /// The profile it was read for.
    pub profile: berilo_core::ProfileId,
    pub history: History,
    pub bookmarks: Bookmarks,
    /// Permissions, dark mode and shield files, read with the rest.
    pub safety: Loaded,
    /// The favicons by host.
    pub icons: IconCache,
}

/// The files a profile keeps its history and bookmarks in, `None` for an id
/// that could name a path outside the data directory.
fn library_dir(data: &std::path::Path, profile_id: &str) -> Option<PathBuf> {
    let plain = !profile_id.is_empty()
        && !profile_id.starts_with('.')
        && profile_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.');
    plain.then(|| data.join("perfiles").join(profile_id))
}

fn read_library(profile: berilo_core::ProfileId, dir: PathBuf, now: u64) -> Library {
    // A missing or unreadable file is an empty list; nothing here writes
    // bookmarks back, so a damaged file stays as it is.
    Library {
        profile,
        history: History::load(&dir.join("historial.tsv"), now).unwrap_or_default(),
        bookmarks: Bookmarks::load(&dir.join("marcadores.json")).unwrap_or_default(),
        safety: Loaded::read(&dir),
        icons: IconCache::load(&dir.join(icons::ICONS_FILE)),
    }
}

/// Appends visits to `historial.tsv` until the window drops the channel.
fn write_history(dir: PathBuf, visits: mpsc::Receiver<HistoryEntry>) {
    if std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .is_err()
    {
        return;
    }
    let path = dir.join("historial.tsv");
    for entry in visits {
        let _ = History::append(&path, &entry);
    }
}

/// Where CEF's pump wakes go before the loop runs, and after.
#[derive(Clone, Default)]
pub struct PumpLink(Arc<Mutex<Option<Sender<Message>>>>);

impl PumpLink {
    pub fn connect(&self, sender: Sender<Message>) {
        if let Ok(mut slot) = self.0.lock() {
            *slot = Some(sender);
        }
    }

    /// Forwards a wake; dropped before the loop runs (the first pump comes
    /// from `connect`'s caller).
    pub fn wake(&self, delay_ms: i64) {
        if let Ok(slot) = self.0.lock() {
            if let Some(sender) = slot.as_ref() {
                let _ = sender.send(Message::Schedule(delay_ms));
            }
        }
    }
}

pub fn window_options(exit_after: Option<std::time::Duration>, metrics: bool) -> WindowOptions {
    WindowOptions {
        app_id: crate::APP_ID,
        title: crate::copy::APP_NAME.to_owned(),
        size: OPEN_SIZE,
        min_size: Some(MIN_SIZE),
        max_size: None,
        shortcuts: Shortcut::all(),
        exit_after,
        metrics,
        icon_themes: celestina_paint::IconThemes::System,
        start_hidden: false,
        drop_mime: None,
    }
}

/// A picture the painter adopted, and the engine generation it shows.
struct Adopted {
    image: celestina_app::controls::ImageHandle,
    generation: u64,
}

pub struct Browser<E: Host> {
    /// The engine every window and profile shares.
    engine: E,
    /// The window being handled (`None`: the main one); the fields below
    /// down to `saved` are its own, the profile's fields its profile's.
    window: Option<celestina_app::WindowId>,
    parked: Vec<panes::Parked>,
    shelved: Vec<panes::Shelved>,
    /// The saved profiles the picker lists (`profiles::Browser::refresh_profiles`).
    known: Vec<profiles::Known>,
    /// Windows whose shown tab another window took or closed this pass.
    robbed: Vec<Option<WindowId>>,
    /// The main window was closed while a second one lived.
    main_hidden: bool,
    /// What asks a frame of each second window: the loop's redraw reaches
    /// only the main one.
    wakers: HashMap<WindowId, Box<dyn Fn()>>,
    tabs: Lifecycle,
    profile: Profile,
    active: Option<TabId>,
    pictures: HashMap<ViewId, Adopted>,
    /// Whether each view can go back and forward, from its last load.
    history: HashMap<ViewId, (bool, bool)>,
    /// A page's copy to publish at the next pass with the loop's context.
    pending_copy: Option<(String, String, Vec<u8>)>,
    /// The engine was told the name resolver once.
    dns_set: bool,
    /// The view a native paste is for, until the system answers.
    paste_for: Option<ViewId>,
    clock: Option<PumpClock>,
    gl_attached: bool,
    /// The page area was laid out with no room, logged once until it has
    /// room again.
    page_starved: bool,
    pointer: PagePointer,
    /// The view whose cursor the window shows (under the pointer).
    hovered: Option<ViewId>,
    ui: Ui,
    /// Text for the space dialog's name field, set once the field exists.
    pending_name: Option<String>,
    /// Where the profile's history and bookmarks live; `None` keeps none.
    library: Option<PathBuf>,
    visits: Option<mpsc::Sender<HistoryEntry>>,
    /// The last (address, title) recorded for each view.
    last_visit: HashMap<ViewId, (String, String)>,
    /// Where the filter lists live and the blocker they feed.
    lists: Option<(PathBuf, Arc<Blocker>)>,
    updater: Option<Updater>,
    guard: Guard,
    /// The data directory (downloads never go inside it).
    data: PathBuf,
    sender: Option<Sender<Message>>,
    /// A sheet whose text fields still wait for their first text.
    fill: Option<SheetId>,
    wake_pending: bool,
    vault: crate::vault::control::Control,
    vault_jobs: Option<mpsc::Sender<crate::vault::control::Job>>,
    nonces: crate::instance::Nonces,
    /// A password or code to offer to the clipboard at the next pass.
    vault_copy: Option<crate::vault::secret::Secret>,
    vault_clear: bool,
    /// Running screen-share captures; dropping one ends it.
    captures: HashMap<
        ViewId,
        (
            crate::screenshare::capture::Capture,
            crate::screenshare::transport::Pace,
        ),
    >,
    /// Whether the session is kept in the data directory (the binary turns it on).
    keep_session: bool,
    /// What the file was last asked to hold, and when to look again.
    saved: Option<(Profile, berilo_core::Window)>,
    saving: bool,
    next_save: Instant,
    /// The choices of `settings.json`, for every window and profile.
    settings: crate::settings_io::Settings,
    /// No session file existed at start: the import card is offered once.
    first_start: bool,
    /// The print in flight: its DevTools call and when it began.
    print: Option<(u32, Instant)>,
    /// The vault page's email draft waiting for its field to exist.
    pending_email: Option<String>,
    /// A package checked and waiting on its sheet.
    pkg_pending: Option<crate::packages::store::Pending>,
    pkg_shown: ui::settings::PackagesShown,
    /// A renderer ran unconfined (threat model 4.1): the engine closed every
    /// view and the page area shows why.
    stopped: bool,
}

/// How often a running Berilo looks for due filter lists.
const LISTS_RECHECK: std::time::Duration = std::time::Duration::from_secs(6 * 3600);

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl<E: Host> Browser<E> {
    /// `data` is the data directory; the profile's history and bookmarks sit
    /// under `perfiles/<id>/`.
    pub fn new(engine: E, tabs: Lifecycle, profile: Profile, data: PathBuf) -> Self {
        let ui = Ui::new(&profile);
        let library = library_dir(&data, &profile.id.0);
        Self {
            library,
            visits: None,
            last_visit: HashMap::new(),
            lists: None,
            updater: None,
            guard: Guard::new(Instant::now()),
            data,
            sender: None,
            fill: None,
            wake_pending: false,
            vault: crate::vault::control::Control::new(),
            vault_jobs: None,
            nonces: crate::instance::Nonces::default(),
            vault_copy: None,
            vault_clear: false,
            captures: HashMap::new(),
            keep_session: false,
            saved: None,
            saving: false,
            next_save: Instant::now() + SAVE_EVERY,
            settings: crate::settings_io::Settings::default(),
            first_start: false,
            print: None,
            pending_email: None,
            pkg_pending: None,
            pkg_shown: ui::settings::PackagesShown::default(),
            stopped: false,
            ui,
            pending_name: None,
            engine,
            window: None,
            parked: Vec::new(),
            shelved: Vec::new(),
            known: Vec::new(),
            robbed: Vec::new(),
            main_hidden: false,
            wakers: HashMap::new(),
            tabs,
            profile,
            active: None,
            pictures: HashMap::new(),
            history: HashMap::new(),
            pending_copy: None,
            dns_set: false,
            paste_for: None,
            clock: None,
            gl_attached: false,
            page_starved: false,
            pointer: PagePointer::default(),
            hovered: None,
        }
    }

    /// Refreshes the filter lists in `dir` once the loop runs.
    pub fn refresh_lists(&mut self, dir: PathBuf, blocker: Arc<Blocker>) {
        self.guard.set_blocker(Arc::clone(&blocker));
        self.lists = Some((dir, blocker));
    }

    /// Keeps the session file from now on and restores the sidebar's mode.
    pub fn keep_session(&mut self, layout: SidebarLayout, first_start: bool) {
        self.keep_session = true;
        self.first_start = first_start;
        self.ui.set_layout(layout);
    }

    pub fn profile(&self) -> &Profile {
        &self.profile
    }

    pub fn active(&self) -> Option<TabId> {
        self.active
    }

    pub fn ui(&self) -> &Ui {
        &self.ui
    }

    /// Shows `tab` in the page area.
    pub fn activate(&mut self, tab: TabId) {
        self.release_elsewhere(tab);
        if self
            .tabs
            .show(&mut self.engine, &mut self.profile, &[tab], now_secs())
            .is_ok()
        {
            self.active = Some(tab);
            self.ui.note_active(&self.profile, Some(tab));
        }
    }

    /// Shows `tab`, or an empty page.
    fn show(&mut self, tab: Option<TabId>) {
        match tab {
            Some(tab) => self.activate(tab),
            None => {
                if self
                    .tabs
                    .show(&mut self.engine, &mut self.profile, &[], now_secs())
                    .is_ok()
                {
                    self.active = None;
                    self.ui.note_active(&self.profile, None);
                }
            }
        }
    }

    fn sleep_space(&mut self, space: berilo_core::SpaceId) {
        let ids: Vec<TabId> = self
            .profile
            .space(space)
            .map(|s| {
                s.tabs
                    .iter()
                    .filter(|t| t.state == TabState::Live)
                    .map(|t| t.id)
                    .collect()
            })
            .unwrap_or_default();
        let slept: Vec<TabId> = ids
            .into_iter()
            .filter(|id| {
                matches!(
                    self.tabs.sleep(&mut self.engine, &mut self.profile, *id),
                    Ok(true)
                )
            })
            .collect();
        self.ui.set_slept(slept);
    }

    fn delete_space(&mut self, space: berilo_core::SpaceId) -> Vec<Effect> {
        let ids: Vec<TabId> = self
            .profile
            .space(space)
            .map(|s| s.tabs.iter().map(|t| t.id).collect())
            .unwrap_or_default();
        for id in ids {
            let _ = self.tabs.close(&mut self.engine, &mut self.profile, id);
            self.release_elsewhere(id);
        }
        self.profile.remove_space(space);
        self.ui.space_deleted(space, &self.profile)
    }

    fn navigate(&mut self, f: impl FnOnce(&mut E, ViewId)) {
        if let Some(view) = self.active_view() {
            f(&mut self.engine, view);
        }
    }

    /// Does what the interface asked of the engine and the window.
    fn apply(&mut self, effects: Vec<Effect>, cx: &mut AppCx<'_>) {
        let mut queue = effects;
        while !queue.is_empty() {
            let mut next = Vec::new();
            for effect in queue {
                match effect {
                    Effect::Show(tab) => self.show(tab),
                    Effect::Close { tab, next: after } => {
                        let was_active = self.active == Some(tab);
                        let _ = self.tabs.close(&mut self.engine, &mut self.profile, tab);
                        self.release_elsewhere(tab);
                        if was_active {
                            self.show(after.filter(|t| *t != tab));
                        }
                    }
                    Effect::Sleep(tab) => {
                        let _ = self.tabs.sleep(&mut self.engine, &mut self.profile, tab);
                    }
                    Effect::SleepSpace(space) => self.sleep_space(space),
                    Effect::Wake(ids) => {
                        for id in ids {
                            let _ =
                                self.tabs
                                    .wake(&mut self.engine, &mut self.profile, id, now_secs());
                        }
                    }
                    Effect::DeleteSpace(space) => next.extend(self.delete_space(space)),
                    Effect::Back => self.navigate(|e, v| e.back(v)),
                    Effect::Forward => self.navigate(|e, v| e.forward(v)),
                    Effect::Reload => self.navigate(|e, v| e.reload(v)),
                    Effect::Menu(anchor, items) => cx.open_menu_at_pointer(anchor, items),
                    Effect::Dropdown(anchor, items) => cx.open_menu(anchor, items),
                    Effect::OpenDialog => {
                        // The delete confirm has no field: its focus starts on Cancel.
                        if let Some(key) = self.ui.dialog_focus() {
                            cx.focus(key);
                        }
                        self.pending_name = self.ui.dialog_initial();
                        self.flush_dialog(cx);
                    }
                    Effect::SubmitDialog => {
                        let name = cx
                            .field_text(ui::space_dialog::FIELD)
                            .unwrap_or("")
                            .to_owned();
                        next.extend(self.ui.submit_dialog(&name, &mut self.profile));
                    }
                    Effect::SwitchProfile(to) => next.extend(self.switch_to(to)),
                    Effect::CreateProfile { name, colour } => {
                        next.extend(self.create_profile(&name, &colour));
                    }
                    Effect::EditProfile { id, name, colour } => {
                        self.edit_profile(&id, &name, &colour);
                    }
                    Effect::DeleteProfile(id) => self.delete_profile(&id),
                    Effect::FocusAddress(text) => {
                        cx.set_field_selected(ui::address::FIELD, &text, 0, text.len());
                        cx.focus(ui::address::k_address_field());
                    }
                    Effect::FocusKey(key) => cx.focus(key),
                    Effect::ReadAddress => {
                        let text = cx.field_text(ui::address::FIELD).unwrap_or("").to_owned();
                        self.ui.address_typed(&text, &self.profile);
                    }
                    Effect::SubmitAddress => {
                        let text = cx.field_text(ui::address::FIELD).unwrap_or("").to_owned();
                        let alt = cx.key_pressed().is_some_and(|(_, mods)| mods.alt);
                        next.extend(self.ui.submit_address(&text, alt));
                    }
                    Effect::Navigate(url) => {
                        let url = house_redirect(&url);
                        match self.active_view() {
                            Some(view) => self.engine.navigate(view, &url),
                            None => next.extend(self.ui.open_url_tab(&mut self.profile, &url)),
                        }
                    }
                    Effect::OpenGlance(url) => {
                        let _ = self.tabs.open_glance(&mut self.engine, &url);
                    }
                    Effect::Sheet(id, choice) => {
                        let tasks = self.answer_sheet(id, choice, cx);
                        next.extend(self.run_tasks(tasks));
                    }
                    Effect::BlockingOff(off) => {
                        let tasks = self
                            .active_view()
                            .map(|v| self.guard.set_blocking_off(v, off))
                            .unwrap_or_default();
                        next.extend(self.run_tasks(tasks));
                    }
                    Effect::DarkOff(off) => {
                        let tasks = self
                            .active_view()
                            .map(|v| self.guard.set_dark_off(v, off))
                            .unwrap_or_default();
                        next.extend(self.run_tasks(tasks));
                    }
                    Effect::DownloadAction(id, action) => {
                        let tasks = self.guard.download_action(id, action);
                        next.extend(self.run_tasks(tasks));
                    }
                    Effect::DownloadsFolder => self.open_downloads_folder(),
                    Effect::DownloadsClear => {
                        self.guard.clear_finished();
                        self.sync_downloads();
                    }
                    Effect::Vault(click) => self.vault_click(click),
                    Effect::StopShare => {
                        if let Some(view) = self.active_view() {
                            let tasks = self.guard.share_stop(view);
                            next.extend(self.run_tasks(tasks));
                        }
                    }
                    Effect::Print => self.print_page(),
                    Effect::ImportScan => self.scan_import(),
                    Effect::ImportRun(browsers) => self.run_import(browsers),
                    Effect::Settings => self.read_settings_page(),
                    Effect::SettingsChanged(values) => self.apply_settings(values, true),
                    Effect::DefaultBrowser => self.make_default_browser(),
                    Effect::ReadVaultEmail => {
                        let text = cx
                            .field_text(ui::settings::vault_page::FIELD_EMAIL)
                            .unwrap_or("")
                            .to_owned();
                        next.extend(self.ui.vault_connect(&text));
                    }
                    effect @ (Effect::VaultConnect(_)
                    | Effect::VaultLockNow
                    | Effect::VaultDisconnect
                    | Effect::VaultLockAfter(_)
                    | Effect::VaultReset
                    | Effect::PackageInstallFile
                    | Effect::PackageInstallFolder
                    | Effect::PackageConfirm
                    | Effect::PackageCancel
                    | Effect::PackageRemove(_)
                    | Effect::PackageKeepOld
                    | Effect::PackageUpdate) => {
                        self.settings_effect(&effect, cx);
                    }
                    Effect::NewWindow(profile) => self.open_window(profile, cx),
                    Effect::Page(view, action) => next.extend(self.page_action(view, action, cx)),
                }
            }
            queue = next;
        }
        if !self.robbed.is_empty() {
            self.refill_robbed(cx);
        }
        self.sync_vault_panel();
        self.redraw_here(cx);
        self.flush_notice(cx);
    }

    /// Shows the notice the interface left, if any.
    fn flush_notice(&mut self, cx: &mut AppCx<'_>) {
        if let Some((notice, action)) = self.ui.take_notice() {
            cx.show_notice_in(self.window, notice, action);
        }
    }

    fn flush_dialog(&mut self, cx: &mut AppCx<'_>) {
        if self.ui.dialog_initial().is_none() {
            self.pending_name = None;
        }
        if let Some(text) = self.pending_name.take() {
            if text.is_empty() || cx.set_field_text(ui::space_dialog::FIELD, &text) {
                cx.focus(ui::k_dialog_name());
            } else {
                self.pending_name = Some(text);
            }
        }
    }

    /// The vault's panel, key and dimming as the model has them now.
    fn flush_vault(&mut self, cx: &mut AppCx<'_>) {
        if let Some(secret) = self.vault_copy.take() {
            let bytes = secret.as_bytes().to_vec();
            cx.copy_typed(vec![
                ("text/plain;charset=utf-8".to_owned(), bytes.clone()),
                ("text/plain".to_owned(), bytes),
                (
                    crate::vault::control::SECRET_HINT.to_owned(),
                    b"secret".to_vec(),
                ),
            ]);
        }
        if std::mem::take(&mut self.vault_clear)
            && cx
                .clipboard_types()
                .iter()
                .any(|t| t == crate::vault::control::SECRET_HINT)
        {
            cx.copy_typed(vec![("text/plain".to_owned(), Vec::new())]);
        }
        let shown = self.vault_settings();
        self.ui.set_vault_settings(Some(shown));
        let lit = self.active_view().is_some_and(|v| self.guard.login_form(v));
        if self.ui.set_vault(lit, self.vault.shown(), self.vault.dim()) {
            cx.redraw();
        }
    }

    fn vault_click(&mut self, click: crate::ui::vault::VaultClick) {
        use crate::ui::{safety::Panel, vault::VaultClick};
        let outs = if click == VaultClick::Toggle {
            let open = (self.ui.panel() == Some(Panel::Vault))
                .then_some(())
                .and(self.active_view());
            self.vault
                .toggle(open.map(|v| (v, self.guard.fill_target(v, false))))
        } else {
            let guard = &self.guard;
            self.vault
                .click(click, |view| guard.fill_target(view, false))
        };
        self.vault_outs(outs);
    }

    /// Every way the vault panel closes ends here: the model's item names
    /// and users go with the drawn panel (7.7).
    fn close_vault_panel(&mut self) {
        use crate::ui::safety::Panel;
        if self.ui.panel() == Some(Panel::Vault) {
            self.ui.close_panel();
        }
        self.vault.close();
        let lit = self.active_view().is_some_and(|v| self.guard.login_form(v));
        self.ui.set_vault(lit, self.vault.shown(), self.vault.dim());
    }

    /// The model stays open only while the drawn panel is the vault's and
    /// on the tab in front: another panel, Esc, a click outside or a tab
    /// switch closed it.
    fn sync_vault_panel(&mut self) {
        use crate::ui::safety::Panel;
        let Some(view) = self.vault.panel_view() else {
            return;
        };
        if self.ui.panel() != Some(Panel::Vault) || self.active_view() != Some(view) {
            self.close_vault_panel();
        }
    }

    fn vault_outs(&mut self, outs: Vec<crate::vault::control::Out>) {
        use crate::vault::control::Out;
        for out in outs {
            match out {
                Out::Run(job) => {
                    if let Some(jobs) = &self.vault_jobs {
                        let _ = jobs.send(job);
                    }
                }
                Out::Send {
                    view,
                    frame,
                    kind,
                    payload,
                } => {
                    self.engine.bridge_send(view, Some(&frame), kind, &payload);
                }
                Out::Copy(secret) => {
                    self.vault_copy = Some(secret);
                    self.wake_after(crate::vault::control::COPY_FOR);
                }
                Out::ClearCopy => self.vault_clear = true,
            }
        }
    }

    /// A `Wake` after `delay`, for a timer of the vault.
    fn wake_after(&self, delay: std::time::Duration) {
        let Some(sender) = &self.sender else { return };
        let _ = celestina_app::worker::spawn_worker(
            "berilo-vault-timer",
            sender,
            move || std::thread::sleep(delay),
            |()| Message::Wake,
        );
    }

    /// The vault's worker, the logind watch and a first lock (a vault left
    /// open by a crash), once the loop's sender exists.
    fn start_vault(&mut self, sender: &Sender<Message>) {
        self.vault_jobs = crate::vault::worker::start(
            self.data.clone(),
            self.nonces.clone(),
            sender.clone(),
            Message::Vault,
            Message::VaultSeen,
        );
        let post = sender.clone();
        crate::vault::lock::watch(move || post.send(Message::VaultLock).is_ok());
        self.vault_outs(vec![
            crate::vault::control::Out::Run(crate::vault::control::Job::Lock),
            crate::vault::control::Out::Run(crate::vault::control::Job::Status),
        ]);
    }

    /// The nonces the single-instance channel answers the pinentry from.
    pub fn nonces(&self) -> crate::instance::Nonces {
        self.nonces.clone()
    }

    /// Screen share: what the guard decided.
    fn share_out(&mut self, out: crate::screenshare::Out) {
        use crate::screenshare::{capture::Capture, transport::Pace, Out};
        match out {
            Out::Reject { view, frame } => {
                self.engine
                    .bridge_send(view, Some(&frame), "display-answer", r#"{"ok":false}"#);
            }
            Out::Start { view, .. } => {
                let Some(sender) = self.sender.clone() else {
                    return;
                };
                if let Some(capture) =
                    Capture::start(move |event| sender.send(Message::Share(view, event)).is_ok())
                {
                    self.captures.insert(view, (capture, Pace::default()));
                }
            }
            Out::Stop { view, frame } => {
                self.captures.remove(&view);
                self.engine.share_ended(view);
                self.engine
                    .bridge_send(view, Some(&frame), "display-end", "null");
            }
            Out::Ask { .. } => {}
        }
    }

    fn share_event(
        &mut self,
        view: ViewId,
        event: crate::screenshare::capture::Event,
        cx: &mut AppCx<'_>,
    ) {
        use crate::screenshare::{capture::Event, transport};
        let tasks = match event {
            Event::Started(ok) => {
                if !ok {
                    self.captures.remove(&view);
                }
                let tasks = self.guard.share_started(view, ok);
                if let (true, Some(frame)) = (ok, self.guard.share_frame(view).map(str::to_owned)) {
                    let answer = serde_json::json!({ "ok": true, "width": transport::WIDTH, "height": transport::HEIGHT });
                    self.engine.bridge_send(
                        view,
                        Some(&frame),
                        "display-answer",
                        &answer.to_string(),
                    );
                }
                tasks
            }
            Event::Frame => {
                let (Some(frame), Some((capture, pace))) = (
                    self.guard.share_frame(view).map(str::to_owned),
                    self.captures.get_mut(&view),
                ) else {
                    return;
                };
                if let Some(pixels) = capture.latest.take() {
                    if pace.admit(Instant::now()) {
                        let _ = self.engine.share_frame(
                            view,
                            &frame,
                            transport::WIDTH,
                            transport::HEIGHT,
                            &pixels,
                        );
                    }
                }
                return;
            }
            Event::Ended => self.guard.share_stop(view),
        };
        let effects = self.run_tasks(tasks);
        self.apply(effects, cx);
        cx.redraw();
    }

    fn active_view(&self) -> Option<ViewId> {
        self.tabs.view_of(self.active?)
    }

    fn arm(&self) {
        if let (Some(clock), Some(at)) = (&self.clock, self.tabs_engine_deadline()) {
            clock.arm(at);
        }
    }

    fn tabs_engine_deadline(&self) -> Option<Instant> {
        self.engine.pump_deadline()
    }

    /// Runs the engine's due work and hands each window the events of its
    /// views; an event of no window's view goes to the window handled now.
    fn pump(&mut self, cx: &mut AppCx<'_>) {
        let now = Instant::now();
        self.engine.pump(now);
        let back = self.live_window();
        let mut events: Vec<(Option<WindowId>, EngineEvent)> = self
            .engine
            .drain()
            .into_iter()
            .map(|event| {
                let owner = berilo_tabs::event_view(&event).and_then(|v| self.owner_of(v));
                (owner.unwrap_or(back), event)
            })
            .collect();
        for window in self.windows() {
            let (mine, rest) = events.into_iter().partition(|(w, _)| *w == window);
            events = rest;
            if self.enter(window) {
                self.pump_window(mine.into_iter().map(|(_, e)| e).collect(), now, cx);
            }
        }
        self.enter(back);
        self.arm();
    }

    fn pump_window(&mut self, events: Vec<EngineEvent>, now: Instant, cx: &mut AppCx<'_>) {
        let visible = self.tabs.visible_views();
        self.guard.set_visible(&self.profile_visible_views());
        let mut redraw = false;
        let mut tasks = self.guard.expire(now);
        for event in &events {
            self.tabs.apply(&mut self.profile, event);
        }
        let mut downloads_moved = false;
        for event in &events {
            tasks.extend(self.guard.on_event(event, now));
            downloads_moved |= matches!(event, EngineEvent::Download { .. });
            redraw |= matches!(
                event,
                EngineEvent::Request { .. } | EngineEvent::Download { .. }
            );
        }
        for event in events {
            match event {
                EngineEvent::Frame { view, .. } => redraw |= visible.contains(&view),
                EngineEvent::Cursor { view, cursor } if Some(view) == self.hovered => {
                    cx.set_area_cursor(page_input::cursor_shape(cursor));
                }
                EngineEvent::Favicon { view, rgba, size } => {
                    if let Some(tab) = self.tabs.tab_of(view) {
                        self.keep_icon(tab, &rgba, size);
                        self.ui.favicons.arrived(tab, rgba, size);
                        redraw = true;
                    }
                }
                EngineEvent::FaviconGone { view } => {
                    if let Some(tab) = self.tabs.tab_of(view) {
                        self.ui.favicons.forget(tab);
                        redraw = true;
                    }
                }
                EngineEvent::Title { view, title } => {
                    self.record_visit(view, &title);
                    redraw = true;
                }
                // A new document in the top frame (not a same-document URL
                // change, which login pages make while the panel is open).
                EngineEvent::CertState { view, .. } => {
                    if self.vault.panel_view() == Some(view) {
                        self.close_vault_panel();
                    }
                    redraw = true;
                }
                EngineEvent::Url { .. } => redraw = true,
                EngineEvent::Loading {
                    view,
                    can_back,
                    can_forward,
                    ..
                } => {
                    self.history.insert(view, (can_back, can_forward));
                    redraw = true;
                }
                EngineEvent::Closed { view } => {
                    self.history.remove(&view);
                    if self.vault.panel_view() == Some(view) {
                        self.close_vault_panel();
                    }
                    // The picture goes at the next frame (`video`).
                    redraw |= self.pictures.contains_key(&view);
                }
                // The engine logged the reason.
                EngineEvent::SandboxFailed { .. } => {
                    self.engine_stopped();
                    redraw = true;
                }
                // The shield keeps no count to add it to; the host is page
                // data and stays out of the log (8.3).
                EngineEvent::FrameBlocked { .. } => {
                    eprintln!("berilo: a frame of a listed host was cancelled");
                }
                EngineEvent::ContextMenu { view, menu } => self.open_page_menu(view, menu, cx),
                EngineEvent::ImagePng { png, .. } => {
                    self.pending_copy = Some((String::new(), String::new(), png));
                }
                EngineEvent::Cdp { call, result, .. } => self.print_result(call, result),
                EngineEvent::Fetched { id, result } => {
                    if let Some(updater) = &mut self.updater {
                        updater.fetched(id, &result);
                    }
                }
                _ => {}
            }
        }
        if downloads_moved {
            self.sync_downloads();
        }
        let mut effects = self.run_tasks(tasks);
        effects.extend(self.ui.home_arrived(&self.profile));
        self.apply(effects, cx);
        self.flush_sheet(cx);
        if let Some((text, html, png)) = self.pending_copy.take() {
            let offers = crate::clipboard::copy_offers(text, html, png);
            if !offers.is_empty() {
                cx.copy_typed(offers);
            }
        }
        if redraw {
            self.redraw_here(cx);
        }
    }

    /// Asks a frame of the window handled now.
    fn redraw_here(&self, cx: &mut AppCx<'_>) {
        match self.window.and_then(|id| self.wakers.get(&id)) {
            Some(wake) => wake(),
            None => cx.redraw(),
        }
    }

    /// The engine closed every view and opens no new one: the page area
    /// says so. The session file is no longer written, so the tabs it holds
    /// survive for the next start.
    fn engine_stopped(&mut self) {
        self.stopped = true;
        self.keep_session = false;
        self.close_vault_panel();
        self.show(None);
    }

    /// The window does what the guard asked. The interface's effects that
    /// follow (a new tab) go back to the caller.
    fn run_tasks(&mut self, tasks: Vec<Task>) -> Vec<Effect> {
        let mut effects = Vec::new();
        for task in tasks {
            match task {
                Task::Answer(id, answer) => self.engine.answer(id, answer),
                Task::Share(out) => self.share_out(out),
                Task::OpenTab {
                    view,
                    url,
                    background,
                } => {
                    let opener = self.tabs.tab_of(view);
                    let space = opener
                        .and_then(|tab| self.profile.space_of(tab))
                        .unwrap_or_else(|| self.ui.space());
                    if background {
                        self.open_behind(space, opener, &url);
                    } else {
                        effects.extend(self.ui.open_url_tab_in(
                            &mut self.profile,
                            space,
                            &house_redirect(&url),
                        ));
                    }
                }
                Task::Launch(url) => self.xdg_open(url.into()),
                Task::ClearCertExceptions => self.engine.clear_cert_exceptions(),
                Task::SavePermissions(permissions) => {
                    self.save_file(guard::PERMISSIONS_FILE, move |path| {
                        permissions.save(path).map_err(std::io::Error::other)
                    });
                }
                Task::SaveProtocols(protocols) => {
                    self.save_file(guard::PROTOCOLS_FILE, move |path| protocols.save(path));
                }
                Task::SaveDark { on, off } => {
                    self.save_file(guard::DARK_FILE, move |path| {
                        Dark::new(on, off).save(path).map_err(std::io::Error::other)
                    });
                }
                Task::SaveShield(sites) => {
                    self.save_file(guard::SHIELD_FILE, move |path| {
                        crate::shield::save(path, &sites)
                    });
                }
                Task::Reserve(job) => self.reserve(job),
                Task::Finish { path, mime } => self.finish(path, mime),
                Task::RunScript {
                    view,
                    frame,
                    package,
                    code,
                } => {
                    self.engine.run_script(
                        view,
                        &frame,
                        &format!("berilo-paquete://{package}"),
                        &code,
                    );
                }
                Task::Cdp(view, call) => {
                    self.engine.cdp(view, call);
                }
                Task::Open(path) => self.xdg_open(path.into_os_string()),
                Task::Reveal(path) => {
                    let folder = path.parent().map(PathBuf::from).unwrap_or(path);
                    self.xdg_open(folder.into_os_string());
                }
                Task::CancelDownload(id) => self.engine.cancel_download(id),
                Task::BridgeSend {
                    view,
                    frame,
                    kind,
                    payload,
                } => {
                    self.engine
                        .bridge_send(view, frame.as_deref(), kind, &payload);
                }
                Task::Copy { text, html, png } => self.pending_copy = Some((text, html, png)),
                Task::Notify { title, body } => crate::notify::post_detached(title, body),
            }
        }
        effects
    }

    /// Ctrl+P: asks the shown page for a PDF.
    fn print_page(&mut self) {
        if self.print.is_some_and(|(_, at)| at.elapsed() < PRINT_WAIT) {
            return;
        }
        let Some(view) = self.active_view() else {
            return;
        };
        let call = self.engine.cdp(view, CdpCall::PrintToPdf);
        self.print = Some((call, Instant::now()));
    }

    /// The DevTools result of the print: written to the runtime directory and
    /// opened in `calcita`, off the interface thread.
    fn print_result(&mut self, call: u32, result: Result<Vec<u8>, berilo_engine::CdpError>) {
        if self.print.map(|(id, _)| id) != Some(call) {
            return;
        }
        self.print = None;
        let (Ok(result), Some(sender)) = (result, &self.sender) else {
            return;
        };
        let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
        else {
            return;
        };
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let _ = celestina_app::worker::spawn_worker(
            "berilo-print",
            sender,
            move || {
                let Some(pdf) = crate::print::pdf_from_result(&result) else {
                    return;
                };
                let Some(program) = crate::print::calcita_path(home.as_deref(), |p| p.exists())
                else {
                    return;
                };
                let _ = crate::print::open_pdf(&crate::print::print_dir(&runtime), &pdf, |file| {
                    crate::print::spawn_detached(&program, file)
                });
            },
            |()| Message::Wake,
        );
    }

    /// Counts what Zen and Floorp hold; the card shows if either has something.
    fn scan_import(&self) {
        let (Some(sender), Some(home)) =
            (&self.sender, std::env::var_os("HOME").map(PathBuf::from))
        else {
            return;
        };
        let _ = celestina_app::worker::spawn_worker(
            "berilo-import-scan",
            sender,
            move || import_card::scan(&home),
            Message::ImportFound,
        );
    }

    /// The choices read at start: they steer the engine, the tab timer and the download rule.
    pub fn use_settings(&mut self, values: crate::settings_io::Settings) {
        self.apply_settings(values, false);
    }

    /// Steers every window and loaded profile; one opened or loaded later
    /// takes `self.settings`.
    pub(super) fn apply_settings(&mut self, values: crate::settings_io::Settings, keep: bool) {
        if !self.dns_set || self.settings.dns != values.dns {
            self.dns_set = true;
            self.engine.set_dns(secure_dns(values.dns));
        }
        self.settings = values.clone();
        self.profile.settings.sleep_minutes = values.sleep.minutes();
        self.guard
            .set_ask_downloads(values.downloads == crate::settings_io::DownloadsTo::Ask);
        if keep {
            if let Some(sender) = &self.sender {
                let (data, saved) = (self.data.clone(), values.clone());
                let _ = celestina_app::worker::spawn_worker(
                    "berilo-settings-save",
                    sender,
                    move || {
                        let _ = crate::settings_io::save(&data, &saved);
                    },
                    |()| Message::Wake,
                );
            }
        }
        let ask = values.downloads == crate::settings_io::DownloadsTo::Ask;
        for pane in &mut self.parked {
            pane.ui.set_settings_values(values.clone());
        }
        for shelf in &mut self.shelved {
            shelf.profile.settings.sleep_minutes = values.sleep.minutes();
            shelf.guard.set_ask_downloads(ask);
        }
        self.ui.set_settings_values(values);
    }

    /// Reads what the settings page shows from the system, off the interface thread.
    fn read_settings_page(&self) {
        let Some(sender) = &self.sender else { return };
        let _ = celestina_app::worker::spawn_worker(
            "berilo-settings-read",
            sender,
            move || {
                (
                    crate::settings_io::read_default_browser(crate::DESKTOP_ENTRY),
                    crate::settings_io::engine_notice_weeks(now_secs()),
                )
            },
            |(default_browser, engine_weeks)| Message::SettingsRead {
                default_browser,
                engine_weeks,
            },
        );
    }

    fn make_default_browser(&self) {
        let Some(sender) = &self.sender else { return };
        let _ = celestina_app::worker::spawn_worker(
            "berilo-default-browser",
            sender,
            || crate::settings_io::set_default_browser(crate::DESKTOP_ENTRY),
            Message::DefaultBrowser,
        );
    }

    /// Gives the vault page's email field its draft once the field exists.
    fn flush_email(&mut self, cx: &mut AppCx<'_>) {
        if let Some(text) = self.ui.take_email_fill() {
            self.pending_email = Some(text);
        }
        if self.ui.settings_page() != Some(ui::settings::SubPage::Vault) {
            return;
        }
        if let Some(text) = self.pending_email.take() {
            if !cx.set_field_text(ui::settings::vault_page::FIELD_EMAIL, &text) {
                self.pending_email = Some(text);
            }
        }
    }

    fn run_import(&self, browsers: Vec<berilo_core::import::Browser>) {
        let (Some(sender), Some(home)) =
            (&self.sender, std::env::var_os("HOME").map(PathBuf::from))
        else {
            return;
        };
        let _ = celestina_app::worker::spawn_worker(
            "berilo-import",
            sender,
            move || import_card::read(&home, &browsers),
            Message::ImportDone,
        );
    }

    /// The imported tabs and spaces join their profile: the window's own in
    /// the model, another in the session file; bookmarks go to their file.
    fn merge_imports(&mut self, imports: Vec<Imported>) {
        for imported in imports {
            let id = imported.profile.clone();
            let bookmarks = imported.bookmarks.clone();
            let mark = |worker: &'static str,
                        sender: &Sender<Message>,
                        work: Box<dyn FnOnce() + Send>| {
                let _ =
                    celestina_app::worker::spawn_worker(worker, sender, work, |()| Message::Wake);
            };
            let name = match id.0.as_str() {
                "trabajo" => crate::copy::PROFILE_TRABAJO,
                "personal" => crate::copy::PROFILE_PERSONAL,
                other => other,
            }
            .to_owned();
            if !self.known.iter().any(|k| k.id == id) {
                self.known.push(profiles::Known {
                    id: id.clone(),
                    name: name.clone(),
                    colour: session_io::fallback_colour(self.known.len()).to_owned(),
                });
            }
            if id == self.profile.id {
                import_card::merge(&mut self.profile, imported);
            } else if let Some(shelf) = self.shelved.iter_mut().find(|s| s.profile.id == id) {
                import_card::merge(&mut shelf.profile, imported);
            } else if self.keep_session {
                let Some(sender) = self.sender.clone() else {
                    continue;
                };
                let data = self.data.clone();
                let target = id.clone();
                mark(
                    "berilo-import-merge",
                    &sender,
                    Box::new(move || {
                        let _ = session_io::update(&data, |session| {
                            let at = match session.profiles.iter().position(|p| p.id == target) {
                                Some(at) => at,
                                None => {
                                    session.profiles.push(Profile::new(target.clone(), name));
                                    session.profiles.len() - 1
                                }
                            };
                            import_card::merge(&mut session.profiles[at], imported);
                        });
                    }),
                );
            }
            if let (Some(dir), Some(sender)) = (library_dir(&self.data, &id.0), self.sender.clone())
            {
                mark(
                    "berilo-import-bookmarks",
                    &sender,
                    Box::new(move || {
                        let _ = import_card::store_bookmarks(&dir, bookmarks);
                    }),
                );
            }
        }
        self.refresh_profiles();
    }

    /// The session file: a changed model is written, at most every
    /// [`SAVE_EVERY`], by a worker.
    fn save_session_if_changed(&mut self, now: Instant) {
        if !self.keep_session || self.saving || now < self.next_save {
            return;
        }
        let window = self.window_entry();
        // An unchanged window leaves the slot to the next one that ticks.
        if self
            .saved
            .as_ref()
            .is_some_and(|(p, w)| *p == self.profile && *w == window)
        {
            return;
        }
        self.next_save = now + SAVE_EVERY;
        let Some(sender) = self.sender.clone() else {
            return;
        };
        let (data, profile, ticket) = (
            self.data.clone(),
            self.profile.clone(),
            session_io::ticket(),
        );
        self.saved = Some((profile.clone(), window.clone()));
        self.saving = celestina_app::worker::spawn_worker(
            "berilo-session",
            &sender,
            move || {
                let _ = session_io::save_merged(&data, &profile, &window, ticket);
            },
            |()| Message::Saved,
        )
        .is_ok();
    }

    fn window_entry(&self) -> berilo_core::Window {
        session_io::window_of(
            &self.profile,
            self.ui.space(),
            self.active,
            self.ui.layout(),
        )
    }

    /// `xdg-open` with `target` as its one argument, off the interface thread.
    fn xdg_open(&self, target: std::ffi::OsString) {
        // A target is a URL with a scheme or an absolute path, never an option.
        if target.as_encoded_bytes().first() == Some(&b'-') {
            return;
        }
        let Some(sender) = &self.sender else { return };
        let _ = celestina_app::worker::spawn_worker(
            "berilo-open",
            sender,
            move || {
                let _ = std::process::Command::new("xdg-open")
                    .arg(&target)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            },
            |()| Message::Wake,
        );
    }

    /// A tab for `url` in `space`, right after `after` when it is there,
    /// loading without coming to the front.
    fn open_behind(&mut self, space: berilo_core::SpaceId, after: Option<TabId>, url: &str) {
        let opened = self
            .ui
            .open_url_tab_in(&mut self.profile, space, &house_redirect(url));
        let Some(Effect::Show(Some(id))) = opened.first().cloned() else {
            return;
        };
        let at = self.profile.space(space).and_then(|s| {
            let after = after?;
            s.tabs.iter().position(|t| t.id == after)
        });
        if let Some(at) = at {
            self.profile.move_tab(id, space, at + 1);
        }
        let loaded = self
            .tabs
            .load_hidden(&mut self.engine, &mut self.profile, id, now_secs());
        if let Err(error) = loaded {
            eprintln!("berilo: the tab opened behind did not load: {error}");
        }
    }

    /// Keeps a page's icon by host, so its tab has it while asleep.
    fn keep_icon(&mut self, tab: TabId, rgba: &[u8], size: (u32, u32)) {
        let Some(tab) = self.profile.tab(tab) else {
            return;
        };
        let host = self
            .ui
            .favicons
            .remember(&self.profile.id, &tab.url, rgba, size);
        if let Some(host) = host {
            let rgba = rgba.to_vec();
            self.save_file(icons::ICONS_FILE, move |path| {
                icons::remember(path, &host, &rgba, size)
            });
        }
    }

    /// Writes a file of the profile directory on a worker.
    fn save_file(
        &self,
        name: &'static str,
        write: impl FnOnce(&std::path::Path) -> std::io::Result<()> + Send + 'static,
    ) {
        let (Some(dir), Some(sender)) = (self.library.clone(), &self.sender) else {
            return;
        };
        let _ = celestina_app::worker::spawn_worker(
            "berilo-save",
            sender,
            move || {
                if std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(&dir)
                    .is_ok()
                {
                    let _ = write(&dir.join(name));
                }
            },
            |()| Message::Wake,
        );
    }

    fn downloads_dir(data: &std::path::Path) -> PathBuf {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        let xdg = std::env::var("XDG_DOWNLOAD_DIR").ok();
        guard::download_dir(xdg.as_deref(), &home, data, |p| p.exists())
    }

    /// Reserves the file of a download on a worker.
    fn reserve(&self, job: ReserveJob) {
        let Some(sender) = &self.sender else { return };
        let data = self.data.clone();
        let _ = celestina_app::worker::spawn_worker(
            "berilo-reserve",
            sender,
            move || {
                let dir = Self::downloads_dir(&data);
                let path = std::fs::create_dir_all(&dir)
                    .and_then(|()| downloads::reserve(&dir, &job.name))
                    .ok();
                (job, path)
            },
            |(job, path)| Message::Reserved(job, path),
        );
    }

    /// Strips the exec bit and classifies a finished download on a worker.
    fn finish(&self, path: PathBuf, mime: String) {
        let Some(sender) = &self.sender else { return };
        let _ = celestina_app::worker::spawn_worker(
            "berilo-finish",
            sender,
            move || {
                downloads::finish(&path, &mime)
                    .ok()
                    .map(|class| (path, class))
            },
            |done| match done {
                Some((path, class)) => Message::Classified(path, class),
                None => Message::Wake,
            },
        );
    }

    fn open_downloads_folder(&self) {
        let Some(sender) = &self.sender else { return };
        let data = self.data.clone();
        let _ = celestina_app::worker::spawn_worker(
            "berilo-folder",
            sender,
            move || {
                let dir = Self::downloads_dir(&data);
                if dir.is_dir() {
                    let _ = std::process::Command::new("xdg-open")
                        .arg(&dir)
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
            },
            |()| Message::Wake,
        );
    }

    fn sync_downloads(&mut self) {
        self.ui
            .set_downloads(self.guard.downloads.rows.clone(), self.guard.ring());
    }

    /// The person chose on the sheet in front: the guard answers.
    fn answer_sheet(&mut self, id: SheetId, choice: SheetChoice, cx: &mut AppCx<'_>) -> Vec<Task> {
        let Some(sheet) = self.ui.sheet().filter(|s| s.id == id).cloned() else {
            return Vec::new();
        };
        let choice = match choice {
            SheetChoice::Allow => Choice::Allow,
            SheetChoice::AllowAlways => Choice::AllowAlways,
            SheetChoice::Deny => Choice::Deny,
            SheetChoice::DenyAlways => Choice::DenyAlways,
            SheetChoice::Submit => match &sheet.kind {
                SheetKind::Prompt(PromptKind::Dialog {
                    kind: berilo_engine::DialogKind::Prompt,
                    ..
                }) => Choice::Text(cx.field_text(safety::FIELD_PROMPT).unwrap_or("").to_owned()),
                SheetKind::Prompt(PromptKind::Auth { .. }) => {
                    let user = cx.field_text(safety::FIELD_USER).unwrap_or("").to_owned();
                    let password = self
                        .ui
                        .secret_mut(safety::k_password())
                        .map(|input| {
                            let secret = input.take();
                            let mut bytes = Vec::new();
                            let _ = secret.write_to(&mut bytes);
                            String::from_utf8(bytes).unwrap_or_default()
                        })
                        .unwrap_or_default();
                    Choice::Credentials { user, password }
                }
                _ => Choice::Allow,
            },
        };
        self.guard.choose(id, choice, Instant::now())
    }

    /// Gives a new sheet's fields their first text once they exist.
    fn flush_sheet(&mut self, cx: &mut AppCx<'_>) {
        let Some(id) = self.fill else { return };
        let Some(sheet) = self.ui.sheet().filter(|s| s.id == id) else {
            self.fill = None;
            return;
        };
        let done = match &sheet.kind {
            SheetKind::Prompt(PromptKind::Dialog { default, .. }) => {
                cx.set_field_text(safety::FIELD_PROMPT, default)
            }
            SheetKind::Prompt(PromptKind::Auth { .. }) => cx.set_field_text(safety::FIELD_USER, ""),
            _ => true,
        };
        if done {
            self.fill = None;
        }
    }

    /// A page got its title: one visit, written by the history worker.
    fn record_visit(&mut self, view: ViewId, title: &str) {
        let Some(url) = self
            .tabs
            .tab_of(view)
            .and_then(|id| self.profile.tab(id))
            .map(|tab| tab.url.clone())
        else {
            return;
        };
        let seen = (url.clone(), title.to_owned());
        if self.last_visit.get(&view) == Some(&seen) {
            return;
        }
        self.last_visit.insert(view, seen);
        let entry = HistoryEntry::new(now_secs(), url, title);
        if let Some(visits) = &self.visits {
            let _ = visits.send(entry.clone());
        }
        self.ui.note_visit(entry);
    }

    /// Finds the stale lists off the UI thread; `ListsDue` fetches them.
    fn check_lists(&mut self, sender: &Sender<Message>) {
        let Some((dir, blocker)) = self.lists.clone() else {
            return;
        };
        if self.updater.is_none() {
            self.updater = Some(Updater::new(dir.clone(), blocker));
            // A browser left open for days refreshes too: look again every
            // few hours (a list is due after a day).
            let _ = celestina_app::worker::spawn_worker(
                "berilo-lists-timer",
                sender,
                || std::thread::sleep(LISTS_RECHECK),
                |()| Message::ListsCheck,
            );
        }
        let _ = celestina_app::worker::spawn_worker(
            "berilo-lists-due",
            sender,
            move || update::due(&dir, SystemTime::now()),
            Message::ListsDue,
        );
    }

    /// The loop's sender exists: read the library and start the history writer.
    fn link(&mut self, sender: &Sender<Message>) {
        let Some(dir) = self.library.clone() else {
            return;
        };
        let now = now_secs();
        let profile = self.profile.id.clone();
        let (visits, rx) = mpsc::channel();
        // The writer starts only after the history was read and compacted,
        // so a compaction never drops a visit appended meanwhile; visits
        // sent before then wait in the channel.
        let _ = celestina_app::worker::spawn_worker(
            "berilo-library",
            sender,
            move || {
                let library = read_library(profile, dir.clone(), now);
                let _ = std::thread::Builder::new()
                    .name("berilo-history".to_owned())
                    .spawn(move || write_history(dir, rx));
                library
            },
            |library| Message::Library(Box::new(library)),
        );
        self.visits = Some(visits);
    }

    /// Reads the guard into the interface before a frame: the sheet of the
    /// tab in front, the marks on background tabs, the shield and the bar's
    /// red. True when something changed.
    fn sync_safety(&mut self, now: Instant) -> bool {
        // Only refusals come from time passing (engine answers, a frame's
        // notification or share answer): nothing opens a tab, so no
        // interface effect follows.
        let tasks = self.guard.expire(now);
        let _no_effects = self.run_tasks(tasks);
        let view = self.active_view();
        let before = self.ui.sheet().map(|s| s.id);
        let sheet = view.and_then(|v| self.guard.sheet(v, now));
        let mut changed = self.ui.set_sheet(sheet);
        let after = self.ui.sheet().map(|s| s.id);
        if after != before && after.is_some() {
            self.fill = after;
        }
        let waiting: std::collections::HashSet<TabId> = self
            .profile
            .spaces
            .iter()
            .flat_map(|s| &s.tabs)
            .chain(&self.profile.pinned)
            .map(|t| t.id)
            .filter(|id| {
                self.tabs
                    .view_of(*id)
                    .is_some_and(|v| Some(v) != view && self.guard.waiting(v))
            })
            .collect();
        changed |= self.ui.set_waiting(waiting);
        let sharing = self.guard.sharing();
        let sharing_tabs = sharing
            .iter()
            .filter_map(|v| self.tabs.tab_of(*v))
            .collect();
        changed |= self
            .ui
            .set_sharing(sharing_tabs, view.is_some_and(|v| sharing.contains(&v)));
        let (back, forward) = view
            .and_then(|v| self.history.get(&v).copied())
            .unwrap_or_default();
        changed |= self.ui.set_history(back, forward);
        changed |= self
            .ui
            .set_shield(view.and_then(|v| self.guard.shield_info(v)));
        changed |= self
            .ui
            .set_cert_exception(view.is_some_and(|v| self.guard.on_cert_exception(v)));
        self.schedule_wake();
        changed
    }

    /// A sheet's buttons arm after half a second and its refusal comes
    /// after a minute: a timer looks at the window again meanwhile.
    fn schedule_wake(&mut self) {
        if self.wake_pending {
            return;
        }
        let delay = match self.ui.sheet() {
            _ if self.fill.is_some() => std::time::Duration::from_millis(100),
            Some(sheet) if !sheet.armed => {
                crate::prompts::ARM_AFTER + std::time::Duration::from_millis(20)
            }
            Some(_) => std::time::Duration::from_secs(5),
            None => return,
        };
        let Some(sender) = &self.sender else { return };
        self.wake_pending = celestina_app::worker::spawn_worker(
            "berilo-wake",
            sender,
            move || std::thread::sleep(delay),
            |()| Message::Wake,
        )
        .is_ok();
    }

    /// The page area of a window whose tab in front has view `active`.
    fn page_of(&self, active: Option<ViewId>, cx: &ViewCx<'_>) -> View {
        let mut area = view::raw_area(page_key()).grow();
        if self.stopped {
            let mut notice = view::col(Key::named("engine-stopped")).grow();
            notice.style.justify_content = taffy::JustifyContent::CENTER;
            return area.child(ui::centred(notice).child(view::text(
                Key::named("engine-stopped-text"),
                crate::copy::ENGINE_STOPPED,
                ui::text_style(
                    cx.theme.type_scale.row_secondary,
                    celestina_paint::Weight::Regular,
                    celestina_paint::Role::TextHi,
                ),
            )));
        }
        if let Some(adopted) = active.and_then(|v| self.pictures.get(&v)) {
            area = area.child(
                view::picture(
                    Key::named("page-picture"),
                    adopted.image.id,
                    adopted.image.size,
                    0.0,
                )
                .grow(),
            );
        }
        area
    }
}

impl<E: Host + 'static> App for Browser<E> {
    type Message = Message;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        self.window_frame(None, cx)
            .unwrap_or_else(|| view::col(Key::named("berilo-no-window")))
    }

    fn window_view(&self, id: WindowId, cx: &ViewCx<'_>) -> Option<View> {
        self.window_frame(Some(id), cx)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if self.enter(None) {
            self.window_event_here(ev, cx);
        }
    }

    fn window_event(&mut self, id: WindowId, ev: UiEvent, cx: &mut AppCx<'_>) {
        if self.enter(Some(id)) {
            self.window_event_here(ev, cx);
        }
    }

    fn window_closed(&mut self, id: WindowId, cx: &mut AppCx<'_>) {
        self.wakers.remove(&id);
        // The last window ends Berilo, a hidden main window included.
        if !self.drop_window(Some(id)) {
            self.shut_down(cx);
        }
    }

    fn chosen(&mut self, tag: u32, paths: Vec<PathBuf>, cx: &mut AppCx<'_>) {
        self.enter(cx.window());
        if matches!(
            tag,
            settings_flow::CHOOSE_PACKAGE_FILE | settings_flow::CHOOSE_PACKAGE_FOLDER
        ) {
            self.package_chosen(tag, paths);
        }
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        ui::window::modal(self.drawn(cx.window())?.ui, cx)
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        self.enter(cx.window());
        match self.ui.escape_package() {
            Some(effects) => self.apply(effects, cx),
            None => {
                self.ui.escape();
            }
        }
        self.sync_vault_panel();
        cx.redraw();
    }

    fn menu_picked(&mut self, _anchor: Key, index: usize, cx: &mut AppCx<'_>) {
        self.enter(cx.window());
        let effects = self.ui.menu_picked(index, &mut self.profile);
        self.apply(effects, cx);
    }

    fn notice_area(&self, size: (f32, f32)) -> Option<Rect> {
        Some(Rect {
            x: NOTICE_INSET,
            y: NOTICE_INSET,
            w: (size.0 - 2.0 * NOTICE_INSET).max(0.0),
            h: (size.1 - 2.0 * NOTICE_INSET).max(0.0),
        })
    }

    fn notice_closes_on_click(&self) -> bool {
        true
    }

    fn dismissable(&self) -> Vec<Key> {
        // Each window's open panel and suggestions; the host asks within one
        // window, and `pressed_outside` acts on that window's own.
        let mut keys = Vec::new();
        for ui in std::iter::once(&self.ui).chain(self.parked.iter().map(|p| &p.ui)) {
            let card = ui::suggestions::k_card();
            if ui.suggestions_open() && !keys.contains(&card) {
                keys.push(card);
            }
            if ui.panel().is_some() && !keys.contains(&safety::k_panel()) {
                keys.push(safety::k_panel());
            }
        }
        keys
    }

    fn pressed_outside(&mut self, key: Key, under: &[Key], cx: &mut AppCx<'_>) {
        self.enter(cx.window());
        let field = [
            ui::address::k_address_field(),
            ui::address::k_address(),
            ui::home::k_search(),
        ];
        let on_field = under.iter().any(|k| field.contains(k));
        if key == ui::suggestions::k_card() && !on_field {
            self.ui.address_cancel();
            cx.redraw();
        }
        if key == safety::k_panel() && !safety::toggles_panel(under) {
            self.ui.close_panel();
            self.sync_vault_panel();
            cx.redraw();
        }
    }

    fn secret(&mut self, key: Key) -> Option<&mut celestina_app::SecretInput> {
        self.ui.secret_mut(key)
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        match msg {
            Message::Schedule(delay) => {
                self.engine.schedule(Instant::now(), delay);
                self.arm();
            }
            Message::Pump => self.pump(cx),
            Message::Clock(clock) => {
                self.clock = Some(clock);
                self.arm();
            }
            Message::Link(sender) => {
                self.sender = Some(sender.clone());
                self.start_vault(&sender);
                self.load_packages();
                self.link(&sender);
                self.check_lists(&sender);
                if std::mem::take(&mut self.first_start) {
                    self.scan_import();
                }
                if self.library.is_none() {
                    let tasks = self.guard.loaded(Loaded::default(), Instant::now());
                    let effects = self.run_tasks(tasks);
                    self.apply(effects, cx);
                }
            }
            Message::ListsDue(due) => {
                for index in due {
                    let Some(source) = lists::SOURCES.get(index) else {
                        continue;
                    };
                    let id =
                        self.engine
                            .fetch(source.url, lists::MAX_LIST_BYTES, update::FETCH_TIMEOUT);
                    if let Some(updater) = &mut self.updater {
                        updater.started(id, index);
                    }
                }
                self.arm();
            }
            Message::Library(library) => {
                let Library {
                    profile,
                    history,
                    bookmarks,
                    safety,
                    icons,
                } = *library;
                let back = self.live_window();
                if self.enter_profile(&profile) {
                    for pane in self.parked.iter_mut().filter(|p| p.profile == profile) {
                        pane.ui.set_library(history.clone(), bookmarks.clone());
                        pane.ui.favicons.load_cache(&profile, icons.clone());
                    }
                    self.ui.set_library(history, bookmarks);
                    self.ui.favicons.load_cache(&profile, icons);
                    if !self.guard.ready() {
                        let tasks = self.guard.loaded(safety, Instant::now());
                        let effects = self.run_tasks(tasks);
                        self.apply(effects, cx);
                    }
                }
                self.enter(back);
                // The cached icons of sleeping tabs show with it.
                cx.redraw();
            }
            Message::Reserved(job, path) => {
                let tasks = self.guard.reserved(job, path);
                let effects = self.run_tasks(tasks);
                self.sync_downloads();
                self.apply(effects, cx);
            }
            Message::Classified(path, class) => {
                self.guard.classified(&path, class);
                self.sync_downloads();
                cx.redraw();
            }
            Message::Wake => {
                self.wake_pending = false;
                let outs = self.vault.tick(Instant::now());
                self.vault_outs(outs);
                self.flush_sheet(cx);
                self.flush_vault(cx);
                cx.redraw();
            }
            Message::Vault(done) => {
                let guard = &self.guard;
                // DevTools views are never a tab's view: no fill reaches one.
                let outs =
                    self.vault
                        .done(done, |view| guard.fill_target(view, false), Instant::now());
                self.vault_outs(outs);
                self.flush_vault(cx);
            }
            Message::VaultSeen(seen) => self.vault.set_seen(seen, crate::vault::worker::today()),
            Message::VaultLock => {
                let tasks = self.guard.share_stop_all();
                let effects = self.run_tasks(tasks);
                self.apply(effects, cx);
                let outs = self.vault.lock_now();
                self.vault_outs(outs);
                self.flush_vault(cx);
            }
            Message::Share(view, event) => self.share_event(view, event, cx),
            Message::PackagesLoaded(packages) => {
                let back = self.live_window();
                if self.enter_profile(&packages.profile) {
                    self.packages_loaded(*packages);
                }
                self.enter(back);
                cx.redraw();
            }
            Message::PackageStaged(staged, folder) => {
                self.package_staged(*staged, folder);
                cx.redraw();
            }
            Message::PackagesChanged => self.load_packages(),
            Message::ListsCheck => {
                if let Some(sender) = self.sender.clone() {
                    let _ = celestina_app::worker::spawn_worker(
                        "berilo-lists-timer",
                        &sender,
                        || std::thread::sleep(LISTS_RECHECK),
                        |()| Message::ListsCheck,
                    );
                    self.check_lists(&sender);
                }
            }
            Message::Saved => self.saving = false,
            Message::ImportFound(found) => {
                self.ui.show_import(found);
                cx.redraw();
            }
            Message::ImportDone(imports) => {
                self.merge_imports(imports);
                cx.redraw();
            }
            Message::SettingsRead {
                default_browser,
                engine_weeks,
            } => {
                self.ui.set_default_browser(default_browser);
                self.ui.set_engine_weeks(engine_weeks);
                cx.redraw();
            }
            Message::DefaultBrowser(is_default) => {
                if is_default.is_some() {
                    self.ui.set_default_browser(is_default);
                }
                cx.redraw();
            }
            Message::ProfileDeleted { id, name, done } => {
                self.profile_deleted(&id, &name, done);
                cx.redraw();
            }
            Message::Open(url) => {
                self.reopen_main(cx);
                // Another launch's address: web or `about:blank` only, never
                // `file:` (threat model 8.2).
                if let Some(url) = ui::address::outside_url(&url, false) {
                    let effects = self
                        .ui
                        .open_url_tab(&mut self.profile, &house_redirect(&url));
                    self.apply(effects, cx);
                }
                cx.activate();
            }
        }
        self.flush_notice(cx);
    }

    fn close_requested(&mut self, cx: &mut AppCx<'_>) {
        // With a second window open the main one hides; a later launch
        // shows it again.
        if !self.parked.is_empty() && self.drop_window(None) {
            self.main_hidden = true;
            cx.hide_window();
            return;
        }
        self.shut_down(cx);
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        self.enter(cx.window());
        if let Some(action) = Shortcut::from_id(id) {
            let effects = self.ui.shortcut(action, &mut self.profile);
            self.apply(effects, cx);
        }
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        if !self.enter(cx.window()) {
            return;
        }
        self.tick_here(cx);
    }

    fn images(&mut self, cx: &mut ImageCx<'_>) {
        let mut upload = |ui: &mut Ui, profile: &berilo_core::Profile| {
            let live = |tab| profile.tab(tab).is_some();
            let mut gone = ui.favicons.upload(live, |rgba, size| cx.upload(rgba, size));
            gone.extend(
                ui.favicons
                    .upload_hosts(profile, |rgba, size| cx.upload(rgba, size)),
            );
            for image in gone {
                cx.release(image);
            }
        };
        upload(&mut self.ui, &self.profile);
        for pane in &mut self.parked {
            let profile = if pane.profile == self.profile.id {
                Some(&self.profile)
            } else {
                self.shelved
                    .iter()
                    .find(|s| s.profile.id == pane.profile)
                    .map(|s| &s.profile)
            };
            if let Some(profile) = profile {
                upload(&mut pane.ui, profile);
            }
        }
    }

    fn video(&mut self, cx: &mut VideoCx<'_>) {
        if !self.enter(cx.window()) {
            return;
        }
        if let Some(id) = cx.window() {
            let waker = cx.waker();
            self.wakers
                .entry(id)
                .or_insert_with(|| Box::new(move || waker.wake()));
        }
        self.video_here(cx);
    }

    fn pasted_typed(&mut self, mime: &str, bytes: Vec<u8>, cx: &mut AppCx<'_>) {
        self.enter(cx.window());
        self.pasted_here(mime, bytes);
    }

    fn area_input(&mut self, key: Key, ev: AreaInput, cx: &mut AppCx<'_>) {
        self.enter(cx.window());
        self.area_input_here(key, ev, cx);
    }
}

impl<E: Host + 'static> Browser<E> {
    fn window_event_here(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        self.flush_dialog(cx);
        self.flush_sheet(cx);
        self.flush_email(cx);
        let effects = self.ui.event(&ev, &mut self.profile);
        self.apply(effects, cx);
    }

    /// The last window closed: the vault and captures stop, the session is
    /// written and the loop ends.
    fn shut_down(&mut self, cx: &mut AppCx<'_>) {
        // The vault does not outlive the last window (7.4); no capture
        // child outlives it either (6.4).
        crate::vault::worker::stop_agent_detached();
        let tasks = self.guard.share_stop_all();
        let _ = self.run_tasks(tasks);
        self.captures.clear();
        if self.keep_session {
            // The last write is on this thread: the process ends right after,
            // and a newer ticket than any worker's keeps it the final word.
            let _ = session_io::save_merged(
                &self.data,
                &self.profile,
                &self.window_entry(),
                session_io::ticket(),
            );
        }
        cx.quit();
    }

    fn tick_here(&mut self, cx: &mut TickCx<'_>) {
        self.save_session_if_changed(cx.now());
        if self.sync_safety(cx.now()) {
            cx.redraw();
        }
        self.ui.follow_settings(cx);
        if self.ui.follow_list(&self.profile, cx) {
            cx.redraw();
        }
        if self
            .ui
            .address_focus(cx.focused_within(self.ui.address_focus_key()).is_some())
        {
            cx.redraw();
        }
        if let Some(rect) = cx.rect_of(page_key()) {
            let starved = rect.w < 2.0 || rect.h < 2.0;
            if starved && !self.page_starved {
                tracing::warn!(
                    rect.w,
                    rect.h,
                    "the page area has no room; pages draw nothing"
                );
            }
            self.page_starved = starved;
            self.tabs.resize(
                &mut self.engine,
                ViewSize {
                    width: rect.w.max(1.0).round() as u32,
                    height: rect.h.max(1.0).round() as u32,
                    scale: cx.scale(),
                },
            );
        }
    }

    /// Adopts the frames of the views the window being drawn shows, and
    /// releases the pictures of views no window shows.
    fn video_here(&mut self, cx: &mut VideoCx<'_>) {
        if !self.gl_attached {
            self.engine.attach_gl(cx.gl());
            self.gl_attached = true;
        }
        let live = self.tabs.visible_views();
        let anywhere = self.all_visible_views();
        let gone: Vec<ViewId> = self
            .pictures
            .keys()
            .filter(|v| !anywhere.contains(v))
            .copied()
            .collect();
        for view in gone {
            if let Some(old) = self.pictures.remove(&view) {
                cx.release(old.image);
            }
        }
        for view in live {
            let Some((texture, size, generation)) = self.engine.picture(view) else {
                continue;
            };
            if self
                .pictures
                .get(&view)
                .is_some_and(|a| a.generation == generation)
            {
                continue;
            }
            if let Some(old) = self.pictures.remove(&view) {
                cx.release(old.image);
            }
            if let Some(image) = cx.adopt(texture, size) {
                self.pictures.insert(view, Adopted { image, generation });
            }
        }
    }

    fn pasted_here(&mut self, mime: &str, bytes: Vec<u8>) {
        let Some(view) = self.paste_for.take() else {
            return;
        };
        if self.active_view() != Some(view) {
            return;
        }
        if let Some(payload) = crate::clipboard::paste_payload(mime, bytes) {
            self.engine.bridge_send(view, None, "paste", &payload);
        }
    }

    fn area_input_here(&mut self, key: Key, ev: AreaInput, cx: &mut AppCx<'_>) {
        if key != page_key() {
            return;
        }
        if let AreaInput::Pointer { x, .. } = &ev {
            if self.ui.page_pointer(*x) {
                cx.redraw();
            }
        }
        let Some(view) = self.active_view() else {
            return;
        };
        match &ev {
            AreaInput::Pointer {
                phase: celestina_app::PointerPhase::Leave,
                ..
            } => self.hovered = None,
            AreaInput::Pointer { .. } => self.hovered = Some(view),
            _ => {}
        }
        if matches!(ev, AreaInput::Button { pressed: true, .. }) && self.ui.page_pressed() {
            self.sync_vault_panel();
            cx.redraw();
        }
        // A sheet that takes the page's place takes its input too.
        if self.ui.sheet().is_some_and(|s| s.blocks_page()) {
            return;
        }
        if let AreaInput::Key {
            keysym,
            mods,
            pressed: true,
            ..
        } = &ev
        {
            if crate::clipboard::is_paste(*keysym, mods.ctrl, mods.alt) {
                self.guard.input(view, Instant::now());
                self.paste_for = Some(view);
                cx.paste_typed(crate::clipboard::PASTE_TYPES);
                return;
            }
        }
        if let Some(event) =
            page_input::to_engine(ev, cx.modifiers(), Instant::now(), &mut self.pointer)
        {
            // A press or a key is the real input that gestures count from.
            if matches!(
                event,
                InputEvent::PointerButton { pressed: true, .. }
                    | InputEvent::Key { pressed: true, .. }
            ) {
                self.guard.input(view, Instant::now());
            }
            self.engine.send(view, event);
        }
    }
}

fn secure_dns(dns: crate::settings_io::Dns) -> SecureDns {
    use crate::settings_io::Dns;
    match dns {
        Dns::Cloudflare => SecureDns::Cloudflare,
        Dns::Quad9 => SecureDns::Quad9,
        Dns::Mullvad => SecureDns::Mullvad,
        Dns::System => SecureDns::System,
    }
}

/// The destination a known redirector carries in its own URL, else `url`.
fn house_redirect(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|parsed| shorteners::destination(&parsed))
        .map_or_else(|| url.to_owned(), |dest| dest.to_string())
}
