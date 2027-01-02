//! What Berilo answers to the engine's held requests (threat model 5.1-5.6):
//! stored decisions, gesture rules, silent refusals and the prompts the
//! person sees. Pure state; the window draws `front` and applies `Action`s.

use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

use berilo_core::{
    permissions::{Decision, Kind, Permissions, Visit},
    site::{self, CertExceptions},
};
use berilo_engine::{Answer, CertError, DialogKind, PermissionKind, Request, RequestId, ViewId};
use berilo_settings::{ExternalApps, Permission, Phishing, Popups, ScreenShare};
use url::Url;

pub mod certs;
pub mod protocols;
mod rules;
mod sites;
use certs::Remembered;
use protocols::Protocols;
pub use rules::Rules;
pub use sites::{SiteRow, What};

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
/// Pop-ups one tab may open without input in a minute, when the person
/// allows them, and all tabs together: each one opened can open more.
pub const POPUPS_PER_MINUTE: usize = 20;
pub const POPUPS_PER_MINUTE_IN_ALL: usize = 60;
/// A floating window counts as asked from Berilo's own controls this soon
/// after (6.13).
const FLOAT_ASKED: Duration = Duration::from_secs(2);
const MINUTE: Duration = Duration::from_secs(60);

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
    /// Interstitial over the page. `may_continue`: [`Rules`] let this error
    /// pass on this host (D3); "Continue" sits behind "Details" only then.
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
    /// The same page, with no way through: the person's setting.
    PhishingBlocked {
        url: String,
    },
    /// Interstitial for a page without encryption; `site` names the page
    /// asked for. "Continue" sits behind "Details", and only when
    /// `may_continue`.
    Insecure {
        url: String,
        may_continue: bool,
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
    /// The frame that asked through the bridge.
    frame: Option<String>,
    /// A clipboard read that takes a picture too.
    images: bool,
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
    /// Take the floating window the view's page made (6.13).
    Float {
        view: ViewId,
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
    /// `certificados.toml` changed; save or delete it (off the UI thread).
    SaveCerts,
    /// The answer to a page's `Notification.requestPermission`, through the
    /// bridge to the frame that asked.
    NotifyAnswer {
        view: ViewId,
        frame: String,
        granted: bool,
    },
    /// The answer to a frame's clipboard read; granted, the window reads it.
    ClipboardAnswer {
        view: ViewId,
        frame: String,
        images: bool,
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
    images: bool,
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

/// How to answer a permission request now.
enum Ask {
    /// Granted, or refused, without a sheet.
    Answer(bool),
    Ask,
}

/// The sheet of a listed page.
fn phishing(rule: Phishing, url: String) -> PromptKind {
    match rule {
        Phishing::Block => PromptKind::PhishingBlocked { url },
        Phishing::Warn | Phishing::Off => PromptKind::Phishing { url },
    }
}

fn is_only(prompt: &PromptKind, kind: Kind) -> bool {
    matches!(prompt, PromptKind::Permission { kinds } if kinds.as_slice() == [kind])
}

fn is_web(url: &str) -> bool {
    Url::parse(url).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
}

pub struct Prompts {
    rules: Rules,
    stored: Permissions,
    protocols: Protocols,
    certs: CertExceptions,
    remembered: Remembered,
    views: HashMap<ViewId, ViewPolicy>,
    open: VecDeque<Prompt>,
    notified: HashMap<String, VecDeque<Instant>>,
    /// The pop-ups of the last minute that no input opened.
    popups: VecDeque<(ViewId, Instant)>,
    /// The view whose video the person last asked Berilo to float.
    float_asked: Option<(ViewId, Instant)>,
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
            rules: Rules::default(),
            stored,
            protocols: Protocols::default(),
            certs: CertExceptions::default(),
            remembered: Remembered::default(),
            views: HashMap::new(),
            open: VecDeque::new(),
            notified: HashMap::new(),
            popups: VecDeque::new(),
            float_asked: None,
            next: 0,
            started: now,
        }
    }

    /// The external-protocol answers read from `protocolos.toml`.
    pub fn with_protocols(mut self, protocols: Protocols) -> Self {
        self.protocols = protocols;
        self
    }

    /// The exceptions read from `certificados.toml`; `set_rules` says which
    /// still count.
    pub fn with_certs(mut self, remembered: Remembered) -> Self {
        self.remembered = remembered;
        self
    }

    pub fn remembered_certs(&self) -> &Remembered {
        &self.remembered
    }

    pub fn permissions(&self) -> &Permissions {
        &self.stored
    }

    pub fn protocols(&self) -> &Protocols {
        &self.protocols
    }

    /// Takes the person's defaults. A prompt that waits on what is now
    /// blocked ends, without counting as the person's refusal.
    pub fn set_rules(&mut self, rules: Rules) -> Vec<Action> {
        let mut actions = self.cert_rules(rules);
        self.rules = rules;
        if rules.notifications == Permission::Block {
            self.end_once(None);
        }
        let (gone, kept): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.open)
                .into_iter()
                .partition(|p| match &p.kind {
                    PromptKind::Permission { kinds } => kinds.iter().any(|k| {
                        rules.of(*k) == Permission::Block
                            && self.stored.decided(&p.site, *k).is_none()
                    }),
                    PromptKind::Screen => rules.screen_share == ScreenShare::Block,
                    PromptKind::ExternalProtocol { .. } => {
                        rules.external_apps == ExternalApps::Never
                    }
                    _ => false,
                });
        self.open = kept.into();
        for prompt in &mut self.open {
            let fingerprint = prompt.fingerprint;
            match &mut prompt.kind {
                PromptKind::Certificate {
                    url,
                    error,
                    may_continue,
                } => {
                    *may_continue =
                        Url::parse(url).is_ok_and(|u| rules.passable(&u, *error, fingerprint));
                }
                kind @ (PromptKind::Phishing { .. } | PromptKind::PhishingBlocked { .. }) => {
                    if let PromptKind::Phishing { url } | PromptKind::PhishingBlocked { url } = kind
                    {
                        *kind = phishing(rules.phishing, std::mem::take(url));
                    }
                }
                _ => {}
            }
        }
        actions.extend(gone.iter().flat_map(Self::refusal));
        actions
    }

    /// What new certificate rules end: the engine asks again on every host,
    /// and the exceptions on disk that no longer count go.
    fn cert_rules(&mut self, rules: Rules) -> Vec<Action> {
        let mut actions = Vec::new();
        if (rules.certificates, rules.certificate_memory)
            != (self.rules.certificates, self.rules.certificate_memory)
        {
            actions.push(Action::ClearCertExceptions);
        }
        let allowed =
            |host: &str| Url::parse(&format!("https://{host}/")).is_ok_and(|u| rules.cert_host(&u));
        if self
            .remembered
            .prune(rules.certificate_memory, certs::now_secs(), allowed)
        {
            actions.push(Action::SaveCerts);
        }
        actions
    }

    /// Whether an exception made before answers this error: the tab's own,
    /// or a remembered one, which then is the tab's too.
    fn cert_passed(&mut self, view: ViewId, url: &Url, fingerprint: [u8; 32]) -> bool {
        self.certs.allows(view.0, url, fingerprint)
            || url.host_str().is_some_and(|host| {
                let memory = self.rules.certificate_memory;
                self.remembered
                    .holds(host, fingerprint, memory, certs::now_secs())
            }) && self.certs.allow_any(view.0, url, fingerprint)
    }

    /// Ends the "once" notification grants of `site`, or of every site.
    fn end_once(&mut self, site: Option<&str>) {
        for policy in self.views.values_mut() {
            let here = policy.url.as_ref().and_then(site::site_of);
            if site.is_none() || here.as_deref() == site {
                policy.notify_once = false;
            }
        }
    }

    /// The order of every decision: the site's stored one, the person's
    /// default for the kind, the silence after refusals, the sheet.
    fn decide(&self, view: ViewId, kind: Kind) -> Ask {
        let policy = self.views.get(&view);
        let Some((policy, page)) = policy.and_then(|p| Some((p, p.url.as_ref()?))) else {
            return Ask::Answer(false);
        };
        let after = self.rules.silence_after.refusals();
        match self.settled(page, kind) {
            Some(granted) => Ask::Answer(granted),
            None if policy.visit.silenced(kind, after) => Ask::Answer(false),
            None => Ask::Ask,
        }
    }

    /// What the top page `page` holds of `kind` before anyone is asked. A
    /// default "allow" counts only where the network cannot have written
    /// the page.
    fn settled(&self, page: &Url, kind: Kind) -> Option<bool> {
        let Some(site) = site::site_of(page) else {
            return Some(false);
        };
        if let Some(decision) = self.stored.decided(&site, kind) {
            return Some(decision == Decision::Allow);
        }
        match self.rules.of(kind) {
            Permission::Block => Some(false),
            Permission::Allow if site::is_authentic(page) => Some(true),
            Permission::Ask | Permission::Allow => None,
        }
    }

    /// The notification permission the top page at `url` starts with;
    /// `None` when it would be asked.
    pub fn notifications_held(&self, url: &str) -> Option<bool> {
        self.settled(&Url::parse(url).ok()?, Kind::Notifications)
    }

    /// Whether a page's new window opens now (5.5). `popup` is false for a
    /// link the person opens in a tab, which no pop-up setting governs.
    fn window_opens(
        &mut self,
        view: ViewId,
        url: &str,
        gesture: bool,
        popup: bool,
        now: Instant,
    ) -> bool {
        let rule = if popup {
            self.rules.popups
        } else {
            Popups::AfterClick
        };
        if rule == Popups::Block {
            return false;
        }
        let ms = self.ms(now);
        let visit = &mut self.views.entry(view).or_default().visit;
        if gesture && visit.take_popup_gesture(ms) {
            return true;
        }
        if rule != Popups::Allow || !is_web(url) {
            return false;
        }
        self.popups
            .retain(|(_, at)| now.saturating_duration_since(*at) < MINUTE);
        let own = self.popups.iter().filter(|(v, _)| *v == view).count();
        if own >= POPUPS_PER_MINUTE || self.popups.len() >= POPUPS_PER_MINUTE_IN_ALL {
            return false;
        }
        self.popups.push_back((view, now));
        true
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

    /// The person asked Berilo itself to float the video of `view`: its
    /// page's next floating window, if it comes in time, is theirs.
    pub fn float_asked(&mut self, view: ViewId, now: Instant) {
        self.float_asked = Some((view, now));
    }

    /// Nothing comes of [`Self::float_asked`].
    pub fn float_unasked(&mut self, view: ViewId) {
        self.float_asked.take_if(|(of, _)| *of == view);
    }

    /// Whether a page's floating window stays (6.13).
    fn floats(&mut self, view: ViewId, now: Instant) -> bool {
        let asked = self.float_asked.take_if(|(of, _)| *of == view);
        if asked.is_some_and(|(_, at)| now.saturating_duration_since(at) <= FLOAT_ASKED) {
            return true;
        }
        let ms = self.ms(now);
        self.rules.popups != Popups::Block
            && self
                .views
                .entry(view)
                .or_default()
                .visit
                .take_popup_gesture(ms)
    }

    /// Real input reached the view (a press or a key).
    pub fn input(&mut self, view: ViewId, now: Instant) {
        let ms = self.ms(now);
        self.views.entry(view).or_default().visit.input(ms);
    }

    /// Whether `view` had real input recently enough to take the screen.
    pub fn fullscreen_gesture(&self, view: ViewId, now: Instant) -> bool {
        let ms = self.ms(now);
        self.views
            .get(&view)
            .is_some_and(|v| v.visit.fullscreen_gesture(ms))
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
            images: extra.images,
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
                let answers: Vec<Ask> = kinds.iter().map(|k| self.decide(view, *k)).collect();
                if answers.is_empty() || answers.iter().any(|a| matches!(a, Ask::Answer(false))) {
                    return deny;
                }
                if answers.iter().all(|a| matches!(a, Ask::Answer(true))) {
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
                let passable = parsed
                    .as_ref()
                    .filter(|u| self.rules.passable(u, error, fingerprint));
                if let (Some(u), Some(fp)) = (passable, fingerprint) {
                    if self.cert_passed(view, u, fp) {
                        return vec![Action::Answer(id, Answer::Allow)];
                    }
                }
                let may_continue = passable.is_some();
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
                if self.rules.external_apps == ExternalApps::Never {
                    return actions;
                }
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
                popup,
            } => {
                let mut actions = deny;
                if self.window_opens(view, &url, gesture, popup, now) {
                    actions.push(Action::OpenTab {
                        view,
                        url,
                        background,
                    });
                } else if is_web(&url) {
                    actions.extend(self.push(view, None, PromptKind::PopupBlocked { url }, now));
                }
                actions
            }
            Request::Float => {
                let mut actions = deny;
                if self.floats(view, now) {
                    actions.push(Action::Float { view });
                }
                actions
            }
            Request::Phishing { url } => {
                self.push(view, Some(id), phishing(self.rules.phishing, url), now)
            }
            Request::Http { url, refused } => {
                let extra = Extra {
                    site: site_of_str(&url),
                    ..Extra::default()
                };
                let kind = PromptKind::Insecure {
                    url,
                    may_continue: !refused,
                };
                self.push_with(view, Some(id), kind, extra, now)
            }
            request @ (Request::Download { .. } | Request::FileChooser { .. }) => {
                vec![Action::Pass { view, id, request }]
            }
        }
    }

    /// The top frame asked for notifications through the bridge (the
    /// engine's own prompt is denied off-screen).
    pub fn ask_notifications(&mut self, view: ViewId, frame: String, now: Instant) -> Vec<Action> {
        if self.views.get(&view).is_some_and(|p| p.notify_once) {
            return vec![Action::NotifyAnswer {
                view,
                frame,
                granted: true,
            }];
        }
        match self.decide(view, Kind::Notifications) {
            Ask::Answer(granted) => vec![Action::NotifyAnswer {
                view,
                frame,
                granted,
            }],
            Ask::Ask => {
                let kind = PromptKind::Permission {
                    kinds: vec![Kind::Notifications],
                };
                if self.open.iter().any(|p| p.view == view && p.kind == kind) {
                    return Vec::new();
                }
                let extra = Extra {
                    frame: Some(frame),
                    ..Extra::default()
                };
                self.push_with(view, None, kind, extra, now)
            }
        }
    }

    /// A frame of the top page's site asks to read the clipboard; `images`:
    /// it takes a picture as well as text.
    pub fn ask_clipboard(
        &mut self,
        view: ViewId,
        frame: String,
        images: bool,
        now: Instant,
    ) -> Vec<Action> {
        match self.decide(view, Kind::ClipboardRead) {
            Ask::Answer(granted) => vec![Action::ClipboardAnswer {
                view,
                frame,
                images,
                granted,
            }],
            Ask::Ask => {
                let kind = PromptKind::Permission {
                    kinds: vec![Kind::ClipboardRead],
                };
                let extra = Extra {
                    frame: Some(frame),
                    images,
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
        if prompt.kind == PromptKind::Screen {
            return Self::frame_answer(&prompt, choice == Choice::Allow)
                .into_iter()
                .collect();
        }
        if prompt.frame.is_some() && matches!(choice, Choice::Allow | Choice::AllowAlways) {
            let mut actions = Vec::new();
            if choice == Choice::AllowAlways {
                actions.extend(self.remember(&prompt, Decision::Allow));
            } else if is_only(&prompt.kind, Kind::Notifications) {
                if let Some(policy) = self.views.get_mut(&prompt.view) {
                    policy.notify_once = true;
                }
            }
            actions.extend(Self::frame_answer(&prompt, true));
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
                | PromptKind::Phishing { .. }
                | PromptKind::Insecure {
                    may_continue: true, ..
                },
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
                    (Ok(parsed), Some(fp)) => {
                        let kept = self.certs.allow_any(prompt.view.0, &parsed, fp);
                        if self.rules.certificate_memory.secs() != Some(0) {
                            if let Some(host) = parsed.host_str().filter(|_| kept) {
                                self.remembered.remember(host, fp, certs::now_secs());
                                actions.push(Action::SaveCerts);
                            }
                        }
                        kept
                    }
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
        actions.extend(Self::frame_answer(prompt, false));
        actions
    }

    /// The answer to the frame that asked through the bridge, if one did.
    fn frame_answer(prompt: &Prompt, granted: bool) -> Option<Action> {
        let (view, frame) = (prompt.view, prompt.frame.clone()?);
        Some(if prompt.kind == PromptKind::Screen {
            Action::ShareAnswer {
                view,
                frame,
                granted,
            }
        } else if is_only(&prompt.kind, Kind::ClipboardRead) {
            Action::ClipboardAnswer {
                view,
                frame,
                images: prompt.images,
                granted,
            }
        } else {
            Action::NotifyAnswer {
                view,
                frame,
                granted,
            }
        })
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
    /// shell now: an "always" grant, a "once" grant of this visit or the
    /// person's default; 10 per minute per site. Counts it.
    pub fn notification_allowed(&mut self, view: ViewId, site: &str, now: Instant) -> bool {
        let policy = self.views.get(&view).filter(|_| self.site(view) == site);
        let once = policy.is_some_and(|p| p.notify_once);
        let granted = match self.stored.decided(site, Kind::Notifications) {
            Some(decision) => decision == Decision::Allow,
            None => policy
                .and_then(|p| self.settled(p.url.as_ref()?, Kind::Notifications))
                .unwrap_or(false),
        };
        if !once && !granted {
            return false;
        }
        let sent = self.notified.entry(site.to_owned()).or_default();
        while sent
            .front()
            .is_some_and(|at| now.saturating_duration_since(*at) >= MINUTE)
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
