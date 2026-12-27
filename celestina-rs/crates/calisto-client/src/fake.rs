//! An in-memory Calisto for previews and tests: fixtures or the approved preview data, with
//! `act`/`undo` applied to the Flatpak, portal, drift, connection, unit and AUR review items and a
//! journal that can be undone. Antivirus: `scan`, restore, move, exemptions and watched folders.
//! Network blocks are in `net`; isolated profiles, panic and `AppImage`s in `profiles`; handed documents in `handed`.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::client::{check_actions, check_scan, AreaStore, AreaView, CallError, Link, Source};
use crate::footprint::Footprint;
use crate::handed::{Handed, HandedItem};
use crate::net::{check_net, NetRequest, NetResult};
use crate::preview;
use crate::proto::{
    decode_message, valid_profile_name, Action, ActionKind, ActionResult, AppKind, AppRef, Area,
    AreaState, Bus, BusEntry, BusPolicy, CheckResult, ConnectionItem, ContextEntry,
    DestinationItem, DriftItem, Effect, EntryMode, EntryState, EnvEntry, FlatpakItem, FoundFolder,
    Inspected, Item, JournalItem, JournalState, JournalSummary, Message, NetDetail, Origin,
    OverviewItem, PendingKind, PendingReview, PermSource, Permission, PermissionItem, Reason,
    ResultStatus, ReviewItem, ReviewState, ScanWhat, SetBy, Warning,
};

mod handed;
mod jobs;
mod net;
mod profiles;
mod scans;
mod units;

const MAX_TEXT: usize = 256;
const MAX_ENV_VALUE: usize = 1024;
const UNDOABLE_RECORDS: usize = 256;

/// Flatpak override path shown in effects; the fake never writes it.
const OVERRIDE_DIR: &str = "/home/user/.local/share/flatpak/overrides";

/// The first snapshot of `area` in a JSON-lines fixture.
pub(crate) fn first_snapshot(text: &str) -> Option<(u64, Vec<Value>)> {
    text.lines()
        .find_map(|line| match decode_message(line.as_bytes()) {
            Ok((
                _,
                Message::Snapshot {
                    revision, items, ..
                },
            )) => Some((revision, items)),
            _ => None,
        })
}

pub(crate) fn store_from(area: Area, text: &str) -> AreaStore {
    let mut store = AreaStore::default();
    match first_snapshot(text) {
        Some((revision, items)) => {
            store.snapshot(area, revision, items);
        }
        None => store.lose(AreaState::Unavailable, None, None),
    }
    store
}

type Snap = (Area, String, Option<Item>);

struct Record {
    id: String,
    at: String,
    summary: Vec<JournalSummary>,
    before: Vec<Snap>,
    after: Vec<Snap>,
    state: JournalState,
    /// The panic flag before and after, when the change moved it.
    panic: Option<(bool, bool)>,
}

struct FakeState {
    link: Link,
    areas: BTreeMap<Area, AreaStore>,
    base_journal: Vec<JournalItem>,
    records: Vec<Record>,
    next_id: u32,
    focus: Option<String>,
    units: BTreeMap<String, units::UnitMeta>,
    outcome: Option<(ResultStatus, Option<Reason>)>,
    unit_actions: bool,
    /// Original paths that already hold a file, for the restore rule.
    occupied: BTreeSet<String>,
    /// The scan that waits behind the arrivals.
    queued: Option<ScanWhat>,
    /// Unix seconds the clock is stopped at; `None` reads the real one.
    clock: Option<i64>,
    window: Option<net::Window>,
    changes_made: u64,
    net_detail: Option<NetDetail>,
    panic: bool,
    x11_ready: Option<bool>,
    /// What `profile_find` answers, by name.
    folders: BTreeMap<String, Vec<FoundFolder>>,
    /// What each profile's application was handed.
    handed: BTreeMap<String, Vec<HandedItem>>,
    portal_silent: bool,
    /// What `footprint` answers; `None` answers as a service below 12.
    footprint: Option<Footprint>,
    inspected: BTreeMap<String, Result<Inspected, Reason>>,
    checked: Option<Vec<CheckResult>>,
    check_refusal: Option<Reason>,
    pending: Option<jobs::PendingJob>,
}

/// A [`Source`] with no socket. Areas not given data read as `unavailable`.
pub struct FakeSource {
    state: Mutex<FakeState>,
}

impl FakeSource {
    /// The v1 to v9 fixtures: first snapshot of every area (`overview` is the v1 one).
    #[must_use]
    pub fn from_fixtures() -> FakeSource {
        let files = [
            (
                Area::Overview,
                include_str!("../fixtures/v1/overview.jsonl"),
            ),
            (
                Area::Vulnerabilities,
                include_str!("../fixtures/v1/vulnerabilities.jsonl"),
            ),
            (Area::Sensors, include_str!("../fixtures/v1/sensors.jsonl")),
            (
                Area::Permissions,
                include_str!("../fixtures/v1/permissions.jsonl"),
            ),
            (Area::Reviews, include_str!("../fixtures/v1/reviews.jsonl")),
            (
                Area::Listeners,
                include_str!("../fixtures/v1/listeners.jsonl"),
            ),
            (
                Area::Services,
                include_str!("../fixtures/v5/services.jsonl"),
            ),
            (Area::Drift, include_str!("../fixtures/v1/drift.jsonl")),
            (
                Area::NetRules,
                include_str!("../fixtures/v6/net_rules.jsonl"),
            ),
            (Area::Scans, include_str!("../fixtures/v7/scans.jsonl")),
            (
                Area::Quarantine,
                include_str!("../fixtures/v7/quarantine.jsonl"),
            ),
            (
                Area::Profiles,
                include_str!("../fixtures/v8/profiles.jsonl"),
            ),
            (
                Area::ProfileCandidates,
                include_str!("../fixtures/v8/profile_candidates.jsonl"),
            ),
            (
                Area::Appimages,
                include_str!("../fixtures/v9/appimages.jsonl"),
            ),
            (Area::Flatpak, include_str!("../fixtures/v2/flatpak.jsonl")),
            (Area::Journal, include_str!("../fixtures/v2/journal.jsonl")),
            (
                Area::Connections,
                include_str!("../fixtures/v3/connections.jsonl"),
            ),
            (
                Area::Destinations,
                include_str!("../fixtures/v3/destinations.jsonl"),
            ),
            (
                Area::AurPending,
                include_str!("../fixtures/v4/aur_pending.jsonl"),
            ),
        ];
        let areas = files
            .into_iter()
            .map(|(area, text)| (area, store_from(area, text)))
            .collect();
        let source = FakeSource::with_areas(areas);
        source.lock().folders = profiles::load_folders(
            "{\"name\":\"mpv\",\"folders\":[{\"path\":\"/home/u/.config/mpv\",\"why\":\"name matches the entry name in ~/.config\"}]}",
        );
        source
    }

    /// The data of the approved Barita preview: 22 vulnerabilities, 3 drift items, 29 portal
    /// permissions without an app, 7 leftover overrides, the Lutris override and so on.
    #[must_use]
    pub fn preview() -> FakeSource {
        let source = FakeSource::with_areas(preview::build());
        {
            let mut state = source.lock();
            state.units = units::load(include_str!("../preview/units.jsonl"));
            state.folders = profiles::load_folders(include_str!("../preview/found_folders.jsonl"));
        }
        source
    }

    /// The next real (not dry-run) unit, antivirus, profile or `AppImage` `act`, or `undo` of one, answers `outcome` and
    /// changes nothing; for tests of `denied`, `no_agent`, `failed` and `changed_since`. `None`
    /// clears it.
    pub fn set_outcome(&self, outcome: Option<(ResultStatus, Option<Reason>)>) {
        self.lock().outcome = outcome;
    }

    /// What `appimage_inspect` answers for `path`; an unknown path is `not_appimage`.
    pub fn set_inspected(&self, path: &str, answer: Result<Inspected, Reason>) {
        self.lock().inspected.insert(path.to_owned(), answer);
    }

    /// What `appimage_check` answers, instead of the items' `update` fields.
    pub fn set_checked(&self, results: Vec<CheckResult>) {
        self.lock().checked = Some(results);
    }

    /// Makes `appimage_check` refuse, or answer again (`None`).
    pub fn set_check_refusal(&self, reason: Option<Reason>) {
        self.lock().check_refusal = reason;
    }

    /// Moves the running `AppImage` job to its next phase; after `switch` it is done.
    pub fn advance_job(&self) {
        self.lock().advance();
    }

    /// Ends the running `AppImage` job with `last_failure`.
    pub fn fail_job(&self, reason: Reason) {
        self.lock().fail(reason);
    }

    /// Ends the running `AppImage` job with a key review waiting.
    pub fn review_job(&self) {
        self.lock().leave_review();
    }

    /// What the application of profile `name` has been handed, instead of the preview's.
    pub fn set_handed(&self, name: &str, items: Vec<HandedItem>) {
        self.lock().handed.insert(name.to_owned(), items);
    }

    /// The programs for an own X server: there, missing, or (`None`) a service below v11.
    pub fn set_x11_ready(&self, ready: Option<bool>) {
        let mut state = self.lock();
        state.x11_ready = ready;
        state.recount_isolation();
    }

    /// What `footprint` answers; `None` answers as a service that does not speak it.
    pub fn set_footprint(&self, footprint: Option<Footprint>) {
        self.lock().footprint = footprint;
    }

    /// The document portal stops answering (`true`), or answers again.
    pub fn set_portal_silent(&self, silent: bool) {
        self.lock().portal_silent = silent;
    }

    /// Files arrive and are looked at (`true`), or that job ends and the waiting scan starts.
    pub fn set_arriving(&self, arriving: bool) {
        self.lock().arrivals(arriving);
    }

    /// A restore to `path` finds a file there and goes to `name (devuelto).ext` instead.
    pub fn set_occupied(&self, path: &str) {
        self.lock().occupied.insert(path.to_owned());
    }

    fn with_areas(mut areas: BTreeMap<Area, AreaStore>) -> FakeSource {
        let base_journal: Vec<JournalItem> = areas
            .get(&Area::Journal)
            .map(|store| {
                store
                    .items
                    .values()
                    .filter_map(|item| match item {
                        Item::Journal(item) => Some(item.clone()),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        let next_id = base_journal
            .iter()
            .filter_map(|item| item.key.strip_prefix("j-")?.parse::<u32>().ok())
            .max()
            .map_or(1, |n| n + 1);
        areas.entry(Area::Journal).or_insert_with(|| {
            let mut store = AreaStore::default();
            store.snapshot(Area::Journal, 1, Vec::new());
            store
        });
        let source = FakeSource {
            state: Mutex::new(FakeState {
                link: Link::Ready,
                areas,
                base_journal,
                records: Vec::new(),
                next_id,
                focus: None,
                units: BTreeMap::new(),
                outcome: None,
                unit_actions: true,
                occupied: BTreeSet::new(),
                queued: None,
                clock: None,
                window: None,
                changes_made: 0,
                net_detail: None,
                panic: false,
                x11_ready: Some(true),
                folders: BTreeMap::new(),
                handed: handed::load_documents(include_str!("../preview/handed.jsonl")),
                portal_silent: false,
                footprint: Some(Footprint {
                    observing: true,
                    since: None,
                    items: Vec::new(),
                }),
                inspected: BTreeMap::new(),
                checked: None,
                check_refusal: None,
                pending: None,
            }),
        };
        source.lock().recount_isolation();
        source
    }

    /// The same source with another link, to see how a page reads when actions are off.
    #[must_use]
    pub fn with_link(self, link: Link) -> FakeSource {
        self.lock().link = link;
        self
    }

    /// The same source as a v4 Calisto: `actions()` lists no unit kind, so a page reads Inicio as
    /// look-only.
    #[must_use]
    pub fn without_unit_actions(self) -> FakeSource {
        self.lock().unit_actions = false;
        self
    }

    /// Simulates the package of a pending review being edited after Calisto listed it: its content
    /// hash changes, so an approval of the hash the person read is refused with `changed`. False
    /// when no review waits for `pkgbase`.
    pub fn edit_pending(&self, pkgbase: &str) -> bool {
        let mut state = self.lock();
        let Some(store) = state.areas.get_mut(&Area::AurPending) else {
            return false;
        };
        let Some(Item::AurPending(review)) = store.items.get_mut(pkgbase) else {
            return false;
        };
        let last = if review.content_hash.ends_with('0') {
            '1'
        } else {
            '0'
        };
        review.content_hash.pop();
        review.content_hash.push(last);
        store.revision += 1;
        true
    }

    fn lock(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Source for FakeSource {
    fn link(&self) -> Link {
        self.lock().link
    }

    fn actions(&self) -> Vec<ActionKind> {
        let state = self.lock();
        if state.link == Link::Ready {
            let mut kinds = vec![
                ActionKind::FlatpakEntry,
                ActionKind::FlatpakBus,
                ActionKind::FlatpakEnv,
                ActionKind::FlatpakReset,
                ActionKind::PortalSet,
                ActionKind::PortalDelete,
                ActionKind::DriftAck,
                ActionKind::ConnectionNotify,
                ActionKind::DestinationAck,
                ActionKind::AurApprove,
                ActionKind::AurReject,
                ActionKind::QuarantineRestore,
                ActionKind::QuarantineMove,
                ActionKind::ScanAllowRevoke,
                ActionKind::ScanPathAdd,
                ActionKind::ScanPathRemove,
                ActionKind::ProfileCreate,
                ActionKind::ProfileSet,
                ActionKind::ProfilePath,
                ActionKind::ProfilePortal,
                ActionKind::ProfileBus,
                ActionKind::ProfileRemove,
                ActionKind::Panic,
                ActionKind::AppimageRollback,
                ActionKind::AppimageRemove,
                ActionKind::AppimageKeyAccept,
                ActionKind::AppimageKeyReject,
                ActionKind::AppimageDismiss,
                ActionKind::AppimageInstall,
                ActionKind::AppimageUpdate,
                ActionKind::AppimageCancel,
                ActionKind::HandedWithdraw,
            ];
            if state.unit_actions {
                kinds.extend([
                    ActionKind::UnitDisable,
                    ActionKind::UnitMask,
                    ActionKind::UnitStop,
                ]);
            }
            kinds
        } else {
            Vec::new()
        }
    }

    fn area(&self, area: Area) -> AreaView {
        let mut state = self.lock();
        state.expire_window();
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

    fn net(&self, request: &NetRequest) -> Result<NetResult, CallError> {
        check_net(request)?;
        self.lock().net(request)
    }

    fn net_detail(&self) -> Option<NetDetail> {
        let mut state = self.lock();
        state.expire_window();
        state.net_detail.clone()
    }

    fn focus_destinations(&self, app: Option<&str>) {
        self.lock().focus = app.map(str::to_owned);
    }

    fn act(&self, actions: &[Action], dry_run: bool) -> Result<ActionResult, CallError> {
        check_actions(actions)?;
        let mut state = self.lock();
        if state.link != Link::Ready {
            return Ok(refusal(Reason::Disabled, dry_run));
        }
        if actions
            .iter()
            .any(|a| matches!(a, Action::HandedWithdraw { .. }))
        {
            return state.withdraw(actions, dry_run);
        }
        if let [action @ (Action::AppimageInstall { .. }
        | Action::AppimageUpdate { .. }
        | Action::AppimageCancel { .. })] = actions
        {
            return Ok(state.act_job(action, dry_run));
        }
        if actions.iter().any(|a| a.kind().min_version() >= 8) {
            return Ok(state.act_isolation(actions, dry_run));
        }
        if actions.iter().any(Action::is_antivirus) {
            return Ok(state.act_scans(actions, dry_run));
        }
        if actions.iter().any(|action| action.unit().is_some()) {
            return Ok(state.act_units(actions, dry_run));
        }
        let mut work = Work::take(&state);
        let before = work.clone();
        let mut warnings = Vec::new();
        for action in actions {
            if let Err(reason) = work.apply(action) {
                return Ok(refusal(reason, dry_run));
            }
            if is_broad_grant(action) && !warnings.contains(&Warning::Broad) {
                warnings.push(Warning::Broad);
            }
        }
        let (snaps_before, snaps_after) = before.diff(&work);
        if snaps_before.is_empty() {
            return Ok(done(
                ResultStatus::Already,
                dry_run,
                None,
                Vec::new(),
                Vec::new(),
            ));
        }
        let effects = effects_of(&snaps_before, &snaps_after);
        if dry_run {
            return Ok(done(ResultStatus::Applied, true, None, warnings, effects));
        }
        work.put(&mut state);
        let id = state.record(summary_of(actions), snaps_before, snaps_after);
        Ok(done(
            ResultStatus::Applied,
            false,
            Some(id),
            warnings,
            effects,
        ))
    }

    fn appimage_inspect(&self, path: &str) -> Result<Result<Inspected, Reason>, CallError> {
        crate::client::check_appimage_path(path)?;
        let state = self.lock();
        if !matches!(state.link, Link::ReadOnly | Link::Ready) {
            return Err(CallError::Unreachable(state.link));
        }
        Ok(state
            .inspected
            .get(path)
            .cloned()
            .unwrap_or(Err(Reason::NotAppimage)))
    }

    fn appimage_check(
        &self,
        name: Option<&str>,
    ) -> Result<Result<Vec<CheckResult>, Reason>, CallError> {
        crate::client::check_appimage_name(name)?;
        let state = self.lock();
        if !matches!(state.link, Link::ReadOnly | Link::Ready) {
            return Err(CallError::Unreachable(state.link));
        }
        Ok(match &state.check_refusal {
            Some(reason) => Err(reason.clone()),
            None => Ok(state.checked_for(name)),
        })
    }

    fn footprint(&self) -> Result<Footprint, CallError> {
        let state = self.lock();
        if !matches!(state.link, Link::ReadOnly | Link::Ready) {
            return Err(CallError::Unreachable(state.link));
        }
        state
            .footprint
            .clone()
            .ok_or(CallError::Invalid(crate::NEEDS_NEWER))
    }

    fn handed(&self, name: &str) -> Result<Handed, CallError> {
        let state = self.lock();
        if !matches!(state.link, Link::ReadOnly | Link::Ready) {
            return Err(CallError::Unreachable(state.link));
        }
        state.handed(name)
    }

    fn profile_find(&self, name: &str) -> Result<Vec<FoundFolder>, CallError> {
        let state = self.lock();
        if !matches!(state.link, Link::ReadOnly | Link::Ready) {
            return Err(CallError::Unreachable(state.link));
        }
        let known = valid_profile_name(name)
            .then(|| state.find_folders(name))
            .flatten();
        known.ok_or(CallError::Invalid("no profile or candidate of that name"))
    }

    fn scan(&self, what: &ScanWhat) -> Result<ActionResult, CallError> {
        check_scan(what)?;
        let mut state = self.lock();
        if !state.hears_scans() {
            return Ok(refusal(Reason::Disabled, false));
        }
        Ok(state.begin_scan(what))
    }

    fn scan_stop(&self) -> Result<ActionResult, CallError> {
        let mut state = self.lock();
        if !state.hears_scans() {
            return Ok(refusal(Reason::Disabled, false));
        }
        Ok(state.end_scan())
    }

    fn undo(&self, id: &str) -> Result<ActionResult, CallError> {
        let mut state = self.lock();
        if state.link != Link::Ready {
            return Ok(refusal(Reason::Disabled, false));
        }
        let Some(index) = state.records.iter().position(|record| record.id == id) else {
            return Ok(refusal(Reason::InvalidTarget, false));
        };
        if state.records[index]
            .summary
            .iter()
            .any(|s| s.unit.is_some() || s.kind.min_version() >= 7)
        {
            if let Some(result) = state.injected() {
                return Ok(result);
            }
        }
        let (before, after, summary) = {
            let record = &state.records[index];
            (
                record.before.clone(),
                record.after.clone(),
                record.summary.clone(),
            )
        };
        let panic = state.records[index].panic;
        let back = panic.is_none_or(|(was, _)| state.panic == was);
        if state.records[index].state == JournalState::Undone || (state.holds(&before) && back) {
            return Ok(done(
                ResultStatus::Already,
                false,
                None,
                Vec::new(),
                Vec::new(),
            ));
        }
        if !state.holds(&after) || panic.is_some_and(|(_, now)| state.panic != now) {
            return Ok(refusal(Reason::ChangedSince, false));
        }
        let mut effects = effects_of(&after, &before);
        if let Some((was, now)) = panic {
            effects.push(Effect::Panic {
                before: now,
                after: was,
            });
            state.panic = was;
        }
        state.restore(&before);
        state.records[index].state = JournalState::Undone;
        let new_id = state.record(summary, after, before);
        if let Some(record) = state.records.last_mut() {
            record.panic = panic.map(|(was, now)| (now, was));
        }
        Ok(done(
            ResultStatus::Applied,
            false,
            Some(new_id),
            Vec::new(),
            effects,
        ))
    }
}

fn refusal(reason: Reason, dry_run: bool) -> ActionResult {
    ActionResult {
        status: ResultStatus::Refused,
        dry_run,
        undo_id: None,
        reason: Some(reason),
        protected_by: Vec::new(),
        warnings: Vec::new(),
        effects: Vec::new(),
        job: None,
    }
}

fn done(
    status: ResultStatus,
    dry_run: bool,
    undo_id: Option<String>,
    warnings: Vec<Warning>,
    effects: Vec<Effect>,
) -> ActionResult {
    ActionResult {
        status,
        dry_run,
        undo_id,
        reason: None,
        protected_by: Vec::new(),
        warnings,
        effects,
        job: None,
    }
}

impl FakeState {
    fn record(
        &mut self,
        summary: Vec<JournalSummary>,
        before: Vec<Snap>,
        after: Vec<Snap>,
    ) -> String {
        let id = format!("j-{:06}", self.next_id);
        self.next_id += 1;
        self.records.push(Record {
            id: id.clone(),
            at: now_rfc3339(),
            summary,
            before,
            after,
            state: JournalState::Applied,
            panic: None,
        });
        self.refresh_journal();
        id
    }

    fn refresh_journal(&mut self) {
        let newest = self.records.len().saturating_sub(UNDOABLE_RECORDS);
        let mut items: Vec<Value> = self
            .base_journal
            .iter()
            .filter_map(|item| serde_json::to_value(item).ok())
            .collect();
        items.extend(self.records.iter().enumerate().filter_map(|(i, record)| {
            let item = JournalItem {
                key: record.id.clone(),
                at: record.at.clone(),
                summary: record.summary.clone(),
                state: record.state.clone(),
                undoable: record.state == JournalState::Applied && i >= newest,
            };
            serde_json::to_value(item).ok()
        }));
        let store = self.areas.entry(Area::Journal).or_default();
        let revision = store.revision + 1;
        store.snapshot(Area::Journal, revision, items);
    }

    fn holds(&self, snaps: &[Snap]) -> bool {
        // The isolation counters of `overview` move on their own.
        let plain = |item: Option<&Item>| {
            item.cloned().map(|mut item| {
                if let Item::Overview(overview) = &mut item {
                    overview.profiles = None;
                    overview.appimages = None;
                }
                item
            })
        };
        snaps.iter().all(|(area, key, item)| {
            plain(self.areas.get(area).and_then(|s| s.items.get(key))) == plain(item.as_ref())
        })
    }

    fn restore(&mut self, snaps: &[Snap]) {
        for (area, key, item) in snaps {
            let store = self.areas.entry(*area).or_default();
            match item {
                Some(item) => store.items.insert(key.clone(), item.clone()),
                None => store.items.remove(key),
            };
            store.revision += 1;
        }
        self.recount_isolation();
    }
}

/// The areas an action can change, typed.
#[derive(Clone)]
struct Work {
    flatpak: BTreeMap<String, FlatpakItem>,
    perms: BTreeMap<String, PermissionItem>,
    drift: BTreeMap<String, DriftItem>,
    connections: BTreeMap<String, ConnectionItem>,
    destinations: BTreeMap<String, DestinationItem>,
    overview: BTreeMap<String, OverviewItem>,
    reviews: BTreeMap<String, ReviewItem>,
    pending: BTreeMap<String, PendingReview>,
}

impl Work {
    fn take(state: &FakeState) -> Work {
        let mut work = Work {
            flatpak: BTreeMap::new(),
            perms: BTreeMap::new(),
            drift: BTreeMap::new(),
            connections: BTreeMap::new(),
            destinations: BTreeMap::new(),
            overview: BTreeMap::new(),
            reviews: BTreeMap::new(),
            pending: BTreeMap::new(),
        };
        for store in state.areas.values() {
            for item in store.items.values() {
                match item {
                    Item::Flatpak(i) => {
                        work.flatpak.insert(i.key.clone(), i.clone());
                    }
                    Item::Permission(i) => {
                        work.perms.insert(i.key.clone(), i.clone());
                    }
                    Item::Drift(i) => {
                        work.drift.insert(i.key.clone(), i.clone());
                    }
                    Item::Connection(i) => {
                        work.connections.insert(i.key.clone(), i.clone());
                    }
                    Item::Destination(i) => {
                        work.destinations.insert(i.key.clone(), i.clone());
                    }
                    Item::Overview(i) => {
                        work.overview.insert(i.key.clone(), i.clone());
                    }
                    Item::Review(i) => {
                        work.reviews.insert(i.key.clone(), i.clone());
                    }
                    Item::AurPending(i) => {
                        work.pending.insert(i.key.clone(), i.clone());
                    }
                    _ => {}
                }
            }
        }
        work
    }

    /// Writes the three maps back into their stores.
    fn put(self, state: &mut FakeState) {
        replace(
            state,
            Area::Flatpak,
            self.flatpak.into_values().map(Item::Flatpak).collect(),
        );
        replace(
            state,
            Area::Permissions,
            self.perms.into_values().map(Item::Permission).collect(),
        );
        replace(
            state,
            Area::Drift,
            self.drift.into_values().map(Item::Drift).collect(),
        );
        replace(
            state,
            Area::Connections,
            self.connections
                .into_values()
                .map(Item::Connection)
                .collect(),
        );
        replace(
            state,
            Area::Destinations,
            self.destinations
                .into_values()
                .map(Item::Destination)
                .collect(),
        );
        replace(
            state,
            Area::Overview,
            self.overview.into_values().map(Item::Overview).collect(),
        );
        replace(
            state,
            Area::Reviews,
            self.reviews.into_values().map(Item::Review).collect(),
        );
        replace(
            state,
            Area::AurPending,
            self.pending.into_values().map(Item::AurPending).collect(),
        );
    }

    /// The keys that differ between `self` and `other`, as before and after snapshots.
    fn diff(&self, other: &Work) -> (Vec<Snap>, Vec<Snap>) {
        let mut before = Vec::new();
        let mut after = Vec::new();
        diff_map(
            Area::Flatpak,
            &self.flatpak,
            &other.flatpak,
            Item::Flatpak,
            &mut before,
            &mut after,
        );
        diff_map(
            Area::Permissions,
            &self.perms,
            &other.perms,
            Item::Permission,
            &mut before,
            &mut after,
        );
        diff_map(
            Area::Drift,
            &self.drift,
            &other.drift,
            Item::Drift,
            &mut before,
            &mut after,
        );
        diff_map(
            Area::Connections,
            &self.connections,
            &other.connections,
            Item::Connection,
            &mut before,
            &mut after,
        );
        diff_map(
            Area::Destinations,
            &self.destinations,
            &other.destinations,
            Item::Destination,
            &mut before,
            &mut after,
        );
        diff_map(
            Area::Overview,
            &self.overview,
            &other.overview,
            Item::Overview,
            &mut before,
            &mut after,
        );
        // The approval comes before the dropped review, as in Calisto's effects.
        diff_map(
            Area::Reviews,
            &self.reviews,
            &other.reviews,
            Item::Review,
            &mut before,
            &mut after,
        );
        diff_map(
            Area::AurPending,
            &self.pending,
            &other.pending,
            Item::AurPending,
            &mut before,
            &mut after,
        );
        (before, after)
    }

    fn apply(&mut self, action: &Action) -> Result<(), Reason> {
        let bad = |()| Reason::InvalidTarget;
        match action {
            Action::FlatpakEntry {
                app,
                permission,
                entry,
                mode,
                state,
            } => {
                check_text(app).map_err(bad)?;
                check_name(entry).map_err(bad)?;
                if *permission == Permission::Persistent && *state == EntryState::Deny {
                    return Err(Reason::InvalidTarget);
                }
                let item = self.override_of(app);
                set_entry(
                    item,
                    permission,
                    entry,
                    mode.as_ref(),
                    state,
                    app == "global",
                );
                self.settle(app);
            }
            Action::FlatpakBus {
                app,
                bus,
                name,
                policy,
            } => {
                check_text(app).map_err(bad)?;
                check_name(name).map_err(bad)?;
                let item = self.override_of(app);
                set_bus(item, bus, name, policy);
                self.settle(app);
            }
            Action::FlatpakEnv { app, name, value } => {
                check_text(app).map_err(bad)?;
                check_name(name).map_err(bad)?;
                if let Some(value) = value {
                    check_env_value(value).map_err(bad)?;
                }
                let item = self.override_of(app);
                set_env(item, name, value.as_deref());
                self.settle(app);
            }
            Action::FlatpakReset { app } => {
                check_text(app).map_err(bad)?;
                if let Some(item) = self.flatpak.get_mut(app) {
                    reset(item);
                }
                self.settle(app);
            }
            Action::PortalSet {
                table,
                id,
                app,
                value,
            } => {
                check_value(table).map_err(bad)?;
                check_value(id).map_err(bad)?;
                check_value(app).map_err(bad)?;
                for word in value {
                    check_value(word).map_err(bad)?;
                }
                let key = portal_key(table, id, app);
                let name = self
                    .flatpak
                    .get(app)
                    .map_or_else(|| app.clone(), |item| item.app.name.clone());
                let item = self
                    .perms
                    .entry(key.clone())
                    .or_insert_with(|| PermissionItem {
                        key,
                        app: AppRef {
                            kind: if app.is_empty() {
                                AppKind::Unknown
                            } else {
                                AppKind::Flatpak
                            },
                            id: app.clone(),
                            name,
                            exe: None,
                            unit: None,
                            package: None,
                        },
                        source: PermSource::Portal,
                        permission: table.clone(),
                        value: Vec::new(),
                        value_more: 0,
                        set_by: SetBy::User,
                        broad: false,
                        installed: !app.is_empty(),
                    });
                item.value.clone_from(value);
                item.set_by = SetBy::User;
            }
            Action::PortalDelete { table, id, app } => {
                check_value(table).map_err(bad)?;
                check_value(id).map_err(bad)?;
                check_value(app).map_err(bad)?;
                let prefix = format!("portal:{table}:{id}:");
                self.perms.retain(|key, _| {
                    let hit = if app.is_empty() {
                        key.starts_with(&prefix)
                    } else {
                        *key == portal_key(table, id, app)
                    };
                    !hit
                });
            }
            Action::DriftAck { key } => {
                if self.drift.remove(key).is_none() {
                    return Err(Reason::InvalidTarget);
                }
            }
            Action::ConnectionNotify { app, on } => {
                check_text(app).map_err(bad)?;
                let item = self.connections.get_mut(app).ok_or(Reason::InvalidTarget)?;
                item.notify = on.unwrap_or(item.notify_default);
            }
            Action::DestinationAck { app, keys } => {
                check_text(app).map_err(bad)?;
                self.acknowledge(app, keys.as_deref()).map_err(bad)?;
            }
            Action::AurApprove {
                pkgbase,
                content_hash,
                typed,
            } => self.approve(pkgbase, content_hash, typed.as_deref())?,
            Action::AurReject {
                pkgbase,
                content_hash,
            } => {
                self.checked(pkgbase, content_hash)?;
                self.pending.remove(pkgbase);
            }
            // Units, antivirus and isolation have their own paths.
            _ => return Err(Reason::InvalidTarget),
        }
        Ok(())
    }

    /// The pending review of `pkgbase` when the hash is the one the person read.
    fn checked(&self, pkgbase: &str, content_hash: &str) -> Result<&PendingReview, Reason> {
        let review = self.pending.get(pkgbase).ok_or(Reason::NotPending)?;
        if review.content_hash == content_hash {
            Ok(review)
        } else {
            Err(Reason::Changed)
        }
    }

    /// Writes the approval a terminal review writes and drops the pending review.
    fn approve(
        &mut self,
        pkgbase: &str,
        content_hash: &str,
        typed: Option<&str>,
    ) -> Result<(), Reason> {
        let review = self.checked(pkgbase, content_hash)?.clone();
        if review.needs_terminal() {
            return Err(Reason::InvalidTarget);
        }
        if review.is_serious() && typed != Some(pkgbase) {
            return Err(Reason::TypedMismatch);
        }
        let item = self
            .reviews
            .entry(pkgbase.to_owned())
            .or_insert_with(|| ReviewItem {
                key: pkgbase.to_owned(),
                pkgbase: pkgbase.to_owned(),
                installed: None,
                approved: None,
                approved_at: None,
                state: ReviewState::Never,
                accepted: Vec::new(),
                network_in_build: false,
                payload: Vec::new(),
            });
        item.approved = Some(review.version.clone());
        item.approved_at = Some(now_rfc3339());
        item.state = ReviewState::Approved;
        if review.kind == PendingKind::Gate {
            item.accepted.clear();
        }
        for warning in &review.warnings {
            if !item.accepted.contains(&warning.rule) {
                item.accepted.push(warning.rule.clone());
            }
        }
        for kind in &review.payload_kinds {
            if !item.payload.contains(kind) {
                item.payload.push(kind.clone());
            }
        }
        self.pending.remove(pkgbase);
        Ok(())
    }

    /// Clears `new` on the application's destinations (the listed keys, or all) and lowers the
    /// counters that count them.
    fn acknowledge(&mut self, app: &str, keys: Option<&[String]>) -> Result<(), ()> {
        if !self.connections.contains_key(app) {
            return Err(());
        }
        if let Some(keys) = keys {
            for key in keys {
                if self.destinations.get(key).is_none_or(|d| d.app != app) {
                    return Err(());
                }
            }
        }
        let mut cleared: u32 = 0;
        for item in self.destinations.values_mut() {
            let wanted = item.app == app && keys.is_none_or(|keys| keys.contains(&item.key));
            if wanted && item.new {
                item.new = false;
                cleared = cleared.saturating_add(1);
            }
        }
        if let Some(connection) = self.connections.get_mut(app) {
            connection.new = connection.new.saturating_sub(cleared);
        }
        for overview in self.overview.values_mut() {
            if let Some(counts) = overview.connections.as_mut() {
                counts.new = counts.new.saturating_sub(cleared);
            }
        }
        Ok(())
    }

    /// The override item of `app`, created as a leftover when none exists.
    fn override_of(&mut self, app: &str) -> &mut FlatpakItem {
        self.flatpak
            .entry(app.to_owned())
            .or_insert_with(|| FlatpakItem {
                key: app.to_owned(),
                app: AppRef {
                    kind: if app == "global" {
                        AppKind::Unknown
                    } else {
                        AppKind::Flatpak
                    },
                    id: app.to_owned(),
                    name: app.to_owned(),
                    exe: None,
                    unit: None,
                    package: None,
                },
                installed: false,
                version: None,
                runtime: None,
                has_override: false,
                context: Vec::new(),
                bus: Vec::new(),
                env: Vec::new(),
                raw: None,
                raw_truncated: false,
            })
    }

    /// Recomputes `has_override` and `raw`; a leftover with no override left disappears.
    fn settle(&mut self, app: &str) {
        let Some(item) = self.flatpak.get_mut(app) else {
            return;
        };
        refresh(item);
        if !item.installed && !item.has_override {
            self.flatpak.remove(app);
        }
    }
}

fn replace(state: &mut FakeState, area: Area, items: Vec<Item>) {
    let store = state.areas.entry(area).or_default();
    store.items = items
        .into_iter()
        .map(|item| (item.key().to_owned(), item))
        .collect();
    store.revision += 1;
    store.state = Some(AreaState::Ready);
}

fn diff_map<T: PartialEq + Clone>(
    area: Area,
    old: &BTreeMap<String, T>,
    new: &BTreeMap<String, T>,
    wrap: fn(T) -> Item,
    before: &mut Vec<Snap>,
    after: &mut Vec<Snap>,
) {
    let keys: std::collections::BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    for key in keys {
        let (a, b) = (old.get(key), new.get(key));
        if a != b {
            before.push((area, key.clone(), a.cloned().map(wrap)));
            after.push((area, key.clone(), b.cloned().map(wrap)));
        }
    }
}

fn effects_of(before: &[Snap], after: &[Snap]) -> Vec<Effect> {
    let mut effects: Vec<Effect> = before
        .iter()
        .zip(after)
        .flat_map(|((area, key, old), (_, _, new))| match area {
            Area::Scans => scans::path_effects(old.as_ref(), new.as_ref()),
            Area::Quarantine => scans::quarantine_effects(key, old.as_ref(), new.as_ref())
                .into_iter()
                .collect(),
            Area::Profiles => profiles::profile_effects(key, old.as_ref(), new.as_ref()),
            Area::Appimages => profiles::appimage_effects(key, old.as_ref(), new.as_ref()),
            _ => effect_of(*area, key, old, new).into_iter().collect(),
        })
        .collect();
    // A moved file is listed before its exemption, as the service does.
    effects.sort_by_key(|effect| !matches!(effect, Effect::Quarantine { .. }));
    effects
}

fn effect_of(area: Area, key: &str, old: &Option<Item>, new: &Option<Item>) -> Option<Effect> {
    match area {
        Area::Flatpak => Some(Effect::FlatpakOverride {
            app: key.to_owned(),
            path: format!("{OVERRIDE_DIR}/{key}"),
            before: raw_of(old.as_ref()),
            after: raw_of(new.as_ref()),
        }),
        Area::Permissions => {
            let value = |item: Option<&Item>| match item {
                Some(Item::Permission(p)) => Some(p.value.clone()),
                _ => None,
            };
            let sample = new.as_ref().or(old.as_ref());
            let Some(Item::Permission(p)) = sample else {
                return None;
            };
            let mut parts = key.splitn(4, ':');
            let (_, table, id) = (
                parts.next(),
                parts.next().unwrap_or_default(),
                parts.next().unwrap_or_default(),
            );
            Some(Effect::Portal {
                table: table.to_owned(),
                id: id.to_owned(),
                app: p.app.id.clone(),
                before: value(old.as_ref()),
                after: value(new.as_ref()),
            })
        }
        Area::Drift => Some(Effect::Drift {
            key: key.to_owned(),
        }),
        Area::Services => units::effect_between(old.as_ref(), new.as_ref()),
        Area::Reviews => match new {
            Some(Item::Review(r)) => Some(Effect::AurApproval {
                pkgbase: key.to_owned(),
                version: r.approved.clone().unwrap_or_default(),
                accepted: r.accepted.clone(),
                payload: r.payload.clone(),
            }),
            _ => None,
        },
        Area::AurPending => Some(Effect::AurPending {
            pkgbase: key.to_owned(),
        }),
        _ => None,
    }
}

fn raw_of(item: Option<&Item>) -> Option<String> {
    match item {
        Some(Item::Flatpak(item)) => item.raw.clone(),
        _ => None,
    }
}

fn summary_of(actions: &[Action]) -> Vec<JournalSummary> {
    actions
        .iter()
        .map(|action| JournalSummary {
            kind: action.kind(),
            app: match action {
                Action::FlatpakEntry { app, .. }
                | Action::FlatpakBus { app, .. }
                | Action::FlatpakEnv { app, .. }
                | Action::FlatpakReset { app }
                | Action::PortalSet { app, .. }
                | Action::PortalDelete { app, .. } => Some(app.clone()),
                Action::ConnectionNotify { app, .. } | Action::DestinationAck { app, .. } => {
                    Some(app.clone())
                }
                Action::AurApprove { pkgbase, .. } | Action::AurReject { pkgbase, .. } => {
                    Some(pkgbase.clone())
                }
                Action::ProfileCreate { entry } => Some(entry.clone()),
                other => other
                    .profile_name()
                    .or_else(|| other.appimage_name())
                    .map(str::to_owned),
            },
            unit: action
                .unit()
                .map(|(scope, unit)| units::key_of(scope, unit)),
        })
        .collect()
}

fn portal_key(table: &str, id: &str, app: &str) -> String {
    format!("portal:{table}:{id}:{app}")
}

fn check_text(text: &str) -> Result<(), ()> {
    if text.is_empty() {
        return Err(());
    }
    check_value(text)
}

/// Entry, bus and variable names: no backslash on top of the value rules.
fn check_name(text: &str) -> Result<(), ()> {
    if text.contains('\\') {
        return Err(());
    }
    check_text(text)
}

/// An environment value may hold `;` and runs to 1024 bytes.
fn check_env_value(text: &str) -> Result<(), ()> {
    if text.len() > MAX_ENV_VALUE || text.contains('\\') || text.chars().any(char::is_control) {
        return Err(());
    }
    Ok(())
}

fn check_value(text: &str) -> Result<(), ()> {
    if text.len() > MAX_TEXT || text.contains(';') || text.chars().any(char::is_control) {
        return Err(());
    }
    Ok(())
}

/// Entries DESIGN.md section 6.4 calls broad.
#[must_use]
pub fn is_broad_entry(permission: &Permission, entry: &str) -> bool {
    match permission {
        Permission::Filesystems => matches!(entry, "host" | "home"),
        Permission::Devices => entry == "all",
        Permission::Sockets => matches!(entry, "x11" | "session-bus" | "system-bus"),
        _ => false,
    }
}

fn is_broad_grant(action: &Action) -> bool {
    matches!(action, Action::FlatpakEntry { permission, entry, state: EntryState::Grant, .. } if is_broad_entry(permission, entry))
}

fn set_entry(
    item: &mut FlatpakItem,
    permission: &Permission,
    entry: &str,
    mode: Option<&EntryMode>,
    state: &EntryState,
    global: bool,
) {
    let position = item
        .context
        .iter()
        .position(|e| e.permission == *permission && e.entry == entry);
    let broad = is_broad_entry(permission, entry);
    match (state, position) {
        (EntryState::Grant, Some(i)) => {
            let current = &mut item.context[i];
            if !current.on || mode.is_some_and(|m| current.mode.as_ref() != Some(m)) {
                current.on = true;
                current.origin = Origin::User;
                if mode.is_some() {
                    current.mode = mode.cloned();
                }
                current.broad = broad;
            }
        }
        (EntryState::Grant, None) => item.context.push(ContextEntry {
            permission: permission.clone(),
            entry: entry.to_owned(),
            mode: mode.cloned(),
            on: true,
            declared: false,
            origin: Origin::User,
            broad,
        }),
        (EntryState::Deny, Some(i)) => {
            let current = &mut item.context[i];
            if current.on && (current.declared || global) {
                current.on = false;
                current.origin = Origin::User;
                current.broad = false;
            } else if current.on {
                item.context.remove(i);
            }
        }
        (EntryState::Deny, None) if global => item.context.push(ContextEntry {
            permission: permission.clone(),
            entry: entry.to_owned(),
            mode: None,
            on: false,
            declared: false,
            origin: Origin::User,
            broad: false,
        }),
        (EntryState::Default, Some(i)) => {
            let current = &mut item.context[i];
            if current.origin == Origin::User {
                if current.declared {
                    current.on = true;
                    current.origin = Origin::App;
                    current.broad = broad;
                } else {
                    item.context.remove(i);
                }
            }
        }
        _ => {}
    }
}

fn set_bus(item: &mut FlatpakItem, bus: &Bus, name: &str, policy: &BusPolicy) {
    let position = item
        .bus
        .iter()
        .position(|e| e.bus == *bus && e.name == name);
    match (policy, position) {
        (BusPolicy::Default, Some(i)) => {
            if item.bus[i].origin == Origin::User {
                item.bus.remove(i);
            }
        }
        (BusPolicy::Default, None) => {}
        (policy, Some(i)) => {
            if item.bus[i].policy != *policy {
                item.bus[i].policy = policy.clone();
                item.bus[i].origin = Origin::User;
                item.bus[i].broad = bus_is_broad(name, policy);
            }
        }
        (policy, None) => item.bus.push(BusEntry {
            bus: bus.clone(),
            name: name.to_owned(),
            policy: policy.clone(),
            origin: Origin::User,
            broad: bus_is_broad(name, policy),
        }),
    }
}

fn bus_is_broad(name: &str, policy: &BusPolicy) -> bool {
    name == "org.freedesktop.Flatpak" && matches!(policy, BusPolicy::Talk | BusPolicy::Own)
}

fn set_env(item: &mut FlatpakItem, name: &str, value: Option<&str>) {
    let position = item.env.iter().position(|e| e.name == name);
    match (value, position) {
        (Some(value), Some(i)) => {
            if item.env[i].value != value {
                item.env[i].value = value.to_owned();
                item.env[i].origin = Origin::User;
            }
        }
        (Some(value), None) => item.env.push(EnvEntry {
            name: name.to_owned(),
            value: value.to_owned(),
            origin: Origin::User,
        }),
        (None, Some(i)) => {
            if item.env[i].origin == Origin::User {
                item.env.remove(i);
            }
        }
        (None, None) => {}
    }
}

fn reset(item: &mut FlatpakItem) {
    item.context
        .retain(|e| e.origin != Origin::User || e.declared);
    for entry in &mut item.context {
        if entry.origin == Origin::User {
            entry.on = true;
            entry.origin = Origin::App;
            entry.broad = is_broad_entry(&entry.permission, &entry.entry);
        }
    }
    item.bus.retain(|e| e.origin != Origin::User);
    item.env.retain(|e| e.origin != Origin::User);
}

pub(crate) fn refresh(item: &mut FlatpakItem) {
    item.has_override = item.context.iter().any(|e| e.origin == Origin::User)
        || item.bus.iter().any(|e| e.origin == Origin::User)
        || item.env.iter().any(|e| e.origin == Origin::User);
    item.raw = render_override(item);
}

/// The override file the item's own (`user`) entries make, as flatpak writes it.
fn render_override(item: &FlatpakItem) -> Option<String> {
    let mut sections = Vec::new();
    let mut context = String::new();
    for permission in [
        Permission::Shared,
        Permission::Sockets,
        Permission::Devices,
        Permission::Features,
        Permission::Filesystems,
        Permission::Persistent,
    ] {
        let words: Vec<String> = item
            .context
            .iter()
            .filter(|e| e.permission == permission && e.origin == Origin::User)
            .map(|e| {
                let bang = if e.on { "" } else { "!" };
                match &e.mode {
                    Some(mode) => format!("{bang}{}:{}", e.entry, mode.as_str()),
                    None => format!("{bang}{}", e.entry),
                }
            })
            .collect();
        if !words.is_empty() {
            context.push_str(&format!("{}={};\n", permission.as_str(), words.join(";")));
        }
    }
    if !context.is_empty() {
        sections.push(format!("[Context]\n{context}"));
    }
    for (bus, title) in [
        (Bus::Session, "Session Bus Policy"),
        (Bus::System, "System Bus Policy"),
    ] {
        let lines: String = item
            .bus
            .iter()
            .filter(|e| e.bus == bus && e.origin == Origin::User)
            .map(|e| format!("{}={}\n", e.name, e.policy.as_str()))
            .collect();
        if !lines.is_empty() {
            sections.push(format!("[{title}]\n{lines}"));
        }
    }
    let env: String = item
        .env
        .iter()
        .filter(|e| e.origin == Origin::User)
        .map(|e| format!("{}={}\n", e.name, e.value))
        .collect();
    if !env.is_empty() {
        sections.push(format!("[Environment]\n{env}"));
    }
    if sections.is_empty() {
        None
    } else {
        Some(sections.join("\n"))
    }
}

fn real_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

fn now_rfc3339() -> String {
    rfc3339(real_now())
}

fn rfc3339(unix_seconds: i64) -> String {
    let secs = u64::try_from(unix_seconds).unwrap_or(0);
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = i64::try_from(days).unwrap_or(0) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod net_tests;
#[cfg(test)]
mod profiles_tests;
#[cfg(test)]
mod tests;
