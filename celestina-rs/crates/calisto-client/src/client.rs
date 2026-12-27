//! The live client: subscription threads with reconnection, per-area stores, a focused
//! `destinations` thread, and blocking `act`/`undo` calls (one connection per request, protocol
//! 10 first, then down to 1, which is read-only). Net requests are in `net`.

use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::footprint::{Footprint, MAX_FOOTPRINT_ITEMS};
use crate::handed::{valid_handed_id, Handed, MAX_HANDED_IDS};
use crate::net::{Held, NetRequest, NetResult, NET_IDLE, NET_VERSION, PENDING_KEY};
use crate::profiles::X11Support;
use crate::proto::{
    valid_bus_name, valid_entry_name, valid_profile_name, valid_quarantine_id, valid_scan_path,
    valid_sha256, valid_signature, valid_unit_name, Action, ActionKind, ActionResult, AppimageItem,
    Area, AreaState, CandidateItem, Change, CheckResult, ErrorCode, FoundFolder, Hello, Inspected,
    Item, Message, Mode, NetDetail, PathMode, PendingReview, PortalKey, ProfileBusPolicy,
    ProfileItem, ProfileKey, ProtocolError, Reason, Request, ScanWhat, MAX_ACTIONS,
    MAX_SUBSCRIBE_AREAS,
};

/// What an area reads as when the service speaks a protocol older than the area (a development
/// token: the page maps it to its own words).
pub const NEEDS_NEWER: &str = "needs Calisto 0.4";

/// The newest protocol version this client speaks.
const MAX_VERSION: u32 = 12;

/// The version that carries `footprint`.
const FOOTPRINT_VERSION: u32 = 12;

/// The version that carries `profile_set x11`.
const X11_VERSION: u32 = 11;
const MAX_DESTINATION_KEYS: usize = 64;
const MAX_APP_KEY: usize = 1024;
const MAX_REASON: usize = 256;
const MAX_PIN_TEXT: usize = 512;
use crate::socket::{CalistoConfig, ConnectError, Read, Wire, WireError};

/// How the service is reachable and what it lets this client do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    /// No trusted socket: not installed, not started for this session, or refused by the checks.
    Absent,
    /// A trusted socket exists but nothing answers, or the connection was lost.
    Stopped,
    /// The kill switch is set.
    Disabled,
    /// Areas are served; actions are not (observe mode, or a service that speaks protocol 1 only).
    ReadOnly,
    Ready,
    /// The service speaks no protocol version this client knows.
    Incompatible,
}

/// One area as the client holds it. Items are sorted by key.
#[derive(Debug, Clone, PartialEq)]
pub struct AreaView {
    pub state: AreaState,
    pub revision: u64,
    pub items: Vec<Item>,
    /// Why the area is not ready, when the service or the client said so (cleared by a snapshot).
    pub reason: Option<String>,
}

impl Default for AreaView {
    fn default() -> Self {
        AreaView {
            state: AreaState::Unavailable,
            revision: 0,
            items: Vec::new(),
            reason: None,
        }
    }
}

/// Why `act` or `undo` produced no [`ActionResult`]. The action was never sent twice.
#[derive(Debug, thiserror::Error)]
pub enum CallError {
    #[error("Calisto is not reachable ({0:?})")]
    Unreachable(Link),
    #[error("the connection dropped before the answer; the change may or may not have happened")]
    Dropped,
    #[error("no answer in time")]
    Timeout,
    #[error("the service speaks protocol 1 only and serves no actions")]
    ReadOnly,
    #[error("no common protocol version")]
    Incompatible,
    #[error("the service answered {0:?}")]
    Service(ProtocolError),
    #[error("unexpected answer")]
    Unexpected,
    #[error("invalid request: {0}")]
    Invalid(&'static str),
    #[error("write failed: {0}")]
    Write(io::Error),
    #[error("the connection that asked for this change is gone; it undoes itself")]
    ChangeLost,
}

/// What a page reads and acts through: the live [`Client`] or a [`crate::FakeSource`].
pub trait Source: Send + Sync {
    fn link(&self) -> Link;
    /// The action kinds the service accepts (empty unless the link is [`Link::Ready`]).
    fn actions(&self) -> Vec<ActionKind>;
    fn area(&self, area: Area) -> AreaView;
    /// # Errors
    /// [`CallError`] when the service gave no result.
    fn act(&self, actions: &[Action], dry_run: bool) -> Result<ActionResult, CallError>;
    /// # Errors
    /// [`CallError`] when the service gave no result.
    fn undo(&self, id: &str) -> Result<ActionResult, CallError>;
    /// Asks for a scan (protocol 7). The default is for sources that serve none.
    ///
    /// # Errors
    /// [`CallError`] when the service gave no result.
    fn scan(&self, _what: &ScanWhat) -> Result<ActionResult, CallError> {
        Err(CallError::Invalid("this source runs no scans"))
    }
    /// Stops the running scan (protocol 7); also applied when none runs.
    ///
    /// # Errors
    /// [`CallError`] when the service gave no result.
    fn scan_stop(&self) -> Result<ActionResult, CallError> {
        Err(CallError::Invalid("this source runs no scans"))
    }
    /// One blocking net request (protocol 6); see [`Client::net`]. The default is for sources
    /// that block nothing.
    ///
    /// # Errors
    /// [`CallError`] when the service gave no result.
    fn net(&self, _request: &NetRequest) -> Result<NetResult, CallError> {
        Err(CallError::Invalid("this source blocks nothing"))
    }
    /// Why the `net_rules` area applies no rules although it is ready, as `hello` says it.
    fn net_detail(&self) -> Option<NetDetail> {
        None
    }
    /// Makes `destinations` follow one application (a `connections` key); `None` stops it. A new
    /// key replaces the old one. The default does nothing, for sources without such a feed.
    fn focus_destinations(&self, _app: Option<&str>) {}
    /// The folders an application of that name keeps (protocol 8); changes nothing. `name` is a
    /// profile's or a candidate's.
    ///
    /// # Errors
    /// [`CallError`] when the service gave no answer.
    fn profile_find(&self, _name: &str) -> Result<Vec<FoundFolder>, CallError> {
        Err(CallError::Invalid("this source has no profiles"))
    }
    /// What the document portal lets the application of profile `name` read (protocol 10);
    /// changes nothing.
    ///
    /// # Errors
    /// [`CallError`] when the service gave no list.
    fn handed(&self, _name: &str) -> Result<Handed, CallError> {
        Err(CallError::Invalid("this source has no profiles"))
    }
    /// The whole footprint inventory (protocol 12); changes nothing. A service below 12 is
    /// [`CallError::Invalid`] with [`NEEDS_NEWER`].
    ///
    /// # Errors
    /// [`CallError`] when the service gave no inventory.
    fn footprint(&self) -> Result<Footprint, CallError> {
        Err(CallError::Invalid("this source has no footprint"))
    }
    /// The isolated profiles, sorted by name; empty while the area is not ready.
    fn profiles(&self) -> Vec<ProfileItem> {
        ready_items(self.area(Area::Profiles), |item| match item {
            Item::Profile(profile) => Some(profile),
            _ => None,
        })
    }
    /// The system entries without a profile; empty while the area is not ready.
    fn profile_candidates(&self) -> Vec<CandidateItem> {
        ready_items(self.area(Area::ProfileCandidates), |item| match item {
            Item::Candidate(candidate) => Some(candidate),
            _ => None,
        })
    }
    /// What installing the `AppImage` at `path` would do (protocol 9), or why Calisto refuses
    /// it; changes nothing.
    ///
    /// # Errors
    /// [`CallError`] when the service gave no answer.
    fn appimage_inspect(&self, _path: &str) -> Result<Result<Inspected, Reason>, CallError> {
        Err(CallError::Invalid("this source has no AppImages"))
    }
    /// Asks for the update information of one `AppImage`, or of all of them (`None`).
    ///
    /// The inner `Err` is Calisto's refusal: the check is turned off, or no such app.
    ///
    /// # Errors
    /// [`CallError`] when the service gave no answer.
    fn appimage_check(
        &self,
        _name: Option<&str>,
    ) -> Result<Result<Vec<CheckResult>, Reason>, CallError> {
        Err(CallError::Invalid("this source has no AppImages"))
    }
    /// The installed `AppImage`s; empty while the area is not ready.
    fn appimages(&self) -> Vec<AppimageItem> {
        ready_items(self.area(Area::Appimages), |item| match item {
            Item::Appimage(appimage) => Some(*appimage),
            _ => None,
        })
    }
    /// Whether the panic flag is set, as `overview.profiles` says it; `None` when unknown.
    fn panic_on(&self) -> Option<bool> {
        self.area(Area::Overview)
            .items
            .into_iter()
            .find_map(|item| match item {
                Item::Overview(overview) => overview.profiles.map(|p| p.panic),
                _ => None,
            })
    }
    /// Whether Calisto can give an application an X server of its own.
    fn x11_support(&self) -> X11Support {
        let profiles = self
            .area(Area::Overview)
            .items
            .into_iter()
            .find_map(|item| match item {
                Item::Overview(overview) => overview.profiles,
                _ => None,
            });
        match profiles.map(|p| p.x11_ready) {
            Some(Some(true)) => X11Support::Ready,
            Some(Some(false)) => X11Support::BridgeMissing,
            Some(None) => X11Support::Older,
            None => X11Support::Unknown,
        }
    }
    /// The AUR reviews that wait for the person, sorted by package base. Empty while the area is
    /// not ready: a service older than protocol 4, an area that cannot be read, or no review.
    /// Read [`Source::area`] with [`Area::AurPending`] to tell those apart.
    fn pending_reviews(&self) -> Vec<PendingReview> {
        ready_items(self.area(Area::AurPending), |item| match item {
            Item::AurPending(review) => Some(review),
            _ => None,
        })
    }
}

fn ready_items<T>(view: AreaView, pick: fn(Item) -> Option<T>) -> Vec<T> {
    if view.state != AreaState::Ready {
        return Vec::new();
    }
    view.items.into_iter().filter_map(pick).collect()
}

/// The bounds `act` puts on a batch, shared with the fake.
pub(crate) fn check_actions(actions: &[Action]) -> Result<(), CallError> {
    if actions.is_empty() {
        return Err(CallError::Invalid("no actions"));
    }
    if actions.len() > MAX_ACTIONS {
        return Err(CallError::Invalid("more than 64 actions"));
    }
    for action in actions {
        match action {
            Action::DestinationAck {
                keys: Some(keys), ..
            } if keys.is_empty() || keys.len() > MAX_DESTINATION_KEYS => {
                return Err(CallError::Invalid("destination_ack takes one to 64 keys"));
            }
            Action::AurApprove {
                pkgbase,
                content_hash,
                ..
            }
            | Action::AurReject {
                pkgbase,
                content_hash,
            } if pkgbase.is_empty() || content_hash.is_empty() => {
                return Err(CallError::Invalid(
                    "an AUR action names a package base and a content hash",
                ));
            }
            _ => {}
        }
        if let Some((_, unit)) = action.unit() {
            if !valid_unit_name(unit) {
                return Err(CallError::Invalid("not a unit name Calisto accepts"));
            }
        }
        check_antivirus(action)?;
        check_profile(action)?;
        check_appimage(action)?;
        check_handed(action, actions.len())?;
    }
    Ok(())
}

const BAD_PATH: CallError = CallError::Invalid("a path is 1 to 4096 bytes with no NUL");

/// The bounds of PROTOCOL-V7 section 5, checked before anything is sent.
fn check_antivirus(action: &Action) -> Result<(), CallError> {
    match action {
        Action::QuarantineRestore { id, .. } | Action::QuarantineMove { id }
            if !valid_quarantine_id(id) =>
        {
            Err(CallError::Invalid("not a quarantine id (q-NNNNNN)"))
        }
        Action::ScanAllowRevoke { sha256, .. } if !valid_sha256(sha256) => {
            Err(CallError::Invalid("not a SHA-256 in lowercase hex"))
        }
        Action::ScanAllowRevoke { signature, .. } if !valid_signature(signature) => {
            Err(CallError::Invalid("a signature is 1 to 512 bytes"))
        }
        Action::ScanPathAdd { path } | Action::ScanPathRemove { path }
            if !valid_scan_path(path) =>
        {
            Err(BAD_PATH)
        }
        _ => Ok(()),
    }
}

const BAD_NAME: CallError = CallError::Invalid("a name is [a-z0-9][a-z0-9-]{0,62}");

/// The bounds of PROTOCOL-V8, checked before anything is sent.
fn check_profile(action: &Action) -> Result<(), CallError> {
    if action
        .profile_name()
        .is_some_and(|name| !valid_profile_name(name))
    {
        return Err(BAD_NAME);
    }
    match action {
        Action::ProfileCreate { entry } if !valid_entry_name(entry) => {
            Err(CallError::Invalid("not a desktop entry file name"))
        }
        Action::ProfileSet {
            key: ProfileKey::Other(_),
            ..
        }
        | Action::ProfilePath {
            mode: Some(PathMode::Other(_)),
            ..
        }
        | Action::ProfilePortal {
            portal: PortalKey::Other(_),
            ..
        }
        | Action::ProfileBus {
            policy: Some(ProfileBusPolicy::Other(_)),
            ..
        } => Err(CallError::Invalid("a word the protocol does not have")),
        Action::ProfilePath { path, .. } if !valid_scan_path(path) => Err(BAD_PATH),
        Action::ProfileBus { bus_name, .. } if !valid_bus_name(bus_name) => {
            Err(CallError::Invalid("a bus name is 1 to 255 bytes"))
        }
        _ => Ok(()),
    }
}

/// The bounds of PROTOCOL-V9, checked before anything is sent.
fn check_appimage(action: &Action) -> Result<(), CallError> {
    if action
        .appimage_name()
        .is_some_and(|name| !valid_profile_name(name))
    {
        return Err(BAD_NAME);
    }
    match action {
        Action::AppimageInstall { path, .. } if check_appimage_path(path).is_err() => {
            Err(BAD_APPIMAGE_PATH)
        }
        Action::AppimageInstall { sha256, .. } if !valid_sha256(sha256) => {
            Err(CallError::Invalid("not a SHA-256 in lowercase hex"))
        }
        Action::AppimageKeyAccept {
            fingerprint, typed, ..
        } if fingerprint
            .as_ref()
            .is_some_and(|f| f.is_empty() || f.len() > MAX_PIN_TEXT)
            || typed.len() > MAX_PIN_TEXT =>
        {
            Err(CallError::Invalid(
                "fingerprint or typed name is empty or too long",
            ))
        }
        _ => Ok(()),
    }
}

const BAD_APPIMAGE_PATH: CallError = CallError::Invalid("an AppImage path is absolute");

/// An `AppImage` path Calisto can read: absolute and within the path bounds.
pub(crate) fn check_appimage_path(path: &str) -> Result<(), CallError> {
    if valid_scan_path(path) && path.starts_with('/') {
        Ok(())
    } else {
        Err(BAD_APPIMAGE_PATH)
    }
}

pub(crate) fn check_appimage_name(name: Option<&str>) -> Result<(), CallError> {
    if name.is_some_and(|name| !valid_profile_name(name)) {
        Err(BAD_NAME)
    } else {
        Ok(())
    }
}

/// The bounds of PROTOCOL-V10, checked before anything is sent.
fn check_handed(action: &Action, batch: usize) -> Result<(), CallError> {
    let Action::HandedWithdraw { ids, .. } = action else {
        return Ok(());
    };
    if batch != 1 {
        return Err(CallError::Invalid("handed_withdraw goes alone"));
    }
    match ids {
        Some(ids) if ids.is_empty() || ids.len() > MAX_HANDED_IDS => {
            Err(CallError::Invalid("handed_withdraw takes one to 256 ids"))
        }
        Some(ids) if !ids.iter().all(|id| valid_handed_id(id)) => {
            Err(CallError::Invalid("not a document id"))
        }
        _ => Ok(()),
    }
}

/// The bounds `scan` puts on its path, shared with the fake.
pub(crate) fn check_scan(what: &ScanWhat) -> Result<(), CallError> {
    match what {
        ScanWhat::Path(path) if !valid_scan_path(path) => Err(BAD_PATH),
        _ => Ok(()),
    }
}

/// The highest protocol version under `below` that the service lists and this client speaks.
fn highest_common(supported: &[u32], below: u32) -> Option<u32> {
    supported
        .iter()
        .copied()
        .filter(|v| (1..below).contains(v))
        .max()
}

/// The first protocol version that carries `request`.
fn needs_version(request: &Request) -> u32 {
    match request {
        Request::Scan { .. } | Request::ScanStop => 7,
        Request::NetRuleAdd { .. }
        | Request::NetRuleRemove { .. }
        | Request::NetKeep { .. }
        | Request::NetRevert { .. }
        | Request::NetResume => NET_VERSION,
        Request::ProfileFind { .. } => 8,
        Request::AppimageInspect { .. } | Request::AppimageCheck { .. } => 9,
        Request::Handed { .. } => 10,
        Request::Footprint { .. } => FOOTPRINT_VERSION,
        Request::Act { actions, .. } => actions
            .iter()
            .map(|action| match action {
                Action::ProfileSet {
                    key: ProfileKey::X11,
                    ..
                } => X11_VERSION,
                other => other.kind().min_version(),
            })
            .max()
            .unwrap_or(2),
        Request::Undo { .. } => 2,
        Request::Hello | Request::Get { .. } | Request::Subscribe { .. } => 1,
    }
}

fn bounded(reason: String) -> String {
    match reason.char_indices().nth(MAX_REASON) {
        Some((end, _)) => reason[..end].to_owned(),
        None => reason,
    }
}

/// Reconnection delay after `attempt` failures: 250 ms doubling, capped at 10 s.
#[must_use]
pub fn backoff(attempt: u32) -> Duration {
    let base = Duration::from_millis(250);
    let cap = Duration::from_secs(10);
    base.saturating_mul(1u32.checked_shl(attempt).unwrap_or(u32::MAX))
        .min(cap)
}

const CALL_TIMEOUT: Duration = Duration::from_secs(60);
/// Calisto reads an image for up to 600 s; its own command line waits this long.
const APPIMAGE_CALL_TIMEOUT: Duration = Duration::from_secs(720);
/// A real `act` or an `undo` can wait on the user's password prompt (5 min) plus the work itself.
const AUTH_CALL_TIMEOUT: Duration = Duration::from_secs(330);

/// Accepting a key runs `gpg`, extracts the image and scans it (Calisto allows each step 600 s
/// and holds its socket 960 s), all before the answer: waiting a little longer than the service
/// lets it end first.
const KEY_ACCEPT_TIMEOUT: Duration = Duration::from_secs(990);

/// How long a call may wait for its result.
pub(crate) fn call_timeout(request: &Request) -> Duration {
    match request {
        Request::Act {
            dry_run: false,
            actions,
        } if actions
            .iter()
            .any(|a| matches!(a, Action::AppimageKeyAccept { .. })) =>
        {
            KEY_ACCEPT_TIMEOUT
        }
        // Reading an image and asking every app's host take longer than a snapshot.
        Request::AppimageInspect { .. } | Request::AppimageCheck { .. } => APPIMAGE_CALL_TIMEOUT,
        Request::Act { dry_run: false, .. }
        | Request::Undo { .. }
        | Request::NetRuleAdd { .. }
        | Request::NetRuleRemove { .. }
        | Request::NetResume => AUTH_CALL_TIMEOUT,
        _ => CALL_TIMEOUT,
    }
}
const HELLO_TIMEOUT: Duration = Duration::from_secs(5);
const READ_SLICE: Duration = Duration::from_millis(500);
const HELLO_REFRESH: Duration = Duration::from_secs(10);

/// One area's items and revision.
#[derive(Debug, Clone, Default)]
pub(crate) struct AreaStore {
    pub(crate) state: Option<AreaState>,
    pub(crate) revision: u64,
    pub(crate) items: BTreeMap<String, Item>,
    pub(crate) reason: Option<String>,
}

impl AreaStore {
    pub(crate) fn view(&self) -> AreaView {
        AreaView {
            state: self.state.clone().unwrap_or(AreaState::Unavailable),
            revision: self.revision,
            items: self.items.values().cloned().collect(),
            reason: self.reason.clone(),
        }
    }

    /// Replaces the items; returns how many wire items did not have their area's shape.
    pub(crate) fn snapshot(&mut self, area: Area, revision: u64, items: Vec<Value>) -> usize {
        self.items.clear();
        self.revision = revision;
        self.reason = None;
        self.state = Some(AreaState::Ready);
        self.upsert_all(area, items)
    }

    pub(crate) fn changes(&mut self, area: Area, revision: u64, changes: Vec<Change>) -> usize {
        self.revision = revision;
        let mut dropped = 0;
        for change in changes {
            match change {
                Change::Remove { key } => {
                    self.items.remove(&key);
                }
                Change::Upsert { key, item } => match Item::decode(area, item) {
                    Ok(item) => {
                        self.items.insert(key, item);
                    }
                    Err(_) => dropped += 1,
                },
            }
        }
        dropped
    }

    pub(crate) fn lose(&mut self, state: AreaState, revision: Option<u64>, reason: Option<String>) {
        self.items.clear();
        self.state = Some(state);
        self.reason = reason.map(bounded);
        if let Some(revision) = revision {
            self.revision = revision;
        }
    }

    fn upsert_all(&mut self, area: Area, items: Vec<Value>) -> usize {
        let mut dropped = 0;
        for value in items {
            match Item::decode(area, value) {
                Ok(item) => {
                    self.items.insert(item.key().to_owned(), item);
                }
                Err(_) => dropped += 1,
            }
        }
        dropped
    }
}

struct State {
    link: Link,
    reason: Option<String>,
    actions: Vec<ActionKind>,
    areas: BTreeMap<Area, AreaStore>,
    /// The protocol version the subscriptions negotiated; 0 before the first hello.
    version: u32,
    net_detail: Option<NetDetail>,
    /// The application `destinations` follows, and the generation of that choice.
    focus: Option<String>,
    focus_gen: u64,
}

struct Shared {
    state: Mutex<State>,
    wake: Mutex<Box<dyn Fn() + Send>>,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wake(&self) {
        let wake = self.wake.lock().unwrap_or_else(PoisonError::into_inner);
        (*wake)();
    }

    fn set_link(&self, link: Link, reason: Option<String>, actions: Vec<ActionKind>) {
        let changed = {
            let mut state = self.state();
            let changed = state.link != link || state.reason != reason;
            state.link = link;
            state.reason = reason;
            state.actions = actions;
            changed
        };
        if changed {
            self.wake();
        }
    }

    fn lose_areas(&self, areas: &[Area]) {
        let mut state = self.state();
        for area in areas {
            state
                .areas
                .entry(*area)
                .or_default()
                .lose(AreaState::Unavailable, None, None);
        }
    }
}

/// The live client. Dropping it stops its threads within a second.
pub struct Client {
    config: CalistoConfig,
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    /// One open connection per change that waits for its keep or revert.
    pub(crate) held: Mutex<Vec<Held>>,
    pub(crate) net_idle: Duration,
}

impl Drop for Client {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Client {
    /// Starts one subscription thread per eight areas (the protocol's `subscribe` bound). Each
    /// reconnects on its own with [`backoff`]; `wake` runs after every change of link or data.
    pub fn spawn(
        config: CalistoConfig,
        areas: &[Area],
        wake: impl Fn() + Send + 'static,
    ) -> Client {
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                link: Link::Absent,
                reason: None,
                actions: Vec::new(),
                areas: BTreeMap::new(),
                version: 0,
                net_detail: None,
                focus: None,
                focus_gen: 0,
            }),
            wake: Mutex::new(Box::new(wake)),
        });
        let stop = Arc::new(AtomicBool::new(false));
        let mut distinct = areas.to_vec();
        // `destinations` comes only through the focus.
        distinct.retain(|area| *area != Area::Destinations);
        distinct.sort();
        distinct.dedup();
        let chunks: Vec<Vec<Area>> = if distinct.is_empty() {
            vec![Vec::new()]
        } else {
            distinct
                .chunks(MAX_SUBSCRIBE_AREAS)
                .map(<[Area]>::to_vec)
                .collect()
        };
        for chunk in chunks {
            let worker = Worker {
                config: config.clone(),
                shared: Arc::clone(&shared),
                stop: Arc::clone(&stop),
                areas: chunk,
                focus: None,
            };
            // A thread that cannot start leaves the link at `Absent`, which pages already handle.
            let _ = std::thread::Builder::new()
                .name("calisto-client".to_owned())
                .spawn(move || worker.run());
        }
        Client {
            config,
            shared,
            stop,
            held: Mutex::new(Vec::new()),
            net_idle: NET_IDLE,
        }
    }

    #[must_use]
    pub fn link(&self) -> Link {
        self.shared.state().link
    }

    /// Why the link is what it is, in English, for logs and diagnostics.
    #[must_use]
    pub fn link_reason(&self) -> Option<String> {
        self.shared.state().reason.clone()
    }

    #[must_use]
    pub fn actions(&self) -> Vec<ActionKind> {
        self.shared.state().actions.clone()
    }

    /// See [`Source::net_detail`].
    #[must_use]
    pub fn net_detail(&self) -> Option<NetDetail> {
        self.shared.state().net_detail.clone()
    }

    #[must_use]
    pub fn area(&self, area: Area) -> AreaView {
        let state = self.shared.state();
        let mut view = state
            .areas
            .get(&area)
            .map(AreaStore::view)
            .unwrap_or_default();
        if area == Area::Destinations {
            match &state.focus {
                Some(app) => view
                    .items
                    .retain(|item| matches!(item, Item::Destination(d) if d.app == *app)),
                None => view = AreaView::default(),
            }
        }
        view
    }

    /// Follows one application's destinations with an extra subscription thread. A new key
    /// replaces the old thread (its late messages are dropped); `None` stops it.
    pub fn focus_destinations(&self, app: Option<&str>) {
        let app = app.filter(|app| !app.is_empty() && app.len() <= MAX_APP_KEY);
        let generation = {
            let mut state = self.shared.state();
            if state.focus.as_deref() == app {
                return;
            }
            state.focus_gen += 1;
            state.focus = app.map(str::to_owned);
            state.areas.remove(&Area::Destinations);
            state.focus_gen
        };
        self.shared.wake();
        let Some(app) = app else { return };
        let worker = Worker {
            config: self.config.clone(),
            shared: Arc::clone(&self.shared),
            stop: Arc::clone(&self.stop),
            areas: vec![Area::Destinations],
            focus: Some(Focus {
                generation,
                app: app.to_owned(),
            }),
        };
        let _ = std::thread::Builder::new()
            .name("calisto-focus".to_owned())
            .spawn(move || worker.run());
    }

    /// One blocking `act` call on its own connection. Never resent.
    ///
    /// # Errors
    /// [`CallError`] when no result came back.
    pub fn act(&self, actions: &[Action], dry_run: bool) -> Result<ActionResult, CallError> {
        check_actions(actions)?;
        self.result(&Request::Act {
            dry_run,
            actions: actions.to_vec(),
        })
    }

    /// One blocking `undo` call on its own connection. Never resent.
    ///
    /// # Errors
    /// [`CallError`] when no result came back.
    pub fn undo(&self, id: &str) -> Result<ActionResult, CallError> {
        self.result(&Request::Undo { id: id.to_owned() })
    }

    /// One blocking `scan` call on its own connection (protocol 7). Never resent.
    ///
    /// # Errors
    /// [`CallError`] when no result came back.
    pub fn scan(&self, what: &ScanWhat) -> Result<ActionResult, CallError> {
        check_scan(what)?;
        self.result(&what.request())
    }

    /// One blocking `scan_stop` call on its own connection (protocol 7). Never resent.
    ///
    /// # Errors
    /// [`CallError`] when no result came back.
    pub fn scan_stop(&self) -> Result<ActionResult, CallError> {
        self.result(&Request::ScanStop)
    }

    /// One blocking `profile_find` call on its own connection (protocol 8).
    ///
    /// # Errors
    /// [`CallError`] when no answer came back.
    pub fn profile_find(&self, name: &str) -> Result<Vec<FoundFolder>, CallError> {
        if !valid_profile_name(name) {
            return Err(BAD_NAME);
        }
        let request = Request::ProfileFind {
            name: name.to_owned(),
        };
        match self.call(&request)?.0 {
            Message::FoundFolders { folders } => Ok(folders),
            _ => Err(CallError::Unexpected),
        }
    }

    /// One blocking `handed` call on its own connection (protocol 10).
    ///
    /// # Errors
    /// [`CallError`] when no list came back.
    pub fn handed(&self, name: &str) -> Result<Handed, CallError> {
        if !valid_profile_name(name) {
            return Err(BAD_NAME);
        }
        let request = Request::Handed {
            name: name.to_owned(),
        };
        match self.call(&request)?.0 {
            Message::Handed { items, more } => Ok(Handed { items, more }),
            // The only refusal: there is no profile of that name.
            Message::Result(_) => Err(CallError::Invalid("no profile of that name")),
            _ => Err(CallError::Unexpected),
        }
    }

    /// Every page of the inventory, one blocking call each (protocol 12), bounded at
    /// [`MAX_FOOTPRINT_ITEMS`].
    ///
    /// # Errors
    /// [`CallError`] when a page did not come back; a service below 12 is
    /// [`CallError::Invalid`] with [`NEEDS_NEWER`].
    pub fn footprint(&self) -> Result<Footprint, CallError> {
        let mut inventory = Footprint::default();
        let mut from = 0;
        loop {
            let message = match self.call(&Request::Footprint { from }) {
                Ok((message, _, _)) => message,
                Err(CallError::Incompatible | CallError::ReadOnly)
                    if self.older_than_footprint() =>
                {
                    return Err(CallError::Invalid(NEEDS_NEWER))
                }
                Err(error) => return Err(error),
            };
            let Message::Footprint {
                observing,
                since,
                next,
                items,
            } = message
            else {
                return Err(CallError::Unexpected);
            };
            inventory.observing = observing;
            inventory.since = since;
            inventory.items.extend(items);
            inventory.items.truncate(MAX_FOOTPRINT_ITEMS);
            match next {
                // A page that does not move forward would loop for ever.
                Some(next) if next > from && inventory.items.len() < MAX_FOOTPRINT_ITEMS => {
                    from = next;
                }
                _ => return Ok(inventory),
            }
        }
    }

    fn older_than_footprint(&self) -> bool {
        let version = self.shared.state().version;
        version != 0 && version < FOOTPRINT_VERSION
    }

    /// One blocking `appimage_inspect` call on its own connection (protocol 9).
    ///
    /// # Errors
    /// [`CallError`] when no answer came back.
    pub fn appimage_inspect(&self, path: &str) -> Result<Result<Inspected, Reason>, CallError> {
        check_appimage_path(path)?;
        let request = Request::AppimageInspect {
            path: path.to_owned(),
        };
        match self.call(&request)?.0 {
            Message::Inspected(inspected) => Ok(Ok(*inspected)),
            Message::Result(ActionResult {
                reason: Some(reason),
                ..
            }) => Ok(Err(reason)),
            _ => Err(CallError::Unexpected),
        }
    }

    /// One blocking `appimage_check` call on its own connection (protocol 9).
    ///
    /// # Errors
    /// [`CallError`] when no answer came back.
    pub fn appimage_check(
        &self,
        name: Option<&str>,
    ) -> Result<Result<Vec<CheckResult>, Reason>, CallError> {
        check_appimage_name(name)?;
        let request = Request::AppimageCheck {
            name: name.map(str::to_owned),
        };
        match self.call(&request)?.0 {
            Message::Checked { results } => Ok(Ok(results)),
            Message::Result(ActionResult {
                reason: Some(reason),
                ..
            }) => Ok(Err(reason)),
            _ => Err(CallError::Unexpected),
        }
    }

    fn result(&self, request: &Request) -> Result<ActionResult, CallError> {
        match self.call(request)?.0 {
            Message::Result(result) => Ok(result),
            _ => Err(CallError::Unexpected),
        }
    }

    /// Tries the version the subscriptions negotiated (12 before the first hello), then lower ones
    /// the service lists. A rejected version means the service did nothing, so going lower is
    /// not a resend; an action is never sent twice at the same version.
    /// Returns the answer with the connection and version that carried it.
    pub(crate) fn call(&self, request: &Request) -> Result<(Message, Wire, u32), CallError> {
        let needs = needs_version(request);
        let mut version = match self.shared.state().version {
            0 => MAX_VERSION,
            known => known,
        };
        loop {
            if version < needs {
                return Err(self.too_old(version));
            }
            let supported = match self.call_at(version, request)? {
                Reply::Answer(message, wire) => return Ok((message, *wire, version)),
                Reply::Incompatible(supported) => supported,
            };
            match highest_common(&supported, version) {
                Some(lower) => version = lower,
                None => {
                    self.shared.set_link(
                        Link::Incompatible,
                        Some(format!("service versions {supported:?}")),
                        Vec::new(),
                    );
                    return Err(CallError::Incompatible);
                }
            }
        }
    }

    fn too_old(&self, version: u32) -> CallError {
        if version <= 1 {
            self.shared.set_link(
                Link::ReadOnly,
                Some("the service speaks protocol 1 only".to_owned()),
                Vec::new(),
            );
            CallError::ReadOnly
        } else {
            CallError::Incompatible
        }
    }

    fn call_at(&self, version: u32, request: &Request) -> Result<Reply, CallError> {
        let mut wire = Wire::open(&self.config, call_timeout(request)).map_err(|err| {
            let (link, reason) = link_of(&err);
            self.shared.set_link(link, Some(reason), Vec::new());
            CallError::Unreachable(link)
        })?;
        match exchange(&mut wire, version, request)? {
            Message::Error(err) if err.code == ErrorCode::IncompatibleVersion => {
                Ok(Reply::Incompatible(err.supported_versions))
            }
            Message::Error(err) => Err(CallError::Service(err)),
            message => Ok(Reply::Answer(message, Box::new(wire))),
        }
    }
}

enum Reply {
    // Boxed: the wire is held for a net change's keep, and dwarfs the other variant.
    Answer(Message, Box<Wire>),
    Incompatible(Vec<u32>),
}

/// Sends one request on `wire` and reads its one answer.
pub(crate) fn exchange(
    wire: &mut Wire,
    version: u32,
    request: &Request,
) -> Result<Message, CallError> {
    wire.send(version, request).map_err(|err| match err {
        WireError::RequestTooLarge => CallError::Invalid("request over 64 KiB"),
        WireError::Io(err) => CallError::Write(err),
        WireError::TooLong | WireError::Malformed(_) => {
            CallError::Invalid("request cannot be written")
        }
    })?;
    match wire.read() {
        Ok(Read::Message(_, message)) => Ok(message),
        Err(WireError::Malformed(_) | WireError::TooLong) => Err(CallError::Unexpected),
        Ok(Read::Pending) => Err(CallError::Timeout),
        Ok(Read::Closed) | Err(WireError::Io(_) | WireError::RequestTooLarge) => {
            Err(CallError::Dropped)
        }
    }
}

impl Source for Client {
    fn link(&self) -> Link {
        Client::link(self)
    }
    fn actions(&self) -> Vec<ActionKind> {
        Client::actions(self)
    }
    fn area(&self, area: Area) -> AreaView {
        Client::area(self, area)
    }
    fn act(&self, actions: &[Action], dry_run: bool) -> Result<ActionResult, CallError> {
        Client::act(self, actions, dry_run)
    }
    fn undo(&self, id: &str) -> Result<ActionResult, CallError> {
        Client::undo(self, id)
    }
    fn scan(&self, what: &ScanWhat) -> Result<ActionResult, CallError> {
        Client::scan(self, what)
    }
    fn scan_stop(&self) -> Result<ActionResult, CallError> {
        Client::scan_stop(self)
    }
    fn profile_find(&self, name: &str) -> Result<Vec<FoundFolder>, CallError> {
        Client::profile_find(self, name)
    }
    fn handed(&self, name: &str) -> Result<Handed, CallError> {
        Client::handed(self, name)
    }
    fn footprint(&self) -> Result<Footprint, CallError> {
        Client::footprint(self)
    }
    fn appimage_inspect(&self, path: &str) -> Result<Result<Inspected, Reason>, CallError> {
        Client::appimage_inspect(self, path)
    }
    fn appimage_check(
        &self,
        name: Option<&str>,
    ) -> Result<Result<Vec<CheckResult>, Reason>, CallError> {
        Client::appimage_check(self, name)
    }
    fn focus_destinations(&self, app: Option<&str>) {
        Client::focus_destinations(self, app);
    }
    fn net(&self, request: &NetRequest) -> Result<NetResult, CallError> {
        Client::net(self, request)
    }
    fn net_detail(&self) -> Option<NetDetail> {
        Client::net_detail(self)
    }
}

/// The link a failed connection means, with the reason for the log.
fn link_of(err: &ConnectError) -> (Link, String) {
    let reason = err.to_string();
    let link = match err {
        ConnectError::Refused(io) if io.kind() != io::ErrorKind::NotFound => Link::Stopped,
        _ => Link::Absent,
    };
    (link, reason)
}

enum Fail {
    Connect(ConnectError),
    Dropped(String),
    Incompatible(Vec<u32>),
    Protocol(ProtocolError),
}

enum HelloReply {
    Hello(Hello),
    Incompatible(Vec<u32>),
}

/// The choice a focus thread serves; it ends when the shared generation moves on.
struct Focus {
    generation: u64,
    app: String,
}

struct Worker {
    config: CalistoConfig,
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    areas: Vec<Area>,
    focus: Option<Focus>,
}

impl Worker {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || self.stale()
    }

    /// A focus thread whose application was replaced; it must not touch the shared state.
    fn stale(&self) -> bool {
        self.stale_in(&self.shared.state())
    }

    /// [`Self::stale`] for a caller that already holds the state.
    fn stale_in(&self, state: &State) -> bool {
        self.focus
            .as_ref()
            .is_some_and(|focus| state.focus_gen != focus.generation)
    }

    fn run(self) {
        let mut attempt = 0;
        while !self.stopped() {
            if self.session(&mut attempt).is_err() || self.stopped() {
                self.nap(backoff(attempt));
                attempt = attempt.saturating_add(1);
            }
        }
    }

    fn nap(&self, total: Duration) {
        let deadline = Instant::now() + total;
        while !self.stopped() {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return;
            }
            std::thread::sleep(left.min(Duration::from_millis(50)));
        }
    }

    /// One connection's life: hello, subscribe, read until it ends. `Err` means "wait and retry".
    fn session(&self, attempt: &mut u32) -> Result<(), ()> {
        let (version, hello) = match self.negotiate() {
            Ok(found) => found,
            Err(fail) => {
                self.fail(&fail);
                return Err(());
            }
        };
        if self.stale() {
            return Ok(());
        }
        let link = link_for(version, &hello.mode);
        let actions = if link == Link::Ready {
            hello.actions.clone()
        } else {
            Vec::new()
        };
        self.shared.state().version = version;
        self.shared.set_link(link, None, actions);
        self.apply_net_detail(&hello);
        self.mark_needs_newer(version);
        self.apply_hello_states(&hello);
        if link == Link::Disabled {
            return Err(());
        }
        let wanted: Vec<Area> = self
            .areas
            .iter()
            .copied()
            .filter(|area| area.min_version() <= version)
            .filter(|area| {
                hello
                    .status(*area)
                    .is_none_or(|s| s.state != AreaState::Disabled)
            })
            .collect();
        if wanted.is_empty() {
            return Err(());
        }
        let mut wire =
            Wire::open(&self.config, READ_SLICE).map_err(|err| self.fail(&Fail::Connect(err)))?;
        wire.send(
            version,
            &Request::Subscribe {
                areas: wanted.clone(),
                app: self.focus.as_ref().map(|focus| focus.app.clone()),
            },
        )
        .map_err(|err| self.fail(&Fail::Dropped(err.to_string())))?;
        let mut last_hello = Instant::now();
        loop {
            if self.stopped() {
                return Ok(());
            }
            match wire.read() {
                Ok(Read::Message(_, message)) => {
                    if let Message::Error(err) = message {
                        self.fail(&Fail::Protocol(err));
                        return Err(());
                    }
                    // `hello` carries the area's detail, which moves with the window.
                    if wanted.contains(&Area::NetRules) && moves_window(&message) {
                        self.refresh_link(version);
                    }
                    if self.apply(&wanted, message) {
                        *attempt = 0;
                    }
                }
                Ok(Read::Pending) => {
                    if last_hello.elapsed() >= HELLO_REFRESH {
                        last_hello = Instant::now();
                        self.refresh_link(version);
                    }
                }
                Ok(Read::Closed) => {
                    self.fail(&Fail::Dropped(
                        "the service closed the connection".to_owned(),
                    ));
                    return Err(());
                }
                Err(err) => {
                    self.fail(&Fail::Dropped(err.to_string()));
                    return Err(());
                }
            }
        }
    }

    fn refresh_link(&self, version: u32) {
        if let Ok(HelloReply::Hello(hello)) = self.hello_at(version) {
            self.apply_net_detail(&hello);
            let link = link_for(version, &hello.mode);
            let actions = if link == Link::Ready {
                hello.actions
            } else {
                Vec::new()
            };
            self.shared.set_link(link, None, actions);
        }
    }

    /// Only the thread that subscribes `net_rules` writes the detail.
    fn apply_net_detail(&self, hello: &Hello) {
        if !self.areas.contains(&Area::NetRules) {
            return;
        }
        let detail = hello
            .status(Area::NetRules)
            .and_then(|status| status.detail.as_ref()?.as_str())
            .map(NetDetail::from_word);
        let changed = {
            let mut state = self.shared.state();
            let changed = state.net_detail != detail;
            state.net_detail = detail;
            changed
        };
        if changed {
            self.shared.wake();
        }
    }

    /// The newest version both sides speak: 12, then what the service lists below it.
    fn negotiate(&self) -> Result<(u32, Hello), Fail> {
        let mut version = MAX_VERSION;
        loop {
            match self.hello_at(version)? {
                HelloReply::Hello(hello) => return Ok((version, hello)),
                HelloReply::Incompatible(supported) => match highest_common(&supported, version) {
                    Some(lower) => version = lower,
                    None => return Err(Fail::Incompatible(supported)),
                },
            }
        }
    }

    fn hello_at(&self, version: u32) -> Result<HelloReply, Fail> {
        let mut wire = Wire::open(&self.config, HELLO_TIMEOUT).map_err(Fail::Connect)?;
        wire.send(version, &Request::Hello)
            .map_err(|err| Fail::Dropped(err.to_string()))?;
        match wire.read() {
            Ok(Read::Message(_, Message::Hello(hello))) => Ok(HelloReply::Hello(hello)),
            Ok(Read::Message(_, Message::Error(err)))
                if err.code == ErrorCode::IncompatibleVersion =>
            {
                Ok(HelloReply::Incompatible(err.supported_versions))
            }
            Ok(Read::Message(_, Message::Error(err))) => Err(Fail::Protocol(err)),
            Ok(Read::Message(..)) => Err(Fail::Dropped(
                "the answer to hello was not a hello".to_owned(),
            )),
            Ok(Read::Pending) => Err(Fail::Dropped("no answer to hello in time".to_owned())),
            Ok(Read::Closed) => Err(Fail::Dropped(
                "the service closed the connection".to_owned(),
            )),
            Err(err) => Err(Fail::Dropped(err.to_string())),
        }
    }

    /// Areas newer than the negotiated version read as unavailable with [`NEEDS_NEWER`].
    fn mark_needs_newer(&self, version: u32) {
        if self.stale() {
            return;
        }
        let mut changed = false;
        {
            let mut state = self.shared.state();
            for area in self.areas.iter().filter(|a| a.min_version() > version) {
                let store = state.areas.entry(*area).or_default();
                if store.reason.as_deref() != Some(NEEDS_NEWER) {
                    store.lose(AreaState::Unavailable, None, Some(NEEDS_NEWER.to_owned()));
                    changed = true;
                }
            }
        }
        if changed {
            self.shared.wake();
        }
    }

    fn apply_hello_states(&self, hello: &Hello) {
        let mut state = self.shared.state();
        if self.stale_in(&state) {
            return;
        }
        for area in &self.areas {
            if let Some(status) = hello.status(*area) {
                let store = state.areas.entry(*area).or_default();
                if status.state != AreaState::Ready {
                    store.lose(status.state.clone(), None, status.reason.clone());
                } else if store.state.is_none() {
                    store.state = Some(AreaState::Starting);
                }
            }
        }
    }

    /// Applies one message; returns true when it carried data.
    fn apply(&self, wanted: &[Area], message: Message) -> bool {
        let mut touched = true;
        {
            let mut state = self.shared.state();
            if self.stale_in(&state) {
                return false;
            }
            match message {
                Message::Snapshot {
                    area,
                    revision,
                    items,
                    ..
                } if wanted.contains(&area) => {
                    let dropped = state
                        .areas
                        .entry(area)
                        .or_default()
                        .snapshot(area, revision, items);
                    note_dropped(area, dropped);
                }
                Message::Changes {
                    area,
                    revision,
                    changes,
                } if wanted.contains(&area) => {
                    let dropped = state
                        .areas
                        .entry(area)
                        .or_default()
                        .changes(area, revision, changes);
                    note_dropped(area, dropped);
                }
                Message::Unavailable {
                    area,
                    revision,
                    reason,
                } if wanted.contains(&area) => {
                    state.areas.entry(area).or_default().lose(
                        AreaState::Unavailable,
                        Some(revision),
                        Some(reason),
                    );
                }
                _ => touched = false,
            }
        }
        if touched {
            self.shared.wake();
        }
        touched
    }

    fn fail(&self, fail: &Fail) {
        if self.stale() {
            return;
        }
        let (link, reason) = match fail {
            Fail::Connect(err) => link_of(err),
            Fail::Dropped(reason) => (Link::Stopped, reason.clone()),
            Fail::Incompatible(versions) => {
                (Link::Incompatible, format!("service versions {versions:?}"))
            }
            Fail::Protocol(err) => (
                Link::Stopped,
                format!("service error {:?}: {}", err.code, err.message),
            ),
        };
        eprintln!("calisto-client: link {link:?}: {reason}");
        self.shared.lose_areas(&self.areas);
        if self.areas.contains(&Area::NetRules) {
            self.shared.state().net_detail = None;
        }
        self.shared.set_link(link, Some(reason), Vec::new());
        self.shared.wake();
    }
}

fn link_for(version: u32, mode: &Mode) -> Link {
    match mode {
        Mode::Disabled => Link::Disabled,
        Mode::Manage if version >= 2 => Link::Ready,
        _ => Link::ReadOnly,
    }
}

/// Whether a `net_rules` message may come with a change of the area's `detail`.
fn moves_window(message: &Message) -> bool {
    match message {
        Message::Snapshot { area, .. } | Message::Unavailable { area, .. } => {
            *area == Area::NetRules
        }
        Message::Changes { area, changes, .. } => {
            *area == Area::NetRules
                && changes.iter().any(|change| match change {
                    Change::Upsert { key, .. } | Change::Remove { key } => key == PENDING_KEY,
                })
        }
        _ => false,
    }
}

fn note_dropped(area: Area, dropped: usize) {
    if dropped > 0 {
        eprintln!(
            "calisto-client: dropped {dropped} malformed item(s) of {}",
            area.name()
        );
    }
}
