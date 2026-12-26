//! Fake antivirus: scan and scan_stop, quarantine restore and move, exemptions and watched folders
//! over the `scans` and `quarantine` areas.

use std::collections::{BTreeMap, BTreeSet};

use super::{diff_map, done, effects_of, now_rfc3339, refusal, FakeState, Snap};
use crate::client::Link;
use crate::proto::{
    Action, ActionResult, AllowItem, Area, EngineItem, EngineState, Item, Job, OverviewItem,
    QuarantineItem, QuarantineState, Reason, ResultStatus, ScanKind, ScanWhat, ScansItem,
    WatchKind, Watched, ALLOW_PREFIX, ENGINE_KEY,
};

/// Where the fake says Calisto keeps quarantined files; it never touches it.
pub(super) const QUARANTINE_DIR: &str = "/home/user/.local/share/calisto/quarantine";

pub(super) fn data_path(id: &str) -> String {
    format!("{QUARANTINE_DIR}/{id}/data")
}

/// `invoice.exe` becomes `invoice (devuelto).exe`; a name with no extension gets the words at the end.
pub(super) fn returned_path(path: &str) -> String {
    let (dir, file) = match path.rfind('/') {
        Some(i) => path.split_at(i + 1),
        None => ("", path),
    };
    match file.rfind('.') {
        Some(i) if i > 0 => {
            let (stem, ext) = file.split_at(i);
            format!("{dir}{stem} (devuelto){ext}")
        }
        _ => format!("{dir}{file} (devuelto)"),
    }
}

/// The items an antivirus action can change, typed.
#[derive(Clone)]
struct Av {
    quarantine: BTreeMap<String, QuarantineItem>,
    engine: BTreeMap<String, ScansItem>,
    overview: BTreeMap<String, OverviewItem>,
}

impl Av {
    fn take(state: &FakeState) -> Av {
        let mut av = Av {
            quarantine: BTreeMap::new(),
            engine: BTreeMap::new(),
            overview: BTreeMap::new(),
        };
        for store in state.areas.values() {
            for item in store.items.values() {
                match item {
                    Item::Quarantine(i) => {
                        av.quarantine.insert(i.key().to_owned(), i.clone());
                    }
                    Item::Scans(i @ ScansItem::Engine(_)) => {
                        av.engine.insert(i.key().to_owned(), i.clone());
                    }
                    Item::Overview(i) => {
                        av.overview.insert(i.key.clone(), i.clone());
                    }
                    _ => {}
                }
            }
        }
        av
    }

    fn engine_mut(&mut self) -> Result<&mut EngineItem, ()> {
        match self.engine.get_mut(ENGINE_KEY) {
            Some(ScansItem::Engine(engine)) => Ok(engine),
            _ => Err(()),
        }
    }

    /// `returned` collects where each restored file goes.
    fn apply(
        &mut self,
        action: &Action,
        occupied: &BTreeSet<String>,
        returned: &mut BTreeMap<String, String>,
    ) -> Result<(), ()> {
        match action {
            Action::QuarantineRestore { id, allow } => {
                let Some(QuarantineItem::Entry(entry)) = self.quarantine.get(id).cloned() else {
                    return Err(());
                };
                if entry.state != QuarantineState::Quarantined {
                    return Err(());
                }
                let dest = if occupied.contains(&entry.from) {
                    returned_path(&entry.from)
                } else {
                    entry.from.clone()
                };
                returned.insert(id.clone(), dest);
                self.quarantine.remove(id);
                if *allow {
                    let key = format!("{ALLOW_PREFIX}{}:{}", entry.sha256, entry.signature);
                    self.quarantine.entry(key.clone()).or_insert_with(|| {
                        QuarantineItem::Allow(AllowItem {
                            key,
                            name: entry.name.clone(),
                            from: entry.from.clone(),
                            at: now_rfc3339(),
                        })
                    });
                }
            }
            Action::QuarantineMove { id } => {
                let Some(QuarantineItem::Entry(entry)) = self.quarantine.get_mut(id) else {
                    return Err(());
                };
                if entry.state != QuarantineState::Held {
                    return Err(());
                }
                entry.state = QuarantineState::Quarantined;
                entry.reason = None;
            }
            Action::ScanAllowRevoke { sha256, signature } => {
                let key = format!("{ALLOW_PREFIX}{sha256}:{signature}");
                self.quarantine.remove(&key).ok_or(())?;
            }
            Action::ScanPathAdd { path } => {
                let engine = self.engine_mut()?;
                if !engine.watched.iter().any(|w| w.path == *path) {
                    engine.watched.push(Watched {
                        path: path.clone(),
                        kind: WatchKind::Added,
                        exists: true,
                        files: 0,
                    });
                }
            }
            Action::ScanPathRemove { path } => {
                let engine = self.engine_mut()?;
                if let Some(at) = engine.watched.iter().position(|w| w.path == *path) {
                    if engine.watched[at].kind != WatchKind::Added {
                        return Err(());
                    }
                    engine.watched.remove(at);
                }
            }
            _ => return Err(()),
        }
        Ok(())
    }

    /// `overview.antivirus.quarantined` follows the items, as the service keeps it.
    fn recount(&mut self) {
        let held = self
            .quarantine
            .values()
            .filter(|item| {
                matches!(item, QuarantineItem::Entry(e) if e.state == QuarantineState::Quarantined)
            })
            .count();
        let held = u32::try_from(held).unwrap_or(u32::MAX);
        for overview in self.overview.values_mut() {
            if let Some(av) = overview.antivirus.as_mut() {
                av.quarantined = held;
            }
        }
    }

    fn diff(&self, other: &Av) -> (Vec<Snap>, Vec<Snap>) {
        let (mut before, mut after) = (Vec::new(), Vec::new());
        diff_map(
            Area::Quarantine,
            &self.quarantine,
            &other.quarantine,
            Item::Quarantine,
            &mut before,
            &mut after,
        );
        diff_map(
            Area::Scans,
            &self.engine,
            &other.engine,
            Item::Scans,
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
        (before, after)
    }
}

fn is_arrival(job: &Job) -> bool {
    job.kind == ScanKind::Arrival
}

fn job_of(kind: ScanKind) -> Job {
    Job {
        kind,
        done: 0,
        total: None,
        current: None,
        paused: false,
    }
}

impl FakeState {
    /// The service scans also when its switch for changes is off.
    pub(super) fn hears_scans(&self) -> bool {
        matches!(self.link, Link::ReadOnly | Link::Ready)
    }

    /// `act` on a batch of antivirus actions, dry run or not.
    pub(super) fn act_scans(&mut self, actions: &[Action], dry_run: bool) -> ActionResult {
        if !actions.iter().all(Action::is_antivirus) {
            return refusal(Reason::InvalidTarget, dry_run);
        }
        let old = Av::take(self);
        let mut new = old.clone();
        let mut returned = BTreeMap::new();
        for action in actions {
            if new.apply(action, &self.occupied, &mut returned).is_err() {
                return refusal(Reason::InvalidTarget, dry_run);
            }
        }
        new.recount();
        let (before, after) = old.diff(&new);
        if before.is_empty() {
            return done(ResultStatus::Already, dry_run, None, Vec::new(), Vec::new());
        }
        let mut effects = effects_of(&before, &after);
        for effect in &mut effects {
            if let crate::proto::Effect::Quarantine { id, to, .. } = effect {
                if let Some(dest) = returned.get(id.as_str()) {
                    dest.clone_into(to);
                }
            }
        }
        if dry_run {
            return done(ResultStatus::Applied, true, None, Vec::new(), effects);
        }
        if let Some(result) = self.injected() {
            return result;
        }
        self.restore(&after);
        let id = self.record(super::summary_of(actions), before, after);
        done(ResultStatus::Applied, false, Some(id), Vec::new(), effects)
    }

    /// `scan`: starts a job, or leaves it waiting behind the arrivals; `busy` only for another
    /// scan running or waiting.
    pub(super) fn begin_scan(&mut self, what: &ScanWhat) -> ActionResult {
        let Some(mut engine) = self.engine() else {
            return refusal(Reason::InvalidTarget, false);
        };
        let arriving = engine.job.as_ref().is_some_and(is_arrival);
        if self.queued.is_some() || (engine.job.is_some() && !arriving) {
            return refusal(Reason::Busy, false);
        }
        if matches!(engine.state, EngineState::Off | EngineState::Missing) {
            return refusal(Reason::Disabled, false);
        }
        if arriving {
            self.queued = Some(what.clone());
        } else {
            engine.job = Some(job_of(match what {
                ScanWhat::Quick => ScanKind::Quick,
                ScanWhat::Daily => ScanKind::Daily,
                ScanWhat::Path(_) => ScanKind::Path,
            }));
            engine.state = EngineState::Running;
            self.put_engine(engine);
        }
        done(ResultStatus::Applied, false, None, Vec::new(), Vec::new())
    }

    /// `scan_stop`: clears the scan that runs or waits, never the arrivals; applied also when none.
    pub(super) fn end_scan(&mut self) -> ActionResult {
        self.queued = None;
        if let Some(mut engine) = self.engine() {
            if engine.job.take_if(|job| !is_arrival(job)).is_some() {
                engine.state = EngineState::Idle;
                self.put_engine(engine);
            }
        }
        done(ResultStatus::Applied, false, None, Vec::new(), Vec::new())
    }

    pub(super) fn arrivals(&mut self, arriving: bool) {
        let Some(mut engine) = self.engine() else {
            return;
        };
        engine.job = arriving.then(|| job_of(ScanKind::Arrival));
        engine.state = if arriving {
            EngineState::Running
        } else {
            EngineState::Idle
        };
        self.put_engine(engine);
        if let Some(what) = self.queued.take_if(|_| !arriving) {
            self.begin_scan(&what);
        }
    }

    fn engine(&self) -> Option<EngineItem> {
        match self.areas.get(&Area::Scans)?.items.get(ENGINE_KEY)? {
            Item::Scans(ScansItem::Engine(engine)) => Some(engine.clone()),
            _ => None,
        }
    }

    /// Stores the engine item and moves `overview.antivirus.state` with it.
    fn put_engine(&mut self, engine: EngineItem) {
        let state = engine.state.clone();
        let store = self.areas.entry(Area::Scans).or_default();
        store.items.insert(
            ENGINE_KEY.to_owned(),
            Item::Scans(ScansItem::Engine(engine)),
        );
        store.revision += 1;
        if let Some(store) = self.areas.get_mut(&Area::Overview) {
            for item in store.items.values_mut() {
                if let Item::Overview(overview) = item {
                    if let Some(av) = overview.antivirus.as_mut() {
                        av.state = state.clone();
                    }
                }
            }
            store.revision += 1;
        }
    }
}

/// The effects of one quarantine item changing, as undo and redo read them.
pub(super) fn quarantine_effects(
    key: &str,
    old: Option<&Item>,
    new: Option<&Item>,
) -> Option<crate::proto::Effect> {
    use crate::proto::{AllowRecord, Effect};
    let (old, new) = (
        match old {
            Some(Item::Quarantine(i)) => Some(i),
            _ => None,
        },
        match new {
            Some(Item::Quarantine(i)) => Some(i),
            _ => None,
        },
    );
    let record = |item: Option<&QuarantineItem>| match item {
        Some(QuarantineItem::Allow(a)) => Some(AllowRecord {
            name: a.name.clone(),
            from: a.from.clone(),
            at: a.at.clone(),
        }),
        _ => None,
    };
    if let QuarantineItem::Allow(allow) = old.or(new)? {
        let (sha256, signature) = allow.parts()?;
        return Some(Effect::ScanAllow {
            sha256: sha256.to_owned(),
            signature: signature.to_owned(),
            before: record(old),
            after: record(new),
        });
    }
    // The path it was found at, when the quarantine keeps the file.
    let kept = |item: Option<&QuarantineItem>| match item {
        Some(QuarantineItem::Entry(e)) if e.state == QuarantineState::Quarantined => {
            Some(e.from.clone())
        }
        _ => None,
    };
    let (from, to) = match (kept(old), kept(new)) {
        (None, Some(found)) => (found, data_path(key)),
        (Some(found), None) => (data_path(key), found),
        _ => return None,
    };
    Some(Effect::Quarantine {
        id: key.to_owned(),
        from,
        to,
    })
}

/// One effect per watched folder that appeared or disappeared between two engine items.
pub(super) fn path_effects(old: Option<&Item>, new: Option<&Item>) -> Vec<crate::proto::Effect> {
    let watched = |item: Option<&Item>| -> Vec<String> {
        match item {
            Some(Item::Scans(ScansItem::Engine(e))) => {
                e.watched.iter().map(|w| w.path.clone()).collect()
            }
            _ => Vec::new(),
        }
    };
    let (was, now) = (watched(old), watched(new));
    let mut effects = Vec::new();
    for path in now.iter().filter(|p| !was.contains(p)) {
        effects.push(crate::proto::Effect::ScanPath {
            path: path.clone(),
            before: false,
            after: true,
        });
    }
    for path in was.iter().filter(|p| !now.contains(p)) {
        effects.push(crate::proto::Effect::ScanPath {
            path: path.clone(),
            before: true,
            after: false,
        });
    }
    effects
}
