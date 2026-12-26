//! What the window decides for a page's held requests: prompts, downloads,
//! dark mode and the per-site shield. Pure state; it returns `Task`s and
//! the window does them (threat model 5.1, 5.5, 5.6).

use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

use berilo_core::{download::Class, permissions::Permissions, site};
use berilo_engine::bridge::{BridgeMessage, FormKind, FrameRef};
use berilo_engine::{
    Answer, CdpCall, DownloadId, DownloadState, EngineEvent, Request, RequestId, ViewId,
};
use url::Url;

use berilo_blocker::{cosmetic, Blocker};
use berilo_bridge::{self as bridge, Bridge, Outcome};
use berilo_dark::Dark;
use berilo_downloads::{self as downloads, Downloads, Row};
use berilo_prompts::{
    protocols::Protocols, Action, Choice, PromptId, PromptKind, Prompts, ARM_AFTER, EXPIRE_AFTER,
};

#[cfg(test)]
mod tests;

pub const PERMISSIONS_FILE: &str = "permisos.toml";
pub const PROTOCOLS_FILE: &str = "protocolos.toml";
pub const DARK_FILE: &str = "oscuro.toml";
pub const SHIELD_FILE: &str = "escudo.toml";

/// What the profile's files held, read on a worker. `None`: the file could
/// not be read, so it is left alone on disk and nothing is written to it.
#[derive(Debug, Default)]
pub struct Loaded {
    pub permissions: Option<Permissions>,
    pub protocols: Option<Protocols>,
    pub dark: Option<Dark>,
    pub shield: Option<HashSet<String>>,
}

impl Loaded {
    /// Blocks: call from a worker.
    pub fn read(dir: &Path) -> Self {
        Self {
            permissions: Permissions::load(&dir.join(PERMISSIONS_FILE)).ok(),
            protocols: Protocols::load(&dir.join(PROTOCOLS_FILE)).ok(),
            dark: Dark::load(&dir.join(DARK_FILE)).ok(),
            shield: berilo_page::shield::load(&dir.join(SHIELD_FILE)).ok(),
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
}

/// What the window does for the guard.
#[derive(Clone, Debug, PartialEq)]
pub enum Task {
    Answer(RequestId, Answer),
    OpenTab {
        view: ViewId,
        url: String,
        background: bool,
    },
    /// `xdg-open` with this one argument.
    Launch(String),
    ClearCertExceptions,
    SavePermissions(Permissions),
    SaveProtocols(Protocols),
    SaveDark {
        on: bool,
        off: HashSet<String>,
    },
    SaveShield(HashSet<String>),
    Reserve(ReserveJob),
    Finish {
        path: PathBuf,
        mime: String,
    },
    Cdp(ViewId, CdpCall),
    Open(PathBuf),
    Reveal(PathBuf),
    CancelDownload(DownloadId),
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
    pub dark_off: bool,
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
    dark: Dark,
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
    commits: HashMap<ViewId, u64>,
    shares: berilo_share::Shares,
    packages: berilo_packages::Packages,
    /// The views on screen now.
    visible: HashSet<ViewId>,
    /// Views whose top frame committed past a certificate error, as the
    /// engine reports it (the pass may come from another tab).
    cert_errors: HashSet<ViewId>,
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
            dark: Dark::new(true, HashSet::new()),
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
            shares: berilo_share::Shares::default(),
            visible: HashSet::new(),
            cert_errors: HashSet::new(),
            commits: HashMap::new(),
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
        self.prompts = Prompts::new(loaded.permissions.unwrap_or_default(), self.started)
            .with_protocols(loaded.protocols.unwrap_or_default());
        self.dark = loaded
            .dark
            .unwrap_or_else(|| Dark::new(true, HashSet::new()));
        self.shield_off = loaded.shield.unwrap_or_default();
        self.ready = true;
        self.apply_shield();
        let mut tasks = Vec::new();
        let mut urls: Vec<(ViewId, String)> =
            self.urls.iter().map(|(v, u)| (*v, u.clone())).collect();
        urls.sort_by_key(|(view, _)| *view);
        for (view, url) in urls {
            self.prompts.committed(view, &url);
            tasks.extend(self.dark_calls(&EngineEvent::Url { view, url }));
        }
        for held in std::mem::take(&mut self.held) {
            let Held::Request(view, id, request) = held;
            let actions = self.prompts.request(view, id, request, now);
            tasks.extend(self.tasks_of(actions, now));
        }
        tasks
    }

    /// The blocker the pages' requests go through.
    pub fn set_blocker(&mut self, blocker: Arc<Blocker>) {
        self.blocker = Some(blocker);
        self.apply_shield();
    }

    /// Every download asks first (true) or only a second one without input.
    pub fn set_ask_downloads(&mut self, ask: bool) {
        self.downloads.ask_always = ask;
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

    /// What an engine event asks of the window; events the guard does not
    /// follow give nothing.
    pub fn on_event(&mut self, ev: &EngineEvent, now: Instant) -> Vec<Task> {
        match ev {
            EngineEvent::Request { view, id, request } => {
                if !self.ready {
                    self.held.push(Held::Request(*view, *id, request.clone()));
                    return Vec::new();
                }
                let actions = self.prompts.request(*view, *id, request.clone(), now);
                self.tasks_of(actions, now)
            }
            EngineEvent::Url { view, url } => {
                let changed = site_of_url(url) != self.urls.get(view).and_then(|u| site_of_url(u));
                self.urls.insert(*view, url.clone());
                if let Outcome::Key { form: None, .. } = self.bridge.committed(*view) {
                    self.keys.remove(view);
                }
                *self.commits.entry(*view).or_default() += 1;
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
            EngineEvent::CertState { view, error } => {
                if *error {
                    self.cert_errors.insert(*view);
                } else {
                    self.cert_errors.remove(view);
                }
                Vec::new()
            }
            EngineEvent::Closed { view } => {
                self.cert_errors.remove(view);
                self.urls.remove(view);
                self.bridge.closed(*view);
                self.keys.remove(view);
                self.commits.remove(view);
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
                let outs = self.shares.gone(*view);
                self.share_tasks(outs)
            }
            EngineEvent::Loading { .. } => self.dark_calls(ev),
            EngineEvent::FrameReady { view, frame } => self.config(*view, frame),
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
        self.prompts.input(view, now);
        self.bridge.input(view, now);
        self.downloads.input(view);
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
                    Choice::Allow | Choice::AllowAlways => vec![Task::Reserve(ask.job)],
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
                    background,
                }),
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
        let packages = self.packages.for_frame(&frame.url);
        css.push_str(&packages.css);
        let notify = match site_of_url(&frame.url) {
            Some(site) if frame.main && self.ready => self
                .prompts
                .permissions()
                .decided(&site, berilo_core::permissions::Kind::Notifications)
                .map(|d| d == berilo_core::permissions::Decision::Allow),
            _ => None,
        };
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
    }

    fn bridge_message(
        &mut self,
        view: ViewId,
        frame: FrameRef,
        message: BridgeMessage,
        now: Instant,
    ) -> Vec<Task> {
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
            // The vault (7.6) and screen share (6.4) take these.
            Outcome::DisplayMedia { view, frame } => {
                let tab = berilo_share::Tab {
                    top_url: self.urls.get(&view).cloned().unwrap_or_default(),
                    visible: self.visible.contains(&view),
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
            Outcome::FormValues { .. } | Outcome::Nothing => Vec::new(),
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

    /// The views on screen now (a share needs its tab visible).
    pub fn set_visible(&mut self, views: &[ViewId]) {
        self.visible = views.iter().copied().collect();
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
    pub fn fill_target(
        &self,
        view: ViewId,
        devtools: bool,
    ) -> Option<berilo_vault_io::fill::Target> {
        let (_, frame) = self.keys.get(&view)?;
        Some(berilo_vault_io::fill::Target {
            frame_id: frame.id.clone(),
            frame_url: frame.url.clone(),
            top_url: self.urls.get(&view)?.clone(),
            commits: self.commits.get(&view).copied().unwrap_or(0),
            cert_exception: self.on_cert_exception(view),
            devtools,
        })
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
                // is written.
                if self.listed(&url) || self.listed(&original_url) {
                    return vec![Task::Answer(id, Answer::Deny)];
                }
                let job = ReserveJob {
                    view,
                    request: id,
                    download,
                    name: suggested_name,
                    mime,
                    total,
                };
                if self.downloads.must_ask(view) {
                    self.next_ask += 1;
                    self.asks.push_back(Ask {
                        id: self.next_ask,
                        view,
                        job,
                        created: now,
                        shown: None,
                    });
                    return Vec::new();
                }
                vec![Task::Reserve(job)]
            }
            // The system portal's chooser is not wired yet: nothing is picked.
            Request::FileChooser { .. } => vec![Task::Answer(id, Answer::Files(Vec::new()))],
            _ => vec![Task::Answer(id, Answer::Deny)],
        }
    }

    /// A file was reserved for `job` (`None`: it could not be).
    pub fn reserved(&mut self, job: ReserveJob, path: Option<PathBuf>) -> Vec<Task> {
        let Some(path) = path else {
            return vec![Task::Answer(job.request, Answer::Deny)];
        };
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
        });
        vec![Task::Answer(job.request, Answer::SaveTo(path))]
    }

    pub fn classified(&mut self, path: &Path, class: Class) {
        self.downloads.classified(path, class);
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
            dark_off: self.dark.site_off(&key),
        })
    }

    /// Turns the blocker off (or on) for the site of `view`.
    pub fn set_blocking_off(&mut self, view: ViewId, off: bool) -> Vec<Task> {
        let Some(url) = self.urls.get(&view).and_then(|u| Url::parse(u).ok()) else {
            return Vec::new();
        };
        let Some(key) = site::site_of(&url) else {
            return Vec::new();
        };
        if let Some(blocker) = &self.blocker {
            blocker.set_site_off(&url, off);
        }
        if off {
            self.shield_off.insert(key);
        } else {
            self.shield_off.remove(&key);
        }
        if self.save_shield {
            vec![Task::SaveShield(self.shield_off.clone())]
        } else {
            Vec::new()
        }
    }

    /// Turns dark mode off (or on) for the site of `view`.
    pub fn set_dark_off(&mut self, view: ViewId, off: bool) -> Vec<Task> {
        let Some(key) = self.urls.get(&view).and_then(|u| site_of_url(u)) else {
            return Vec::new();
        };
        let mut tasks: Vec<Task> = self
            .dark
            .set_site(&key, off)
            .into_iter()
            .map(|(v, call)| Task::Cdp(v, call))
            .collect();
        if self.save_dark {
            tasks.push(Task::SaveDark {
                on: self.dark.is_on(),
                off: self.dark.off_sites().clone(),
            });
        }
        tasks
    }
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
