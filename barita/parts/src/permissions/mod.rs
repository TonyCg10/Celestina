//! Permisos: the list of applications beside the editor of one application's Flatpak override, the
//! leftovers of uninstalled applications, the remembered screen-sharing sessions and the dialogs
//! that ask before a broad grant or a removal. Every change is Calisto's `act` and `undo`.

mod dialogs;
mod editor;
mod leftover;
mod list;
pub mod profile;
pub mod profile_appimage;
pub mod profile_dialogs;
pub mod profile_handed;
mod profile_page;
pub mod profile_windows;
mod screencast;
mod vocabulary;

pub use list::search_key;

#[cfg(test)]
mod profile_appimage_tests;
#[cfg(test)]
mod profile_handed_tests;
#[cfg(test)]
mod profile_review_tests;
#[cfg(test)]
mod profile_tests;
#[cfg(test)]
mod profile_windows_tests;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use calisto_client::{
    Action, ActionKind, ActionResult, CandidateItem, Effect, FlatpakItem, Link, PermissionItem,
    ProfileItem, ProfileKey, Reason, ResultStatus, Source, Warning, X11Support,
};
use celestina_app::{
    controls::{icon_button, Label},
    nav::{self, NavMode},
    wheel_key, AppCx, Notice, NoticeAction, NoticeKind, TickCx, UiEvent, View, ViewCx,
};
use celestina_ui::{view, Key};

use crate::{
    copy, copy_profiles,
    message::{Message, Section},
    source::{Acted, Env},
    widgets::{blank, column_width, note, page_area, tilde, visible, Scroller},
};

pub use dialogs::Dialog;
pub use list::tile;
use list::Target;
pub use profile_handed::{HandedAnswer, HandedJob};
pub use profile_page::FindJob;
use profile_page::Isolate;

/// `UiEvent::NoticeAction` id of «Deshacer» on this page's notices.
pub const UNDO: u32 = 2;

/// Why a grant is broad, to say in the dialog what it opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Files,
    Devices,
    Other,
}

/// What the person asked of Calisto and what the notice says when it is done.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub actions: Vec<Action>,
    pub done: String,
    /// The application's name and the name of what changes, for the dialogs.
    pub name: String,
    pub what: String,
    pub kind: Kind,
}

/// How a call is made.
#[derive(Clone, Debug)]
enum Run {
    /// A dry run first; the real `act` follows unless the grant is broad or nothing changes.
    Try(Vec<Action>),
    /// The real `act` the person already agreed to.
    Act(Vec<Action>),
    /// A dry run alone: what a new profile would write, for the box that asks.
    Plan(Vec<Action>),
    Undo(String),
}

/// A call on its way to a worker.
pub struct Job {
    source: Arc<dyn Source>,
    tag: u64,
    run: Run,
}

impl Job {
    /// Asks Calisto. Blocks until it answers: a worker's.
    pub fn run(self) -> Acted {
        let source = self.source;
        let result = match self.run {
            Run::Try(actions) => try_then_act(source.as_ref(), &actions),
            Run::Act(actions) => source.act(&actions, false),
            Run::Plan(actions) => source.act(&actions, true),
            Run::Undo(id) => source.undo(&id),
        };
        Acted {
            section: Section::Permissions,
            tag: self.tag,
            result,
        }
    }
}

/// The dry run's answer when it stops the change (broad, nothing to do, refused), else the real one.
fn try_then_act(
    source: &dyn Source,
    actions: &[Action],
) -> Result<ActionResult, calisto_client::CallError> {
    let dry = source.act(actions, true)?;
    let broad = dry.warnings.contains(&Warning::Broad);
    if dry.status != ResultStatus::Applied || broad {
        return Ok(dry);
    }
    source.act(actions, false)
}

/// The call in flight: the page waits for it before it takes another.
#[derive(Debug)]
struct Inflight {
    tag: u64,
    change: Option<Change>,
    plan: Option<Box<CandidateItem>>,
    /// What Calisto said of the own X server when the call was sent, for the words of its refusal.
    x11: X11Support,
}

/// What the page tells the window after a call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It worked; `undoable` says the notice carries «Deshacer».
    Said { text: String, undoable: bool },
    /// Nothing to say: a dialog opened or nothing changed.
    Quiet,
}

/// What an event did.
pub struct Handled {
    pub taken: bool,
    pub job: Option<Job>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Pane {
    #[default]
    List,
    Editor,
}

/// What the editor shows for a target.
enum Page {
    Editor {
        target: Target,
        item: FlatpakItem,
        name: String,
        portal: Vec<PermissionItem>,
    },
    Leftover {
        app: String,
        name: String,
        item: Option<FlatpakItem>,
        portal: Vec<PermissionItem>,
    },
    Screencast {
        sessions: Vec<PermissionItem>,
    },
    Profile(Box<ProfileItem>),
    /// The profile the person just removed.
    Removed(String),
}

/// The page's state: its search, the selection, the dialog it has open and the call it waits for.
#[derive(Debug, Default)]
pub struct Permissions {
    query: String,
    selected: Option<Target>,
    pane: Pane,
    list_scroll: Scroller,
    editor_scroll: Scroller,
    dialog: Option<Dialog>,
    inflight: Option<Inflight>,
    undo_id: Option<String>,
    next_tag: u64,
    iso: Isolate,
}

/// Whether Calisto takes changes.
fn can_change(env: &Env) -> bool {
    env.source.link() == Link::Ready && env.source.actions().contains(&ActionKind::FlatpakEntry)
}

/// The page for `target`, read from what Calisto reports.
fn page_of(env: &Env, target: &Target) -> Option<Page> {
    let items = list::items(env);
    let portal = list::portal(env);
    match target {
        Target::Profile(name) => env
            .source
            .profiles()
            .into_iter()
            .find(|item| item.key == *name)
            .map(|item| {
                let item = profile::named(item, &env.source.appimages());
                Page::Profile(Box::new(item))
            }),
        Target::Screencast => Some(Page::Screencast {
            sessions: list::sessions(&portal).into_iter().cloned().collect(),
        }),
        Target::Global => {
            let item = editor::item_or_blank(
                list::item_of(&items, target),
                target,
                copy::permissions::GLOBAL_NAME,
            );
            Some(Page::Editor {
                target: target.clone(),
                item,
                name: copy::permissions::GLOBAL_NAME.to_owned(),
                portal: Vec::new(),
            })
        }
        Target::App(id) => {
            let item = list::item_of(&items, target);
            let of_app: Vec<PermissionItem> =
                portal.iter().filter(|p| p.app.id == *id).cloned().collect();
            let name = item
                .as_ref()
                .map(|item| item.app.name.clone())
                .or_else(|| of_app.first().map(|p| p.app.name.clone()))
                .unwrap_or_else(|| id.clone());
            match item {
                Some(item) if item.installed => Some(Page::Editor {
                    target: target.clone(),
                    item,
                    name,
                    portal: of_app,
                }),
                item => (item.is_some() || !of_app.is_empty()).then_some(Page::Leftover {
                    app: id.clone(),
                    name,
                    item,
                    portal: of_app,
                }),
            }
        }
    }
}

/// The dialog of a change Calisto did not make; `own` says it better than the client's words.
fn refusal(status: &ResultStatus, reason: Option<&Reason>, own: Option<String>) -> Dialog {
    let detail = match reason {
        Some(reason) => format!("{}: {}", status.as_str(), reason.as_str()),
        None => status.as_str().to_owned(),
    };
    let text = own.unwrap_or_else(|| calisto_client::copy::reason(status, reason).to_owned());
    dialogs::failed(text, Some(detail))
}

/// Calisto refuses an own X server, asked for a profile or a new one, without the programs for it.
fn bridge_gone(change: Option<&Change>, result: &ActionResult) -> Option<String> {
    if result.reason != Some(Reason::X11Required) {
        return None;
    }
    match change?.actions.first()? {
        Action::ProfileSet {
            key: ProfileKey::X11,
            value: true,
            ..
        } => Some(copy_profiles::BRIDGE_GONE.to_owned()),
        Action::ProfileCreate { .. } => Some(copy_profiles::BRIDGE_REFUSAL.to_owned()),
        _ => None,
    }
}

/// A profile's removal stopped by a launcher file someone else wrote over: which one.
fn edited_by_hand(change: Option<&Change>, result: &ActionResult) -> Option<String> {
    let removing = matches!(change?.actions.first(), Some(Action::ProfileRemove { .. }));
    if !removing || result.reason != Some(Reason::ChangedSince) {
        return None;
    }
    result.effects.iter().find_map(|effect| match effect {
        Effect::DesktopEntry { path, .. } => Some(copy_profiles::changed_file(&tilde(path))),
        _ => None,
    })
}

impl Permissions {
    /// Forgets the word of the page's search.
    pub fn clear_search(&mut self) {
        self.query.clear();
    }

    pub fn new() -> Permissions {
        Permissions::default()
    }

    /// The top bar's line after the title: the profiles' while one is shown.
    pub fn status(&self, env: &Env) -> Option<String> {
        if let Some(Target::Profile(_)) = self.current(env) {
            return Some(profile_page::status(env));
        }
        Some(list::status(env))
    }

    /// The target the editor shows: the person's pick while it exists, else the list's first.
    fn current(&self, env: &Env) -> Option<Target> {
        let all = list::entries(env, "");
        if let (Some(Target::Profile(name)), Some((gone, _))) = (&self.selected, &self.iso.removed)
        {
            if name == gone
                && !all
                    .iter()
                    .any(|e| e.target == Target::Profile(name.clone()))
            {
                return self.selected.clone();
            }
        }
        self.selected
            .clone()
            .filter(|target| all.iter().any(|e| e.target == *target))
            .or_else(|| all.first().map(|e| e.target.clone()))
    }

    /// The dialog the page has open, if any.
    pub fn dialog(&self) -> Option<&Dialog> {
        self.dialog.as_ref()
    }

    /// Whether a call is waiting for its answer.
    pub fn busy(&self) -> bool {
        self.inflight.is_some()
    }

    fn start(&mut self, env: &Env, change: Change, try_first: bool) -> Job {
        self.next_tag += 1;
        let actions = change.actions.clone();
        self.inflight = Some(Inflight {
            tag: self.next_tag,
            change: Some(change),
            plan: None,
            x11: env.source.x11_support(),
        });
        Job {
            source: Arc::clone(&env.source),
            tag: self.next_tag,
            run: if try_first {
                Run::Try(actions)
            } else {
                Run::Act(actions)
            },
        }
    }

    fn start_plan(&mut self, env: &Env, candidate: Box<CandidateItem>) -> Job {
        self.next_tag += 1;
        let actions = vec![Action::ProfileCreate {
            entry: candidate.entry.clone(),
        }];
        self.inflight = Some(Inflight {
            tag: self.next_tag,
            change: None,
            plan: Some(candidate),
            x11: env.source.x11_support(),
        });
        Job {
            source: Arc::clone(&env.source),
            tag: self.next_tag,
            run: Run::Plan(actions),
        }
    }

    fn start_undo(&mut self, env: &Env, id: String) -> Job {
        self.next_tag += 1;
        self.inflight = Some(Inflight {
            tag: self.next_tag,
            change: None,
            plan: None,
            x11: env.source.x11_support(),
        });
        Job {
            source: Arc::clone(&env.source),
            tag: self.next_tag,
            run: Run::Undo(id),
        }
    }

    /// What an event does to the page: the state it changes and the call it starts.
    pub fn handle(&mut self, ev: &UiEvent, env: &Env, search: Option<&str>) -> Handled {
        let none = Handled {
            taken: false,
            job: None,
        };
        let taken = Handled {
            taken: true,
            job: None,
        };
        if self.iso.modal.is_some() && !matches!(ev, UiEvent::NoticeAction(_)) {
            return self.iso_event(ev, env, search);
        }
        if let UiEvent::Click(key) | UiEvent::Activate(key) = ev {
            if self.dialog.is_some() {
                return self.answer(*key, env).unwrap_or(none);
            }
        }
        if let Some(handled) = self.iso_field(ev, search) {
            return handled;
        }
        match ev {
            UiEvent::NoticeAction(id) if *id == UNDO => {
                // Nothing starts under a dialog or beside a call in flight, and
                // the undo waits for the next click then.
                let free = self.inflight.is_none()
                    && self.dialog.is_none()
                    && self.iso.modal.is_none()
                    && env.source.link() == Link::Ready;
                let job = if free {
                    self.undo_id
                        .take()
                        .map(|undo_id| self.start_undo(env, undo_id))
                } else {
                    None
                };
                Handled { taken: true, job }
            }
            UiEvent::FieldChanged(id) if *id == list::SEARCH => {
                if let Some(text) = search {
                    text.clone_into(&mut self.query);
                }
                taken
            }
            UiEvent::Scroll(key, _, _) => {
                let entries = list::entries(env, &self.query);
                let in_list = *key == wheel_key(list::list_key())
                    || *key == list::add_key()
                    || entries.iter().any(|e| list::row_key(&e.target) == *key);
                let used = if in_list {
                    self.list_scroll.event(ev)
                } else {
                    self.editor_scroll.event(ev)
                };
                Handled {
                    taken: used,
                    job: None,
                }
            }
            UiEvent::Click(key) => self.pressed(*key, false, env),
            UiEvent::Activate(key) => self.pressed(*key, true, env),
            _ => none,
        }
    }

    /// A click or activation when no dialog is open.
    fn pressed(&mut self, key: Key, activated: bool, env: &Env) -> Handled {
        let none = Handled {
            taken: false,
            job: None,
        };
        if key == list::add_key() {
            return Handled {
                taken: self.add_pressed(env),
                job: None,
            };
        }
        let entries = list::entries(env, &self.query);
        if let Some(entry) = entries.iter().find(|e| list::row_key(&e.target) == key) {
            self.selected = Some(entry.target.clone());
            self.pane = Pane::Editor;
            self.editor_scroll = Scroller::default();
            self.iso.reset_fields();
            self.iso.shelf.again();
            return Handled {
                taken: true,
                job: None,
            };
        }
        if key == editor::back_key() {
            self.pane = Pane::List;
            return Handled {
                taken: true,
                job: None,
            };
        }
        let enabled = can_change(env) && self.inflight.is_none();
        let Some(page) = self.current(env).and_then(|t| page_of(env, &t)) else {
            return none;
        };
        if let Page::Profile(item) = &page {
            return self.profile_pressed(key, activated, env, item);
        }
        if !enabled {
            return none;
        }
        let mut change = None;
        match &page {
            Page::Editor {
                target,
                item,
                name,
                portal,
            } => {
                let global = *target == Target::Global;
                if key == editor::reset_key() && item.has_override {
                    let change = Change {
                        actions: vec![Action::FlatpakReset {
                            app: item.key.clone(),
                        }],
                        done: copy::permissions::reset_done(name),
                        name: name.clone(),
                        what: name.clone(),
                        kind: Kind::Other,
                    };
                    self.dialog = Some(dialogs::reset(
                        change,
                        &item.key,
                        global,
                        item.raw.as_deref(),
                        item.raw_truncated,
                    ));
                    return Handled {
                        taken: true,
                        job: None,
                    };
                }
                let refs: Vec<&PermissionItem> = portal.iter().collect();
                let blocks = editor::blocks(item, &refs, global);
                change = editor::change_for(key, &item.key, name, &blocks);
            }
            Page::Leftover {
                app,
                name,
                item,
                portal,
            } => {
                if key == leftover::remove_key() {
                    let refs: Vec<&PermissionItem> = portal.iter().collect();
                    self.dialog = Some(leftover::dialog(app, name, item.as_ref(), &refs));
                    return Handled {
                        taken: true,
                        job: None,
                    };
                }
            }
            Page::Screencast { sessions } => {
                let refs: Vec<&PermissionItem> = sessions.iter().collect();
                if key == screencast::forget_all_key() {
                    self.dialog = Some(screencast::dialog(&refs));
                    return Handled {
                        taken: true,
                        job: None,
                    };
                }
                change = screencast::change_for(key, &refs);
            }
            Page::Profile(_) | Page::Removed(_) => {}
        }
        match change {
            Some(change) => Handled {
                taken: true,
                job: Some(self.start(env, change, true)),
            },
            None => none,
        }
    }

    /// A click while a dialog is open: its two buttons.
    fn answer(&mut self, key: Key, env: &Env) -> Option<Handled> {
        if key == dialogs::cancel_key() {
            self.dialog = None;
        } else if key == dialogs::ok_key() {
            // A link that went, or a call in flight, sends nothing: the
            // dialog just closes.
            let free = self.inflight.is_none() && can_change(env);
            let job = self
                .dialog
                .take()
                .and_then(|dialog| dialog.change().cloned())
                .filter(|_| free)
                .map(|change| self.start(env, change, false));
            return Some(Handled { taken: true, job });
        } else {
            return None;
        }
        Some(Handled {
            taken: true,
            job: None,
        })
    }

    /// A click, a key or a field change reached the page; true when it was the page's.
    pub fn event(&mut self, ev: &UiEvent, env: &Env, cx: &mut AppCx<'_>) -> bool {
        let search = match ev {
            UiEvent::FieldChanged(id) => cx.field_text(*id).map(str::to_owned),
            _ => None,
        };
        if matches!(ev, UiEvent::Click(_) | UiEvent::Activate(_)) && self.iso.modal.is_none() {
            self.iso.read_fields(cx);
        }
        let handled = self.handle(ev, env, search.as_deref());
        self.iso.apply(cx);
        // The dialog's button goes while Calisto checks: focus stays in the dialog, on Cancel.
        if matches!(self.iso.modal, Some(profile_dialogs::Modal::Checking(_))) {
            cx.focus(dialogs::cancel_key());
        }
        self.spawn_find(env);
        if let Some(job) = handled.job {
            let started = env.workers.spawn(move || job.run(), Message::Acted);
            if !matches!(started, Ok(true)) {
                self.inflight = None;
                self.stop_checking();
                cx.show_notice(Notice {
                    icon: "circle-alert",
                    text: calisto_client::copy::call_error(&calisto_client::CallError::Dropped),
                    kind: NoticeKind::Error,
                });
            }
        }
        handled.taken
    }

    /// What a worker's answer means: it keeps the undo, opens a dialog or says what happened.
    pub fn settle(&mut self, acted: Acted) -> Outcome {
        let Some(inflight) = self.inflight.take_if(|call| call.tag == acted.tag) else {
            return Outcome::Quiet;
        };
        if let Some(candidate) = inflight.plan {
            self.planned(*candidate, acted.result);
            return Outcome::Quiet;
        }
        let undo = inflight.change.is_none();
        let handed = self.settled_handed(inflight.change.as_ref());
        let result = match acted.result {
            Ok(result) => result,
            // The portal is silent, or the service is stopping with the withdrawal half done.
            Err(calisto_client::CallError::Service(error))
                if error.code == calisto_client::ErrorCode::Unavailable && handed.is_some() =>
            {
                let text = copy_profiles::handed_partial(handed.as_deref().unwrap_or_default(), 0);
                self.dialog = Some(dialogs::failed(visible(&text), None));
                return Outcome::Quiet;
            }
            Err(error) => {
                self.dialog = Some(dialogs::failed(
                    calisto_client::copy::call_error(&error),
                    None,
                ));
                return Outcome::Quiet;
            }
        };
        match result.status {
            ResultStatus::Applied if result.dry_run => {
                if let Some(change) = inflight.change {
                    self.dialog = Some(dialogs::broad(change, &result.effects));
                }
                Outcome::Quiet
            }
            // A rollback, and its undo, are long jobs Calisto only accepts.
            ResultStatus::Applied | ResultStatus::Accepted => {
                self.settled_profile(inflight.change.as_ref(), &result.effects);
                let text = match inflight.change {
                    Some(change) if handed.is_some() => {
                        profile_handed::said(&change.name, &result.effects, &self.iso.shelf.sent)
                    }
                    Some(change) => change.done,
                    None => copy::drift::UNDONE.to_owned(),
                };
                self.undo_id = if undo { None } else { result.undo_id.clone() };
                Outcome::Said {
                    text: visible(&text),
                    undoable: self.undo_id.is_some(),
                }
            }
            ResultStatus::Already => Outcome::Quiet,
            ResultStatus::Failed if handed.is_some() && result.reason == Some(Reason::Bus) => {
                let text = copy_profiles::handed_partial(
                    handed.as_deref().unwrap_or_default(),
                    profile_handed::gone(&result.effects),
                );
                self.dialog = Some(dialogs::failed(visible(&text), None));
                Outcome::Quiet
            }
            _ => {
                let own = inflight
                    .change
                    .as_ref()
                    .and_then(|change| change.actions.first())
                    .and_then(Action::appimage_name)
                    .zip(result.reason.as_ref())
                    .and_then(|(name, reason)| {
                        copy_profiles::appimage_reason(reason, name, inflight.x11)
                    })
                    .or_else(|| bridge_gone(inflight.change.as_ref(), &result))
                    .or_else(|| edited_by_hand(inflight.change.as_ref(), &result));
                self.dialog = Some(refusal(&result.status, result.reason.as_ref(), own));
                Outcome::Quiet
            }
        }
    }

    /// A worker that ran a call of this page answered.
    pub fn acted(&mut self, acted: Acted, cx: &mut AppCx<'_>) {
        let checking = matches!(self.iso.modal, Some(profile_dialogs::Modal::Checking(_)));
        let outcome = self.settle(acted);
        self.iso.apply(cx);
        // Cancel, not the agreeing button: a repeated Enter must not agree.
        if checking && (self.iso.modal.is_some() || self.dialog.is_some()) {
            cx.focus(dialogs::cancel_key());
        }
        if let Outcome::Said { text, undoable } = outcome {
            let notice = Notice {
                icon: "check",
                text,
                kind: NoticeKind::Info,
            };
            if undoable {
                cx.show_notice_with_action(
                    notice,
                    NoticeAction {
                        label: copy::drift::UNDO.to_owned(),
                        id: UNDO,
                    },
                );
            } else {
                cx.show_notice(notice);
            }
        }
    }

    /// Whether the last frame drew the editor's column.
    pub fn editor_shown(cx: &TickCx<'_>) -> bool {
        cx.rect_of(editor::editor_key()).is_some()
            || cx.rect_of(wheel_key(editor::editor_key())).is_some()
    }

    /// Time passes: scrolls glide.
    pub fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.list_scroll.tick(list::list_key(), cx);
        self.editor_scroll.tick(editor::editor_key(), cx);
        self.tick_iso(cx);
    }

    /// The dialog the page shows over the window, if any.
    pub fn modal(&self, env: &Env, cx: &ViewCx<'_>) -> Option<View> {
        self.iso_view(env, cx)
            .or_else(|| self.dialog.as_ref().map(|dialog| dialogs::view(dialog, cx)))
    }

    /// Escape with a dialog open: true when the page closed it.
    pub fn modal_dismissed(&mut self, _cx: &mut AppCx<'_>) -> bool {
        self.dismiss()
    }

    /// Closes the dialog; true when there was one.
    fn dismiss(&mut self) -> bool {
        self.iso.modal.take().is_some() || self.dialog.take().is_some()
    }

    /// The page's content, in the room beside the side list.
    pub fn view(&self, env: &Env, cx: &ViewCx<'_>) -> View {
        let (width, height) = page_area(cx);
        let entries = list::entries(env, &self.query);
        let current = self.current(env);
        let root = view::row(Key::named("barita-permissions-page"))
            .size(width, height)
            .gap(cx.theme.spacing.sm);
        if nav::mode(cx.size.0) == NavMode::Rail {
            return match self.pane {
                Pane::Editor => {
                    root.child(self.editor_pane(env, current.as_ref(), width, height, true, cx))
                }
                Pane::List => root.child(self.list_pane(
                    env,
                    &entries,
                    current.as_ref(),
                    column_width(width),
                    height,
                    cx,
                )),
            };
        }
        let list_width = list::WIDTH.min(width / 2.0);
        let editor_width = column_width(width - list_width - cx.theme.spacing.sm);
        root.child(self.list_pane(env, &entries, current.as_ref(), list_width, height, cx))
            .child(self.editor_pane(env, current.as_ref(), editor_width, height, false, cx))
    }

    fn list_pane(
        &self,
        env: &Env,
        entries: &[list::Entry],
        selected: Option<&Target>,
        width: f32,
        height: f32,
        cx: &ViewCx<'_>,
    ) -> View {
        let viewport = (height - cx.theme.metrics.field - cx.theme.spacing.sm).max(0.0);
        let rows = list::view_rows(
            entries,
            selected,
            &list::isolation(env),
            !self.query.trim().is_empty(),
            width,
            cx,
        );
        let mut content = view::col(Key::named("barita-perm-list-content"))
            .width(width)
            .gap(cx.theme.spacing.sm);
        if entries.is_empty() {
            content = content.child(
                note(
                    Key::named("barita-perm-no-match"),
                    "search",
                    copy::permissions::NO_MATCH,
                    cx,
                )
                .width(width),
            );
        }
        let content = content.children(rows);
        view::col(Key::named("barita-perm-left"))
            .width(width)
            .gap(cx.theme.spacing.sm)
            .child(list::search(width, cx))
            .child(self.list_scroll.view(list::list_key(), content, viewport))
    }

    fn editor_pane(
        &self,
        env: &Env,
        target: Option<&Target>,
        width: f32,
        height: f32,
        narrow: bool,
        cx: &ViewCx<'_>,
    ) -> View {
        let removed = || match (target, &self.iso.removed) {
            (Some(Target::Profile(key)), Some((gone, name))) if key == gone => {
                Some(Page::Removed(name.clone()))
            }
            _ => None,
        };
        let Some(page) = target.and_then(|t| page_of(env, t)).or_else(removed) else {
            return blank(
                "barita-perm-pick",
                "key",
                copy::permissions::PICK_TITLE,
                copy::permissions::PICK_TEXT,
                Vec::new(),
                (width, height),
                cx,
            );
        };
        let link = env.source.link();
        let enabled = can_change(env) && self.inflight.is_none();
        let back = narrow.then(|| {
            icon_button(
                editor::back_key(),
                "chevron-left",
                Label::new(copy::permissions::BACK),
                true,
                cx,
            )
        });
        let viewport = (height - editor::HEAD - cx.theme.spacing.sm).max(0.0);
        let (head, body) = match &page {
            Page::Editor {
                target,
                item,
                name,
                portal,
            } => {
                let global = *target == Target::Global;
                let refs: Vec<&PermissionItem> = portal.iter().collect();
                let blocks = editor::blocks(item, &refs, global);
                let views = editor::blocks_view(&blocks, enabled, width, cx);
                let head = editor::header(
                    target,
                    name,
                    &editor::sub_line(item, global),
                    back,
                    Some(editor::reset_button(enabled && item.has_override, cx)),
                    width,
                    cx,
                );
                (head, views)
            }
            Page::Leftover {
                app,
                name,
                item,
                portal,
            } => {
                let refs: Vec<&PermissionItem> = portal.iter().collect();
                let views = leftover::body(app, item.as_ref(), &refs, enabled, width, cx);
                let head = editor::header(
                    &Target::App(app.clone()),
                    name,
                    &copy::permissions::gone(app),
                    back,
                    None,
                    width,
                    cx,
                );
                (head, views)
            }
            Page::Screencast { sessions } => {
                let refs: Vec<&PermissionItem> = sessions.iter().collect();
                let views = screencast::body(&refs, enabled, width, cx);
                let head = editor::header(
                    &Target::Screencast,
                    copy::permissions::SCREENCAST,
                    copy::permissions::SCREENCAST_HEAD,
                    back,
                    Some(screencast::forget_all_button(enabled, cx)),
                    width,
                    cx,
                );
                (head, views)
            }
            Page::Profile(item) => {
                let writable = self.can_isolate(env) && item.error.is_none();
                let app = profile_appimage::of(env, &item.key);
                let views = profile::body(
                    item,
                    app.as_ref(),
                    env,
                    writable,
                    (&self.iso.shelf, width),
                    cx,
                );
                let head =
                    profile::header(item, app.as_ref(), back, self.can_isolate(env), width, cx);
                (head, views)
            }
            Page::Removed(name) => {
                return blank(
                    "barita-iso-removed",
                    "shield",
                    copy_profiles::REMOVED_TITLE,
                    &copy_profiles::removed(&visible(name)),
                    back.into_iter().collect(),
                    (width, height),
                    cx,
                );
            }
        };
        let mut content = view::col(Key::named("barita-perm-editor-content"))
            .width(width)
            .gap(cx.theme.spacing.sm);
        if link == Link::ReadOnly {
            content = content.child(
                note(
                    Key::named("barita-perm-read-only"),
                    "info",
                    copy::permissions::READ_ONLY_LINE,
                    cx,
                )
                .width(width),
            );
        }
        view::col(Key::named("barita-perm-editor"))
            .width(width)
            .gap(cx.theme.spacing.sm)
            .child(head)
            .child(
                self.editor_scroll
                    .view(editor::editor_key(), content.children(body), viewport),
            )
    }
}
