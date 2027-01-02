//! The browser window on `celestina-app`: one profile's tabs, the page area
//! that forwards seat input to the engine, the engine's frames adopted as
//! pictures, and the pump driven by CEF's schedule. The sidebar and the
//! sheets build on this.

use std::{
    collections::{HashMap, HashSet},
    os::unix::fs::DirBuilderExt,
    path::PathBuf,
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use berilo_core::{
    import::Imported, Bookmarks, History, HistoryEntry, Profile, SidebarLayout, TabId, TabState,
};
use berilo_engine::{CdpCall, EngineEvent, InputEvent, ViewId, ViewSize};
use berilo_page::{
    suggest,
    zoom::{self, Step},
};
use berilo_session_io::icons::{self, IconCache};
use celestina_app::{
    App, AppCx, AreaInput, ImageCx, Key, LayerDrawn, LayerId, LayerPlace, Modifiers, Sender,
    TickCx, UiEvent, VideoCx, View, ViewCx, WindowId, WindowOptions,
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
    tabs::{Lifecycle, SleepRules},
    ui::{
        self,
        import::{self as import_card, Found},
        safety::{self, SheetChoice},
        Effect, Shortcut, Ui,
    },
    vault::focus::FieldRequest,
};

/// The session is written at most this often, and only when it changed.
const SAVE_EVERY: Duration = Duration::from_secs(2);
/// How often idle tabs are looked for.
const SLEEP_CHECK: Duration = Duration::from_secs(60);
/// A print whose DevTools result never came stops blocking the next one after this.
const PRINT_WAIT: Duration = Duration::from_secs(60);

/// Default window size (preview: 1248×768).
use crate::prefs::ExternalLinks;
pub use crate::ui::{page_key, MIN_SIZE};

pub const OPEN_SIZE: (u32, u32) = (1248, 768);
/// From a notice to the window's lower right corner.
const NOTICE_INSET: f32 = 24.0;

#[cfg(test)]
mod bench;
mod capture;
#[cfg(test)]
mod capture_tests;
mod cookies;
#[cfg(test)]
mod cookies_tests;
mod data;
mod finder;
#[cfg(test)]
mod finder_tests;
mod float;
mod float_offer;
#[cfg(test)]
mod float_tests;
mod focus_list;
#[cfg(test)]
mod focus_list_tests;
mod gallery;
mod gesture;
#[cfg(test)]
mod gesture_tests;
mod glance;
#[cfg(test)]
mod glance_tests;
#[cfg(test)]
mod history_keys_tests;
mod live;
mod page_files;
#[cfg(test)]
mod page_files_tests;
mod page_menu;
mod page_read;
mod panes;
mod phone;
pub use phone::watch_phones;
mod page_translation;
#[cfg(test)]
mod page_translation_tests;
mod pager;
#[cfg(test)]
mod pager_tests;
mod popups;
#[cfg(test)]
mod popups_tests;
mod profiles;
mod reader;
#[cfg(test)]
mod reader_tests;
mod save_offer;
#[cfg(test)]
mod save_offer_tests;
mod settings_flow;
mod sponsor;
#[cfg(test)]
mod sponsor_tests;
mod tab_preview;
#[cfg(test)]
mod tab_preview_tests;
mod translate;
#[cfg(test)]
mod translate_tests;
mod vault;
#[cfg(test)]
mod vault_tests;
mod video;
#[cfg(test)]
mod video_tests;
mod viewer;
#[cfg(test)]
mod viewer_tests;
mod web;
mod windows;

/// What reaches the window from other threads.
#[derive(Debug)]
pub enum Message {
    /// A tab under the pointer waited the label delay.
    PreviewDue,
    /// Time passed while a zoom search waits.
    ZoomDue,
    /// The code on show in the vault menu lost a second.
    VaultSecond,
    /// CEF asked for work after this many ms (from any CEF thread).
    Schedule(i64),
    /// The pump clock fired.
    Pump,
    /// The pump clock, started once the loop's sender exists.
    Clock(PumpClock),
    /// The loop's own sender, for the workers that read and write history.
    Link(Sender<Message>),
    /// A full-page capture was written, and Selenita asked to show it.
    CaptureKept(ViewId, capture::Kept),
    /// History and bookmarks, read off the interface thread.
    Library(Box<Library>),
    /// Filter lists to fetch again (indices into `lists::SOURCES`).
    ListsDue(Vec<update::Due>),
    /// The blocker's builder finished a batch.
    ListsBuilt,
    /// When the lists were last stored.
    ListsStatus(Option<update::When>),
    /// A file for a download was reserved (`None`: it could not be).
    /// The `bool`: the chosen folder was not used.
    Reserved(ReserveJob, Option<PathBuf>, bool),
    /// Cancel was pressed on a download's live notice.
    LiveCancel(berilo_engine::DownloadId),
    /// A finished download was classified.
    Classified(PathBuf, downloads::Finished),
    /// The phones connected now.
    Phones(Vec<berilo_phone::Device>),
    /// A send to a phone ended: the window that asked, whether it went, and
    /// what to say.
    PhoneSaid(Option<WindowId>, bool, String),
    /// The translation models on disk.
    ModelsFound(Vec<&'static berilo_translate::File>),
    /// The model file of this fetch was checked and kept, or why not.
    ModelKept(
        berilo_engine::FetchId,
        Result<(), berilo_translate::Trouble>,
    ),
    /// A model was deleted from the disk, or could not be.
    ModelDeleted(&'static berilo_translate::Model, bool),
    /// A model read for the translator; `None` when it could not be.
    ModelLoaded(
        &'static berilo_translate::Model,
        Option<berilo_engine::ModelFiles>,
    ),
    /// A worker ended or a timer ran out: look at the sheets again.
    Wake,
    /// The vault's worker answered.
    Vault(crate::vault::control::Done),
    /// The first-fill record, read at start.
    VaultSeen(crate::vault::fill::Seen, crate::vault::save_offer::Never),
    /// logind: the session locked or the machine goes to sleep.
    VaultLock(crate::vault::lock::Signal),
    /// Another launch handed this address over (empty: just show the window).
    Open(String),
    /// Time to look for tabs idle long enough to sleep.
    SleepCheck,
    /// A printed page was saved: its file name (`None`: it could not be)
    /// and whether the chosen folder was not used.
    PrintSaved(Option<String>, bool),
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
    /// A data row's work ended.
    Data(Box<berilo_data::Done>),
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
    pub zoom_memory: berilo_data::zoom_memory::Memory,
    pub pager_memory: berilo_data::pager_memory::Memory,
    pub rules: berilo_translate::Rules,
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

fn read_library(
    profile: berilo_core::ProfileId,
    dir: PathBuf,
    now: u64,
    days: Option<u64>,
) -> Library {
    // A missing or unreadable file is an empty list; nothing here writes
    // bookmarks back, so a damaged file stays as it is.
    Library {
        profile,
        history: History::load_keeping(&dir.join("historial.tsv"), now, days).unwrap_or_default(),
        bookmarks: Bookmarks::load(&dir.join("marcadores.json")).unwrap_or_default(),
        safety: Loaded::read(&dir),
        zoom_memory: berilo_data::zoom_memory::Memory::load(&dir, now, days),
        pager_memory: berilo_data::pager_memory::Memory::load(&dir, now, days),
        rules: berilo_translate::Rules::load(&dir),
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
        shortcuts: Shortcut::all(&crate::prefs::Settings::default()),
        exit_after,
        metrics,
        icon_themes: celestina_paint::IconThemes::System,
        start_hidden: false,
        drop_mime: Some(celestina_app::DROP_URI_LIST),
    }
}

/// A picture the painter adopted, and the engine generation it shows.
struct Adopted {
    image: celestina_app::controls::ImageHandle,
    generation: u64,
    /// The tab whose page it is; `None` for a list or a glance.
    of: Option<crate::web::tab_preview::TabRef>,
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
    /// Each view's page picture and, under `true`, its open list's.
    pictures: HashMap<(ViewId, bool), Adopted>,
    previews: tab_preview::Previews,
    /// Where each open list goes in its page.
    popups: HashMap<ViewId, (i32, i32, u32, u32)>,
    /// Whether each view can go back and forward, from its last load.
    history: HashMap<ViewId, (bool, bool)>,
    /// A page's copy to publish at the next pass with the loop's context.
    pending_copy: Option<(String, String, Vec<u8>)>,
    /// What the engine was last told of the settings.
    policy: Option<berilo_engine::Policy>,
    /// The refresh rate of the fastest screen, once known.
    screen_hz: Option<u32>,
    /// The view a native paste is for, until the system answers.
    paste_for: Option<(ViewId, Instant)>,
    page_reads: page_read::PageReads,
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
    /// Lists are being looked for or fetched.
    lists_busy: bool,
    lists_when: Option<update::When>,
    guard: Guard,
    /// The data directory (downloads never go inside it).
    data: PathBuf,
    sender: Option<Sender<Message>>,
    /// The downloads' live notices, from the first one on.
    live: Option<downloads::live::LiveNotice>,
    /// The view behind each notice of `live`.
    live_shown: downloads::live::Shown,
    /// A sheet whose text fields still wait for their first text.
    fill: Option<SheetId>,
    wake_pending: bool,
    vault: crate::vault::control::Control,
    vault_jobs: Option<mpsc::Sender<crate::vault::control::Job>>,
    nonces: crate::instance::Nonces,
    /// A password or code to offer to the clipboard at the next pass.
    vault_copy: Option<crate::vault::secret::Secret>,
    vault_clear: bool,
    /// A second's timer of the code's countdown is running.
    vault_counting: bool,
    /// The wake on its way for the agent's own lock.
    vault_idle: Option<Instant>,
    /// The field the vault's list hangs under, while it is up.
    field: Option<focus_list::Field>,
    /// The same field, while the vault menu that the list opened is up.
    menu_field: Option<focus_list::Field>,
    /// The keys that list took and the person still holds.
    taken: focus_list::Taken,
    /// The frame whose image viewer is up, and the size keys held on it.
    viewer: Option<viewer::Viewer>,
    /// The person paused the image zoom with its shortcut.
    zoom_paused: bool,
    pager: pager::Pager,
    /// The copy or save the viewer waits to hear about.
    viewer_job: Option<viewer::Job>,
    /// The picture asked for the clipboard, by the menu or the zoom.
    copy_wait: Option<viewer::CopyWait>,
    copy_serial: u32,
    redraw_due: bool,
    /// When the timer for an unanswered gallery download fires, if one is on
    /// its way.
    gallery_wake: Option<Instant>,
    /// The connected phones, for the menu's rows.
    phones: Vec<berilo_phone::Device>,
    /// The zoom searches the resolver still owes an answer.
    zoom_asked: Vec<viewer::Asked>,
    /// The zoom searches whose guesses are being looked at.
    zoom_compared: Vec<viewer::Compared>,
    /// A thread is on its way to say [`Message::ZoomDue`].
    zoom_ticking: bool,
    /// Per loaded profile, the kind of source that won on each site.
    zoom_memory: HashMap<berilo_core::ProfileId, berilo_data::zoom_memory::Memory>,
    /// Per loaded profile, the paginator picked on each kind of page.
    pager_memory: HashMap<berilo_core::ProfileId, berilo_data::pager_memory::Memory>,
    /// Per loaded profile, its translation rules.
    rules: HashMap<berilo_core::ProfileId, berilo_translate::Rules>,
    models: translate::Models,
    /// A page waiting for a file, and how many have asked.
    file_ask: Option<page_files::FileAsk>,
    file_asks: u32,
    /// Tabs' views that are pop-ups, with the tab that opened each.
    popup_views: HashMap<ViewId, Option<TabId>>,
    /// The views this pump says are gone, whichever window hears of them.
    just_closed: Vec<ViewId>,
    /// The one floating video window.
    floating: Option<crate::web::float::Float>,
    /// The view whose page may open it, until the tasks are done.
    float_wanted: Option<ViewId>,
    /// Its controls changed and it was not drawn yet.
    float_due: bool,
    float_offers: float_offer::Offers,
    viewer_taken: focus_list::Taken,
    cookies: cookies::Cookies,
    reader: reader::Reader,
    sponsor: sponsor::Sponsor,
    /// The windows told they lost the keyboard.
    inactive: HashSet<Option<WindowId>>,
    /// The view in front when the vault menu was last checked against it.
    vault_front: Option<ViewId>,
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
    /// The choices of `ajustes.toml`, for every window and profile.
    settings: crate::prefs::Settings,
    keys: Vec<celestina_app::Shortcut>,
    /// Each window's size while neither maximised nor fullscreen.
    sizes: HashMap<Option<WindowId>, (u32, u32)>,
    expanded: HashSet<Option<WindowId>>,
    /// The settings of a chosen copy, until the person accepts them.
    incoming: Option<Box<crate::prefs::Settings>>,
    /// The window that asked for the copy being read.
    import_window: Option<WindowId>,
    /// The person changed a setting in this run.
    settings_changed: bool,
    /// `ajustes.toml` could not say how long to keep the history: no visit
    /// is dropped for its age until the person chooses.
    retention_unread: bool,
    /// Settings fields waiting for their first text until they show.
    settings_fills: Vec<(celestina_app::FieldId, String)>,
    /// No session file existed at start: the import card is offered once.
    first_start: bool,
    /// The print in flight: its DevTools call and when it began.
    print: Option<(u32, Instant, String)>,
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
const LISTS_RECHECK: std::time::Duration = std::time::Duration::from_secs(3600);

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
            lists_busy: false,
            lists_when: None,
            guard: Guard::new(Instant::now()),
            data,
            sender: None,
            live: None,
            live_shown: Default::default(),
            fill: None,
            wake_pending: false,
            vault: crate::vault::control::Control::new(&crate::copy::VAULT_TEXTS),
            vault_jobs: None,
            nonces: crate::instance::Nonces::default(),
            vault_copy: None,
            vault_clear: false,
            vault_counting: false,
            vault_idle: None,
            vault_front: None,
            field: None,
            menu_field: None,
            taken: focus_list::Taken::default(),
            viewer: None,
            zoom_paused: false,
            pager: Default::default(),
            viewer_job: None,
            copy_wait: None,
            copy_serial: 0,
            redraw_due: false,
            gallery_wake: None,
            phones: Vec::new(),
            zoom_asked: Vec::new(),
            zoom_compared: Vec::new(),
            zoom_ticking: false,
            zoom_memory: HashMap::new(),
            pager_memory: HashMap::new(),
            rules: HashMap::new(),
            models: translate::Models::default(),
            file_ask: None,
            file_asks: 0,
            popup_views: HashMap::new(),
            just_closed: Vec::new(),
            floating: None,
            float_wanted: None,
            float_due: false,
            float_offers: float_offer::Offers::default(),
            viewer_taken: focus_list::Taken::default(),
            cookies: cookies::Cookies::default(),
            reader: reader::Reader::default(),
            sponsor: sponsor::Sponsor::default(),
            inactive: HashSet::new(),
            captures: HashMap::new(),
            keep_session: false,
            saved: None,
            saving: false,
            next_save: Instant::now() + SAVE_EVERY,
            settings: crate::prefs::Settings::default(),
            keys: Shortcut::all(&Default::default()),
            sizes: HashMap::new(),
            expanded: HashSet::new(),
            settings_fills: Vec::new(),
            incoming: None,
            import_window: None,
            settings_changed: false,
            retention_unread: false,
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
            previews: tab_preview::Previews::default(),
            popups: HashMap::new(),
            history: HashMap::new(),
            pending_copy: None,
            policy: None,
            screen_hz: None,
            paste_for: None,
            page_reads: page_read::PageReads::default(),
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
    pub fn keep_session(
        &mut self,
        layout: SidebarLayout,
        first_start: bool,
        size: Option<(u32, u32)>,
    ) {
        if let Some(size) = size {
            self.sizes.insert(None, size);
        }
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
            self.forget_viewer_behind();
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
        self.drop_focus_list_here();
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
                        self.owe_pictures();
                        let _ = self.tabs.sleep(&mut self.engine, &mut self.profile, tab);
                    }
                    Effect::SleepSpace(space) => {
                        self.owe_pictures();
                        self.sleep_space(space);
                    }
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
                    Effect::Reload => {
                        if let (Some(tab), Some(view)) = (self.active, self.active_view()) {
                            self.ui.web.loading.reload(tab.0, view, Instant::now());
                        }
                        self.navigate(|e, v| e.reload(v));
                    }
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
                        if self.tabs.glance().is_none()
                            && self.ui.suggestion_wanted(&text, Instant::now())
                        {
                            self.wake_after(suggest::DEBOUNCE);
                        }
                    }
                    Effect::SubmitAddress => {
                        let text = cx.field_text(ui::address::FIELD).unwrap_or("").to_owned();
                        let alt = cx.key_pressed().is_some_and(|(_, mods)| mods.alt);
                        next.extend(self.ui.submit_address(&text, alt));
                    }
                    Effect::Navigate(url) => {
                        self.close_glance(cx);
                        let url = shorteners::cleaned(&url, self.settings.clean_links);
                        match self.active_view() {
                            Some(view) => self.engine.navigate(view, &url),
                            None => next.extend(self.ui.open_url_tab(&mut self.profile, &url)),
                        }
                    }
                    Effect::OpenGlance(url) => self.open_glance(&url, cx),
                    Effect::OpenTab(url) => {
                        self.close_glance(cx);
                        let url = shorteners::cleaned(&url, self.settings.clean_links);
                        next.extend(self.ui.open_url_tab(&mut self.profile, &url));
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
                    Effect::Dark(choice) => {
                        let tasks = self
                            .active_view()
                            .map(|v| self.guard.set_dark(v, choice))
                            .unwrap_or_default();
                        next.extend(self.run_tasks(tasks));
                    }
                    Effect::CookiesByHand(site) => {
                        let values = self.cookies_by_hand(site);
                        next.extend(values.map(|v| Effect::SettingsChanged(Box::new(v))));
                    }
                    Effect::ClearSite(site) => self.clear_cookie_site(&site),
                    Effect::SponsorUndo => self.sponsor_undo(),
                    Effect::Reader(click) => {
                        if let Some(look) = self.reader_asks(click) {
                            let mut values = self.settings.clone();
                            values.reader_look = look;
                            next.push(Effect::SettingsChanged(Box::new(values)));
                        }
                    }
                    Effect::DownloadAction(id, action) => {
                        let tasks = self.guard.download_action(id, action);
                        next.extend(self.run_tasks(tasks));
                    }
                    Effect::DownloadsFolder => self.open_downloads_folder(),
                    Effect::OpenLinks(profile) => self.open_links(profile, cx),
                    Effect::DownloadsClear => {
                        self.guard.clear_finished();
                        self.sync_downloads();
                    }
                    Effect::Vault(click) => self.vault_click(click, cx),
                    Effect::StopShare => {
                        if let Some(view) = self.active_view() {
                            let tasks = self.guard.share_stop(view);
                            next.extend(self.run_tasks(tasks));
                        }
                    }
                    Effect::BringFloat => self.float_end(cx),
                    Effect::FloatVideo => self.float_press(Instant::now()),
                    Effect::TranslateCard => self.translate_toggled(cx),
                    Effect::Language(slot, lang) => self.language_picked(slot, lang, cx),
                    Effect::Print => self.print_page(),
                    Effect::Gallery(click) => self.gallery_click(click, cx),
                    Effect::Capture(click) => self.capture_click(click, cx),
                    Effect::Zoom(step) => self.zoom_page(step),
                    Effect::PauseZoom => self.pause_zoom(),
                    Effect::ImportScan => self.scan_import(),
                    Effect::ImportRun(browsers) => self.run_import(browsers),
                    Effect::Settings => {
                        self.read_sites();
                        self.read_settings_page(true);
                        self.read_list_status();
                    }
                    Effect::SettingsChanged(values) => self.apply_settings(*values, true),
                    Effect::SettingsAsk(event) => {
                        next.extend(self.settings_asks(*event, cx));
                    }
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
                    | Effect::VaultAskOwn
                    | Effect::VaultOwnSet
                    | Effect::VaultOwnRemove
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
                // Before a later effect can give a closed tab's id away.
                self.prune_previews();
            }
            queue = next;
        }
        if !self.robbed.is_empty() {
            self.refill_robbed(cx);
        }
        self.sync_vault_panel();
        self.flush_vault(cx);
        self.reconcile_glance(cx);
        self.leave_finder(cx);
        if self.ui.settings_page().is_some() {
            self.ui.set_permission_sites(&self.guard.site_rows());
            self.show_blocker();
        }
        self.sync_translation();
        self.pager_sync();
        self.redraw_here(cx);
        self.flush_page_reads(cx);
        self.flush_settings(cx);
        self.flush_notice(cx);
    }

    /// Shows the notice the interface left, if any.
    fn flush_notice(&mut self, cx: &mut AppCx<'_>) {
        if let Some((notice, action)) = self.ui.take_notice() {
            cx.show_notice_in(self.window, notice, action);
        }
    }

    /// Gives the settings fields their texts once they exist.
    fn flush_settings(&mut self, cx: &mut AppCx<'_>) {
        self.settings_fills.extend(self.ui.take_settings_fills());
        self.settings_fills
            .retain(|(field, text)| !cx.set_field_text(*field, text));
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
        self.arm_cookies();
        self.arm_reader();
        self.arm_pager();
        self.arm_sponsor();
        self.arm_translation();
        self.arm_float();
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
        self.float_heard(&mut events, cx);
        // A pop-up closed before it had its tab belongs to no window yet.
        self.just_closed = popups::closed_views(events.iter().map(|(_, e)| e));
        for window in self.windows() {
            let (mine, rest) = events.into_iter().partition(|(w, _)| *w == window);
            events = rest;
            if self.enter(window) {
                self.pump_window(mine.into_iter().map(|(_, e)| e).collect(), now, cx);
            }
        }
        // Every window has taken its pop-ups: the rest were refused.
        self.engine.close_unclaimed_popups();
        self.engine.set_popups(self.guard.popups_allowed());
        self.enter(back);
        self.arm();
    }

    fn pump_window(&mut self, events: Vec<EngineEvent>, now: Instant, cx: &mut AppCx<'_>) {
        let visible = self.tabs.visible_views();
        self.guard.set_visible(&self.profile_visible_views());
        self.guard.set_glances(self.glance_views());
        let mut redraw = false;
        let mut tasks = self.guard.expire(now);
        let mut closed = popups::closed_views(&events);
        closed.extend_from_slice(&self.just_closed);
        let mut gone = self.popups_gone(&closed);
        for event in &events {
            self.tabs.apply(&mut self.profile, event);
        }
        let mut downloads_moved = false;
        let mut notices_moved = false;
        for event in &events {
            self.float_confirmed(event, now);
            tasks.extend(self.guard.on_event(event, now));
            self.preview_heard(event);
            downloads_moved |= matches!(event, EngineEvent::Download { .. });
            notices_moved |= matches!(
                event,
                EngineEvent::Download { .. } | EngineEvent::Closed { .. }
            );
            redraw |= matches!(
                event,
                EngineEvent::Request { .. }
                    | EngineEvent::Download { .. }
                    // The measure may dim the page, or stop dimming it.
                    | EngineEvent::Bridge {
                        message: berilo_engine::bridge::BridgeMessage::Theme { .. },
                        ..
                    }
            );
        }
        if notices_moved {
            self.publish_downloads(&events);
        }
        for mut event in events {
            redraw |= self.models_heard(&mut event);
            self.page_script_heard(&event, cx);
            if self.cookies_heard(&event, now) {
                redraw |= berilo_tabs::event_view(&event).is_some_and(|v| visible.contains(&v));
            }
            self.reader_heard(&event);
            self.pager_heard(&event);
            self.sponsor_heard(&event, now);
            self.float_offer_heard(&event);
            self.focus_list_heard(&event);
            self.offer_heard(&event);
            self.viewer_page_left(&event);
            self.viewer_saw(&event);
            self.gallery_heard(&event);
            self.capture_heard(&event);
            match event {
                EngineEvent::Thumbnail { view, id, picture } => {
                    redraw |= self.gallery_thumbnail(view, id, picture);
                }
                EngineEvent::Frame { view, .. } => redraw |= visible.contains(&view),
                EngineEvent::Popup { view, rect } => {
                    match rect {
                        Some(rect) => self.popups.insert(view, rect),
                        // The next frame releases it; a list opened again
                        // never takes the old one for its own.
                        None => {
                            if let Some(old) = self.pictures.get_mut(&(view, true)) {
                                old.generation = u64::MAX;
                            }
                            self.popups.remove(&view)
                        }
                    };
                    redraw |= visible.contains(&view);
                }
                EngineEvent::Cursor { view, cursor }
                    if Some(view) == self.hovered && self.ui.web.drag.view().is_none() =>
                {
                    cx.set_area_cursor(page_input::cursor_shape(cursor));
                }
                EngineEvent::Favicon { view, rgba, size } => {
                    if let Some(tab) = self.tabs.tab_of(view) {
                        self.keep_icon(tab, &rgba, size);
                        self.ui.favicons.arrived(tab, rgba, size);
                        redraw = true;
                    } else if self.tabs.glance().is_some_and(|g| g.view == view) {
                        self.ui.web.glance.set_icon(view, rgba, size);
                    }
                }
                EngineEvent::FaviconGone { view } => {
                    self.ui.web.glance.forget_icon(view);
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
                    self.ui.web.hover.forget(view);
                    self.ui.web.glance.forget(view);
                    self.ui.web.files.forget(view);
                    redraw = true;
                }
                EngineEvent::Fullscreen { view, on } => self.page_fullscreen(view, on, cx),
                EngineEvent::Status { view, url } => {
                    self.page_status(view, url.as_deref());
                    redraw = true;
                }
                EngineEvent::Tooltip { view, text } => {
                    // A view behind has nothing to show, only to take back; over an
                    // open image viewer the page's title would cover the picture.
                    if text.is_none() || (self.front_view() == Some(view) && !self.viewer_up(view))
                    {
                        let (text, now) = (text.as_deref(), Instant::now());
                        self.ui.web.hover.tooltip(view, text, now);
                    }
                    redraw = true;
                }
                EngineEvent::DragStarted { view, image } => {
                    self.page_drag_started(view, image, cx);
                    redraw = true;
                }
                EngineEvent::DragCursor { view, op } => self.page_drag_cursor(view, op, cx),
                EngineEvent::DragEnded { view } => redraw |= self.page_drag_ended(view, cx),
                EngineEvent::Url { view, ref url } => {
                    if self.ui.web.fullscreen.leaves_on_commit(view, url) {
                        self.leave_fullscreen(cx);
                    }
                    redraw = true;
                }
                EngineEvent::Crashed { view } => {
                    self.ui.web.loading.set(view, false);
                    if self.ui.web.fullscreen.view() == Some(view) {
                        self.leave_fullscreen(cx);
                    }
                    if self.tabs.glance().is_some_and(|g| g.view == view) {
                        self.close_glance(cx);
                    }
                    redraw = true;
                }
                EngineEvent::Selection { view, text } => self.ui.web.glance.selected(view, text),
                EngineEvent::Capturing { .. } => redraw = true,
                EngineEvent::Loading {
                    view,
                    loading,
                    can_back,
                    can_forward,
                } => {
                    self.ui.web.loading.set(view, loading);
                    self.history.insert(view, (can_back, can_forward));
                    redraw = true;
                }
                EngineEvent::Progress { view, value } => {
                    redraw |= self.ui.web.loading.progress(view, value);
                }
                EngineEvent::Closed { view } => {
                    self.ui.web.loading.set(view, false);
                    self.ui.web.glance.forget(view);
                    self.history.remove(&view);
                    if self.vault.panel_view() == Some(view) {
                        self.drop_vault_panel();
                    }
                    // The picture goes at the next frame (`video`).
                    redraw |= self.pictures.contains_key(&(view, false));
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
                EngineEvent::Resolved { id, urls } => self.zoom_resolved(id, urls),
                EngineEvent::Sampled { id, look } => self.zoom_sampled(id, &look),
                // Empty: nothing was fetched.
                EngineEvent::ImagePng { view, id, png } if !png.is_empty() => {
                    if self.copy_due(view, id) {
                        self.copy_wait = None;
                        self.pending_copy = Some((String::new(), String::new(), png));
                    }
                }
                EngineEvent::Cdp { call, result, .. } => self.print_result(call, result),
                EngineEvent::Icon { id, picture } => {
                    redraw |= self.vault.icons.arrived(id, picture);
                }
                EngineEvent::Fetched { id, result } => {
                    if self.ui.suggestions_arrived(id, &result) {
                        redraw = true;
                        continue;
                    }
                    if self.sponsor_fetched(id, &result) {
                        continue;
                    }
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
        // One that closed before it had its tab has it now.
        gone.extend(self.popups_gone(&closed));
        self.close_popup_tabs(gone, cx);
        self.flush_sheet(cx);
        if let Some((text, html, png)) = self.pending_copy.take() {
            let offers = crate::clipboard::copy_offers(text, html, png);
            if !offers.is_empty() {
                cx.copy_typed(offers);
            }
        }
        self.reconcile_fullscreen(cx);
        self.reconcile_video(cx);
        self.reconcile_cookies(now, cx);
        self.reconcile_sponsor(now, cx);
        self.reconcile_float(cx);
        // A page's cue or list that was taken.
        redraw |= std::mem::take(&mut self.redraw_due);
        // After the tasks: a page's list is one of them.
        redraw |= self.gallery_pump();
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
        self.settle_offers();
        self.clear_previews();
        self.keep_session = false;
        self.drop_vault_panel();
        self.show(None);
    }

    /// The window does what the guard asked. The interface's effects that
    /// follow (a new tab) go back to the caller.
    fn run_tasks(&mut self, tasks: Vec<Task>) -> Vec<Effect> {
        let mut effects = Vec::new();
        for task in tasks {
            match task {
                Task::Answer(id, answer) => {
                    if answer == berilo_engine::Answer::Deny {
                        self.viewer_refused(id);
                    }
                    self.engine.answer(id, answer);
                }
                Task::ChooseFile { id, mode, accept } => self.page_wants_file(id, mode, accept),
                Task::Share(out) => self.share_out(out),
                Task::Float(view) => self.float_wanted = Some(view),
                Task::FloatState(view, state) => self.float_told(view, state),
                Task::OpenTab {
                    view,
                    url,
                    background,
                } => {
                    let opener = self.tabs.tab_of(view);
                    let space = opener
                        .and_then(|tab| self.profile.space_of(tab))
                        .unwrap_or_else(|| self.ui.space());
                    let popup = opener.and_then(|_| self.engine.take_popup(view, &url));
                    if let Some(popup) = popup {
                        effects.extend(self.open_popup_tab(space, opener, &url, popup));
                    } else if background {
                        self.open_behind(space, opener, &url);
                    } else {
                        effects.extend(self.ui.open_url_tab_in(
                            &mut self.profile,
                            space,
                            &shorteners::cleaned(&url, self.settings.clean_links),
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
                Task::SaveCerts(certs) => self.write_file(move || certs.save()),
                Task::SaveDark { on, sites } => {
                    self.save_file(guard::DARK_FILE, move |path| {
                        Dark::with_sites(on, sites)
                            .save(path)
                            .map_err(std::io::Error::other)
                    });
                }
                Task::SaveShield(sites) => {
                    self.save_file(guard::SHIELD_FILE, move |path| {
                        crate::shield::save(path, &sites)
                    });
                }
                Task::Zooms(zooms) => {
                    self.engine.set_zooms(self.tabs.session(), zooms.sites());
                }
                Task::SaveZoom(zooms) => {
                    self.save_file(zoom::FILE, move |path| zooms.save(path));
                }
                Task::Reserve(job) => self.reserve(job),
                Task::Discard(path) => self.write_file(move || std::fs::remove_file(path)),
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
                Task::Copy { text, html, png } => {
                    // A newer copy wins over a picture still on its way.
                    self.copy_wait = None;
                    self.pending_copy = Some((text, html, png));
                }
                Task::ReadClipboard {
                    view,
                    frame,
                    images,
                } => self.page_reads.waiting.push((view, frame, images)),
                Task::Notify { title, body } => {
                    crate::notify::post_detached(crate::APP_ID, title, body)
                }
                Task::Field {
                    view,
                    frame,
                    kind,
                    sure,
                    rect,
                    target,
                } => {
                    let request = FieldRequest {
                        view,
                        kind,
                        sure,
                        target,
                    };
                    self.open_focus_list(request, frame, rect);
                }
                Task::FieldGone { view, frame } => self.focus_field_gone(view, &frame),
                Task::Viewer { view, frame, state } => self.viewer_heard(view, frame, state),
                Task::GalleryList { view, list } => self.gallery_listed(view, &list),
                Task::PhoneSend(image) => self.phone_image(image),
                Task::PhoneFailed(to) => {
                    self.phone_failed(&to);
                    self.redraw_due = true;
                }
                Task::ViewerSource {
                    view,
                    frame,
                    source,
                } => self.viewer_shows(view, &frame, source),
                Task::ViewerAct { view, frame, act } => {
                    if let Some(address) = self.viewer_pressed(view, &frame, act) {
                        self.copy_wait = None;
                        self.pending_copy = Some((address, String::new(), Vec::new()));
                    }
                }
                Task::Video {
                    view,
                    frame,
                    message,
                } => self.video_heard(view, &frame, message),
                Task::ZoomFind {
                    view,
                    frame,
                    search,
                } => self.zoom_find(view, &frame, &search),
                Task::ZoomUsed { view, frame, kind } => self.zoom_used(view, &frame, kind),
                Task::Signup {
                    view,
                    frame,
                    origin,
                    user,
                    password,
                } => self.signed_up(view, &frame, &origin, &user, &password),
                Task::SignupGone { view, frame } => self.signup_gone(view, &frame),
            }
        }
        effects
    }

    fn zoom_page(&mut self, step: Step) {
        self.drop_focus_list_here();
        if let Some(view) = self.front_view() {
            let tasks = self.guard.zoom(view, step);
            let _no_effects = self.run_tasks(tasks);
        }
    }

    /// Asks the shown page for a PDF.
    fn print_page(&mut self) {
        if self
            .print
            .as_ref()
            .is_some_and(|(_, at, _)| at.elapsed() < PRINT_WAIT)
        {
            return;
        }
        // A glance in front is what gets printed.
        let Some(view) = self.front_view() else {
            return;
        };
        let tab = self.active.and_then(|id| self.profile.tab(id));
        let glance = self.tabs.glance().map(|g| &g.title);
        let title = glance.or(tab.map(|t| &t.title));
        let title = title.cloned().unwrap_or_default();
        let call = self.engine.cdp(view, CdpCall::PrintToPdf);
        self.print = Some((call, Instant::now(), title));
    }

    /// The DevTools result of the print: written to the runtime directory and
    /// opened in `calcita`, off the interface thread.
    fn print_result(&mut self, call: u32, result: Result<Vec<u8>, berilo_engine::CdpError>) {
        if self.print.as_ref().map(|(id, ..)| *id) != Some(call) {
            return;
        }
        let title = self
            .print
            .take()
            .map(|(_, _, title)| title)
            .unwrap_or_default();
        let (Ok(result), Some(sender)) = (result, &self.sender) else {
            return;
        };
        if let Some(folder) = guard::print_folder(&self.settings, &self.profile.name) {
            let data = self.data.clone();
            let _ = celestina_app::worker::spawn_worker(
                "berilo-print-save",
                sender,
                move || {
                    let pdf = crate::print::pdf_from_result(&result);
                    let dir = Self::downloads_dir(&data, &folder);
                    let fell_back = matches!(dir, Ok((_, true)));
                    let saved = pdf.and_then(|pdf| {
                        let (dir, _) = dir.ok()?;
                        let path = downloads::save_pdf(&dir, &title, &pdf).ok()?;
                        Some(path.file_name()?.to_string_lossy().into_owned())
                    });
                    (saved, fell_back)
                },
                |(saved, fell_back)| Message::PrintSaved(saved, fell_back),
            );
            return;
        }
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

    /// What `ajustes.toml` gave at start; says once when part of it could not
    /// be read.
    pub fn use_settings(&mut self, loaded: crate::prefs::Loaded) {
        let hidden = self.profile.settings.hide_home_sites;
        let settings = migrated(loaded.settings, &loaded.held, hidden, || {
            crate::vault::worker::read_lock_minutes(&self.data)
        });
        self.retention_unread = loaded
            .bad
            .iter()
            .any(|k| k == "history" || k == crate::prefs::FILE);
        self.apply_settings(settings, false);
        if !loaded.bad.is_empty() {
            self.ui
                .post("circle-alert", crate::copy::SETTINGS_BAD.to_owned(), None);
        }
    }

    /// Steers every window and loaded profile; one opened or loaded later
    /// takes `self.settings`.
    pub(super) fn apply_settings(&mut self, values: crate::prefs::Settings, keep: bool) {
        if !self.tell_engine(&values) && keep {
            // The page shows what still holds, and the file keeps it.
            self.ui.set_settings_values(self.settings.clone());
            self.ui
                .post("circle-alert", crate::copy::ENGINE_REFUSED.to_owned(), None);
            return;
        }
        let reread = keep && self.settings.engine_notice != values.engine_notice;
        let shorter = berilo_data::history::shortened(self.settings.history, values.history);
        let relist = keep
            && (
                &self.settings.lists_off,
                &self.settings.own_lists,
                self.settings.lists_every,
            ) != (&values.lists_off, &values.own_lists, values.lists_every);
        self.settings = values.clone();
        self.follow_cookie_settings();
        self.follow_reader_settings();
        self.follow_sponsor_settings();
        if !values.image_zoom {
            self.viewer = None;
        }
        if !values.tab_preview {
            self.clear_previews();
        }
        self.offers_changed();
        // One table for every window.
        self.keys = Shortcut::all(&values);
        let copied = crate::copy::vault_copied(values.vault_clipboard);
        let mut outs = self.vault.set_rules((&values).into(), copied);
        let master = values.vault_master_on_start;
        outs.extend(self.vault.set_master_on_start(master));
        self.vault_outs(outs);
        let shown = self.vault_settings();
        for pane in &mut self.parked {
            pane.ui.set_vault_settings(Some(shown.clone()));
        }
        self.ui.set_vault_settings(Some(shown));
        self.settle_focus_list();
        if let Some(at) = self.vault.next_deadline() {
            self.wake_after(at.saturating_duration_since(Instant::now()));
        }
        self.profile.settings.sleep_minutes = values.sleep.minutes();
        let rules = SleepRules {
            pinned: values.sleep_pinned,
            never: values.never_sleep.clone(),
        };
        self.tabs.set_sleep_rules(rules.clone());
        self.guard
            .set_packages_on(!self.profile.settings.packages_off);
        let mut tasks = self.guard.apply_settings(&values);
        if keep {
            self.settings_changed = true;
            if let Some(sender) = &self.sender {
                let (data, saved) = (self.data.clone(), values.clone());
                let ticket = crate::prefs::ticket();
                let _ = celestina_app::worker::spawn_worker(
                    "berilo-settings-save",
                    sender,
                    move || {
                        if let Err(error) = crate::prefs::save(&data, &saved, ticket) {
                            eprintln!("berilo: the settings were not kept: {error}");
                        }
                    },
                    |()| Message::Wake,
                );
            }
        }
        for pane in &mut self.parked {
            pane.ui.set_settings_values(values.clone());
            pane.tabs.set_sleep_rules(rules.clone());
        }
        for shelf in &mut self.shelved {
            shelf.profile.settings.sleep_minutes = values.sleep.minutes();
            shelf
                .guard
                .set_packages_on(!shelf.profile.settings.packages_off);
            tasks.extend(shelf.guard.apply_settings(&values));
        }
        self.ui.set_settings_values(values);
        // Only the dark mode calls of pages already open.
        let _no_effects = self.run_tasks(tasks);
        if let (true, Some(days)) = (keep, shorter) {
            self.prune_history(days);
        }
        if reread {
            self.read_settings_page(true);
        }
        if relist {
            self.fetch_lists(false);
        }
    }

    /// Gives the engine what it must know of `values`; `false` when it
    /// refused, and goes on with what it had.
    fn tell_engine(&mut self, values: &crate::prefs::Settings) -> bool {
        let policy = guard::engine_policy(values, self.screen_hz);
        if self.policy.as_ref() == Some(&policy) {
            return true;
        }
        match self.engine.set_policy(&policy) {
            Ok(()) => {
                self.policy = Some(policy);
                true
            }
            Err(error) => {
                eprintln!("berilo: the engine refused the settings: {error}");
                false
            }
        }
    }

    /// Asks the search engine for suggestions once the pause has passed.
    fn ask_suggestions(&mut self) {
        let Some(url) = self.ui.suggestion_due(Instant::now()) else {
            return;
        };
        let id = self
            .engine
            .fetch(&url, suggest::MAX_BYTES, suggest::TIMEOUT);
        self.ui.suggestion_sent(id);
        self.arm();
    }

    /// Reads what the settings page shows from the system, off the interface
    /// thread; without `page` only the engine's age, for the shield.
    fn read_settings_page(&self, page: bool) {
        let Some(sender) = &self.sender else { return };
        let days = self.settings.engine_notice.days();
        let _ = celestina_app::worker::spawn_worker(
            "berilo-settings-read",
            sender,
            move || {
                (
                    page.then(|| crate::settings_io::read_default_browser(crate::DESKTOP_ENTRY))
                        .flatten(),
                    crate::settings_io::engine_notice_weeks(now_secs(), days),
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
        if self.ui.settings_page() != Some(crate::prefs::Section::Vault) {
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
        let mut entry = session_io::window_of(
            &self.profile,
            self.ui.space(),
            self.active,
            self.ui.layout(),
        );
        entry.size = self.last_size();
        entry
    }

    /// The handled window's size to keep, else the main one's.
    fn last_size(&self) -> Option<(u32, u32)> {
        self.sizes
            .get(&self.window)
            .or_else(|| self.sizes.get(&None))
            .copied()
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
        let opened = self.ui.open_url_tab_in(
            &mut self.profile,
            space,
            &shorteners::cleaned(url, self.settings.clean_links),
        );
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
        // The file names the hosts visited: without history it is not written.
        let kept = self.settings.history != crate::prefs::History::Off;
        if let Some(host) = host.filter(|_| kept) {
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
        let Some(dir) = self.library.clone() else {
            return;
        };
        self.write_file(move || {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&dir)?;
            write(&dir.join(name))
        });
    }

    /// Writes in the directory of the profile `profile` on a worker.
    fn save_in_profile(
        &self,
        profile: &berilo_core::ProfileId,
        write: impl FnOnce(&std::path::Path) -> std::io::Result<()> + Send + 'static,
    ) {
        let Some(dir) = library_dir(&self.data, &profile.0) else {
            return;
        };
        self.write_file(move || {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&dir)?;
            write(&dir)
        });
    }

    fn write_file(&self, write: impl FnOnce() -> std::io::Result<()> + Send + 'static) {
        let Some(sender) = &self.sender else { return };
        let work = move || {
            let _ = write();
        };
        let _ =
            celestina_app::worker::spawn_worker("berilo-save", sender, work, |()| Message::Wake);
    }

    /// The folder `folder` stands for now, and whether the chosen one was
    /// not used. Blocking: workers only.
    fn downloads_dir(
        data: &std::path::Path,
        folder: &downloads::Folder,
    ) -> std::io::Result<(PathBuf, bool)> {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        let xdg = std::env::var("XDG_DOWNLOAD_DIR").ok();
        let standard = guard::download_dir(xdg.as_deref(), &home, data, |p| p.exists());
        folder.resolve(&standard, &home, data)
    }

    /// Reserves the file of a download on a worker.
    fn reserve(&self, job: ReserveJob) {
        let Some(sender) = &self.sender else { return };
        let data = self.data.clone();
        let folder = guard::download_folder(&self.settings, &self.profile.name);
        let _ = celestina_app::worker::spawn_worker(
            "berilo-reserve",
            sender,
            move || {
                let dir = Self::downloads_dir(&data, &folder);
                let fell_back = !job.phone && matches!(dir, Ok((_, true)));
                let path = if job.phone {
                    phone::reserve(&job.name)
                } else {
                    dir.and_then(|(dir, _)| gallery::folder_of(&data, &dir, job.folder.as_ref()))
                        .and_then(|dir| downloads::reserve(&dir, &job.name))
                        .ok()
                };
                (job, path, fell_back)
            },
            |(job, path, fell_back)| Message::Reserved(job, path, fell_back),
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
                    .map(|finished| (path, finished))
            },
            |done| match done {
                Some((path, finished)) => Message::Classified(path, finished),
                None => Message::Wake,
            },
        );
    }

    fn open_downloads_folder(&self) {
        let Some(sender) = &self.sender else { return };
        let data = self.data.clone();
        let folder = guard::download_folder(&self.settings, &self.profile.name);
        let _ = celestina_app::worker::spawn_worker(
            "berilo-folder",
            sender,
            move || {
                if let Ok((dir, _)) = Self::downloads_dir(&data, &folder) {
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

    /// A link another app handed over, where the person set it to open.
    fn outside_link(&mut self, url: String, cx: &mut AppCx<'_>) {
        match self.settings.external_links {
            ExternalLinks::Tab => {
                let effects = self.ui.open_url_tab(&mut self.profile, &url);
                self.apply(effects, cx);
            }
            ExternalLinks::Window => {
                self.open_window_with(self.profile.id.clone(), vec![url], cx);
            }
            ExternalLinks::AskProfile => {
                self.ui.ask_link(url);
                cx.redraw();
            }
        }
    }

    /// Opens the links that waited for a profile: in the window that shows
    /// it, else in a new one.
    fn open_links(&mut self, profile: berilo_core::ProfileId, cx: &mut AppCx<'_>) {
        let urls = self.ui.take_links();
        let back = self.live_window();
        let shown_by = if self.profile.id == profile {
            Some(self.window)
        } else {
            self.parked
                .iter()
                .find(|p| p.profile == profile)
                .map(|p| p.window)
        };
        match shown_by {
            Some(window) => {
                if self.enter(window) {
                    for url in urls {
                        let effects = self.ui.open_url_tab(&mut self.profile, &url);
                        self.apply(effects, cx);
                    }
                }
            }
            None => self.open_window_with(profile, urls, cx),
        }
        self.enter(back);
    }

    /// Sleeps the tabs of every window that have idled long enough.
    fn sleep_idle_tabs(&mut self) -> bool {
        let back = self.live_window();
        let mut slept = false;
        for window in self.windows() {
            if self.enter(window) {
                let busy = self.guard.busy_views();
                self.tabs.set_busy(busy);
                let ticked = self
                    .tabs
                    .tick(&mut self.engine, &mut self.profile, now_secs());
                slept |= !ticked.is_empty();
            }
        }
        self.enter(back);
        slept
    }

    fn watch_idle_tabs(&self) {
        let Some(sender) = &self.sender else { return };
        let _ = celestina_app::worker::spawn_worker(
            "berilo-sleep-timer",
            sender,
            || std::thread::sleep(SLEEP_CHECK),
            |()| Message::SleepCheck,
        );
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
        let kept = self.settings.history;
        let Some(entry) = berilo_data::history::visit(kept, now_secs(), url.clone(), title) else {
            return;
        };
        let seen = (url.clone(), title.to_owned());
        if self.last_visit.get(&view) == Some(&seen) {
            return;
        }
        self.last_visit.insert(view, seen);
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
            let built = sender.clone();
            blocker.on_built(move || {
                let _ = built.send(Message::ListsBuilt);
            });
            self.updater = Some(Updater::new(dir, blocker));
            // A browser left open for days refreshes too: look again every
            // hour.
            let _ = celestina_app::worker::spawn_worker(
                "berilo-lists-timer",
                sender,
                || std::thread::sleep(LISTS_RECHECK),
                |()| Message::ListsCheck,
            );
        }
        self.fetch_lists(false);
    }

    /// The loop's sender exists: read the library and start the history writer.
    fn link(&mut self, sender: &Sender<Message>) {
        let Some(dir) = self.library.clone() else {
            return;
        };
        let now = now_secs();
        let profile = self.profile.id.clone();
        let days = self.retention();
        let (visits, rx) = mpsc::channel();
        // The writer starts only after the history was read and compacted,
        // so a compaction never drops a visit appended meanwhile; visits
        // sent before then wait in the channel.
        let _ = celestina_app::worker::spawn_worker(
            "berilo-library",
            sender,
            move || {
                let library = read_library(profile, dir.clone(), now, days);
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
        // A glance asks with the same sheets as a tab.
        let front = self.front_view();
        let before = self.ui.sheet().map(|s| s.id);
        let sheet = front.and_then(|v| self.guard.sheet(v, now));
        let mut changed = self.ui.set_sheet(sheet);
        let after = self.ui.sheet().map(|s| s.id);
        if after != before && after.is_some() {
            self.fill = after;
        }
        let waiting: HashSet<TabId> = self
            .profile
            .spaces
            .iter()
            .flat_map(|s| &s.tabs)
            .chain(&self.profile.pinned)
            .map(|t| t.id)
            .filter(|id| {
                self.tabs
                    .view_of(*id)
                    .is_some_and(|v| Some(v) != front && self.guard.waiting(v))
            })
            .collect();
        changed |= self.ui.set_waiting(waiting);
        let sharing = self.guard.sharing();
        changed |= self.sync_vault_sharing();
        let sharing_tabs = sharing
            .iter()
            .filter_map(|v| self.tabs.tab_of(*v))
            .collect();
        changed |= self
            .ui
            .set_sharing(sharing_tabs, view.is_some_and(|v| sharing.contains(&v)));
        let recording = self
            .guard
            .capturing()
            .iter()
            .filter_map(|(v, (camera, _))| Some((self.tabs.tab_of(*v)?, *camera)))
            .collect();
        changed |= self.ui.set_recording(recording);
        let (back, forward) = view
            .and_then(|v| self.history.get(&v).copied())
            .unwrap_or_default();
        changed |= self.ui.set_history(back, forward);
        changed |= self
            .ui
            .set_shield(view.and_then(|v| self.guard.shield_info(v)));
        changed |= self.ui.set_cookies(self.cookies_shown());
        changed |= self.ui.set_reader(self.reader_shown());
        let floatable = self.float_offered();
        changed |= std::mem::replace(&mut self.ui.web.floatable, floatable) != floatable;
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
        let mut area = view::raw_area(page_key()).grow().clip();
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
        // What a glance or the finder sinks: the page and what is drawn on it, not what
        // floats over it.
        let floating = self.floating.as_ref().filter(|f| f.fills());
        if floating.is_some_and(|f| active == Some(f.view)) {
            return area.child(crate::web::float::held(cx));
        }
        let mut layers = view::row(Key::named("page-layers")).grow();
        if let Some(adopted) = active.and_then(|v| self.pictures.get(&(v, false))) {
            layers = layers.child(
                view::picture(
                    Key::named("page-picture"),
                    adopted.image.id,
                    adopted.image.size,
                    0.0,
                )
                .grow(),
            );
        }
        let list =
            active.and_then(|v| Some((self.pictures.get(&(v, true))?, self.popups.get(&v)?)));
        if let Some((adopted, rect)) = list {
            let image = &adopted.image;
            layers = layers.child(ui::window::popup_picture(image.id, image.size, *rect));
        }
        let drawn = self.drawn(cx.window);
        let mut glance = false;
        if let Some(drawn) = &drawn {
            let fullscreen = drawn.ui.web.fullscreen.view().is_some();
            glance = (drawn.tabs.glance().is_some() || drawn.ui.finder_open()) && !fullscreen;
            layers = layers
                .children(crate::web::veil::veil(
                    active.is_some_and(|v| drawn.guard.dimmed(v)),
                    fullscreen,
                    cx.theme,
                ))
                .children(drawn.ui.web.load_line(active, cx));
        }
        let at = crate::web::behind::at(glance, cx);
        area = area.child(crate::web::behind::view(layers, at, cx));
        match drawn {
            Some(drawn) => area
                .children(drawn.ui.web.gesture.view(active, cx))
                .children(drawn.ui.web.video.view(active, Instant::now(), cx))
                .children(drawn.ui.web.cookies.view(active, Instant::now(), cx))
                .children(drawn.ui.web.sponsor.view(active, Instant::now(), cx))
                .children(drawn.ui.web.capture.view(active, cx))
                .children(drawn.ui.web.hover.views(active, cx.theme))
                .children(drawn.ui.web.drag.view_over(active))
                .children(self.offer_card(cx.window, cx))
                .children(self.focus_card(cx.window, cx)),
            None => area,
        }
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
        // The floating window's come here too, main window or not.
        if !self.float_event(&ev, cx) && self.enter(None) {
            self.window_event_here(ev, cx);
        }
    }

    fn window_event(&mut self, id: WindowId, ev: UiEvent, cx: &mut AppCx<'_>) {
        if self.enter(Some(id)) {
            self.window_event_here(ev, cx);
        }
    }

    fn layer_view(&self, id: LayerId, cx: &ViewCx<'_>) -> Option<View> {
        self.float_view(id, cx)
    }

    fn layer_frame(
        &mut self,
        id: LayerId,
        drawn: LayerDrawn,
        cx: &mut VideoCx<'_>,
    ) -> Option<LayerPlace> {
        self.float_frame(id, drawn, cx)
    }

    fn layer_gone(&mut self, id: LayerId, cx: &mut AppCx<'_>) {
        if self.floating.as_ref().is_some_and(|f| f.layer == id) {
            self.float_end(cx);
        }
    }

    fn screen_refresh(&mut self, hz: Option<u32>) {
        if hz.is_some() && self.screen_hz != hz {
            self.screen_hz = hz;
            let values = self.settings.clone();
            self.tell_engine(&values);
        }
    }

    fn window_expanded(&mut self, window: Option<WindowId>, expanded: bool) {
        if expanded {
            self.expanded.insert(window);
        } else {
            self.expanded.remove(&window);
        }
    }

    fn window_closed(&mut self, id: WindowId, cx: &mut AppCx<'_>) {
        self.wakers.remove(&id);
        self.sizes.remove(&Some(id));
        self.expanded.remove(&Some(id));
        self.inactive.remove(&Some(id));
        // The last window ends Berilo, a hidden main window included.
        if !self.drop_window(Some(id)) {
            self.shut_down(cx);
        }
    }

    /// The mouse's side buttons over the window's own pages; over a web page
    /// they reach the engine with the rest of the pointer.
    fn navigate(&mut self, forward: bool, cx: &mut AppCx<'_>) {
        self.enter(cx.window());
        self.navigate(|engine, view| {
            if forward {
                engine.forward(view);
            } else {
                engine.back(view);
            }
        });
        cx.redraw();
    }

    fn chosen(&mut self, tag: u32, paths: Vec<PathBuf>, cx: &mut AppCx<'_>) {
        self.enter(cx.window());
        if self.gallery_folder_chosen(tag, &paths) {
            cx.redraw();
            return;
        }
        if self.page_file_chosen(tag, &paths) {
            return;
        }
        if matches!(
            tag,
            settings_flow::CHOOSE_PACKAGE_FILE | settings_flow::CHOOSE_PACKAGE_FOLDER
        ) {
            self.package_chosen(tag, paths);
        } else {
            self.data_chosen(tag, paths);
        }
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        ui::window::modal(self.drawn(cx.window())?.ui, cx)
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        self.enter(cx.window());
        if self.vault_dismissed(cx) || self.rule_form_dismissed(cx) {
            return;
        }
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
        let finder = std::iter::once(&self.ui)
            .chain(self.parked.iter().map(|p| &p.ui))
            .any(Ui::finder_open);
        keys.extend(finder.then(crate::web::finder::k_card));
        keys.extend(self.focus_card_key());
        keys.extend(self.translate_card_key());
        keys
    }

    fn pressed_outside(&mut self, key: Key, under: &[Key], cx: &mut AppCx<'_>) {
        self.enter(cx.window());
        if Some(key) == self.focus_card_key() {
            self.close_focus_list_here(cx);
            return;
        }
        let field = [
            ui::address::k_address_field(),
            ui::address::k_address(),
            ui::home::k_search(),
        ];
        let on_field = under.iter().any(|k| field.contains(k));
        let finder = key == crate::web::finder::k_card() && self.ui.finder_open();
        if finder || (key == ui::suggestions::k_card() && !on_field) {
            self.ui.address_cancel();
            self.leave_finder(cx);
            cx.redraw();
        }
        if key == crate::web::translate_card::k_card()
            && !under.contains(&ui::translate::k_translate())
        {
            self.close_translate_card(cx);
        }
        if key == safety::k_panel() && !safety::toggles_panel(under) {
            if self.ui.panel() == Some(safety::Panel::Vault) {
                self.close_vault_panel();
                self.flush_vault(cx);
            } else {
                self.ui.close_panel();
            }
            cx.redraw();
        }
    }

    fn window_fullscreen(&mut self, window: Option<WindowId>, on: bool) {
        self.window_filled(window, on);
    }

    // Which window, and whether something covers its page, is only known to
    // the event's handler (`page_files`), which refuses there.
    fn accepts_drop(&self, key: Key) -> bool {
        key == page_key()
    }

    fn drop_follows(&self, key: Key) -> bool {
        key == page_key()
    }

    fn drop_in_windows(&self) -> bool {
        true
    }

    fn secret(&mut self, key: Key) -> Option<&mut celestina_app::SecretInput> {
        self.ui.secret_mut(key)
    }

    fn secret_changed(&mut self, key: Key, cx: &mut AppCx<'_>) {
        self.enter(cx.window());
        self.vault_secret_typed(key, cx);
    }

    fn modal_focus(&self) -> Option<Key> {
        self.ui.vault_question_focus()
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        self.message_here(msg, cx);
        self.open_page_chooser(cx);
        self.reconcile_windows(cx);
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

    fn shortcuts(&self) -> Option<&[celestina_app::Shortcut]> {
        Some(&self.keys)
    }

    fn grab_key(&mut self, keysym: u32, held: Modifiers, cx: &mut AppCx<'_>) -> bool {
        if !self.enter(cx.window()) {
            return false;
        }
        // Escape leaves full screen before the page sees it (5.3).
        const XKB_KEY_ESCAPE: u32 = 0xff1b;
        if keysym == XKB_KEY_ESCAPE {
            if self.capture_escape() {
                return true;
            }
            // A held press goes too, and full screen is left all the same.
            let gave_up = self.gesture_escape(cx);
            if !gave_up && self.pager_takes(keysym, held) {
                return true;
            }
            if self.leave_fullscreen(cx) || self.glance_escape(cx) || gave_up {
                return true;
            }
            if self.reader_escape() {
                return true;
            }
        }
        if self.pager_takes(keysym, held)
            || self.focus_list_key(keysym, held, cx)
            || self.viewer_key(keysym, held, cx)
        {
            return true;
        }
        // Caps Lock is no modifier of a shortcut.
        let held = [held.ctrl, held.shift, held.alt, held.logo];
        if held == [false; 4] && self.glance_header(keysym, cx) {
            return true;
        }
        let Some(effects) = self.ui.record_key(keysym, held) else {
            return false;
        };
        self.apply(effects, cx);
        true
    }

    fn window_activated(&mut self, window: Option<WindowId>, active: bool, cx: &mut AppCx<'_>) {
        self.focus_list_activated(window, active, cx);
        // A recording does not outlive its window's focus, nor a held press.
        if !active && self.enter(window) {
            self.ui.stop_recording();
            self.gesture_cancel(cx);
        }
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        self.enter(cx.window());
        if let Some(action) = Shortcut::from_id(id) {
            // Closing closes what is in front.
            if action == Shortcut::CloseTab && self.tabs.glance().is_some() {
                return self.close_glance(cx);
            }
            if self.glance_navigates(action) {
                return;
            }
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
        let icons = &self.vault.icons;
        let mut upload = |ui: &mut Ui, profile: &berilo_core::Profile| {
            let live = |tab| profile.tab(tab).is_some();
            let mut gone = ui.favicons.upload(live, |rgba, size| cx.upload(rgba, size));
            gone.extend(
                ui.favicons
                    .upload_hosts(profile, |rgba, size| cx.upload(rgba, size)),
            );
            gone.extend(ui.web.drag.upload(|rgba, size| cx.upload(rgba, size)));
            gone.extend(ui.web.gallery.upload(|rgba, size| cx.upload(rgba, size)));
            gone.extend(
                ui.web
                    .vault
                    .upload(icons, |rgba, size| cx.upload(rgba, size)),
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
        self.preview_images(cx);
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
        self.pasted_here(mime, bytes, cx);
    }

    fn area_input(&mut self, key: Key, ev: AreaInput, cx: &mut AppCx<'_>) {
        self.enter(cx.window());
        self.area_input_here(key, ev, cx);
    }
}

impl<E: Host + 'static> Browser<E> {
    fn message_here(&mut self, msg: Message, cx: &mut AppCx<'_>) {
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
                self.read_settings_page(false);
                self.load_packages();
                self.scan_models();
                self.link(&sender);
                self.check_lists(&sender);
                self.watch_idle_tabs();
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
                for list in due {
                    let id =
                        self.engine
                            .fetch(&list.url, lists::MAX_LIST_BYTES, update::FETCH_TIMEOUT);
                    if let Some(updater) = &mut self.updater {
                        updater.started(id, list);
                    }
                }
                self.lists_answered();
                self.arm();
                cx.redraw();
            }
            Message::ListsBuilt => {
                self.lists_answered();
                self.read_list_status();
                cx.redraw();
            }
            Message::Data(done) => self.data_done(*done, cx),
            Message::ListsStatus(when) => {
                self.lists_when = when;
                self.show_blocker();
                cx.redraw();
            }
            Message::Library(library) => {
                let Library {
                    profile,
                    history,
                    bookmarks,
                    safety,
                    icons,
                    zoom_memory,
                    pager_memory,
                    rules,
                } = *library;
                self.rules.entry(profile.clone()).or_insert(rules);
                // One already here is newer than the file.
                let memory = self.zoom_memory.entry(profile.clone());
                memory.or_insert(zoom_memory);
                let memory = self.pager_memory.entry(profile.clone());
                memory.or_insert(pager_memory);
                self.show_pagers();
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
                self.early_pages(cx);
                // The cached icons of sleeping tabs show with it.
                cx.redraw();
            }
            Message::Reserved(job, path, fell_back) => {
                if fell_back {
                    self.ui
                        .post("circle-alert", crate::copy::FOLDER_GONE.to_owned(), None);
                }
                let tasks = self.guard.reserved(job, path);
                let effects = self.run_tasks(tasks);
                self.sync_downloads();
                self.apply(effects, cx);
            }
            Message::LiveCancel(id) => self.cancel_from_notice(id),
            Message::Phones(phones) => self.phones = phones,
            Message::PhoneSaid(window, sent, text) => self.phone_said(window, sent, text, cx),
            Message::Classified(path, finished) => {
                let tasks = self.guard.classified(&path, finished);
                let _no_effects = self.run_tasks(tasks);
                self.sync_downloads();
                cx.redraw();
            }
            Message::ModelsFound(files) => {
                self.models_found(files);
                self.early_pages(cx);
            }
            Message::ModelLoaded(model, files) => self.model_loaded(model, files),
            Message::ModelDeleted(model, gone) => {
                self.model_deleted(model, gone);
                self.flush_notice(cx);
                cx.redraw();
            }
            Message::ModelKept(id, result) => {
                self.model_kept(id, result);
                self.sync_translation();
                cx.redraw();
            }
            Message::Wake => {
                self.wake_pending = false;
                self.phone_tick(cx);
                if self.gallery_pump() {
                    cx.redraw();
                }
                self.ask_suggestions();
                let now = Instant::now();
                self.vault_idle.take_if(|at| now >= *at);
                self.time_cookies(now);
                let outs = self.vault.tick(now);
                self.vault_outs(outs);
                self.flush_sheet(cx);
                self.flush_page_reads(cx);
                self.flush_vault(cx);
                cx.redraw();
            }
            Message::PreviewDue => self.redraw_previews(cx),
            Message::ZoomDue => self.zoom_due(Instant::now()),
            Message::VaultSecond => {
                self.vault_counting = false;
                let outs = self.vault.tick(Instant::now());
                self.vault_outs(outs);
                self.flush_vault(cx);
            }
            Message::Vault(done) => {
                self.enter_vault_window();
                let guard = &self.guard;
                let field = self.answer_field();
                // DevTools views are never a tab's view: no fill reaches one.
                let target = |view| Self::answer_target(guard, field.as_ref(), view);
                let outs = self.vault.done(done, target, Instant::now());
                self.vault_outs(outs);
                self.flush_vault(cx);
            }
            Message::VaultSeen(seen, never) => {
                self.vault.set_seen(seen, crate::vault::worker::today());
                self.vault.set_never(never);
                self.show_never();
            }
            Message::VaultLock(signal) => {
                let tasks = self.guard.share_stop_all();
                let effects = self.run_tasks(tasks);
                self.apply(effects, cx);
                if crate::vault::lock::locks(&signal) {
                    self.clear_previews();
                    self.redraw_previews(cx);
                }
                let outs = self.vault.signalled(&signal);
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
            Message::CaptureKept(view, kept) => {
                self.capture_kept(view, &kept);
                cx.redraw();
            }
            Message::PrintSaved(name, fell_back) => {
                let text = match name {
                    Some(name) => crate::copy::print_saved(&name),
                    None => crate::copy::PRINT_NOT_SAVED.to_owned(),
                };
                let text = if fell_back {
                    format!("{}. {text}", crate::copy::FOLDER_GONE)
                } else {
                    text
                };
                self.ui.post("printer", text, None);
                cx.redraw();
            }
            Message::SleepCheck => {
                if self.sleep_idle_tabs() {
                    cx.redraw();
                }
                self.watch_idle_tabs();
            }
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
                // `None` too when only the engine's age was read.
                if default_browser.is_some() {
                    self.ui.set_default_browser(default_browser);
                }
                self.ui.set_engine_weeks(engine_weeks);
                for pane in &mut self.parked {
                    pane.ui.set_engine_weeks(engine_weeks);
                }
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
                if let Some(url) = berilo_core::omnibox::outside_url(&url, false) {
                    self.outside_link(shorteners::cleaned(&url, self.settings.clean_links), cx);
                }
                cx.activate();
            }
        }
        self.flush_settings(cx);
        self.flush_notice(cx);
    }

    fn window_event_here(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        self.flush_dialog(cx);
        self.flush_sheet(cx);
        self.flush_email(cx);
        // A field the person already typed in keeps what they typed.
        if let UiEvent::FieldChanged(field) = &ev {
            self.settings_fills.retain(|(f, _)| f != field);
        }
        self.flush_settings(cx);
        self.preview_event(&ev, cx);
        if self.page_files(&ev, cx)
            || self.glance_event(&ev, cx)
            || self.focus_list_event(&ev, cx)
            || self.offer_event(&ev, cx)
            || self.models_event(&ev, cx)
            || self.translate_event(&ev, cx)
            || self.vault_event(&ev, cx)
        {
            return;
        }
        let effects = self.ui.event(&ev, &mut self.profile);
        // A filter or a choice may show images with no thumbnail yet.
        self.gallery_pump();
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
        self.clear_previews();
        if self.settings_changed {
            // As the session below: a worker may not get to end.
            let ticket = crate::prefs::ticket();
            if let Err(error) = crate::prefs::save(&self.data, &self.settings, ticket) {
                eprintln!("berilo: the settings were not kept: {error}");
            }
        }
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
        self.preview_tick(cx);
        self.focus_list_tick(cx);
        self.offer_tick(cx);
        self.models_tick(cx);
        self.vault_tick(cx);
        self.ui.shield_tick(cx);
        self.ui.reader_tick(cx);
        // The grid's scroll brings tiles that have none yet.
        self.gallery_thumbnails();
        if self.ui.follow_list(&self.profile, cx) {
            cx.redraw();
        }
        if self
            .ui
            .address_focus(cx.focused_within(self.ui.address_focus_key()).is_some())
        {
            cx.redraw();
        }
        if let Some(rect) = cx.rect_of(Key::named("window")) {
            if !self.expanded.contains(&self.window) {
                let size = (rect.w.round() as u32, rect.h.round() as u32);
                self.sizes.insert(self.window, size);
            }
        }
        if let Some(rect) = cx.rect_of(page_key()) {
            self.ui.page_width = rect.w;
            self.ui.web.hover.set_area((rect.w, rect.h));
            self.ui.web.video.set_area((rect.w, rect.h));
            self.ui.web.cookies.set_page(rect.w);
            self.ui.web.sponsor.set_area((rect.w, rect.h));
            self.ui.web.capture.set_area(rect.w);
            self.ui.web.gesture.set_area((rect.w, rect.h));
            self.ui.web.files.set_origin((rect.x, rect.y));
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
        if let Some(rect) = cx.rect_of(crate::web::glance::k_area()) {
            self.ui.web.glance.laid_out((rect.w, rect.h));
            // The home page has no page area to place the capsule by.
            if cx.rect_of(page_key()).is_none() {
                let area = crate::web::glance::page_around((rect.w, rect.h));
                self.ui.web.hover.set_area(area);
            }
            self.tabs.resize_glance(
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
        self.attach_gl(cx);
        let live = self.tabs.visible_views();
        let mut anywhere = self.all_visible_views();
        anywhere.extend(self.floating.as_ref().map(|f| f.view));
        let gone: Vec<(ViewId, bool)> = self
            .pictures
            .keys()
            .filter(|(v, list)| !anywhere.contains(v) || *list && !self.popups.contains_key(v))
            .copied()
            .collect();
        for view in gone {
            let old = self.pictures.remove(&view);
            if let Some(old) = old.and_then(|old| self.keep_leaving(view, old)) {
                cx.release(old.image);
            }
        }
        for (view, popup) in live.into_iter().flat_map(|v| [(v, false), (v, true)]) {
            self.adopt_picture(view, popup, cx);
        }
    }

    fn attach_gl(&mut self, cx: &VideoCx<'_>) {
        if !self.gl_attached {
            self.engine.attach_gl(cx.gl());
            self.gl_attached = true;
        }
    }

    /// Takes the last picture of `view`, in place of the one it showed.
    fn adopt_picture(&mut self, view: ViewId, popup: bool, cx: &mut VideoCx<'_>) {
        self.attach_gl(cx);
        let Some((texture, size, generation)) = self.engine.picture(view, popup) else {
            return;
        };
        let tab = self.tabs.tab_of(view).filter(|_| !popup);
        let of = tab.map(|tab| (self.profile.id.clone(), tab));
        if let Some(old) = self.pictures.get_mut(&(view, popup)) {
            if old.generation == generation {
                old.of = of;
                return;
            }
        }
        if let Some(old) = self.pictures.remove(&(view, popup)) {
            cx.release(old.image);
        }
        if let Some(image) = cx.adopt(texture, size) {
            let adopted = Adopted {
                image,
                generation,
                of,
            };
            self.pictures.insert((view, popup), adopted);
        }
    }

    fn area_input_here(&mut self, key: Key, ev: AreaInput, cx: &mut AppCx<'_>) {
        if self.pager_holds(&ev)
            || self.focus_list_release(&ev)
            || self.focus_list_repeat(&ev, cx)
            || self.viewer_holds(&ev)
        {
            return;
        }
        self.focus_list_page_input(&ev, cx);
        // The keyboard left the page: its digits are for something else.
        if key == page_key() && matches!(ev, AreaInput::Focus(false)) {
            self.pager_cancel();
        }
        let view = if key == page_key() {
            if let AreaInput::Pointer { x, .. } = &ev {
                if self.ui.page_pointer(*x) {
                    cx.redraw();
                }
            }
            self.hover_input(&ev, cx);
            // No typing reaches the page under a glance, wherever focus is.
            match ev {
                AreaInput::Key { .. } | AreaInput::Text { .. } => self.front_view(),
                _ => self.active_view(),
            }
        } else if key == crate::web::glance::k_area() {
            let ev_in_page = self.ui.web.glance.in_page(&ev);
            self.hover_input(&ev_in_page, cx);
            self.tabs.glance().map(|g| g.view)
        } else {
            None
        };
        let Some(view) = view else { return };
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
        // Before the sheet's test: a release must be heard under one too.
        if key == page_key() && self.gesture_takes(view, &ev, cx) {
            return;
        }
        // A sheet that takes the page's place takes its input too.
        if self.ui.sheet().is_some_and(|s| s.blocks_page()) {
            return;
        }
        // Ctrl+wheel over an open image sizes it, not the page.
        if let AreaInput::Wheel { dy, notches, .. } = &ev {
            if cx.modifiers().ctrl && self.viewer_up(view) {
                if let Some(up) = self.pointer.zoom_turn(*dy, *notches) {
                    self.viewer_resize(up);
                }
                return;
            }
        }
        if self.glance_gesture(view, &ev, cx) {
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
                self.close_focus_list_here(cx);
                self.paste_into(view, cx);
                return;
            }
        }
        if let AreaInput::Wheel { dy, notches, .. } = &ev {
            if cx.modifiers().ctrl {
                if let Some(up) = self.pointer.zoom_turn(*dy, *notches) {
                    self.zoom_page(if up { Step::In } else { Step::Out });
                }
                return;
            }
        }
        let typing = matches!(
            &ev,
            AreaInput::Key { keysym, mods, .. } if focus_list::typing(*keysym, *mods)
        );
        if let Some(event) =
            page_input::to_engine(ev, cx.modifiers(), Instant::now(), &mut self.pointer)
        {
            self.page_send(view, event, typing);
        }
    }

    /// Hands the page its input, and the guard what counts as the person's.
    fn page_send(&mut self, view: ViewId, event: InputEvent, typing: bool) {
        // No input reaches the page in the floating window.
        let away = self.floating.as_ref().is_some_and(|f| f.view == view);
        if away && !matches!(event, InputEvent::Focus(_)) {
            return;
        }
        // A press or a key is the real input that gestures count from.
        if matches!(
            event,
            InputEvent::PointerButton { pressed: true, .. } | InputEvent::Key { pressed: true, .. }
        ) {
            if typing {
                self.guard.typed(view, Instant::now());
            } else {
                self.guard.input(view, Instant::now());
            }
        }
        if matches!(event, InputEvent::PointerMove { .. }) {
            self.guard.pointer(view, Instant::now());
        }
        self.engine.send(view, event);
    }
}

/// Two choices lived elsewhere before the file kept them: a profile that hid
/// the home page's sites, and the vault account's lock time.
fn migrated(
    mut settings: crate::prefs::Settings,
    held: &[String],
    home_hidden: bool,
    lock_minutes: impl FnOnce() -> u32,
) -> crate::prefs::Settings {
    use crate::prefs::{Choice, VaultLock};
    if !held.iter().any(|k| k == "home_sites") && home_hidden {
        settings.home_sites = false;
    }
    if !held.iter().any(|k| k == "vault_lock") {
        let minutes = lock_minutes();
        settings.vault_lock = VaultLock::ALL
            .iter()
            .copied()
            .rfind(|l| l.number() <= minutes)
            .unwrap_or(VaultLock::Min1);
    }
    settings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::{Settings, VaultLock};

    #[test]
    fn a_file_without_the_key_takes_what_lived_elsewhere() {
        let old = migrated(Settings::default(), &[], true, || 5);
        assert_eq!((old.home_sites, old.vault_lock), (false, VaultLock::Min5));
        let held = ["home_sites".to_owned(), "vault_lock".to_owned()];
        for (minutes, kept) in [(30, VaultLock::Min30), (20, VaultLock::Min15)] {
            let settings = migrated(Settings::default(), &[], false, || minutes);
            assert_eq!(settings.vault_lock, kept, "never looser than it was");
        }
        let new = migrated(Settings::default(), &held, true, || 5);
        assert_eq!(new, Settings::default());
    }

    #[test]
    fn a_choice_made_since_outlives_the_old_flag() {
        let text = crate::prefs::to_text(&Settings::default()).unwrap_or_default();
        let loaded = crate::prefs::parse(&text);
        let next = migrated(loaded.settings, &loaded.held, true, || 5);
        assert_eq!(next, Settings::default());
    }
}
