//! What Berilo answers to the engine's held requests (threat model 5.1-5.6):
//! stored decisions, gesture rules, silent refusals and the prompts the
//! person sees. Pure state; the window draws `front` and applies `Action`s.

use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

use berilo_core::{
    permissions::{Ask, Decision, Kind, Permissions, Visit},
    site::{self, CertExceptions},
};
use berilo_engine::{Answer, CertError, DialogKind, PermissionKind, Request, RequestId, ViewId};
use url::Url;

pub mod protocols;
use protocols::Protocols;

/// Buttons ignore input this long after the prompt shows (5.1).
pub const ARM_AFTER: Duration = Duration::from_millis(500);
/// An unanswered prompt is refused after this (5.1).
pub const EXPIRE_AFTER: Duration = Duration::from_secs(60);
/// Page text in a prompt is cut here (5.1).
pub const MAX_PAGE_TEXT: usize = 1000;
pub const MAX_REALM: usize = 100;
/// External protocol URLs longer than this are never passed on (5.6).
pub const MAX_EXTERNAL_URL: usize = 2048;
pub const NOTIFICATIONS_PER_MINUTE: usize = 10;
pub const NOTIFICATION_TITLE: usize = 100;
pub const NOTIFICATION_BODY: usize = 300;
/// Prompts one view may hold waiting; a page asking past this cap is
/// refused at once instead of queueing without end.
pub const MAX_OPEN_PER_VIEW: usize = 8;

/// Schemes never offered to another app (5.6).
const FORBIDDEN_SCHEMES: &[&str] = &[
    "file",
    "javascript",
    "data",
    "vbscript",
    "ssh",
    "sftp",
    "smb",
    "nfs",
    "dav",
    "davs",
    "afp",
    "admin",
    "trash",
    "computer",
    "recent",
    "network",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PromptId(pub u64);

/// What the person is asked; every string from the page is already cut.
#[derive(Clone, Debug, PartialEq)]
pub enum PromptKind {
    /// Sheet 5A, anchored to the address bar.
    Permission {
        kinds: Vec<Kind>,
    },
    /// Interstitial over the page. `may_continue`: the error is passable and
    /// the host local (D3); "Continue" sits behind "Details" only then.
    Certificate {
        url: String,
        error: CertError,
        may_continue: bool,
    },
    Dialog {
        kind: DialogKind,
        message: String,
        default: String,
    },
    BeforeUnload {
        reload: bool,
    },
    Auth {
        host: String,
        realm: String,
        proxy: bool,
    },
    ExternalProtocol {
        scheme: String,
        url: String,
    },
    /// Interstitial; "Continue" behind "Details".
    Phishing {
        url: String,
    },
    /// A quiet indicator: a popup without input was blocked.
    PopupBlocked {
        url: String,
    },
    /// Sheet 5A for a screen share: asked every time, no "always" (6.4).
    Screen,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prompt {
    pub id: PromptId,
    pub view: ViewId,
    /// The top frame's site in the address bar's form.
    pub site: String,
    pub kind: PromptKind,
    request: Option<RequestId>,
    /// A certificate prompt's leaf SHA-256, the exception's key.
    fingerprint: Option<[u8; 32]>,
    /// The frame a bridge notification request came from.
    frame: Option<String>,
    created: Instant,
    shown: Option<Instant>,
}

/// The person's answer to a prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    Allow,
    /// Allow and remember for the site.
    AllowAlways,
    Deny,
    /// Deny and remember for the site.
    DenyAlways,
    Text(String),
    Credentials {
        user: String,
        password: String,
    },
}

/// What the window does next.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Answer(RequestId, Answer),
    /// Open `url` in a new tab of the view's profile and space, behind the
    /// one in front when `background`.
    OpenTab {
        view: ViewId,
        url: String,
        background: bool,
    },
    /// Hand the URL to `xdg-open` as one argument.
    Launch {
        url: String,
    },
    /// The engine's memory of certificate exceptions must go too.
    ClearCertExceptions,
    /// `permisos.toml` changed; save it (off the UI thread).
    SavePermissions,
    /// `protocolos.toml` changed; save it (off the UI thread).
    SaveProtocols,
    /// The answer to a page's `Notification.requestPermission`, through the
    /// bridge to the frame that asked.
    NotifyAnswer {
        view: ViewId,
        frame: String,
        granted: bool,
    },
    /// The screen-share sheet's answer for the frame that asked.
    ShareAnswer {
        view: ViewId,
        frame: String,
        granted: bool,
    },
    /// Not for this module: the downloads and file chooser paths take it.
    Pass {
        view: ViewId,
        id: RequestId,
        request: Request,
    },
}

#[derive(Default)]
struct ViewPolicy {
    url: Option<Url>,
    visit: Visit,
    /// A "once" notification grant: good until the next commit.
    notify_once: bool,
}

/// What a queued prompt carries besides its kind.
#[derive(Default)]
struct Extra {
    fingerprint: Option<[u8; 32]>,
    frame: Option<String>,
    /// The site named, when it is not the top frame's (a cross-site
    /// frame's alert).
    site: Option<String>,
}

/// Kinds a view holds one of at a time; a second is refused while the
/// first waits.
fn one_at_a_time(a: &PromptKind, b: &PromptKind) -> bool {
    match (a, b) {
        (PromptKind::Permission { kinds: x }, PromptKind::Permission { kinds: y }) => x == y,
        (PromptKind::BeforeUnload { .. }, PromptKind::BeforeUnload { .. })
        | (PromptKind::PopupBlocked { .. }, PromptKind::PopupBlocked { .. })
        | (PromptKind::ExternalProtocol { .. }, PromptKind::ExternalProtocol { .. })
        | (PromptKind::Screen, PromptKind::Screen) => true,
        _ => false,
    }
}

pub struct Prompts {
    stored: Permissions,
    protocols: Protocols,
    certs: CertExceptions,
    views: HashMap<ViewId, ViewPolicy>,
    open: VecDeque<Prompt>,
    notified: HashMap<String, VecDeque<Instant>>,
    next: u64,
    started: Instant,
}

fn cut(text: &str, max: usize) -> String {
    text.chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(max)
        .collect()
}

fn kind_of(kind: PermissionKind) -> Kind {
    match kind {
        PermissionKind::Camera => Kind::Camera,
        PermissionKind::Microphone => Kind::Microphone,
        PermissionKind::Notifications => Kind::Notifications,
        PermissionKind::PointerLock => Kind::PointerLock,
    }
}

fn site_of_str(url: &str) -> Option<String> {
    Url::parse(url).ok().and_then(|u| site::site_of(&u))
}

impl Prompts {
    pub fn new(stored: Permissions, now: Instant) -> Self {
        Self {
            stored,
            protocols: Protocols::default(),
            certs: CertExceptions::default(),
            views: HashMap::new(),
            open: VecDeque::new(),
            notified: HashMap::new(),
            next: 0,
            started: now,
        }
    }

    /// The external-protocol answers read from `protocolos.toml`.
    pub fn with_protocols(mut self, protocols: Protocols) -> Self {
        self.protocols = protocols;
        self
    }

    pub fn permissions(&self) -> &Permissions {
        &self.stored
    }

    pub fn protocols(&self) -> &Protocols {
        &self.protocols
    }

    pub fn forget_site(&mut self, site: &str) -> Vec<Action> {
        self.stored.forget(site);
        self.protocols.forget(site);
        vec![Action::SavePermissions, Action::SaveProtocols]
    }

    fn ms(&self, now: Instant) -> u64 {
        u64::try_from(now.saturating_duration_since(self.started).as_millis()).unwrap_or(u64::MAX)
    }

    fn site(&self, view: ViewId) -> String {
        self.views
            .get(&view)
            .and_then(|v| v.url.as_ref())
            .and_then(site::site_of)
            .unwrap_or_default()
    }

    /// Real input reached the view (a press or a key).
    pub fn input(&mut self, view: ViewId, now: Instant) {
        let ms = self.ms(now);
        self.views.entry(view).or_default().visit.input(ms);
    }

    /// Whether a tab is on a certificate exception (the vault refuses to
    /// fill and the bar stays red).
    pub fn on_cert_exception(&self, view: ViewId) -> bool {
        self.certs.active(view.0)
    }

    /// The top frame committed `url`: a new site starts a new visit, open
    /// prompts of the old page end as refusals, a left host ends its
    /// certificate exception.
    pub fn committed(&mut self, view: ViewId, url: &str) -> Vec<Action> {
        let Ok(url) = Url::parse(url) else {
            return Vec::new();
        };
        let mut actions = Vec::new();
        if self.certs.committed(view.0, &url) {
            actions.push(Action::ClearCertExceptions);
        }
        let policy = self.views.entry(view).or_default();
        let new_site = policy.url.as_ref().and_then(site::site_of) != site::site_of(&url);
        policy.notify_once = false;
        if new_site {
            policy.visit = Visit::default();
        }
        policy.url = Some(url);
        if new_site {
            actions.extend(self.end_view(view));
        }
        actions
    }

    pub fn closed(&mut self, view: ViewId) -> Vec<Action> {
        let mut actions = self.end_view(view);
        if self.certs.closed(view.0) {
            actions.push(Action::ClearCertExceptions);
        }
        self.views.remove(&view);
        actions
    }

    fn end_view(&mut self, view: ViewId) -> Vec<Action> {
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.open)
            .into_iter()
            .partition(|p| p.view == view);
        self.open = kept.into();
        gone.into_iter()
            .filter_map(|p| p.request.map(|id| Action::Answer(id, Answer::Deny)))
            .collect()
    }

    /// Prompts past `EXPIRE_AFTER` end as refusals.
    pub fn expire(&mut self, now: Instant) -> Vec<Action> {
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.open)
            .into_iter()
            .partition(|p| now.saturating_duration_since(p.created) >= EXPIRE_AFTER);
        self.open = kept.into();
        let mut actions = Vec::new();
        for prompt in gone {
            actions.extend(self.refuse(&prompt));
        }
        actions
    }

    /// The prompt to draw on `view` now; the first call arms its buttons
    /// `ARM_AFTER` later.
    pub fn front(&mut self, view: ViewId, now: Instant) -> Option<&Prompt> {
        let prompt = self.open.iter_mut().find(|p| p.view == view)?;
        prompt.shown.get_or_insert(now);
        Some(prompt)
    }

    /// Whether `view` has a prompt waiting (a background tab's mark).
    pub fn waiting(&self, view: ViewId) -> bool {
        self.open.iter().any(|p| p.view == view)
    }

    /// Whether a prompt's buttons take input now.
    pub fn armed(&self, id: PromptId, now: Instant) -> bool {
        self.open
            .iter()
            .find(|p| p.id == id)
            .and_then(|p| p.shown)
            .is_some_and(|at| now.saturating_duration_since(at) >= ARM_AFTER)
    }

    fn push(
        &mut self,
        view: ViewId,
        request: Option<RequestId>,
        kind: PromptKind,
        now: Instant,
    ) -> Vec<Action> {
        self.push_with(view, request, kind, Extra::default(), now)
    }

    /// Queues a prompt. One past [`MAX_OPEN_PER_VIEW`], or a second of a
    /// kind the view already waits on, is answered as refused instead.
    fn push_with(
        &mut self,
        view: ViewId,
        request: Option<RequestId>,
        kind: PromptKind,
        extra: Extra,
        now: Instant,
    ) -> Vec<Action> {
        self.next += 1;
        let prompt = Prompt {
            id: PromptId(self.next),
            view,
            site: extra.site.unwrap_or_else(|| self.site(view)),
            kind,
            request,
            fingerprint: extra.fingerprint,
            frame: extra.frame,
            created: now,
            shown: None,
        };
        let mut queued = self.open.iter().filter(|p| p.view == view);
        let full = queued.clone().count() >= MAX_OPEN_PER_VIEW;
        if full || queued.any(|p| one_at_a_time(&p.kind, &prompt.kind)) {
            return Self::refusal(&prompt);
        }
        self.open.push_back(prompt);
        Vec::new()
    }

    /// An engine request: answered now, shown as a prompt, or passed on.
    pub fn request(
        &mut self,
        view: ViewId,
        id: RequestId,
        request: Request,
        now: Instant,
    ) -> Vec<Action> {
        let ms = self.ms(now);
        let deny = vec![Action::Answer(id, Answer::Deny)];
        let site = self.site(view);
        match request {
            Request::Permission { origin, kinds } => {
                // Decisions are keyed by the top frame's site; an iframe
                // asking for another site gets nothing.
                if site_of_str(&origin).is_some_and(|o| o != site) || site.is_empty() {
                    return deny;
                }
                let kinds: Vec<Kind> = kinds.into_iter().map(kind_of).collect();
                if kinds.contains(&Kind::PointerLock) {
                    let policy = self.views.entry(view).or_default();
                    let ok = kinds.len() == 1 && policy.visit.fullscreen_gesture(ms);
                    return vec![Action::Answer(
                        id,
                        if ok { Answer::Allow } else { Answer::Deny },
                    )];
                }
                let visit = &self.views.entry(view).or_default().visit;
                let answers: Vec<Ask> = kinds
                    .iter()
                    .map(|k| visit.ask(&self.stored, &site, *k))
                    .collect();
                if answers.contains(&Ask::Answer(Decision::Deny)) {
                    return deny;
                }
                if answers.iter().all(|a| *a == Ask::Answer(Decision::Allow)) {
                    return vec![Action::Answer(id, Answer::Allow)];
                }
                self.push(view, Some(id), PromptKind::Permission { kinds }, now)
            }
            Request::Certificate {
                url,
                error,
                fingerprint,
            } => {
                let parsed = Url::parse(&url).ok();
                if let (Some(u), Some(fp)) = (&parsed, fingerprint) {
                    if self.certs.allows(view.0, u, fp) && !matches!(error, CertError::Final(_)) {
                        return vec![Action::Answer(id, Answer::Allow)];
                    }
                }
                let local = parsed
                    .as_ref()
                    .and_then(|u| u.host().map(|h| site::is_local_host(&h)))
                    .unwrap_or(false);
                let may_continue =
                    local && fingerprint.is_some() && !matches!(error, CertError::Final(_));
                let kind = PromptKind::Certificate {
                    url,
                    error,
                    may_continue,
                };
                let extra = Extra {
                    fingerprint,
                    ..Extra::default()
                };
                self.push_with(view, Some(id), kind, extra, now)
            }
            Request::Dialog {
                origin,
                kind,
                message,
                default,
            } => {
                let frame_site = site_of_str(&origin).filter(|o| *o != site);
                if frame_site.is_some() && kind != DialogKind::Alert {
                    // A cross-site frame's confirm or prompt is refused.
                    return deny;
                }
                if !self.views.entry(view).or_default().visit.dialog_allowed() {
                    return deny;
                }
                let kind = PromptKind::Dialog {
                    kind,
                    message: cut(&message, MAX_PAGE_TEXT),
                    default: cut(&default, MAX_PAGE_TEXT),
                };
                // A cross-site frame's alert names that frame's site, never
                // the top one's.
                let extra = Extra {
                    site: frame_site,
                    ..Extra::default()
                };
                self.push_with(view, Some(id), kind, extra, now)
            }
            Request::BeforeUnload { reload } => {
                self.push(view, Some(id), PromptKind::BeforeUnload { reload }, now)
            }
            Request::Auth {
                origin,
                host,
                realm,
                proxy,
            } => {
                if !proxy && site_of_str(&origin).is_some_and(|o| o != site) {
                    return deny;
                }
                let kind = PromptKind::Auth {
                    host: cut(&host, MAX_PAGE_TEXT),
                    realm: cut(&realm, MAX_REALM),
                    proxy,
                };
                self.push(view, Some(id), kind, now)
            }
            Request::ExternalProtocol { url, scheme } => {
                let mut actions = deny;
                let Some(target) =
                    external_target(&url).filter(|t| t.split(':').next() == Some(scheme.as_str()))
                else {
                    return actions;
                };
                let policy = self.views.entry(view).or_default();
                if !policy.visit.take_popup_gesture(ms) {
                    return actions;
                }
                // Remembered per scheme: "always" for `mailto:` says nothing
                // of `magnet:`. The old per-site `external_protocol` entry of
                // `permisos.toml` is never read.
                match self.protocols.decided(&site, &scheme) {
                    Some(Decision::Allow) => actions.push(Action::Launch { url: target }),
                    Some(Decision::Deny) => {}
                    None => {
                        let kind = PromptKind::ExternalProtocol {
                            scheme,
                            url: target,
                        };
                        actions.extend(self.push(view, None, kind, now));
                    }
                }
                actions
            }
            Request::NewWindow {
                url,
                gesture,
                background,
            } => {
                let mut actions = deny;
                let ok = gesture
                    && self
                        .views
                        .entry(view)
                        .or_default()
                        .visit
                        .take_popup_gesture(ms);
                if ok {
                    actions.push(Action::OpenTab {
                        view,
                        url,
                        background,
                    });
                } else if Url::parse(&url).is_ok_and(|u| matches!(u.scheme(), "http" | "https")) {
                    actions.extend(self.push(view, None, PromptKind::PopupBlocked { url }, now));
                }
                actions
            }
            Request::Phishing { url } => {
                self.push(view, Some(id), PromptKind::Phishing { url }, now)
            }
            request @ (Request::Download { .. } | Request::FileChooser { .. }) => {
                vec![Action::Pass { view, id, request }]
            }
        }
    }

    /// The top frame asked for notifications through the bridge (the
    /// engine's own prompt is denied off-screen).
    pub fn ask_notifications(&mut self, view: ViewId, frame: String, now: Instant) -> Vec<Action> {
        let site = self.site(view);
        if site.is_empty() {
            return vec![Action::NotifyAnswer {
                view,
                frame,
                granted: false,
            }];
        }
        let policy = self.views.entry(view).or_default();
        if policy.notify_once {
            return vec![Action::NotifyAnswer {
                view,
                frame,
                granted: true,
            }];
        }
        match policy.visit.ask(&self.stored, &site, Kind::Notifications) {
            Ask::Answer(decision) => vec![Action::NotifyAnswer {
                view,
                frame,
                granted: decision == Decision::Allow,
            }],
            Ask::Ask => {
                if self
                    .open
                    .iter()
                    .any(|p| p.view == view && p.frame.is_some() && p.kind != PromptKind::Screen)
                {
                    return Vec::new();
                }
                let kind = PromptKind::Permission {
                    kinds: vec![Kind::Notifications],
                };
                let extra = Extra {
                    frame: Some(frame),
                    ..Extra::default()
                };
                self.push_with(view, None, kind, extra, now)
            }
        }
    }

    /// A frame asks to share the screen; the checks of 6.4 already passed.
    pub fn ask_screen(&mut self, view: ViewId, frame: String, now: Instant) -> Vec<Action> {
        let extra = Extra {
            frame: Some(frame),
            ..Extra::default()
        };
        self.push_with(view, None, PromptKind::Screen, extra, now)
    }

    /// The person answered prompt `id`; ignored before it is armed.
    pub fn choose(&mut self, id: PromptId, choice: Choice, now: Instant) -> Vec<Action> {
        if !self.armed(id, now) {
            return Vec::new();
        }
        let Some(at) = self.open.iter().position(|p| p.id == id) else {
            return Vec::new();
        };
        let Some(prompt) = self.open.remove(at) else {
            return Vec::new();
        };
        if let (PromptKind::Screen, Some(frame)) = (&prompt.kind, prompt.frame.clone()) {
            return vec![Action::ShareAnswer {
                view: prompt.view,
                frame,
                granted: choice == Choice::Allow,
            }];
        }
        if let Some(frame) = prompt.frame.clone() {
            let granted = matches!(choice, Choice::Allow | Choice::AllowAlways);
            if !granted {
                // `refuse` also answers the frame.
                let mut actions = self.refuse(&prompt);
                if choice == Choice::DenyAlways {
                    actions.extend(self.remember(&prompt, Decision::Deny));
                }
                return actions;
            }
            let mut actions = Vec::new();
            if choice == Choice::AllowAlways {
                actions.extend(self.remember(&prompt, Decision::Allow));
            } else if let Some(policy) = self.views.get_mut(&prompt.view) {
                policy.notify_once = true;
            }
            actions.push(Action::NotifyAnswer {
                view: prompt.view,
                frame,
                granted,
            });
            return actions;
        }
        if matches!(choice, Choice::Deny | Choice::DenyAlways) {
            let mut actions = self.refuse(&prompt);
            if choice == Choice::DenyAlways {
                actions.extend(self.remember(&prompt, Decision::Deny));
            }
            return actions;
        }
        let answer = |a: Answer| prompt.request.map(|r| Action::Answer(r, a));
        let mut actions = Vec::new();
        match (&prompt.kind, choice) {
            (PromptKind::Permission { .. }, Choice::AllowAlways) => {
                actions.extend(self.remember(&prompt, Decision::Allow));
                actions.extend(answer(Answer::Allow));
            }
            (
                PromptKind::Permission { .. }
                | PromptKind::BeforeUnload { .. }
                | PromptKind::Phishing { .. },
                Choice::Allow,
            ) => {
                actions.extend(answer(Answer::Allow));
            }
            (
                PromptKind::Certificate {
                    url,
                    may_continue: true,
                    ..
                },
                Choice::Allow,
            ) => {
                let kept = match (Url::parse(url), prompt.fingerprint) {
                    (Ok(parsed), Some(fp)) => self.certs.allow(prompt.view.0, &parsed, fp),
                    _ => false,
                };
                actions.extend(answer(if kept { Answer::Allow } else { Answer::Deny }));
            }
            (
                PromptKind::Dialog {
                    kind: DialogKind::Prompt,
                    ..
                },
                Choice::Text(text),
            ) => {
                actions.extend(answer(Answer::Text(cut(&text, MAX_PAGE_TEXT))));
            }
            (PromptKind::Dialog { .. }, Choice::Allow) => actions.extend(answer(Answer::Allow)),
            (PromptKind::Auth { .. }, Choice::Credentials { user, password }) => {
                actions.extend(answer(Answer::Credentials { user, password }));
            }
            (
                PromptKind::ExternalProtocol { url, .. },
                choice @ (Choice::Allow | Choice::AllowAlways),
            ) => {
                let url = url.clone();
                if choice == Choice::AllowAlways {
                    actions.extend(self.remember(&prompt, Decision::Allow));
                }
                actions.push(Action::Launch { url });
            }
            (PromptKind::PopupBlocked { url }, Choice::Allow) => {
                actions.push(Action::OpenTab {
                    view: prompt.view,
                    url: url.clone(),
                    background: false,
                });
            }
            _ => actions.extend(self.refuse(&prompt)),
        }
        actions
    }

    /// The person refused, or the prompt ended unanswered: it counts toward
    /// the silent refusal of its kind.
    fn refuse(&mut self, prompt: &Prompt) -> Vec<Action> {
        if let PromptKind::Permission { kinds } = &prompt.kind {
            let policy = self.views.entry(prompt.view).or_default();
            for kind in kinds {
                policy.visit.refused(*kind);
            }
        }
        Self::refusal(prompt)
    }

    /// The answers that end `prompt` as a refusal.
    fn refusal(prompt: &Prompt) -> Vec<Action> {
        let mut actions: Vec<Action> = prompt
            .request
            .map(|r| Action::Answer(r, Answer::Deny))
            .into_iter()
            .collect();
        if let Some(frame) = &prompt.frame {
            let (view, frame) = (prompt.view, frame.clone());
            actions.push(if prompt.kind == PromptKind::Screen {
                Action::ShareAnswer {
                    view,
                    frame,
                    granted: false,
                }
            } else {
                Action::NotifyAnswer {
                    view,
                    frame,
                    granted: false,
                }
            });
        }
        actions
    }

    fn remember(&mut self, prompt: &Prompt, decision: Decision) -> Vec<Action> {
        if prompt.site.is_empty() {
            return Vec::new();
        }
        let kinds = match &prompt.kind {
            PromptKind::Permission { kinds } => kinds.clone(),
            PromptKind::ExternalProtocol { scheme, .. } => {
                return if self.protocols.remember(&prompt.site, scheme, decision) {
                    vec![Action::SaveProtocols]
                } else {
                    Vec::new()
                };
            }
            _ => return Vec::new(),
        };
        let mut changed = false;
        for kind in kinds {
            changed |= self.stored.remember(&prompt.site, kind, decision);
        }
        if changed {
            vec![Action::SavePermissions]
        } else {
            Vec::new()
        }
    }

    /// Whether a page notification from `site` in `view` may go to the
    /// shell now: an "always" grant, or a "once" grant of this visit; 10 per
    /// minute per site. Counts it.
    pub fn notification_allowed(&mut self, view: ViewId, site: &str, now: Instant) -> bool {
        let once = self.views.get(&view).is_some_and(|p| p.notify_once) && self.site(view) == site;
        if !once && self.stored.decided(site, Kind::Notifications) != Some(Decision::Allow) {
            return false;
        }
        let sent = self.notified.entry(site.to_owned()).or_default();
        while sent
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= Duration::from_secs(60))
        {
            sent.pop_front();
        }
        if sent.len() >= NOTIFICATIONS_PER_MINUTE {
            return false;
        }
        sent.push_back(now);
        true
    }
}

/// The URL handed to another app: an allowed scheme, re-serialized, at most
/// `MAX_EXTERNAL_URL` bytes.
pub fn external_target(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    let scheme = parsed.scheme();
    if FORBIDDEN_SCHEMES.contains(&scheme)
        || matches!(scheme, "http" | "https" | "about" | "blob" | "chrome")
    {
        return None;
    }
    let serialized = parsed.to_string();
    (serialized.len() <= MAX_EXTERNAL_URL).then_some(serialized)
}

/// A notification's text as the shell gets it: plain, cut, the site
/// appended by Berilo.
pub fn notification_text(site: &str, title: &str, body: &str) -> (String, String) {
    let title = cut(title, NOTIFICATION_TITLE).replace('\n', " ");
    let body = cut(body, NOTIFICATION_BODY);
    (title, format!("{body}\n{site}"))
}

#[cfg(test)]
mod tests;
