//! Fake isolation: the profile actions, panic and the `AppImage` rollback, removal and key review
//! over `profiles`, `profile_candidates`, `appimages` and `overview`.

use std::collections::BTreeMap;

use super::{done, effects_of, now_rfc3339, refusal, summary_of, FakeState, Snap};
use crate::client::AreaStore;
use crate::proto::{
    valid_profile_name, Action, ActionResult, AppimageItem, AppimagePrevious, AppimageSignature,
    AppimageVersions, Area, AreaState, CandidateItem, Effect, FoundFolder, Item, OverviewAppimages,
    OverviewProfiles, PathMode, PortalKey, ProfileBusItem, ProfileItem, ProfileKey,
    ProfileLauncher, ProfilePathItem, ProfileValues, Reason, ResultStatus, SignatureState,
};

const HOME: &str = "/home/user";

fn profile_path(name: &str) -> String {
    format!("{HOME}/.config/calisto/profiles/{name}.toml")
}

/// The preview's folders, one `{"name", "folders"}` object per line.
pub(super) fn load_folders(text: &str) -> BTreeMap<String, Vec<FoundFolder>> {
    #[derive(serde::Deserialize)]
    struct Line {
        name: String,
        folders: Vec<FoundFolder>,
    }
    text.lines()
        .filter_map(|line| serde_json::from_str::<Line>(line).ok())
        .map(|line| (line.name, line.folders))
        .collect()
}

/// The profile name Calisto derives from an entry: its whole stem in lowercase, each run of
/// other characters one dash, trimmed to 63.
fn name_of_entry(entry: &str) -> Option<String> {
    let stem = entry.strip_suffix(".desktop")?;
    let mut name = String::new();
    for c in stem.chars().map(|c| c.to_ascii_lowercase()) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            name.push(c);
        } else if !name.ends_with('-') {
            name.push('-');
        }
    }
    let name: String = name.trim_matches('-').chars().take(63).collect();
    let name = name.trim_end_matches('-').to_owned();
    valid_profile_name(&name).then_some(name)
}

fn is_forbidden(path: &str) -> bool {
    let path = path.trim_end_matches('/');
    matches!(path, "" | "~" | "/home" | "/etc" | HOME)
        || path.starts_with("/etc/")
        || path == "~/.ssh"
        || path.starts_with("~/.ssh/")
}

fn new_profile(name: &str, candidate: &CandidateItem) -> ProfileItem {
    let id = format!("org.calisto.run.{name}");
    let applications = format!("{HOME}/.local/share/applications");
    ProfileItem {
        key: name.to_owned(),
        name: name.to_owned(),
        entry: candidate.entry.clone(),
        exec: candidate.exec.clone(),
        values: ProfileValues {
            network: false,
            pulseaudio: false,
            dri: false,
            look: true,
            x11: candidate.x11.is_some(),
        },
        paths: Vec::new(),
        portals: vec![PortalKey::FileChooser, PortalKey::Notifications],
        bus: Vec::new(),
        home: format!("{HOME}/.local/share/calisto/homes/{id}"),
        hand_edited: false,
        error: None,
        running: 0,
        last_failure: None,
        launcher: ProfileLauncher {
            menu: format!("{applications}/{id}.desktop"),
            hides: format!("{applications}/{}", candidate.entry),
            prior: candidate.own_entry,
        },
        mime: Vec::new(),
        id,
    }
}

fn candidate_of(profile: &ProfileItem) -> CandidateItem {
    CandidateItem {
        key: profile.entry.clone(),
        entry: profile.entry.clone(),
        name: profile.name.clone(),
        icon: None,
        exec: profile.exec.clone(),
        x11: None,
        shell_exec: false,
        own_entry: profile.launcher.prior,
        chromium: None,
    }
}

/// The areas an isolation action can change, and the panic flag.
#[derive(Clone)]
struct Iso {
    profiles: BTreeMap<String, ProfileItem>,
    candidates: BTreeMap<String, CandidateItem>,
    appimages: BTreeMap<String, AppimageItem>,
    panic: bool,
    x11_ready: Option<bool>,
}

fn items<T>(state: &FakeState, area: Area, pick: fn(&Item) -> Option<T>) -> BTreeMap<String, T> {
    state
        .areas
        .get(&area)
        .map(|store| {
            store
                .items
                .iter()
                .filter_map(|(key, item)| Some((key.clone(), pick(item)?)))
                .collect()
        })
        .unwrap_or_default()
}

fn diff<T: PartialEq + Clone>(
    area: Area,
    old: &BTreeMap<String, T>,
    new: &BTreeMap<String, T>,
    wrap: fn(T) -> Item,
    snaps: &mut (Vec<Snap>, Vec<Snap>),
) {
    super::diff_map(area, old, new, wrap, &mut snaps.0, &mut snaps.1);
}

impl Iso {
    fn take(state: &FakeState) -> Iso {
        Iso {
            profiles: items(state, Area::Profiles, |item| match item {
                Item::Profile(p) => Some(p.clone()),
                _ => None,
            }),
            candidates: items(state, Area::ProfileCandidates, |item| match item {
                Item::Candidate(c) => Some(c.clone()),
                _ => None,
            }),
            appimages: items(state, Area::Appimages, |item| match item {
                Item::Appimage(a) => Some((**a).clone()),
                _ => None,
            }),
            panic: state.panic,
            x11_ready: state.x11_ready,
        }
    }

    fn diff(&self, other: &Iso) -> (Vec<Snap>, Vec<Snap>) {
        let mut snaps = (Vec::new(), Vec::new());
        diff(
            Area::Profiles,
            &self.profiles,
            &other.profiles,
            Item::Profile,
            &mut snaps,
        );
        diff(
            Area::ProfileCandidates,
            &self.candidates,
            &other.candidates,
            Item::Candidate,
            &mut snaps,
        );
        diff(
            Area::Appimages,
            &self.appimages,
            &other.appimages,
            |a| Item::Appimage(Box::new(a)),
            &mut snaps,
        );
        snaps
    }

    /// The profile a change can edit: it exists and its file can be read.
    fn editable(&mut self, name: &str) -> Result<&mut ProfileItem, Reason> {
        self.profiles
            .get_mut(name)
            .filter(|p| p.error.is_none())
            .ok_or(Reason::InvalidTarget)
    }

    fn appimage(&mut self, name: &str) -> Result<&mut AppimageItem, Reason> {
        self.appimages.get_mut(name).ok_or(Reason::InvalidTarget)
    }

    fn apply(&mut self, action: &Action) -> Result<(), Reason> {
        match action {
            Action::ProfileCreate { entry } => self.create(entry)?,
            Action::ProfileSet { name, key, value } => {
                if *key == ProfileKey::X11 && *value && self.x11_ready != Some(true) {
                    return Err(Reason::X11Required);
                }
                let values = &mut self.editable(name)?.values;
                let slot = match key {
                    ProfileKey::Network => &mut values.network,
                    ProfileKey::Pulseaudio => &mut values.pulseaudio,
                    ProfileKey::Dri => &mut values.dri,
                    ProfileKey::Look => &mut values.look,
                    ProfileKey::X11 => &mut values.x11,
                    ProfileKey::Other(_) => return Err(Reason::InvalidTarget),
                };
                *slot = *value;
            }
            Action::ProfilePath { name, path, mode } => {
                if mode.is_some() && is_forbidden(path) {
                    return Err(Reason::ForbiddenPath);
                }
                set_path(self.editable(name)?, path, mode.as_ref());
            }
            Action::ProfilePortal { name, portal, on } => {
                let portals = &mut self.editable(name)?.portals;
                if !on {
                    portals.retain(|p| p != portal);
                } else if !portals.contains(portal) {
                    portals.push(portal.clone());
                }
            }
            Action::ProfileBus {
                name,
                bus_name,
                policy,
            } => {
                if bus_name.starts_with("org.freedesktop.portal.") {
                    return Err(Reason::NotOffered);
                }
                let bus = &mut self.editable(name)?.bus;
                let at = bus.iter().position(|b| b.name == *bus_name);
                match (policy, at) {
                    (Some(policy), Some(i)) => bus[i].policy = policy.clone(),
                    (Some(policy), None) => bus.push(ProfileBusItem {
                        name: bus_name.clone(),
                        policy: policy.clone(),
                    }),
                    (None, Some(i)) => {
                        bus.remove(i);
                    }
                    (None, None) => {}
                }
            }
            Action::ProfileRemove { name } => {
                if self.appimages.values().any(|a| a.profile == *name) {
                    return Err(Reason::Appimage);
                }
                let profile = self.profiles.remove(name).ok_or(Reason::InvalidTarget)?;
                // A file that could not be read names no entry to offer again.
                if !profile.entry.is_empty() {
                    self.candidates
                        .insert(profile.entry.clone(), candidate_of(&profile));
                }
            }
            Action::Panic { on } => self.panic = *on,
            Action::AppimageRollback { name } => roll_back(self.appimage(name)?)?,
            Action::AppimageRemove { name } => {
                let gone = self.appimages.remove(name).ok_or(Reason::InvalidTarget)?;
                self.profiles.remove(&gone.profile);
            }
            Action::AppimageKeyAccept {
                name,
                fingerprint,
                typed,
            } => {
                let item = self.appimage(name)?;
                if typed != name {
                    return Err(Reason::TypedMismatch);
                }
                accept_key(item, fingerprint.as_deref())?;
            }
            Action::AppimageKeyReject { name } => {
                self.appimage(name)?
                    .review
                    .take()
                    .ok_or(Reason::NotPending)?;
            }
            Action::AppimageDismiss { name } => {
                self.appimage(name)?.last_failure = None;
            }
            // Installing, updating and cancelling are Malaquita's; the fake downloads nothing.
            _ => return Err(Reason::InvalidTarget),
        }
        Ok(())
    }

    fn create(&mut self, entry: &str) -> Result<(), Reason> {
        let candidate = self.candidates.get(entry).ok_or(Reason::InvalidTarget)?;
        if candidate.x11.is_some() && self.x11_ready != Some(true) {
            return Err(Reason::X11Required);
        }
        if candidate.shell_exec {
            return Err(Reason::ShellExec);
        }
        let name = name_of_entry(entry).ok_or(Reason::InvalidTarget)?;
        if self.profiles.contains_key(&name) {
            return Err(Reason::Exists);
        }
        let profile = new_profile(&name, candidate);
        self.profiles.insert(name, profile);
        self.candidates.remove(entry);
        Ok(())
    }
}

fn set_path(profile: &mut ProfileItem, path: &str, mode: Option<&PathMode>) {
    let at = profile.paths.iter().position(|p| p.path == path);
    match (mode, at) {
        (Some(mode), Some(i)) => profile.paths[i].mode = mode.clone(),
        (Some(mode), None) => profile.paths.push(ProfilePathItem {
            path: path.to_owned(),
            mode: mode.clone(),
        }),
        (None, Some(i)) => {
            profile.paths.remove(i);
        }
        (None, None) => {}
    }
}

fn roll_back(item: &mut AppimageItem) -> Result<(), Reason> {
    let back = item.previous.take().ok_or(Reason::NoUpdate)?;
    item.previous = Some(AppimagePrevious {
        version: item.version.take(),
        file_bytes: item.file_bytes,
    });
    item.version = back.version;
    item.file_bytes = back.file_bytes;
    Ok(())
}

/// Pins the key of the waiting download (or clears the pin for an unsigned one) and switches to
/// it. A `fingerprint` that is not the download's is `changed_since`.
fn accept_key(item: &mut AppimageItem, fingerprint: Option<&str>) -> Result<(), Reason> {
    let review = item.review.take().ok_or(Reason::NotPending)?;
    if review.fingerprint.as_deref() != fingerprint {
        return Err(Reason::ChangedSince);
    }
    item.previous = Some(AppimagePrevious {
        version: item.version.take(),
        file_bytes: item.file_bytes,
    });
    item.version.clone_from(&review.version);
    let signed = review.fingerprint.is_some();
    item.signature = AppimageSignature {
        state: if signed {
            SignatureState::Signed
        } else {
            SignatureState::Unsigned
        },
        fingerprint: review.fingerprint,
        uid: review.uid,
        pinned_at: signed.then(now_rfc3339),
        since_version: review.version.filter(|_| signed),
    };
    item.update.available = None;
    Ok(())
}

/// The profile file the fake shows in effects.
fn render(profile: &ProfileItem) -> String {
    let mut text = format!(
        "format = 1\nid = \"{}\"\nnetwork = {}\npulseaudio = {}\ndri = {}\nlook = {}\n",
        profile.id,
        profile.values.network,
        profile.values.pulseaudio,
        profile.values.dri,
        profile.values.look
    );
    for path in &profile.paths {
        text.push_str(&format!(
            "path = \"{}:{}\"\n",
            path.path,
            path.mode.as_str()
        ));
    }
    for portal in &profile.portals {
        text.push_str(&format!("portal = \"{}\"\n", portal.as_str()));
    }
    for bus in &profile.bus {
        text.push_str(&format!("bus = \"{}:{}\"\n", bus.name, bus.policy.as_str()));
    }
    text
}

/// The profile file's change and, when it is created or removed, the two launcher files'.
pub(super) fn profile_effects(key: &str, old: Option<&Item>, new: Option<&Item>) -> Vec<Effect> {
    let profile = |item: Option<&Item>| match item {
        Some(Item::Profile(p)) => Some(p.clone()),
        _ => None,
    };
    let (old, new) = (profile(old), profile(new));
    let mut effects = vec![Effect::Profile {
        name: key.to_owned(),
        path: profile_path(key),
        before: old.as_ref().map(render),
        after: new.as_ref().map(render),
    }];
    if old.is_some() != new.is_some() {
        if let Some(p) = old.as_ref().or(new.as_ref()) {
            let menu = format!("[Desktop Entry]\nExec=calisto-run {key} --\n");
            let hidden = format!("[Desktop Entry]\nHidden=true\nX-Calisto-Hides={}\n", p.id);
            let entry = |path: &str, text: String, prior: Option<String>| {
                let (before, after) = if new.is_some() {
                    (prior, Some(text))
                } else {
                    (Some(text), prior)
                };
                Effect::DesktopEntry {
                    path: path.to_owned(),
                    before,
                    after,
                }
            };
            let own = p
                .launcher
                .prior
                .then(|| format!("[Desktop Entry]\nName={}\n", p.name));
            effects.push(entry(&p.launcher.menu, menu, None));
            effects.push(entry(&p.launcher.hides, hidden, own));
        }
    }
    effects
}

/// The version change of an `AppImage`, and the trashed file of a removed one.
pub(super) fn appimage_effects(key: &str, old: Option<&Item>, new: Option<&Item>) -> Vec<Effect> {
    let versions = |item: Option<&Item>| match item {
        Some(Item::Appimage(a)) => Some(AppimageVersions {
            current: a.version.clone(),
            previous: a.previous.as_ref().and_then(|p| p.version.clone()),
        }),
        _ => None,
    };
    let (before, after) = (versions(old), versions(new));
    if before == after {
        return Vec::new();
    }
    let removed = after.is_none();
    let mut effects = vec![Effect::Appimage {
        name: key.to_owned(),
        before,
        after,
    }];
    if removed {
        effects.push(Effect::Trash {
            path: format!("{HOME}/.local/share/calisto/appimages/{key}/v1/file.AppImage"),
            trashed_as: format!("{HOME}/.local/share/Trash/files/{key}.AppImage"),
        });
    }
    effects
}

impl FakeState {
    /// Rewrites `overview.profiles` and `overview.appimages` from the areas, as the service does.
    pub(super) fn recount_isolation(&mut self) {
        let ready = |store: &&AreaStore| store.state == Some(AreaState::Ready);
        let now = Iso::take(self);
        let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        let profiles = self
            .areas
            .get(&Area::Profiles)
            .filter(ready)
            .map(|_| OverviewProfiles {
                count: count(now.profiles.len()),
                running: count(now.profiles.values().filter(|p| p.running > 0).count()),
                panic: now.panic,
                errors: count(now.profiles.values().filter(|p| p.error.is_some()).count()),
                x11_ready: now.x11_ready,
            });
        let appimages = self
            .areas
            .get(&Area::Appimages)
            .filter(ready)
            .map(|_| OverviewAppimages {
                count: count(now.appimages.len()),
                updates: count(
                    now.appimages
                        .values()
                        .filter(|a| a.update.available.is_some())
                        .count(),
                ),
                reviews: count(
                    now.appimages
                        .values()
                        .filter(|a| a.review.is_some())
                        .count(),
                ),
            });
        let Some(store) = self.areas.get_mut(&Area::Overview) else {
            return;
        };
        let mut changed = false;
        for item in store.items.values_mut() {
            if let Item::Overview(overview) = item {
                changed |= overview.profiles != profiles || overview.appimages != appimages;
                overview.profiles.clone_from(&profiles);
                overview.appimages.clone_from(&appimages);
            }
        }
        if changed {
            store.revision += 1;
        }
    }

    /// `act` on a batch of profile, panic and `AppImage` actions, dry run or not.
    pub(super) fn act_isolation(&mut self, actions: &[Action], dry_run: bool) -> ActionResult {
        if !actions.iter().all(|a| a.kind().min_version() >= 8) {
            return refusal(Reason::InvalidTarget, dry_run);
        }
        let old = Iso::take(self);
        let mut new = old.clone();
        for action in actions {
            if let Err(reason) = new.apply(action) {
                return refusal(reason, dry_run);
            }
        }
        let (before, after) = old.diff(&new);
        let panic = (old.panic != new.panic).then_some((old.panic, new.panic));
        if before.is_empty() && panic.is_none() {
            return done(ResultStatus::Already, dry_run, None, Vec::new(), Vec::new());
        }
        let mut effects = effects_of(&before, &after);
        effects.extend(panic.map(|(before, after)| Effect::Panic { before, after }));
        if dry_run {
            return done(ResultStatus::Applied, true, None, Vec::new(), effects);
        }
        if let Some(result) = self.injected() {
            return result;
        }
        self.panic = new.panic;
        self.restore(&after);
        // Forgetting a failure is not journaled.
        if actions
            .iter()
            .all(|a| matches!(a, Action::AppimageDismiss { .. }))
        {
            return done(ResultStatus::Applied, false, None, Vec::new(), effects);
        }
        let id = self.record(summary_of(actions), before, after);
        if let Some(record) = self.records.last_mut() {
            record.panic = panic;
        }
        // A rollback is a long job: accepted, and journaled when it switches.
        if let [Action::AppimageRollback { name }] = actions {
            return ActionResult {
                job: Some(name.clone()),
                ..done(ResultStatus::Accepted, false, None, Vec::new(), Vec::new())
            };
        }
        done(ResultStatus::Applied, false, Some(id), Vec::new(), effects)
    }

    /// The folders proposed for a profile or candidate name; `None` when it names neither.
    pub(super) fn find_folders(&self, name: &str) -> Option<Vec<FoundFolder>> {
        let now = Iso::take(self);
        let known = now.profiles.contains_key(name)
            || now
                .candidates
                .keys()
                .any(|entry| name_of_entry(entry).as_deref() == Some(name));
        known.then(|| self.folders.get(name).cloned().unwrap_or_default())
    }
}
