//! What the window decides for a page's held requests: prompts, downloads,
//! dark mode and the per-site shield. Pure state; it returns `Task`s and
//! the window does them (threat model 5.1, 5.5, 5.6).

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

use berilo_core::{permissions::Permissions, site};
use berilo_engine::bridge::{
    BridgeMessage, FieldKind, FieldRect, FloatState, FormKind, FrameRef, Typed, VideoMessage,
    ViewerAct, ViewerSource, ViewerState, ZoomFind, ZoomKind,
};
use berilo_engine::{
    Answer, CdpCall, ChooserMode, DownloadId, DownloadState, EngineEvent, PermissionKind, Request,
    RequestId, ViewId,
};
use url::Url;

use berilo_blocker::{cosmetic, Blocker};
use berilo_bridge::{self as bridge, Bridge, Outcome};
use berilo_dark::{Dark, Mode, SiteDark, Sites};
use berilo_downloads::{self as downloads, Downloads, Finished, Gate, Many, Row};
use berilo_gallery::{Claim, Queue, Target};
use berilo_page::zoom::{self, Step, Zooms};
use berilo_phone::{Device, Images, Landed};
use berilo_prompts::{
    certs, protocols::Protocols, Action, Choice, PromptId, PromptKind, Prompts, Rules, SiteRow,
    ARM_AFTER, EXPIRE_AFTER,
};
use berilo_settings::{
    DangerousFiles, DarkMode, DownloadFolder, ManyDownloads, MiddleClick, Popups, Print,
    ScreenShare, Settings, VaultServer,
};
use berilo_vault_io::fill;

mod policy;
pub use policy::engine_policy;

#[cfg(test)]
mod tests;

pub const PERMISSIONS_FILE: &str = "permisos.toml";
pub const PROTOCOLS_FILE: &str = "protocolos.toml";
pub const CERTS_FILE: &str = "certificados.toml";
pub const DARK_FILE: &str = "oscuro.toml";
pub const SHIELD_FILE: &str = "escudo.toml";

/// What the profile's files held, read on a worker. `None`: the file could
/// not be read, so it is left alone on disk and nothing is written to it.
#[derive(Debug, Default)]
pub struct Loaded {
    pub permissions: Option<Permissions>,
    pub protocols: Option<Protocols>,
    /// Never fails: a file out of shape remembers nothing.
    pub certs: certs::Remembered,
    pub dark: Option<Dark>,
    pub shield: Option<HashSet<String>>,
    pub zoom: Option<Zooms>,
}

impl Loaded {
    /// Blocks: call from a worker.
    pub fn read(dir: &Path) -> Self {
        Self {
            permissions: Permissions::load(&dir.join(PERMISSIONS_FILE)).ok(),
            protocols: Protocols::load(&dir.join(PROTOCOLS_FILE)).ok(),
            certs: certs::Remembered::load(&dir.join(CERTS_FILE)),
            dark: Dark::load(&dir.join(DARK_FILE)).ok(),
            shield: berilo_page::shield::load(&dir.join(SHIELD_FILE)).ok(),
            zoom: Zooms::load(&dir.join(zoom::FILE)).ok(),
        }
    }
}

/// A download that waits for a file to be reserved on a worker.
#[derive(Clone, Debug, PartialEq)]
pub struct ReserveJob {
    pub view: ViewId,
    pub request: RequestId,
    pub download: DownloadId,
    pub name: String,
    pub mime: String,
    pub total: Option<u64>,
    /// From a listed host; see [`Row::dangerous`].
    pub dangerous: bool,
    /// The gallery's folder, under the downloads one.
    pub folder: Option<Target>,
    /// An image for the phone: written into its cache, in no panel.
    pub phone: bool,
    /// See [`Row::gesture`].
    pub gesture: bool,
}

/// What the window does for the guard.
#[derive(Clone, Debug, PartialEq)]
pub enum Task {
    Answer(RequestId, Answer),
    /// A page wants a file; the window's dialog answers the request.
    ChooseFile {
        id: RequestId,
        mode: ChooserMode,
        accept: Vec<String>,
    },
    OpenTab {
        view: ViewId,
        url: String,
        background: bool,
    },
    /// The floating window `view`'s page made may stay.
    Float(ViewId),
    /// What the video in it does, as `view`'s page tells it.
    FloatState(ViewId, FloatState),
    /// `xdg-open` with this one argument.
    Launch(String),
    ClearCertExceptions,
    SavePermissions(Permissions),
    SaveProtocols(Protocols),
    /// It names its own file: a change of settings saves every profile's.
    SaveCerts(certs::Snapshot),
    SaveDark {
        on: bool,
        sites: Sites,
    },
    SaveShield(HashSet<String>),
    /// The sites' own zooms changed: the engine takes them.
    Zooms(Zooms),
    SaveZoom(Zooms),
    Reserve(ReserveJob),
    /// Removes a file reserved for a download that is no longer wanted.
    Discard(PathBuf),
    /// The top document of `view` listed its images.
    GalleryList {
        view: ViewId,
        list: String,
    },
    Finish {
        path: PathBuf,
        mime: String,
    },
    Cdp(ViewId, CdpCall),
    Open(PathBuf),
    Reveal(PathBuf),
    CancelDownload(DownloadId),
    /// An image is whole in the cache: send it.
    PhoneSend(Landed),
    /// An image never got there.
    PhoneFailed(Device),
    /// Berilo's message to a frame's bridge script (`None`: the main frame).
    BridgeSend {
        view: ViewId,
        frame: Option<String>,
        kind: &'static str,
        payload: String,
    },
    /// Publish a page's copy to the system selection (6.3).
    Copy {
        text: String,
        html: String,
        png: Vec<u8>,
    },
    /// Read the selection for a frame that may have it (6.3), and answer it
    /// with `clipboard-answer`.
    ReadClipboard {
        view: ViewId,
        frame: String,
        images: bool,
    },
    /// A page notification for the shell, already capped and cut.
    Notify {
        title: String,
        body: String,
    },
    /// Screen share: reject, start or stop (6.4); the sheet is the guard's.
    Share(berilo_share::Out),
    /// A package's script into a frame (6.2).
    RunScript {
        view: ViewId,
        frame: String,
        package: String,
        code: String,
    },
    /// A field got the focus after real input: the window may show its own
    /// list there. Nothing goes to the page for it (7.5).
    Field {
        view: ViewId,
        frame: FrameRef,
        kind: FieldKind,
        sure: bool,
        rect: FieldRect,
        /// The frame as it was when it reported, not when the task is done:
        /// a commit in between makes it stale.
        target: fill::Target,
    },
    /// The house image viewer of the frame says it is up, asks its size or
    /// is gone; only while the viewer is on.
    Viewer {
        view: ViewId,
        frame: FrameRef,
        state: ViewerState,
    },
    /// What the frame's open viewer shows.
    ViewerSource {
        view: ViewId,
        frame: FrameRef,
        source: ViewerSource,
    },
    /// A button of the frame's viewer, just after real input.
    ViewerAct {
        view: ViewId,
        frame: FrameRef,
        act: ViewerAct,
    },
    /// The video keys of the frame ask for the person's keys, or did
    /// something to a video of a visible page.
    Video {
        view: ViewId,
        frame: FrameRef,
        message: VideoMessage,
    },
    /// The image zoom of the frame looks for a sharper picture, after the
    /// pointer moved over the view. Every address in it is the page's word.
    ZoomFind {
        view: ViewId,
        frame: FrameRef,
        search: Box<ZoomFind>,
    },
    /// The frame's last [`Task::ZoomFind`] ended with a picture of `kind`, as
    /// the page says.
    ZoomUsed {
        view: ViewId,
        frame: FrameRef,
        kind: ZoomKind,
    },
    /// The field `frame` reported lost the focus or went away.
    FieldGone {
        view: ViewId,
        frame: FrameRef,
    },
    /// The person sent a form that makes an account at `origin` (6.1), what
    /// they typed in it included. Nothing goes to the page for it.
    Signup {
        view: ViewId,
        frame: String,
        origin: String,
        user: Typed,
        password: Typed,
    },
    /// The form of that frame's last [`Task::Signup`] is gone.
    SignupGone {
        view: ViewId,
        frame: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SheetId {
    Prompt(PromptId),
    Download(u64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum SheetKind {
    Prompt(PromptKind),
    Download { name: String },
}

/// The sheet a tab shows now. `armed` is false for the first half second.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    pub id: SheetId,
    /// The top frame's site, as the address bar shows it.
    pub site: String,
    pub kind: SheetKind,
    pub armed: bool,
}

impl Sheet {
    /// A sheet that takes the page's place: the page gets no input meanwhile.
    pub fn blocks_page(&self) -> bool {
        match &self.kind {
            SheetKind::Download { .. } => true,
            SheetKind::Prompt(kind) => !matches!(
                kind,
                PromptKind::Permission { .. }
                    | PromptKind::ExternalProtocol { .. }
                    | PromptKind::PopupBlocked { .. }
                    | PromptKind::Screen
            ),
        }
    }
}

/// The shield panel's facts for the active page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShieldInfo {
    pub site: String,
    pub blocking_off: bool,
    /// The site's own dark choice; `None` follows the setting.
    pub dark: Option<SiteDark>,
    /// What the setting gives a site without a choice.
    pub dark_setting: SiteDark,
}

/// A second download from a tab without new input, waiting for a yes.
struct Ask {
    id: u64,
    view: ViewId,
    job: ReserveJob,
    created: Instant,
    shown: Option<Instant>,
}

enum Held {
    Request(ViewId, RequestId, Request),
}

pub struct Guard {
    prompts: Prompts,
    pub downloads: Downloads,
    /// The gallery download a press started, and the view it came from.
    pub gallery: Option<(ViewId, Target, Queue)>,
    /// Stopped galleries that a later press replaced, while an address they
    /// asked may still be answered: that answer is theirs to drop.
    stale: Vec<(ViewId, Queue)>,
    /// The images on their way to a phone.
    pub phone: Images,
    dark: Dark,
    dark_mode: Mode,
    /// A middle click on a link shows the tab it opens.
    show_middle_click: bool,
    image_zoom: bool,
    video_keys: bool,
    zooms: Zooms,
    /// The zoom of a site without its own, percent.
    zoom_default: u32,
    save_zoom: bool,
    warn_dangerous: bool,
    shield_off: HashSet<String>,
    blocker: Option<Arc<Blocker>>,
    ready: bool,
    save_permissions: bool,
    save_protocols: bool,
    save_dark: bool,
    save_shield: bool,
    held: Vec<Held>,
    asks: VecDeque<Ask>,
    next_ask: u64,
    urls: HashMap<ViewId, String>,
    started: Instant,
    bridge: Bridge,
    /// Views whose page reported a login form (the vault key lights), and
    /// the frame that did.
    keys: HashMap<ViewId, (FormKind, FrameRef)>,
    /// Commits per view: a vault fill needs the count it opened with.
    commits: HashMap<ViewId, Commits>,
    /// Views whose document showed a password or code field, or got a fill.
    private: HashSet<ViewId>,
    shares: berilo_share::Shares,
    /// Views whose page records now, with the camera and the microphone.
    capturing: HashMap<ViewId, (bool, bool)>,
    rules: Rules,
    /// The person's settings arrived: until then no file is judged by them.
    configured: bool,
    packages: berilo_packages::Packages,
    /// The profile runs packages.
    packages_on: bool,
    package_blocked: Vec<String>,
    /// What the blocker is told; `None` until the settings arrived.
    blocking: Option<berilo_blocker::Config>,
    /// The views on screen now.
    visible: HashSet<ViewId>,
    /// Views that are a glance: no tab of theirs could show a live indicator.
    glances: HashSet<ViewId>,
    /// Views whose top frame committed past a certificate error, as the
    /// engine reports it (the pass may come from another tab).
    cert_errors: HashSet<ViewId>,
}

/// When each document of a view was committed, in one count that only grows.
#[derive(Debug, Default)]
struct Commits {
    count: u64,
    top: u64,
    /// The subframes, by CEF's identifier.
    frames: HashMap<String, u64>,
}

/// Subframes counted one by one; past it every open target is stale.
const MAX_FRAMES: usize = 512;

impl Commits {
    fn top(&mut self) {
        self.count += 1;
        self.top = self.count;
        self.frames.clear();
    }

    fn frame(&mut self, id: &str) {
        if self.frames.len() >= MAX_FRAMES && !self.frames.contains_key(id) {
            self.top();
        }
        self.count += 1;
        self.frames.insert(id.to_owned(), self.count);
    }

    /// Changes whenever the top document or the frame's own does.
    fn of(&self, id: &str) -> u64 {
        self.frames.get(id).copied().unwrap_or(0).max(self.top)
    }
}

/// The answer to a frame's clipboard read: the JSON of what it gets, or a
/// refusal for `None`.
pub fn clipboard_answer(view: ViewId, frame: String, content: Option<String>) -> Task {
    Task::BridgeSend {
        view,
        frame: Some(frame),
        kind: "clipboard-answer",
        payload: content.unwrap_or_else(|| "null".to_owned()),
    }
}

/// The site as the address bar shows it: no scheme.
pub fn site_label(site: &str) -> String {
    site.split_once("://")
        .map_or(site, |(_, host)| host)
        .to_owned()
}

fn site_of_url(url: &str) -> Option<String> {
    Url::parse(url).ok().and_then(|u| site::site_of(&u))
}

impl Guard {
    pub fn new(now: Instant) -> Self {
        Self {
            prompts: Prompts::new(Permissions::default(), now),
            downloads: Downloads::default(),
            gallery: None,
            stale: Vec::new(),
            phone: Images::default(),
            dark: Dark::new(true, HashSet::new()),
            dark_mode: Mode::Auto,
            show_middle_click: false,
            image_zoom: true,
            video_keys: true,
            zooms: Zooms::default(),
            zoom_default: 100,
            save_zoom: false,
            warn_dangerous: false,
            shield_off: HashSet::new(),
            blocker: None,
            ready: false,
            save_permissions: false,
            save_protocols: false,
            save_dark: false,
            save_shield: false,
            held: Vec::new(),
            asks: VecDeque::new(),
            next_ask: 0,
            urls: HashMap::new(),
            started: now,
            bridge: Bridge::default(),
            keys: HashMap::new(),
            packages: berilo_packages::Packages::house().0,
            packages_on: true,
            package_blocked: Vec::new(),
            blocking: None,
            shares: berilo_share::Shares::default(),
            capturing: HashMap::new(),
            rules: Rules::default(),
            configured: false,
            visible: HashSet::new(),
            glances: HashSet::new(),
            cert_errors: HashSet::new(),
            commits: HashMap::new(),
            private: HashSet::new(),
        }
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    pub fn prompts(&self) -> &Prompts {
        &self.prompts
    }

    /// The profile's files were read: adopt them, replay what the pages did
    /// meanwhile and answer what they asked.
    pub fn loaded(&mut self, loaded: Loaded, now: Instant) -> Vec<Task> {
        self.save_permissions = loaded.permissions.is_some();
        self.save_protocols = loaded.protocols.is_some();
        self.save_dark = loaded.dark.is_some();
        self.save_shield = loaded.shield.is_some();
        self.save_zoom = loaded.zoom.is_some();
        self.zooms = loaded.zoom.unwrap_or_default();
        self.prompts = Prompts::new(loaded.permissions.unwrap_or_default(), self.started)
            .with_protocols(loaded.protocols.unwrap_or_default())
            .with_certs(loaded.certs);
        let ended = if self.configured {
            self.prompts.set_rules(self.rules)
        } else {
            Vec::new()
        };
        self.dark = loaded
            .dark
            .unwrap_or_else(|| Dark::new(true, HashSet::new()));
        self.shield_off = loaded.shield.unwrap_or_default();
        self.ready = true;
        self.apply_shield();
        let mut tasks = self.tasks_of(ended, now);
        tasks.extend(self.apply_dark());
        tasks.push(Task::Zooms(self.zooms.clone()));
        let mut urls: Vec<(ViewId, String)> =
            self.urls.iter().map(|(v, u)| (*v, u.clone())).collect();
        urls.sort_by_key(|(view, _)| *view);
        for (view, url) in urls {
            self.prompts.committed(view, &url);
            tasks.extend(self.dark_calls(&EngineEvent::Url { view, url }));
        }
        for held in std::mem::take(&mut self.held) {
            let Held::Request(view, id, request) = held;
            tasks.extend(self.request(view, id, request, now));
        }
        tasks
    }

    /// The blocker the pages' requests go through.
    pub fn set_blocker(&mut self, blocker: Arc<Blocker>) {
        blocker.set_warn_downloads(self.warn_dangerous);
        if let Some(config) = &self.blocking {
            blocker.configure(config.clone());
        }
        self.blocker = Some(blocker);
        self.apply_shield();
    }

    /// Steers the guard by the person's settings; also at a profile's load.
    pub fn apply_settings(&mut self, values: &Settings) -> Vec<Task> {
        self.downloads.ask_always = values.ask_downloads;
        self.downloads.open_pdfs = values.open_pdfs;
        self.downloads.many = match values.many_downloads {
            ManyDownloads::Ask => Many::Ask,
            ManyDownloads::Block => Many::Block,
            ManyDownloads::Allow => Many::Allow,
        };
        self.warn_dangerous = values.dangerous_files == DangerousFiles::Warn;
        self.blocking = Some(values.into());
        if let Some(blocker) = &self.blocker {
            blocker.set_warn_downloads(self.warn_dangerous);
            blocker.configure(values.into());
        }
        self.package_blocked = values.package_blocked.clone();
        // The person's vault server, as the vault's own sites (6.2).
        if values.vault_server == VaultServer::Own {
            let server = url::Url::parse(&values.vault_url).ok();
            let host = server.and_then(|u| u.host_str().map(str::to_owned));
            self.package_blocked.extend(host);
        }
        self.packages
            .set_rules(self.packages_on, &self.package_blocked);
        self.zoom_default = values.zoom.number();
        self.show_middle_click = values.middle_click == MiddleClick::Show;
        self.image_zoom = values.image_zoom;
        self.packages.set_image_zoom(values.image_zoom);
        self.video_keys = values.video_keys;
        self.packages.set_video_keys(values.video_keys);
        self.dark_mode = match values.dark {
            DarkMode::Auto => Mode::Auto,
            DarkMode::Always => Mode::Always,
            DarkMode::Dimmed => Mode::Dimmed,
            DarkMode::Off => Mode::Off,
        };
        self.rules = Rules::from(values);
        self.configured = true;
        self.shares.set_rules(
            values.screen_share == ScreenShare::Block,
            values.silence_after.refusals(),
        );
        let ended = self.prompts.set_rules(self.rules);
        let mut tasks = self.tasks_of(ended, Instant::now());
        tasks.extend(self.apply_dark());
        tasks
    }

    /// The decisions the profile keeps, for the settings page.
    pub fn site_rows(&self) -> Vec<SiteRow> {
        self.prompts.site_rows()
    }

    /// Takes back the decision `key` names, or every one for `None`.
    pub fn forget_site_row(&mut self, key: Option<&str>) -> Vec<Task> {
        let actions = match key {
            Some(key) => self.prompts.forget_row(key),
            None => self.prompts.forget_all(),
        };
        self.tasks_of(actions, Instant::now())
    }

    /// The camera and the microphone, as each view's page uses them now.
    pub fn capturing(&self) -> &HashMap<ViewId, (bool, bool)> {
        &self.capturing
    }

    fn apply_dark(&mut self) -> Vec<Task> {
        self.dark
            .set_mode(self.dark_mode)
            .into_iter()
            .map(|(v, call)| Task::Cdp(v, call))
            .collect()
    }

    /// Whether Berilo dims the page in `view`.
    pub fn dimmed(&self, view: ViewId) -> bool {
        self.dark.dimmed(view)
    }

    /// The sites with a dark choice of their own, by the name shown.
    pub fn dark_sites(&self) -> Vec<(String, SiteDark)> {
        let kept = self.dark.sites();
        let mut sites: Vec<(String, SiteDark)> = [&kept.original, &kept.dimmed, &kept.dark]
            .into_iter()
            .flatten()
            .filter_map(|site| Some((site.clone(), kept.of(site)?)))
            .collect();
        sites.sort_by_cached_key(|(site, _)| (site_label(site), site.clone()));
        // A file edited by hand may hold a site in two sets.
        sites.dedup();
        sites
    }

    /// Views that lose something if their page goes: sharing the screen,
    /// recording, with a download running or with a form not sent.
    pub fn busy_views(&self) -> HashSet<ViewId> {
        let downloading = self
            .downloads
            .rows
            .iter()
            .filter(|r| r.state == DownloadState::Running)
            .map(|r| r.view);
        let unsent = self.bridge.unsent(Instant::now());
        self.shares
            .sharing()
            .chain(self.capturing.keys().copied())
            .chain(downloading)
            .chain(unsent)
            .collect()
    }

    fn apply_shield(&self) {
        let Some(blocker) = &self.blocker else { return };
        for site in &self.shield_off {
            if let Ok(url) = Url::parse(site) {
                blocker.set_site_off(&url, true);
            }
        }
    }

    fn dark_calls(&mut self, ev: &EngineEvent) -> Vec<Task> {
        self.dark
            .on_event(ev)
            .into_iter()
            .map(|(view, call)| Task::Cdp(view, call))
            .collect()
    }

    /// A held request, decided as any tab's; a glance gets no camera,
    /// microphone or pointer lock, which only a tab can show and stop (5.3).
    fn request(
        &mut self,
        view: ViewId,
        id: RequestId,
        request: Request,
        now: Instant,
    ) -> Vec<Task> {
        let unshown = |k: &PermissionKind| *k != PermissionKind::Notifications;
        if self.glances.contains(&view)
            && matches!(&request, Request::Permission { kinds, .. } if kinds.iter().any(unshown))
        {
            return vec![Task::Answer(id, Answer::Deny)];
        }
        let actions = self.prompts.request(view, id, request, now);
        self.tasks_of(actions, now)
    }

    /// What an engine event asks of the window; events the guard does not
    /// follow give nothing.
    pub fn on_event(&mut self, ev: &EngineEvent, now: Instant) -> Vec<Task> {
        match ev {
            EngineEvent::Request { view, id, request } => {
                if !self.ready {
                    self.held.push(Held::Request(*view, *id, request.clone()));
                    return Vec::new();
                }
                self.request(*view, *id, request.clone(), now)
            }
            EngineEvent::Url { view, url } => {
                let changed = site_of_url(url) != self.urls.get(view).and_then(|u| site_of_url(u));
                self.urls.insert(*view, url.clone());
                if let Outcome::Key { form: None, .. } = self.bridge.committed(*view, url) {
                    self.keys.remove(view);
                }
                self.commits.entry(*view).or_default().top();
                let outs = self.shares.committed(*view);
                let mut tasks = self.share_tasks(outs);
                if self.ready {
                    let actions = self.prompts.committed(*view, url);
                    tasks.extend(self.tasks_of(actions, now));
                }
                if changed {
                    tasks.extend(self.end_asks(Some(*view)));
                }
                tasks.extend(self.dark_calls(ev));
                tasks
            }
            // The engine says it at each document of the top frame, and only
            // then: an address moved by `pushState` keeps the page private.
            EngineEvent::CertState { view, error } => {
                self.private.remove(view);
                if *error {
                    self.cert_errors.insert(*view);
                } else {
                    self.cert_errors.remove(view);
                }
                self.signups_left(*view, None)
            }
            EngineEvent::Capturing {
                view,
                camera,
                microphone,
            } => {
                if *camera || *microphone {
                    self.capturing.insert(*view, (*camera, *microphone));
                } else {
                    self.capturing.remove(view);
                }
                Vec::new()
            }
            EngineEvent::DownloadRefused { view, url } => {
                let replaced = self
                    .stale
                    .iter_mut()
                    .any(|(of, queue)| of == view && queue.refused(url));
                if let Some((_, _, queue)) =
                    self.gallery.as_mut().filter(|g| !replaced && g.0 == *view)
                {
                    queue.refused(url);
                }
                let failed = self.phone.refused(view.0, url);
                failed.map(Task::PhoneFailed).into_iter().collect()
            }
            EngineEvent::Closed { view } => {
                self.gallery.take_if(|g| g.0 == *view);
                self.stale.retain(|(of, _)| of != view);
                self.phone.gone(view.0);
                self.capturing.remove(view);
                self.cert_errors.remove(view);
                self.urls.remove(view);
                self.bridge.closed(*view);
                self.keys.remove(view);
                self.commits.remove(view);
                self.private.remove(view);
                let outs = self.shares.gone(*view);
                let mut tasks = self.share_tasks(outs);
                if self.ready {
                    let actions = self.prompts.closed(*view);
                    tasks.extend(self.tasks_of(actions, now));
                }
                tasks.extend(self.end_asks(Some(*view)));
                tasks.extend(self.dark_calls(ev));
                tasks
            }
            EngineEvent::Crashed { view } => {
                self.capturing.remove(view);
                let outs = self.shares.gone(*view);
                self.share_tasks(outs)
            }
            EngineEvent::Loading { .. } => self.dark_calls(ev),
            EngineEvent::FrameReady { view, frame } => {
                let mut tasks = Vec::new();
                if !frame.main {
                    self.commits.entry(*view).or_default().frame(&frame.id);
                    tasks = self.signups_left(*view, Some(&frame.id));
                }
                tasks.extend(self.config(*view, frame));
                tasks
            }
            EngineEvent::Bridge {
                view,
                frame,
                message,
            } => self.bridge_message(*view, frame.clone(), message.clone(), now),
            EngineEvent::Download {
                id,
                received,
                total,
                state,
                ..
            } => {
                if *state != DownloadState::Running {
                    self.gallery_ended(*id, matches!(state, DownloadState::Done(_)));
                    if let Some((to, landed)) = self.phone.ended(id.0) {
                        return match (state, landed) {
                            (DownloadState::Done(_), Some(image)) => vec![Task::PhoneSend(image)],
                            (_, landed) => std::iter::once(Task::PhoneFailed(to))
                                .chain(landed.map(|image| Task::Discard(image.path)))
                                .collect(),
                        };
                    }
                }
                let ended = self.downloads.update(*id, *received, *total, state.clone());
                ended
                    .map(|(path, mime)| Task::Finish { path, mime })
                    .into_iter()
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// Denies the waiting downloads of `view` (all of them for `None`).
    fn end_asks(&mut self, view: Option<ViewId>) -> Vec<Task> {
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.asks)
            .into_iter()
            .partition(|a| view.is_none_or(|v| a.view == v));
        self.asks = kept.into();
        gone.into_iter()
            .map(|a| Task::Answer(a.job.request, Answer::Deny))
            .collect()
    }

    /// Real input (a press or a key) reached `view`.
    pub fn input(&mut self, view: ViewId, now: Instant) {
        self.typed(view, now);
        self.bridge.input(view, now);
    }

    /// The same for a key that types: a field it moves the focus to opens no
    /// list.
    pub fn typed(&mut self, view: ViewId, now: Instant) {
        self.prompts.input(view, now);
        self.bridge.typed(view, now);
        self.downloads.input(view);
    }

    /// The window's own pointer moved over the page of `view`.
    pub fn pointer(&mut self, view: ViewId, now: Instant) {
        self.bridge.pointer(view, now);
    }

    /// See [`Bridge::searching`]: asked again before a late answer goes out.
    pub fn zoom_searching(&self, view: ViewId, frame: &str, token: u32) -> bool {
        self.bridge.searching(view, frame, token)
    }

    /// Whether `frame` is the top one of `view` or of the same site.
    pub fn own_frame(&self, view: ViewId, frame: &FrameRef) -> bool {
        let top = || self.urls.get(&view).and_then(|u| site_of_url(u));
        frame.main || site_of_url(&frame.url).is_some_and(|site| Some(site) == top())
    }

    /// Whether a page of `view` may take the screen now (5.3).
    pub fn fullscreen_gesture(&self, view: ViewId, now: Instant) -> bool {
        self.prompts.fullscreen_gesture(view, now)
    }

    /// Refuses what waited too long.
    pub fn expire(&mut self, now: Instant) -> Vec<Task> {
        let mut tasks = Vec::new();
        if self.ready {
            let actions = self.prompts.expire(now);
            tasks.extend(self.tasks_of(actions, now));
        }
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.asks)
            .into_iter()
            .partition(|a| now.saturating_duration_since(a.created) >= EXPIRE_AFTER);
        self.asks = kept.into();
        tasks.extend(
            gone.into_iter()
                .map(|a| Task::Answer(a.job.request, Answer::Deny)),
        );
        tasks
    }

    /// The sheet to draw on `view` now; the first call starts its arming.
    pub fn sheet(&mut self, view: ViewId, now: Instant) -> Option<Sheet> {
        let prompt = self
            .prompts
            .front(view, now)
            .map(|p| (p.id, p.site.clone(), p.kind.clone()));
        if let Some((id, site, kind)) = prompt {
            let armed = self.prompts.armed(id, now);
            return Some(Sheet {
                id: SheetId::Prompt(id),
                site: site_label(&site),
                kind: SheetKind::Prompt(kind),
                armed,
            });
        }
        let site = self
            .urls
            .get(&view)
            .and_then(|u| site_of_url(u))
            .map(|s| site_label(&s))
            .unwrap_or_default();
        let ask = self.asks.iter_mut().find(|a| a.view == view)?;
        let shown = *ask.shown.get_or_insert(now);
        Some(Sheet {
            id: SheetId::Download(ask.id),
            site,
            kind: SheetKind::Download {
                name: ask.job.name.clone(),
            },
            armed: now.saturating_duration_since(shown) >= ARM_AFTER,
        })
    }

    /// Whether `view` has a sheet waiting (a background tab's mark).
    pub fn waiting(&self, view: ViewId) -> bool {
        self.prompts.waiting(view) || self.asks.iter().any(|a| a.view == view)
    }

    /// The person answered `sheet`. Ignored before the buttons are armed.
    pub fn choose(&mut self, sheet: SheetId, choice: Choice, now: Instant) -> Vec<Task> {
        match sheet {
            SheetId::Prompt(id) => {
                let actions = self.prompts.choose(id, choice, now);
                self.tasks_of(actions, now)
            }
            SheetId::Download(n) => {
                let Some(at) = self.asks.iter().position(|a| a.id == n) else {
                    return Vec::new();
                };
                let armed = self.asks[at]
                    .shown
                    .is_some_and(|s| now.saturating_duration_since(s) >= ARM_AFTER);
                if !armed {
                    return Vec::new();
                }
                let Some(ask) = self.asks.remove(at) else {
                    return Vec::new();
                };
                match choice {
                    // The click on the sheet is the person's own input.
                    Choice::Allow | Choice::AllowAlways => vec![Task::Reserve(ReserveJob {
                        gesture: true,
                        ..ask.job
                    })],
                    _ => vec![Task::Answer(ask.job.request, Answer::Deny)],
                }
            }
        }
    }

    fn tasks_of(&mut self, actions: Vec<Action>, now: Instant) -> Vec<Task> {
        let mut tasks = Vec::new();
        for action in actions {
            match action {
                Action::Answer(id, answer) => tasks.push(Task::Answer(id, answer)),
                Action::OpenTab {
                    view,
                    url,
                    background,
                } => tasks.push(Task::OpenTab {
                    view,
                    url,
                    background: background && !self.show_middle_click,
                }),
                Action::Float { view } => tasks.push(Task::Float(view)),
                Action::Launch { url } => tasks.push(Task::Launch(url)),
                Action::ClearCertExceptions => tasks.push(Task::ClearCertExceptions),
                Action::SavePermissions => {
                    if self.save_permissions {
                        tasks.push(Task::SavePermissions(self.prompts.permissions().clone()));
                    }
                }
                Action::SaveProtocols => {
                    if self.save_protocols {
                        tasks.push(Task::SaveProtocols(self.prompts.protocols().clone()));
                    }
                }
                Action::SaveCerts => {
                    let snapshot = self.prompts.remembered_certs().snapshot();
                    tasks.extend(snapshot.map(Task::SaveCerts));
                }
                Action::Pass { view, id, request } => {
                    tasks.extend(self.pass(view, id, request, now))
                }
                Action::ShareAnswer {
                    view,
                    frame,
                    granted,
                } => {
                    let outs = self.shares.answered(view, &frame, granted);
                    tasks.extend(self.share_tasks(outs));
                }
                Action::ClipboardAnswer {
                    view,
                    frame,
                    images,
                    granted,
                } => tasks.push(if granted {
                    Task::ReadClipboard {
                        view,
                        frame,
                        images,
                    }
                } else {
                    clipboard_answer(view, frame, None)
                }),
                Action::NotifyAnswer {
                    view,
                    frame,
                    granted,
                } => tasks.push(Task::BridgeSend {
                    view,
                    frame: Some(frame),
                    kind: "notify-answer",
                    payload: bridge::notify_answer(granted),
                }),
            }
        }
        tasks
    }

    /// Berilo's `config` for a frame that just got its bridge script: the
    /// cosmetic sheet (unless the shield is off for the tab's site) and the
    /// notification permission the site holds.
    fn config(&self, view: ViewId, frame: &FrameRef) -> Vec<Task> {
        let top = self.urls.get(&view).and_then(|u| Url::parse(u).ok());
        let shield_off = match (&self.blocker, &top) {
            (Some(blocker), Some(top)) => blocker.site_off(top),
            _ => false,
        };
        let (mut css, procedural) = match self.blocker.as_ref().and_then(|b| b.lists()) {
            Some(lists) if !shield_off => cosmetic::for_page(&lists, &frame.url),
            _ => (String::new(), Vec::new()),
        };
        let packages = if top.as_ref().is_some_and(|top| self.packages.refuses(top)) {
            berilo_packages::ForFrame::default()
        } else {
            self.packages.for_frame(&frame.url)
        };
        css.push_str(&packages.css);
        let notify = (frame.main && self.ready)
            .then(|| self.prompts.notifications_held(&frame.url))
            .flatten();
        let mut tasks = vec![Task::BridgeSend {
            view,
            frame: Some(frame.id.clone()),
            kind: "config",
            payload: bridge::config(&css, &procedural, notify),
        }];
        tasks.extend(
            packages
                .scripts
                .into_iter()
                .map(|(package, code)| Task::RunScript {
                    view,
                    frame: frame.id.clone(),
                    package,
                    code,
                }),
        );
        tasks
    }

    /// The window's profile packages (house ones and the person's).
    pub fn set_packages(&mut self, packages: berilo_packages::Packages) {
        self.packages = packages;
        self.packages.set_image_zoom(self.image_zoom);
        self.packages.set_video_keys(self.video_keys);
        self.packages
            .set_rules(self.packages_on, &self.package_blocked);
    }

    /// The profile's switch for packages.
    pub fn set_packages_on(&mut self, on: bool) {
        self.packages_on = on;
        self.packages.set_rules(on, &self.package_blocked);
    }

    /// The sites of this profile's `escudo.toml`, sorted.
    pub fn blocking_off_sites(&self) -> Vec<String> {
        let mut sites: Vec<String> = self.shield_off.iter().cloned().collect();
        sites.sort();
        sites
    }

    /// The new accounts whose document `frame` (the top one for `None`) left.
    fn signups_left(&mut self, view: ViewId, frame: Option<&str>) -> Vec<Task> {
        self.bridge
            .document(view, frame)
            .into_iter()
            .filter_map(|outcome| match outcome {
                Outcome::SignupGone { view, frame } => Some(Task::SignupGone { view, frame }),
                _ => None,
            })
            .collect()
    }

    fn bridge_message(
        &mut self,
        view: ViewId,
        frame: FrameRef,
        message: BridgeMessage,
        now: Instant,
    ) -> Vec<Task> {
        if matches!(
            message,
            BridgeMessage::Form { .. }
                | BridgeMessage::Field {
                    kind: FieldKind::Login | FieldKind::Code,
                    ..
                }
        ) {
            self.private.insert(view);
        }
        // As no fill goes there (7.5).
        if matches!(message, BridgeMessage::Signup { .. }) && self.on_cert_exception(view) {
            return Vec::new();
        }
        // A frame that gets no fill must not use up the input that opens the
        // list of one that does.
        if matches!(message, BridgeMessage::Field { .. })
            && !self
                .field_target(view, &frame, false)
                .is_some_and(|target| fill::check(&target).is_ok())
        {
            return Vec::new();
        }
        // Nor does a frame that gets no search use up the pointer's motion.
        if matches!(
            message,
            BridgeMessage::ZoomFind(_) | BridgeMessage::ZoomUsed { .. }
        ) && !(self.image_zoom && self.visible.contains(&view) && self.own_frame(view, &frame))
        {
            return Vec::new();
        }
        let from = frame.clone();
        match self.bridge.message(view, frame, message, now) {
            Outcome::Key { view, form } => {
                match form {
                    Some(kind) => self.keys.insert(view, (kind, from)),
                    None => self.keys.remove(&view),
                };
                Vec::new()
            }
            Outcome::Copy {
                text, html, png, ..
            } => vec![Task::Copy { text, html, png }],
            Outcome::AskNotify { view, frame, .. } => {
                if !self.ready {
                    let payload = bridge::notify_answer(false);
                    return vec![Task::BridgeSend {
                        view,
                        frame: Some(frame),
                        kind: "notify-answer",
                        payload,
                    }];
                }
                let actions = self.prompts.ask_notifications(view, frame, now);
                self.tasks_of(actions, now)
            }
            Outcome::Notify {
                view,
                site,
                title,
                body,
            } => {
                if !self.ready || !self.prompts.notification_allowed(view, &site, now) {
                    return Vec::new();
                }
                let (title, body) =
                    berilo_prompts::notification_text(&site_label(&site), &title, &body);
                vec![Task::Notify { title, body }]
            }
            Outcome::ClipboardRead {
                view,
                frame,
                images,
            } => {
                let top = self.urls.get(&view).and_then(|u| Url::parse(u).ok());
                let may_ask = self.ready
                    && self.visible.contains(&view)
                    && top.as_ref().is_some_and(site::is_authentic)
                    && self.own_frame(view, &frame);
                if !may_ask {
                    return vec![clipboard_answer(view, frame.id, None)];
                }
                let actions = self.prompts.ask_clipboard(view, frame.id, images, now);
                self.tasks_of(actions, now)
            }
            // Screen share (6.4) takes these.
            Outcome::DisplayMedia { view, frame } => {
                let tab = berilo_share::Tab {
                    top_url: self.urls.get(&view).cloned().unwrap_or_default(),
                    // A glance shares nothing: no tab of it could say so.
                    visible: self.visible.contains(&view) && !self.glances.contains(&view),
                    input_at: self.bridge.input_at(view),
                };
                let outs = self.shares.request(view, &frame, &tab, now);
                self.share_tasks(outs)
            }
            Outcome::DisplayStop { view } => {
                let outs = self.shares.stop(view);
                self.share_tasks(outs)
            }
            Outcome::Theme { view, dark } => self
                .dark
                .set_page_theme(view, Some(dark))
                .into_iter()
                .map(|(view, call)| Task::Cdp(view, call))
                .collect(),
            // For the window's list: never a task towards the page.
            Outcome::Field {
                kind,
                sure,
                rect,
                frame,
            } => self
                .field_target(view, &frame, false)
                .map(|target| Task::Field {
                    view,
                    frame,
                    kind,
                    sure,
                    rect,
                    target,
                })
                .into_iter()
                .collect(),
            Outcome::FieldGone { frame } => vec![Task::FieldGone { view, frame }],
            // An open viewer takes keys of the whole page: not for an ad.
            Outcome::Viewer { state, frame }
                if self.image_zoom
                    && (state != ViewerState::Open || self.own_frame(view, &frame)) =>
            {
                vec![Task::Viewer { view, frame, state }]
            }
            Outcome::ViewerSource { source, frame }
                if self.image_zoom
                    && self.visible.contains(&view)
                    && self.own_frame(view, &frame) =>
            {
                vec![Task::ViewerSource {
                    view,
                    frame,
                    source,
                }]
            }
            Outcome::ViewerAct { act, frame }
                if self.image_zoom
                    && self.visible.contains(&view)
                    && self.own_frame(view, &frame) =>
            {
                vec![Task::ViewerAct { view, frame, act }]
            }
            // A script left in a page still hears that the keys are off.
            Outcome::Video { message, frame }
                if message == VideoMessage::Ask
                    || (self.video_keys && self.visible.contains(&view)) =>
            {
                vec![Task::Video {
                    view,
                    frame,
                    message,
                }]
            }
            Outcome::FloatState(state) => vec![Task::FloatState(view, state)],
            Outcome::GalleryList { list, .. } => vec![Task::GalleryList { view, list }],
            Outcome::ZoomFind { frame, search } => vec![Task::ZoomFind {
                view,
                frame,
                search,
            }],
            Outcome::ZoomUsed { frame, kind } => vec![Task::ZoomUsed { view, frame, kind }],
            Outcome::Signup {
                view,
                frame,
                origin,
                user,
                password,
            } => vec![Task::Signup {
                view,
                frame,
                origin,
                user,
                password,
            }],
            Outcome::SignupGone { view, frame } => vec![Task::SignupGone { view, frame }],
            Outcome::Viewer { .. }
            | Outcome::ViewerSource { .. }
            | Outcome::ViewerAct { .. }
            | Outcome::Video { .. }
            | Outcome::Nothing => Vec::new(),
        }
    }

    /// Share outs for the window; a sheet is opened here.
    fn share_tasks(&mut self, outs: Vec<berilo_share::Out>) -> Vec<Task> {
        use berilo_share::Out;
        let mut tasks = Vec::new();
        for out in outs {
            match out {
                Out::Ask { view, frame, .. } => {
                    let actions = self.prompts.ask_screen(view, frame, Instant::now());
                    tasks.extend(self.tasks_of(actions, Instant::now()));
                }
                out => tasks.push(Task::Share(out)),
            }
        }
        tasks
    }

    /// The person asked Berilo itself to float the video of `view`.
    pub fn float_asked(&mut self, view: ViewId, now: Instant) {
        self.prompts.float_asked(view, now);
    }

    /// Nothing comes of [`Self::float_asked`].
    pub fn float_unasked(&mut self, view: ViewId) {
        self.prompts.float_unasked(view);
    }

    /// Whether the settings let a page open a window at all.
    pub fn popups_allowed(&self) -> bool {
        self.rules.popups != Popups::Block
    }

    /// The views on screen now (a share needs its tab visible).
    pub fn set_visible(&mut self, views: &[ViewId]) {
        self.visible = views.iter().copied().collect();
    }

    /// The views that are a glance now.
    pub fn set_glances(&mut self, views: impl IntoIterator<Item = ViewId>) {
        self.glances = views.into_iter().collect();
    }

    /// The portal answered for the view's share.
    pub fn share_started(&mut self, view: ViewId, ok: bool) -> Vec<Task> {
        let outs = self.shares.started(view, ok);
        self.share_tasks(outs)
    }

    /// The indicator was clicked or the capture ended on its own.
    pub fn share_stop(&mut self, view: ViewId) -> Vec<Task> {
        let outs = self.shares.stop(view);
        self.share_tasks(outs)
    }

    /// The session locked or Berilo exits: every share ends.
    pub fn share_stop_all(&mut self) -> Vec<Task> {
        let outs = self.shares.stop_all();
        self.share_tasks(outs)
    }

    /// The frame receiving the view's share.
    pub fn share_frame(&self, view: ViewId) -> Option<&str> {
        self.shares.live(view)
    }

    /// Views sharing now.
    pub fn sharing(&self) -> HashSet<ViewId> {
        self.shares.sharing().collect()
    }

    /// Whether the view's page shows a login form (the key in the bar).
    pub fn login_form(&self, view: ViewId) -> bool {
        self.keys.contains_key(&view)
    }

    /// The frame a vault fill would go to, as CEF reported it, with what the
    /// fill checks need (threat model 7.5).
    pub fn fill_target(&self, view: ViewId, devtools: bool) -> Option<fill::Target> {
        let (_, frame) = self.keys.get(&view)?;
        self.field_target(view, frame, devtools)
    }

    /// The same for the frame that reported a focused field. Asked again with
    /// that frame, its commit count tells whether its document is still there.
    pub fn field_target(
        &self,
        view: ViewId,
        frame: &FrameRef,
        devtools: bool,
    ) -> Option<fill::Target> {
        Some(fill::Target {
            frame_id: frame.id.clone(),
            frame_url: frame.url.clone(),
            top_url: self.urls.get(&view)?.clone(),
            commits: self.commits.get(&view).map_or(0, |c| c.of(&frame.id)),
            cert_exception: self.on_cert_exception(view),
            devtools,
        })
    }

    /// Whether no picture of the page may be kept: since the top document's
    /// commit it had a password or code field, got a fill or is on a
    /// certificate exception.
    pub fn private_page(&self, view: ViewId) -> bool {
        self.private.contains(&view) || self.on_cert_exception(view)
    }

    /// Berilo sent the page of `view` something from the vault.
    pub fn filled(&mut self, view: ViewId) {
        self.private.insert(view);
    }

    /// The tab must not sleep: unsaved input in its page.
    pub fn keeps_awake(&self, view: ViewId, now: Instant) -> bool {
        self.bridge.keeps_awake(view, now)
    }

    fn listed(&self, url: &str) -> bool {
        let Some(lists) = self.blocker.as_ref().and_then(|b| b.lists()) else {
            return false;
        };
        Url::parse(url).is_ok_and(|u| lists.is_phishing(&u))
    }

    fn pass(&mut self, view: ViewId, id: RequestId, request: Request, now: Instant) -> Vec<Task> {
        match request {
            Request::Download {
                id: download,
                url,
                original_url,
                suggested_name,
                mime,
                total,
            } => {
                // A listed host anywhere on the chain stops it before a byte
                // is written, unless the person chose a warning.
                let dangerous = self.listed(&url) || self.listed(&original_url);
                self.stale.retain(|(_, queue)| queue.awaits(now));
                let replaced = self.stale.iter_mut().any(|(of, queue)| {
                    *of == view
                        && queue.claim(download.0, &url, &original_url, &suggested_name, &mime)
                            == Claim::Drop
                });
                if replaced {
                    return vec![Task::Answer(id, Answer::Deny)];
                }
                let (claim, to) = self.phone.claim(
                    view.0,
                    download.0,
                    &url,
                    &original_url,
                    &suggested_name,
                    &mime,
                );
                match claim {
                    // No warning was chosen for this file: a listed host
                    // never reaches the phone.
                    Claim::Take(name) if !dangerous => {
                        return vec![Task::Reserve(ReserveJob {
                            view,
                            request: id,
                            download,
                            name,
                            mime,
                            total,
                            dangerous,
                            folder: None,
                            phone: true,
                            gesture: false,
                        })];
                    }
                    Claim::Take(_) | Claim::Drop => {
                        let ended = self.phone.ended(download.0).map(|(to, _)| to);
                        let failed = to.or(ended).map(Task::PhoneFailed);
                        return std::iter::once(Task::Answer(id, Answer::Deny))
                            .chain(failed)
                            .collect();
                    }
                    Claim::Other => {}
                }
                let (folder, claim) = match self.gallery.as_mut().filter(|g| g.0 == view) {
                    Some((_, folder, queue)) => (
                        Some(folder.clone()),
                        queue.claim(download.0, &url, &original_url, &suggested_name, &mime),
                    ),
                    None => (None, Claim::Other),
                };
                if dangerous && !self.warn_dangerous {
                    self.gallery_ended(download, false);
                    return vec![Task::Answer(id, Answer::Deny)];
                }
                // The gallery's one press covers all of it: no second question.
                match claim {
                    Claim::Take(name) => {
                        return vec![Task::Reserve(ReserveJob {
                            view,
                            request: id,
                            download,
                            name,
                            mime,
                            total,
                            dangerous,
                            gesture: false,
                            folder,
                            phone: false,
                        })];
                    }
                    Claim::Drop => return vec![Task::Answer(id, Answer::Deny)],
                    Claim::Other => {}
                }
                let gate = self.downloads.gate(view);
                let job = ReserveJob {
                    view,
                    request: id,
                    download,
                    name: suggested_name,
                    mime,
                    total,
                    dangerous,
                    gesture: gate == Gate::Go { gesture: true },
                    folder: None,
                    phone: false,
                };
                match gate {
                    Gate::Go { .. } => vec![Task::Reserve(job)],
                    Gate::Refuse => vec![Task::Answer(id, Answer::Deny)],
                    Gate::Ask => {
                        self.next_ask += 1;
                        self.asks.push_back(Ask {
                            id: self.next_ask,
                            view,
                            job,
                            created: now,
                            shown: None,
                        });
                        Vec::new()
                    }
                }
            }
            Request::FileChooser { mode, accept, .. } => {
                vec![Task::ChooseFile { id, mode, accept }]
            }
            _ => vec![Task::Answer(id, Answer::Deny)],
        }
    }

    /// A file was reserved for `job` (`None`: it could not be).
    pub fn reserved(&mut self, job: ReserveJob, path: Option<PathBuf>) -> Vec<Task> {
        let Some(path) = path else {
            self.gallery_ended(job.download, false);
            let failed = self.phone.ended(job.download.0);
            return std::iter::once(Task::Answer(job.request, Answer::Deny))
                .chain(failed.map(|(to, _)| Task::PhoneFailed(to)))
                .collect();
        };
        if job.phone {
            return if self.phone.reserved(job.download.0, &path) {
                vec![Task::Answer(job.request, Answer::SaveTo(path))]
            } else {
                vec![Task::Answer(job.request, Answer::Deny), Task::Discard(path)]
            };
        }
        // The gallery was stopped while its file was being reserved.
        let wanted = |g: &(ViewId, Target, Queue)| g.0 == job.view && g.2.holds(job.download.0);
        if job.folder.is_some() && !self.gallery.as_ref().is_some_and(wanted) {
            return vec![Task::Answer(job.request, Answer::Deny), Task::Discard(path)];
        }
        self.downloads.start(Row {
            id: job.download,
            view: job.view,
            name: path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&job.name)
                .to_owned(),
            path: path.clone(),
            mime: job.mime,
            received: 0,
            total: job.total,
            state: DownloadState::Running,
            class: None,
            dangerous: job.dangerous,
            gesture: job.gesture,
        });
        vec![Task::Answer(job.request, Answer::SaveTo(path))]
    }

    /// A press starts `next` in place of a gallery that is over or stopped.
    pub fn start_gallery(&mut self, next: (ViewId, Target, Queue), now: Instant) {
        if let Some((view, _, queue)) = self.gallery.replace(next) {
            if queue.awaits(now) {
                self.stale.push((view, queue));
            }
        }
    }

    /// The gallery addresses to download now, and from which view. A listed
    /// host counts as failed unless the person chose a warning.
    pub fn gallery_due(&mut self, now: Instant) -> Option<(ViewId, Vec<String>)> {
        let (view, _, queue) = self.gallery.as_mut()?;
        let view = *view;
        let mut due = queue.due(now);
        if !self.warn_dangerous {
            let listed: Vec<String> = due.iter().filter(|u| self.listed(u)).cloned().collect();
            if let Some((_, _, queue)) = self.gallery.as_mut() {
                for url in &listed {
                    queue.refused(url);
                }
            }
            due.retain(|u| !listed.contains(u));
        }
        Some((view, due))
    }

    fn gallery_ended(&mut self, download: DownloadId, whole: bool) {
        if let Some((_, _, queue)) = self.gallery.as_mut() {
            queue.ended(download.0, whole);
        }
    }

    pub fn classified(&mut self, path: &Path, finished: Finished) -> Vec<Task> {
        if self.downloads.classified(path, finished) {
            vec![Task::Open(path.to_path_buf())]
        } else {
            Vec::new()
        }
    }

    /// Ctrl with plus, minus, zero or the wheel over `view`: its site's zoom
    /// moves and is kept.
    pub fn zoom(&mut self, view: ViewId, step: Step) -> Vec<Task> {
        let site = self
            .urls
            .get(&view)
            .and_then(|u| Url::parse(u).ok())
            .and_then(|u| site::domain_of(&u));
        let moved = site.is_some_and(|site| self.zooms.step(&site, self.zoom_default, step));
        if !moved {
            return Vec::new();
        }
        let mut tasks = vec![Task::Zooms(self.zooms.clone())];
        if self.save_zoom {
            tasks.push(Task::SaveZoom(self.zooms.clone()));
        }
        tasks
    }

    /// A row's button; only what the row offers is done.
    pub fn download_action(&mut self, id: DownloadId, action: downloads::Action) -> Vec<Task> {
        let Some(row) = self.downloads.rows.iter().find(|r| r.id == id) else {
            return Vec::new();
        };
        if !row.actions().contains(&action) {
            return Vec::new();
        }
        let path = row.path.clone();
        match action {
            downloads::Action::Open => vec![Task::Open(path)],
            downloads::Action::ShowInFolder => vec![Task::Reveal(path)],
            downloads::Action::Cancel => vec![Task::CancelDownload(id)],
        }
    }

    /// Drops the rows that are over.
    pub fn clear_finished(&mut self) {
        self.downloads
            .rows
            .retain(|r| r.state == DownloadState::Running);
    }

    /// Progress of what is downloading: `None` when nothing is.
    pub fn ring(&self) -> Option<f32> {
        let running: Vec<&Row> = self
            .downloads
            .rows
            .iter()
            .filter(|r| r.state == DownloadState::Running)
            .collect();
        if running.is_empty() {
            return None;
        }
        let total: u64 = running.iter().filter_map(|r| r.total).sum();
        let got: u64 = running
            .iter()
            .filter(|r| r.total.is_some())
            .map(|r| r.received)
            .sum();
        Some(if total == 0 {
            0.0
        } else {
            (got as f64 / total as f64).clamp(0.0, 1.0) as f32
        })
    }

    /// Whether `view` is on a certificate exception (the bar stays red).
    pub fn on_cert_exception(&self, view: ViewId) -> bool {
        self.prompts.on_cert_exception(view) || self.cert_errors.contains(&view)
    }

    pub fn shield_info(&self, view: ViewId) -> Option<ShieldInfo> {
        let key = site_of_url(self.urls.get(&view)?)?;
        Some(ShieldInfo {
            site: site_label(&key),
            blocking_off: self.shield_off.contains(&key),
            dark: self.dark.sites().of(&key),
            dark_setting: self.dark.by_setting(),
        })
    }

    /// Turns the blocker off (or on) for the site of `view`.
    pub fn set_blocking_off(&mut self, view: ViewId, off: bool) -> Vec<Task> {
        let Some(url) = self.urls.get(&view).cloned() else {
            return Vec::new();
        };
        self.set_blocking_site(&url, off)
    }

    /// The same for the site of `address`: a page or a site key, or a bare
    /// host, which stands for its `https:` and its `http:` site.
    pub fn set_blocking_site(&mut self, address: &str, off: bool) -> Vec<Task> {
        let urls = if address.contains("://") {
            vec![address.to_owned()]
        } else {
            ["https", "http"]
                .map(|scheme| format!("{scheme}://{address}"))
                .to_vec()
        };
        let mut any = false;
        for url in urls.iter().filter_map(|url| Url::parse(url).ok()) {
            let Some(key) = site::site_of(&url) else {
                continue;
            };
            any = true;
            if let Some(blocker) = &self.blocker {
                blocker.set_site_off(&url, off);
            }
            if off {
                self.shield_off.insert(key);
            } else {
                self.shield_off.remove(&key);
            }
        }
        if !any {
            return Vec::new();
        }
        if self.save_shield {
            vec![Task::SaveShield(self.shield_off.clone())]
        } else {
            Vec::new()
        }
    }

    /// Keeps `choice` for the site of `view`; `None` leaves it to the setting.
    pub fn set_dark(&mut self, view: ViewId, choice: Option<SiteDark>) -> Vec<Task> {
        let Some(key) = self.urls.get(&view).and_then(|u| site_of_url(u)) else {
            return Vec::new();
        };
        self.set_dark_site(&key, choice)
    }

    /// The same for the site `key`; `None` leaves it to the setting.
    pub fn set_dark_site(&mut self, key: &str, choice: Option<SiteDark>) -> Vec<Task> {
        let mut tasks: Vec<Task> = self
            .dark
            .set_site(key, choice)
            .into_iter()
            .map(|(v, call)| Task::Cdp(v, call))
            .collect();
        if self.save_dark {
            tasks.push(Task::SaveDark {
                on: self.dark.is_on(),
                sites: self.dark.sites().clone(),
            });
        }
        tasks
    }
}

/// The folder `values` puts the files of the profile `profile` in.
pub fn download_folder(values: &Settings, profile: &str) -> downloads::Folder {
    downloads::Folder {
        chosen: (values.download_folder == DownloadFolder::Other)
            .then(|| PathBuf::from(&values.download_dir)),
        per_profile: values.folder_per_profile.then(|| profile.to_owned()),
    }
}

/// Where a printed page is saved; `None` opens it in the viewer.
pub fn print_folder(values: &Settings, profile: &str) -> Option<downloads::Folder> {
    (values.print == Print::Save).then(|| download_folder(values, profile))
}

/// Where downloads go: `$XDG_DOWNLOAD_DIR`, else `~/Descargas`, else
/// `~/Downloads` when only that exists. A hidden folder, one inside Berilo's
/// data or one that runs programs is refused (threat model 5.6).
pub fn download_dir(
    xdg: Option<&str>,
    home: &Path,
    data: &Path,
    exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let fixed = xdg.map(PathBuf::from).filter(|dir| {
        let relative = dir.strip_prefix(home).unwrap_or(dir);
        dir.is_absolute()
            && !relative
                .components()
                .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
            && !dir.starts_with(data)
            && !dir.starts_with(home.join(".local/share/applications"))
            && !dir.starts_with(home.join(".local/bin"))
    });
    if let Some(dir) = fixed {
        return dir;
    }
    let spanish = home.join("Descargas");
    let english = home.join("Downloads");
    if !exists(&spanish) && exists(&english) {
        english
    } else {
        spanish
    }
}
