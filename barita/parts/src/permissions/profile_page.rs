//! Permisos: what an isolation profile's controls ask of Calisto and what the page keeps for them
//! (the typed path and bus name, the line to copy, the profile just removed).

use calisto_client::{
    Action, ActionKind, ActionResult, AppimageItem, CandidateItem, Effect, Link, PathMode,
    PortalKey, ProfileBusPolicy, ProfileItem, ProfileKey, Reason, ResultStatus, ReviewKind,
};
use std::{collections::BTreeSet, sync::Arc, thread};

use calisto_client::{CallError, FoundFolder, Source};
use celestina_app::{AppCx, Fields, Notice, NoticeKind, TickCx, UiEvent, View, ViewCx};
use celestina_ui::Key;

use crate::{
    activation, copy_profiles as words,
    message::Message,
    source::{Env, Found as FoundAnswer},
    widgets::Scroller,
};

use super::{
    dialogs, list, profile, profile_appimage as image,
    profile_dialogs::{self as modals, Found, Modal, Planned},
    profile_handed::{HandedAnswer, HandedJob, Shelf},
    profile_windows as windows, refusal, Change, Handled, Kind, Pane, Permissions, Target,
};

/// A call for the folders of an application, on its way to a worker.
pub struct FindJob {
    source: Arc<dyn Source>,
    tag: u64,
    name: String,
}

impl std::fmt::Debug for FindJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FindJob").field("name", &self.name).finish()
    }
}

impl FindJob {
    /// Asks Calisto. Blocks until it answers: a worker's.
    pub fn run(self) -> FoundAnswer {
        FoundAnswer {
            tag: self.tag,
            result: self.source.profile_find(&self.name),
        }
    }
}

/// The page's state for profiles.
#[derive(Debug, Default)]
pub struct Isolate {
    /// What is typed in the add-path field.
    path: String,
    /// What is typed in the add-bus-name field.
    bus: String,
    /// The fields to empty at the next frame.
    pub(super) clear: bool,
    /// A line the person asked to copy.
    copy: Option<String>,
    /// The profile just removed: its name and how it is called.
    pub removed: Option<(String, String)>,
    /// The dialog of the profiles that is open.
    pub modal: Option<Modal>,
    pub(super) scroll: Scroller,
    /// The call for folders that waits for its worker.
    find: Option<FindJob>,
    /// What the profile shown was handed.
    pub(super) shelf: Shelf,
    /// Malaquita could not be started: said at the next frame.
    unopened: bool,
}

impl Isolate {
    pub fn reset_fields(&mut self) {
        self.path.clear();
        self.bus.clear();
        self.clear = true;
    }

    /// What the fields hold now: a field that left the window took its text with it, and a
    /// button must not add what nobody sees.
    pub(super) fn read_fields(&mut self, fields: &impl Fields) {
        // A field still waiting to be emptied holds another profile's text.
        if self.clear {
            return;
        }
        self.path = fields.text(profile::PATH_FIELD).unwrap_or_default();
        self.bus = fields.text(profile::BUS_FIELD).unwrap_or_default();
    }

    /// What needs the window: the fields to empty and the clipboard.
    pub fn apply(&mut self, cx: &mut AppCx<'_>) {
        if std::mem::take(&mut self.clear) {
            for (field, text) in [
                (profile::PATH_FIELD, self.path.as_str()),
                (profile::BUS_FIELD, self.bus.as_str()),
                (modals::SEARCH_FIELD, ""),
                (modals::KEY_FIELD, ""),
            ] {
                cx.set_field_text(field, text);
            }
        }
        if std::mem::take(&mut self.unopened) {
            cx.show_notice(Notice {
                icon: "circle-alert",
                text: words::MALAQUITA_FAILED.to_owned(),
                kind: NoticeKind::Error,
            });
        }
        if let Some(line) = self.copy.take() {
            cx.copy(line);
            cx.show_notice(Notice {
                icon: "check",
                text: words::COPIED.to_owned(),
                kind: NoticeKind::Info,
            });
        }
    }
}

/// The top bar's line while a profile is shown.
pub fn status(env: &Env) -> String {
    if env.source.panic_on() == Some(true) {
        return words::PANIC_STATUS.to_owned();
    }
    words::status(u32::try_from(env.source.profiles().len()).unwrap_or(u32::MAX))
}

/// `text` without a trailing `:suffix`, and the value of the suffix it had.
fn suffixed<'a, T: Clone>(text: &'a str, words: &[(&str, T)]) -> (&'a str, Option<T>) {
    words
        .iter()
        .find_map(|(word, value)| {
            let rest = text.strip_suffix(word)?.strip_suffix(':')?;
            Some((rest, Some(value.clone())))
        })
        .unwrap_or((text, None))
}

/// A typed path as Calisto takes it: `:ro` or `:rw` at the end, read and write without one.
pub fn typed_path(text: &str) -> Option<(String, PathMode)> {
    let (path, mode) = suffixed(text.trim(), &[("ro", PathMode::Ro), ("rw", PathMode::Rw)]);
    (!path.is_empty()).then(|| (path.to_owned(), mode.unwrap_or(PathMode::Rw)))
}

/// A typed bus name: `:own` to own it, else (or with `:talk`) only to talk to it.
pub fn typed_bus(text: &str) -> Option<(String, ProfileBusPolicy)> {
    let (name, policy) = suffixed(
        text.trim(),
        &[
            ("own", ProfileBusPolicy::Own),
            ("talk", ProfileBusPolicy::Talk),
        ],
    );
    (!name.is_empty()).then(|| (name.to_owned(), policy.unwrap_or(ProfileBusPolicy::Talk)))
}

/// The change of one action on `item`, whose notice says `what` was granted or taken away.
fn change(item: &ProfileItem, action: Action, what: &str, on: bool) -> Change {
    Change {
        actions: vec![action],
        done: words::changed(&item.name, what, on, item.running > 0),
        name: item.name.clone(),
        what: what.to_owned(),
        kind: Kind::Other,
    }
}

impl Permissions {
    /// Time passes in the dialog's list.
    pub(super) fn tick_iso(&mut self, cx: &mut TickCx<'_>) {
        self.iso.scroll.tick(modals::list_key(), cx);
        self.iso.scroll.measure(modals::body_key(), cx);
    }

    /// The call for folders the last event asked for, for the worker.
    pub fn take_find(&mut self) -> Option<FindJob> {
        self.iso.find.take()
    }

    /// Starts the call for folders, if one waits.
    pub(super) fn spawn_find(&mut self, env: &Env) {
        if let Some(job) = self.take_find() {
            let tag = job.tag;
            let started = env.workers.spawn(move || job.run(), Message::Found);
            if !matches!(started, Ok(true)) {
                self.found(FoundAnswer {
                    tag,
                    result: Err(CallError::Dropped),
                });
            }
        }
    }

    /// Asks for what the profile shown was handed, while its editor is on screen: when it is
    /// opened and then when its timer says so. `editor_shown` is whether the last frame drew it,
    /// which a narrow window showing the list does not.
    pub fn watch_handed(&mut self, env: &Env, editor_shown: bool) {
        let Some(Target::Profile(name)) = &self.selected else {
            return;
        };
        let hidden = self.pane == Pane::List && !editor_shown;
        if hidden || self.dialog.is_some() || self.iso.modal.is_some() || self.inflight.is_some() {
            return;
        }
        if !self.iso.shelf.wants(name)
            || !matches!(env.source.link(), Link::ReadOnly | Link::Ready)
            || !env
                .source
                .profiles()
                .iter()
                .any(|item| item.key == *name && item.error.is_none())
        {
            return;
        }
        self.iso.shelf.ask(&env.source, name);
    }

    /// Calisto changed. One that went away may come back newer, even between two frames.
    pub fn link_changed(&mut self, env: &Env) {
        if !matches!(env.source.link(), Link::ReadOnly | Link::Ready) {
            self.iso.shelf.again();
        }
    }

    /// The question [`Permissions::watch_handed`] left for a worker.
    pub fn take_handed(&mut self) -> Option<HandedJob> {
        self.iso.shelf.take_job()
    }

    /// The timer the list waits on: its number and how long it sleeps.
    pub fn take_handed_timer(&mut self) -> Option<(u64, std::time::Duration)> {
        self.iso.shelf.take_timer()
    }

    /// Starts the question and the timer that wait; the question first, since one that finds no worker
    /// sets a timer.
    pub fn spawn_handed(&mut self, env: &Env) {
        if let Some(job) = self.take_handed() {
            let started = env.workers.spawn(move || job.run(), Message::Handed);
            if !matches!(started, Ok(true)) {
                self.iso.shelf.unstarted();
            }
        }
        if let Some((timer, after)) = self.take_handed_timer() {
            // Without its timer the list is read again when the editor is opened again.
            let _ = env.workers.spawn(
                move || {
                    thread::sleep(after);
                    timer
                },
                Message::HandedTick,
            );
        }
    }

    /// The list a worker brought back.
    pub fn handed(&mut self, answer: HandedAnswer) {
        self.iso.shelf.answer(answer);
    }

    /// A timer of the list ran out.
    pub fn handed_timer(&mut self, timer: u64) {
        self.iso.shelf.timer(timer);
    }

    /// The page was left: the list is read again on the way back.
    pub fn leave(&mut self) {
        self.iso.shelf.again();
    }

    /// The name of the profile whose documents `change` withdraws; the list is stale from here.
    pub(super) fn settled_handed(&mut self, change: Option<&Change>) -> Option<String> {
        let change = change?;
        matches!(change.actions.first(), Some(Action::HandedWithdraw { .. })).then(|| {
            self.iso.shelf.again();
            change.name.clone()
        })
    }

    /// The folders a worker brought back, for the dialog that still waits for them.
    pub fn found(&mut self, answer: FoundAnswer) {
        if let Some(Modal::Find {
            found,
            granted,
            home,
            ..
        }) = &mut self.iso.modal
        {
            if matches!(found, Found::Searching(tag) if *tag == answer.tag) {
                *found = match answer.result {
                    Ok(mut folders) => {
                        let any = !folders.is_empty();
                        folders.retain(|folder| {
                            !granted.contains(&modals::expanded(&folder.path, home.as_deref()))
                        });
                        if any && folders.is_empty() {
                            Found::Granted
                        } else {
                            Found::Done(folders)
                        }
                    }
                    Err(error) => Found::Failed(calisto_client::copy::call_error(&error)),
                };
            }
        }
    }

    /// What Calisto says a new profile would write, for the box that still waits for it.
    pub(super) fn planned(
        &mut self,
        candidate: CandidateItem,
        result: Result<ActionResult, CallError>,
    ) {
        let waited = matches!(
            &self.iso.modal,
            Some(Modal::Checking(c)) if c.entry == candidate.entry
        );
        if !waited {
            return;
        }
        self.iso.modal = None;
        match result {
            Ok(result) => {
                let name = result.effects.iter().find_map(created);
                match name {
                    Some(name) if result.status == ResultStatus::Applied => {
                        // The confirm scrolls on its own: not from where the list was left.
                        self.iso.scroll = Scroller::default();
                        self.iso.modal = Some(Modal::Confirm(Box::new(Planned {
                            candidate,
                            name,
                            effects: result.effects,
                        })));
                    }
                    _ => {
                        let own = (result.reason == Some(Reason::X11Required))
                            .then(|| words::BRIDGE_REFUSAL.to_owned());
                        self.dialog = Some(refusal(&result.status, result.reason.as_ref(), own));
                    }
                }
            }
            Err(error) => {
                self.dialog = Some(dialogs::failed(
                    calisto_client::copy::call_error(&error),
                    None,
                ));
            }
        }
    }

    /// The check of a new profile that could not be asked.
    pub(super) fn stop_checking(&mut self) {
        if matches!(self.iso.modal, Some(Modal::Checking(_))) {
            self.iso.modal = None;
        }
    }

    /// The profile dialog that is open.
    pub fn iso_modal(&self) -> Option<&Modal> {
        self.iso.modal.as_ref()
    }

    /// Shows the profile `name`: what a launch asked for. It waits for a profile not yet read.
    pub fn open_profile(&mut self, name: String) {
        self.dialog = None;
        self.iso.modal = None;
        self.show_profile(name);
    }

    fn show_profile(&mut self, name: String) {
        self.selected = Some(Target::Profile(name));
        self.pane = Pane::Editor;
        self.editor_scroll = Default::default();
        self.iso.reset_fields();
        self.iso.shelf.again();
    }

    pub(super) fn iso_view(&self, env: &Env, cx: &ViewCx<'_>) -> Option<View> {
        self.iso
            .modal
            .as_ref()
            .map(|modal| modals::view(modal, env, &self.iso.scroll, cx))
    }

    /// Opens the dialog that isolates an application from the menu.
    pub(super) fn add_pressed(&mut self, env: &Env) -> bool {
        let list::Isolation::Shown { add: true, .. } = list::isolation(env) else {
            return false;
        };
        if self.inflight.is_some() {
            return false;
        }
        self.iso.scroll = Scroller::default();
        self.iso.clear = true;
        self.iso.modal = Some(Modal::Create {
            query: String::new(),
            picked: None,
        });
        true
    }

    /// An event while a profile dialog is open: everything it takes is the dialog's.
    pub(super) fn iso_event(&mut self, ev: &UiEvent, env: &Env, text: Option<&str>) -> Handled {
        let taken = |job| Handled { taken: true, job };
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                let key = *key;
                if key == dialogs::cancel_key() {
                    self.iso.modal = None;
                    return taken(None);
                }
                if key == dialogs::ok_key() {
                    return taken(self.iso_agree(env));
                }
                self.iso_pick(key, env);
                taken(None)
            }
            UiEvent::FieldChanged(id) if *id == modals::SEARCH_FIELD => {
                if let (Some(Modal::Create { query, picked }), Some(text)) =
                    (&mut self.iso.modal, text)
                {
                    text.clone_into(query);
                    *picked = None;
                    self.iso.scroll = Scroller::default();
                }
                taken(None)
            }
            UiEvent::FieldChanged(id) if *id == modals::KEY_FIELD => {
                if let (Some(Modal::Key { typed, .. }), Some(text)) = (&mut self.iso.modal, text) {
                    text.clone_into(typed);
                }
                taken(None)
            }
            UiEvent::Scroll(..) => {
                self.iso.scroll.event(ev);
                taken(None)
            }
            _ => Handled {
                taken: false,
                job: None,
            },
        }
    }

    fn iso_pick(&mut self, key: Key, env: &Env) {
        match &mut self.iso.modal {
            Some(Modal::Create { query, picked }) => {
                if let Some(candidate) = modals::candidates(env, query)
                    .into_iter()
                    .find(|c| modals::candidate_key(&c.entry) == key)
                {
                    *picked = Some(candidate.entry);
                }
            }
            Some(Modal::Find {
                found: Found::Done(folders),
                picked,
                ..
            }) => {
                if let Some(FoundFolder { path, .. }) = folders
                    .iter()
                    .find(|folder| modals::pick_key(&folder.path) == key)
                {
                    if !picked.remove(path) {
                        picked.insert(path.clone());
                    }
                }
            }
            _ => {}
        }
    }

    /// The dialog's button: the next step, or the call the person agreed to.
    fn iso_agree(&mut self, env: &Env) -> Option<super::Job> {
        if !self.iso.modal.as_ref().is_some_and(modals::can_agree) {
            return None;
        }
        let free = self.can_isolate(env);
        let change = match self.iso.modal.take()? {
            Modal::Create { query, picked } => {
                let next = modals::candidates(env, "")
                    .into_iter()
                    .find(|c| Some(&c.entry) == picked.as_ref())
                    .map(|c| modals::after_pick(c, env.source.x11_support()));
                return match next {
                    Some(Modal::Checking(candidate)) if free => {
                        self.iso.modal = Some(Modal::Checking(candidate.clone()));
                        Some(self.start_plan(env, candidate))
                    }
                    // A call in flight: the pick waits in the list.
                    Some(Modal::Checking(_)) => {
                        self.iso.modal = Some(Modal::Create { query, picked });
                        None
                    }
                    other => {
                        self.iso.modal = other;
                        None
                    }
                };
            }
            Modal::Confirm(plan) => {
                let Planned { candidate, .. } = *plan;
                Change {
                    actions: vec![Action::ProfileCreate {
                        entry: candidate.entry,
                    }],
                    done: words::isolated(&candidate.name),
                    what: candidate.name.clone(),
                    name: candidate.name,
                    kind: Kind::Other,
                }
            }
            Modal::Find {
                key, name, picked, ..
            } => Change {
                done: words::folders_added(&name, picked.len()),
                actions: picked
                    .into_iter()
                    .map(|path| Action::ProfilePath {
                        name: key.clone(),
                        path,
                        mode: Some(PathMode::Rw),
                    })
                    .collect(),
                what: name.clone(),
                name,
                kind: Kind::Other,
            },
            Modal::Remove(item) => Change {
                actions: vec![Action::ProfileRemove {
                    name: item.key.clone(),
                }],
                done: words::profile_removed(&item.name),
                what: item.name.clone(),
                name: item.name.clone(),
                kind: Kind::Other,
            },
            Modal::Managed { .. } => {
                self.open_malaquita(env);
                return None;
            }
            Modal::Key { item, typed } => {
                if let Some(why) = moved(env, &item) {
                    self.dialog = Some(dialogs::failed(why, None));
                    return None;
                }
                let version = item.review.as_ref().and_then(|r| r.version.as_deref());
                let unsigned = item
                    .review
                    .as_ref()
                    .is_some_and(|r| r.kind == ReviewKind::UnsignedAfterSigned);
                Change {
                    done: words::key_accepted(&item.name, version, unsigned),
                    actions: vec![item.accept_key_action(&typed)?],
                    what: item.name.clone(),
                    name: item.name,
                    kind: Kind::Other,
                }
            }
            Modal::Checking(_) | Modal::Refuse { .. } => return None,
        };
        // A link that went, or a call in flight, sends nothing: the dialog just closes.
        free.then(|| self.start(env, change, false))
    }

    fn open_malaquita(&mut self, env: &Env) {
        let started = env
            .workers
            .spawn(activation::open_malaquita, Message::Malaquita);
        // `Ok(false)` is a window without its loop yet, and the tests.
        self.iso.unopened = started.is_err();
    }

    fn open_review(&mut self, env: &Env, profile: &str) -> bool {
        let Some(app) = image::of(env, profile).filter(|app| app.review.is_some()) else {
            return false;
        };
        if !image::can_accept(env) {
            return false;
        }
        self.iso.clear = true;
        self.iso.scroll = Scroller::default();
        self.iso.modal = Some(Modal::Key {
            item: Box::new(app),
            typed: String::new(),
        });
        true
    }

    /// The find and remove dialogs of the profile shown.
    fn open_dialog(&mut self, key: Key, env: &Env, item: &ProfileItem) -> bool {
        if key == profile::remove_key() {
            self.iso.modal = Some(match image::of(env, &item.key) {
                Some(app) => Modal::Managed {
                    name: app.name,
                    key: app.key,
                },
                None => Modal::Remove(Box::new(item.clone())),
            });
            return true;
        }
        if key == profile::find_key() && item.error.is_none() {
            self.next_tag += 1;
            self.iso.scroll = Scroller::default();
            let home = profile::person_home(item);
            self.iso.modal = Some(Modal::Find {
                granted: item
                    .paths
                    .iter()
                    .map(|path| modals::expanded(&path.path, home))
                    .collect(),
                home: home.map(str::to_owned),
                key: item.key.clone(),
                name: item.name.clone(),
                found: Found::Searching(self.next_tag),
                picked: BTreeSet::new(),
            });
            self.iso.find = Some(FindJob {
                source: Arc::clone(&env.source),
                tag: self.next_tag,
                name: item.key.clone(),
            });
            return true;
        }
        false
    }

    /// Whether Calisto takes changes to profiles.
    pub(super) fn can_isolate(&self, env: &Env) -> bool {
        env.source.link() == Link::Ready
            && env.source.actions().contains(&ActionKind::ProfileSet)
            && self.inflight.is_none()
    }

    /// Keeps what is typed in the profile's fields.
    pub(super) fn iso_field(&mut self, ev: &UiEvent, text: Option<&str>) -> Option<Handled> {
        let UiEvent::FieldChanged(id) = ev else {
            return None;
        };
        let slot = match *id {
            id if id == profile::PATH_FIELD => &mut self.iso.path,
            id if id == profile::BUS_FIELD => &mut self.iso.bus,
            _ => return None,
        };
        if let Some(text) = text {
            text.clone_into(slot);
        }
        Some(Handled {
            taken: true,
            job: None,
        })
    }

    /// A click or Enter on a control of the editor of `item`.
    pub(super) fn profile_pressed(
        &mut self,
        key: Key,
        activated: bool,
        env: &Env,
        item: &ProfileItem,
    ) -> Handled {
        let taken = |taken| Handled { taken, job: None };
        if key == profile::copy_key() {
            self.iso.copy = profile::mime_command(item);
            return taken(true);
        }
        // Opening Malaquita changes nothing of Calisto's.
        if key == image::malaquita_key() {
            self.open_malaquita(env);
            return taken(true);
        }
        if !self.can_isolate(env) {
            return taken(false);
        }
        if key == image::review_key() {
            return taken(self.open_review(env, &item.key));
        }
        if self.open_dialog(key, env, item) {
            return taken(true);
        }
        if item.error.is_none() {
            if let Some(change) = windows::change(key, item, env.source.x11_support()) {
                return Handled {
                    taken: true,
                    job: Some(self.start(env, change, false)),
                };
            }
            if let Some(change) = self.iso.shelf.change(key, item) {
                return Handled {
                    taken: true,
                    job: Some(self.start(env, change, false)),
                };
            }
        }
        let Some(change) = self.profile_change(key, activated, item) else {
            return taken(false);
        };
        Handled {
            taken: true,
            job: Some(self.start(env, change, false)),
        }
    }

    /// A field adds what it holds only on Enter (`activated`): a click inside it places the
    /// caret and must grant nothing.
    fn profile_change(&mut self, key: Key, activated: bool, item: &ProfileItem) -> Option<Change> {
        // A file that cannot be read takes no change.
        if item.error.is_some() {
            return None;
        }
        let name = item.key.clone();
        let switches = [
            (ProfileKey::Network, item.values.network, words::NETWORK),
            (ProfileKey::Pulseaudio, item.values.pulseaudio, words::SOUND),
            (ProfileKey::Dri, item.values.dri, words::GPU),
            (ProfileKey::Look, item.values.look, words::LOOK),
        ];
        for (switch, on, what) in switches {
            if key == profile::switch_key(&switch) {
                let action = Action::ProfileSet {
                    name,
                    key: switch,
                    value: !on,
                };
                return Some(change(item, action, what, !on));
            }
        }
        for portal in [
            PortalKey::FileChooser,
            PortalKey::Notifications,
            PortalKey::Camera,
            PortalKey::Screenshot,
            PortalKey::Screencast,
            PortalKey::OpenUri,
        ] {
            if key == profile::portal_key(&portal) {
                let on = !item.portals.contains(&portal);
                let what = words::portal(portal.as_str()).map_or("", |(title, _)| title);
                let action = Action::ProfilePortal { name, portal, on };
                return Some(change(item, action, what, on));
            }
        }
        for path in &item.paths {
            if key == profile::path_key(&path.path) {
                let action = Action::ProfilePath {
                    name,
                    path: path.path.clone(),
                    mode: None,
                };
                return Some(change(item, action, &path.path, false));
            }
        }
        for entry in &item.bus {
            if key == profile::bus_key(&entry.name) {
                let action = Action::ProfileBus {
                    name,
                    bus_name: entry.name.clone(),
                    policy: None,
                };
                return Some(change(item, action, &entry.name, false));
            }
        }
        if key == profile::path_add_key() || (activated && key == profile::path_field_key()) {
            let (path, mode) = typed_path(&self.iso.path)?;
            self.iso.path.clear();
            self.iso.clear = true;
            let action = Action::ProfilePath {
                name,
                path: path.clone(),
                mode: Some(mode),
            };
            return Some(change(item, action, &path, true));
        }
        if key == profile::bus_add_key() || (activated && key == profile::bus_field_key()) {
            let (bus_name, policy) = typed_bus(&self.iso.bus)?;
            self.iso.bus.clear();
            self.iso.clear = true;
            let action = Action::ProfileBus {
                name,
                bus_name: bus_name.clone(),
                policy: Some(policy),
            };
            return Some(change(item, action, &bus_name, true));
        }
        None
    }

    /// A change Calisto applied: a removed profile is remembered to say so in the editor, and a
    /// new one is shown.
    pub(super) fn settled_profile(&mut self, change: Option<&Change>, effects: &[Effect]) {
        let Some(Change { actions, name, .. }) = change else {
            return;
        };
        match actions.as_slice() {
            [Action::ProfileRemove { name: key }] => {
                self.iso.removed = Some((key.clone(), name.clone()));
            }
            [Action::ProfileCreate { .. }] => {
                if let Some(name) = effects.iter().find_map(created) {
                    self.show_profile(name);
                }
            }
            _ => {}
        }
    }
}

/// The name of the profile an effect writes.
fn created(effect: &Effect) -> Option<String> {
    match effect {
        Effect::Profile { name, .. } => Some(name.clone()),
        _ => None,
    }
}

/// Why the accept of `shown` must not be sent: what Calisto holds now is not what the dialog
/// showed, or it no longer takes keys.
fn moved(env: &Env, shown: &AppimageItem) -> Option<String> {
    // Without the link the list reads empty, which says nothing about the review.
    if env.source.link() != Link::Ready {
        return Some(calisto_client::copy::call_error(&CallError::Dropped));
    }
    let now = image::of(env, &shown.profile).and_then(|app| app.review);
    let reason = match now {
        None => Reason::NotPending,
        Some(review) if Some(&review) != shown.review.as_ref() => Reason::Changed,
        Some(_) if !image::can_accept(env) => {
            return Some(
                calisto_client::copy::reason(&ResultStatus::Refused, Some(&Reason::Disabled))
                    .to_owned(),
            )
        }
        Some(_) => return None,
    };
    words::appimage_reason(&reason, &shown.key, env.source.x11_support())
}
