//! Fake `AppImage` jobs: what `appimage_inspect` and `appimage_check` answer, and the running
//! install or update that `advance_job`, `fail_job` and `review_job` move.

use super::{done, now_rfc3339, refusal, FakeState};
use crate::proto::{
    Action, ActionResult, AppimageFailure, AppimageItem, AppimageJob, AppimageJobKind,
    AppimagePrevious, AppimageReview, AppimageScan, AppimageScanState, AppimageSignature,
    AppimageUpdateInfo, Area, CheckResult, Grants, Inspected, Item, JobPhase, ProfileItem,
    ProfileLauncher, ProfileValues, Reason, ResultStatus, ReviewKind, SignatureState,
};

/// The version and sizes the running job will leave behind.
pub(super) struct PendingJob {
    name: String,
    version: Option<String>,
}

const HOME: &str = "/home/user";

/// The review a `review_job` leaves: a download signed by a key that is not the pinned one.
const REVIEW_KEY: &str = "0000111122223333444455556666777788889999";

fn accepted(name: &str, dry_run: bool) -> ActionResult {
    ActionResult {
        job: (!dry_run).then(|| name.to_owned()),
        ..done(
            ResultStatus::Accepted,
            dry_run,
            None,
            Vec::new(),
            Vec::new(),
        )
    }
}

fn next_phase(phase: &JobPhase) -> Option<JobPhase> {
    match phase {
        JobPhase::Download => Some(JobPhase::Verify),
        JobPhase::Verify => Some(JobPhase::Extract),
        JobPhase::Extract => Some(JobPhase::Scan),
        JobPhase::Scan => Some(JobPhase::Switch),
        _ => None,
    }
}

fn new_item(info: &Inspected) -> AppimageItem {
    AppimageItem {
        key: info.name.clone(),
        name: info.display.clone(),
        profile: info.name.clone(),
        entry: format!("org.calisto.run.{}.desktop", info.name),
        icon: None,
        version: None,
        installed_at: None,
        file_bytes: info.file_bytes,
        tree_bytes: info.tree_bytes_estimate,
        signature: AppimageSignature {
            state: info.signature.state.clone(),
            fingerprint: info.signature.fingerprint.clone(),
            uid: info.signature.uid.clone(),
            pinned_at: (info.signature.state == SignatureState::Signed).then(now_rfc3339),
            since_version: None,
        },
        update: AppimageUpdateInfo {
            kind: info.update.kind.clone(),
            line: info.update.line.clone(),
            r#where: info.update.r#where.clone(),
            checked_at: None,
            available: None,
            error: None,
        },
        previous: None,
        review: None,
        scan: AppimageScan {
            state: AppimageScanState::Clean,
            at: None,
            detail: None,
        },
        electron: info.electron,
        proposals: info.proposals.clone(),
        running: 0,
        cleanup_pending: false,
        job: None,
        last_failure: None,
    }
}

fn new_profile(name: &str, grants: Grants, x11: bool) -> ProfileItem {
    let id = format!("org.calisto.run.{name}");
    let applications = format!("{HOME}/.local/share/applications");
    ProfileItem {
        key: name.to_owned(),
        name: name.to_owned(),
        entry: format!("{id}.desktop"),
        exec: vec![format!(
            "{HOME}/.local/share/calisto/appimages/{name}/current/tree/AppRun"
        )],
        values: ProfileValues {
            network: grants.network,
            pulseaudio: grants.pulseaudio,
            dri: grants.dri,
            look: true,
            x11,
        },
        paths: Vec::new(),
        portals: Vec::new(),
        bus: Vec::new(),
        home: format!("{HOME}/.local/share/calisto/homes/{id}"),
        hand_edited: false,
        error: None,
        running: 0,
        last_failure: None,
        launcher: ProfileLauncher {
            menu: format!("{applications}/{id}.desktop"),
            hides: String::new(),
            prior: false,
        },
        mime: Vec::new(),
        id,
    }
}

impl FakeState {
    fn appimage_item(&self, name: &str) -> Option<&AppimageItem> {
        match self.areas.get(&Area::Appimages)?.items.get(name)? {
            Item::Appimage(item) => Some(item),
            _ => None,
        }
    }

    pub(super) fn appimage_items(&self) -> Vec<AppimageItem> {
        self.areas.get(&Area::Appimages).map_or_else(Vec::new, |s| {
            s.items
                .values()
                .filter_map(|item| match item {
                    Item::Appimage(a) => Some((**a).clone()),
                    _ => None,
                })
                .collect()
        })
    }

    fn job_name(&self) -> Option<String> {
        self.appimage_items()
            .into_iter()
            .find(|a| a.job.is_some())
            .map(|a| a.key)
    }

    fn put_appimage(&mut self, item: AppimageItem) {
        let store = self.areas.entry(Area::Appimages).or_default();
        store
            .items
            .insert(item.key.clone(), Item::Appimage(Box::new(item)));
        store.revision += 1;
        self.recount_isolation();
    }

    fn drop_appimage(&mut self, name: &str) {
        for area in [Area::Appimages, Area::Profiles] {
            if let Some(store) = self.areas.get_mut(&area) {
                if store.items.remove(name).is_some() {
                    store.revision += 1;
                }
            }
        }
        self.recount_isolation();
    }

    fn edit_job(&mut self, edit: impl FnOnce(&mut AppimageItem, Option<PendingJob>)) {
        let Some(mut item) = self
            .job_name()
            .and_then(|n| self.appimage_item(&n).cloned())
        else {
            return;
        };
        let pending = self.pending.take().filter(|p| p.name == item.key);
        edit(&mut item, pending);
        if item.job.is_some() {
            return self.put_appimage(item);
        }
        self.pending = None;
        self.put_appimage(item);
    }

    /// Moves the running job to its next phase; past `switch` it ends with the new version.
    pub(super) fn advance(&mut self) {
        let Some(name) = self.job_name() else {
            return;
        };
        let Some(mut item) = self.appimage_item(&name).cloned() else {
            return;
        };
        let Some(job) = item.job.as_mut() else {
            return;
        };
        if let Some(next) = next_phase(&job.phase) {
            job.phase = next;
            return self.put_appimage(item);
        }
        let kind = job.kind.clone();
        item.job = None;
        let version = self.pending.take().filter(|p| p.name == name);
        if let Some(pending) = version {
            if item.version.is_some() {
                item.previous = Some(AppimagePrevious {
                    version: item.version.take(),
                    file_bytes: item.file_bytes,
                });
            }
            item.version = pending.version;
        }
        if kind == AppimageJobKind::Install {
            item.installed_at = Some(now_rfc3339());
        }
        item.update.available = None;
        self.put_appimage(item);
    }

    pub(super) fn fail(&mut self, reason: Reason) {
        self.edit_job(|item, _| {
            item.job = None;
            item.last_failure = Some(AppimageFailure {
                at: now_rfc3339(),
                reason,
                detail: None,
            });
        });
    }

    pub(super) fn leave_review(&mut self) {
        self.edit_job(|item, pending| {
            item.job = None;
            item.review = Some(AppimageReview {
                version: pending.and_then(|p| p.version),
                kind: ReviewKind::KeyChanged,
                fingerprint: Some(REVIEW_KEY.to_owned()),
                uid: None,
                since: now_rfc3339(),
            });
        });
    }

    /// `act` on one install, update or cancel.
    pub(super) fn act_job(&mut self, action: &Action, dry_run: bool) -> ActionResult {
        if let Action::AppimageCancel { name } = action {
            return self.cancel_job(name, dry_run);
        }
        if self.job_name().is_some() {
            return refusal(Reason::Busy, dry_run);
        }
        let planned = match action {
            Action::AppimageInstall {
                path,
                sha256,
                replace,
                grants,
            } => self.plan_install(path, sha256, *replace, *grants),
            Action::AppimageUpdate { name } => self.plan_update(name),
            _ => Err(Reason::InvalidTarget),
        };
        let (item, profile, version) = match planned {
            Ok(planned) => planned,
            Err(reason) => return refusal(reason, dry_run),
        };
        if dry_run {
            return accepted(&item.key, true);
        }
        if let Some(result) = self.injected() {
            return result;
        }
        let name = item.key.clone();
        self.pending = Some(PendingJob {
            name: name.clone(),
            version,
        });
        if let Some(profile) = profile {
            let store = self.areas.entry(Area::Profiles).or_default();
            store
                .items
                .insert(profile.key.clone(), Item::Profile(profile));
            store.revision += 1;
        }
        self.put_appimage(item);
        accepted(&name, false)
    }

    fn plan_install(
        &self,
        path: &str,
        sha256: &str,
        replace: bool,
        grants: Grants,
    ) -> Result<Planned, Reason> {
        let info = match self.inspected.get(path) {
            Some(Ok(info)) => info,
            Some(Err(reason)) => return Err(reason.clone()),
            None => return Err(Reason::NotAppimage),
        };
        if info.sha256 != sha256 {
            return Err(Reason::ChangedSince);
        }
        if info.x11.is_some() && self.x11_ready != Some(true) {
            return Err(Reason::X11Required);
        }
        let mut item = match self.appimage_item(&info.name) {
            Some(_) if !replace => return Err(Reason::Exists),
            Some(item) => item.clone(),
            None => new_item(info),
        };
        let profile = self
            .appimage_item(&info.name)
            .is_none()
            .then(|| new_profile(&info.name, grants, info.x11.is_some()));
        item.job = Some(running(AppimageJobKind::Install));
        item.last_failure = None;
        item.review = None;
        Ok((item, profile, info.version.clone()))
    }

    fn plan_update(&self, name: &str) -> Result<Planned, Reason> {
        let mut item = self
            .appimage_item(name)
            .ok_or(Reason::InvalidTarget)?
            .clone();
        if item.review.is_some() {
            return Err(Reason::ReviewNeeded);
        }
        let version = item.update.available.clone().ok_or(Reason::NoUpdate)?;
        item.job = Some(running(AppimageJobKind::Update));
        item.last_failure = None;
        Ok((item, None, Some(version)))
    }

    fn cancel_job(&mut self, name: &str, dry_run: bool) -> ActionResult {
        let Some(item) = self.appimage_item(name) else {
            return refusal(Reason::InvalidTarget, dry_run);
        };
        let cuttable = item
            .job
            .as_ref()
            .is_some_and(|j| j.phase != JobPhase::Switch);
        let status = if cuttable {
            ResultStatus::Applied
        } else {
            ResultStatus::Already
        };
        if cuttable && !dry_run {
            let mut item = item.clone();
            self.pending = None;
            if item.version.is_none() {
                self.drop_appimage(name);
            } else {
                item.job = None;
                self.put_appimage(item);
            }
        }
        done(status, dry_run, None, Vec::new(), Vec::new())
    }

    pub(super) fn checked_for(&self, name: Option<&str>) -> Vec<CheckResult> {
        let all = self.checked.clone().unwrap_or_else(|| {
            self.appimage_items()
                .into_iter()
                .map(|item| CheckResult {
                    name: item.key,
                    available: item.update.available,
                    error: item.update.error,
                })
                .collect()
        });
        all.into_iter()
            .filter(|c| name.is_none_or(|name| c.name == name))
            .collect()
    }
}

type Planned = (AppimageItem, Option<ProfileItem>, Option<String>);

fn running(kind: AppimageJobKind) -> AppimageJob {
    AppimageJob {
        kind,
        phase: JobPhase::Download,
        done: 0,
        total: None,
    }
}
