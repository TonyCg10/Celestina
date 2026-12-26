//! Antivirus calls: scan and stop, the folder chooser's answer, the dry run behind the restore
//! dialog, restore, move, exemptions, watched folders, undo, and what each answer of Calisto means.

use std::{path::PathBuf, sync::Arc};

use calisto_client::{
    Action, ActionResult, CallError, Effect, Reason, ResultStatus, ScanWhat, Source,
};
use celestina_app::{AppCx, Notice, NoticeAction, NoticeKind, UiEvent};
use celestina_ui::Key;

use super::{engine, folder, name_of, Antivirus};
use crate::{
    app::{Message, Section},
    copy::{self, antivirus as words},
    source::{Acted, Env},
    widgets::visible,
};

/// `UiEvent::NoticeAction` id of the undo button on this page's notices.
pub const UNDO: u32 = 5;
/// The folder chooser's tag for picking what to scan.
pub const PICK_SCAN: u32 = 1;
/// The folder chooser's tag for adding a watched folder.
pub const PICK_WATCH: u32 = 2;

/// How a call is made.
#[derive(Clone, Debug)]
pub(crate) enum Run {
    Scan(ScanWhat),
    Stop,
    /// What an action would do, without doing it.
    Dry(Action),
    Act(Action),
    Undo(String),
}

/// What an undo takes back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Undone {
    Folder,
    Restore,
}

/// What a call is, for the words of its answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Scan,
    Stop,
    Folder,
    Restore { id: String, name: String },
    Move,
    Revoke,
    Undo(Undone),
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
        let result: Result<ActionResult, CallError> = match &self.run {
            Run::Scan(what) => self.source.scan(what),
            Run::Stop => self.source.scan_stop(),
            Run::Dry(action) => self.source.act(std::slice::from_ref(action), true),
            Run::Act(action) => self.source.act(std::slice::from_ref(action), false),
            Run::Undo(id) => self.source.undo(id),
        };
        Acted {
            section: Section::Antivirus,
            tag: self.tag,
            result,
        }
    }
}

/// The one call that changes something and has not answered yet.
#[derive(Debug)]
pub(super) struct Inflight {
    tag: u64,
    kind: Kind,
    /// What the notice says when it worked; `None` says nothing or is worded from the answer.
    said: Option<String>,
}

/// What a worker's answer asks the window to tell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Said { text: String, undoable: bool },
    Failed(String),
    Quiet,
}

/// What an event did: the call to start, the chooser to open, what to copy, tell or focus.
#[derive(Default)]
pub struct Handled {
    pub taken: bool,
    pub job: Option<Job>,
    pub choose: Option<u32>,
    /// The text for the clipboard and the notice that says so.
    pub copy: Option<(String, &'static str)>,
    pub failed: Option<String>,
    pub focus: Option<Key>,
}

impl Handled {
    pub(super) fn taken() -> Handled {
        Handled {
            taken: true,
            ..Handled::default()
        }
    }
}

/// A path's folder as a notice names it: from the home directory, without `~/`.
fn folder_of(path: &str) -> String {
    let folder = folder(path);
    folder.strip_prefix("~/").unwrap_or(&folder).to_owned()
}

/// Why Calisto did not do a call of `kind`: each says what stayed as it was.
pub(super) fn refusal(kind: &Kind, status: &ResultStatus, reason: Option<&Reason>) -> &'static str {
    // changed_since, invalid_target, io, busy, disabled, denied, anything else.
    let own = match kind {
        Kind::Restore { .. } => [
            words::RESTORE_CHANGED,
            words::RESTORE_GONE,
            words::RESTORE_IO,
            words::RESTORE_BUSY,
            words::RESTORE_DISABLED,
            words::RESTORE_DENIED,
            words::RESTORE_FAILED,
        ],
        Kind::Move => [
            words::MOVE_CHANGED,
            words::MOVE_GONE,
            words::MOVE_IO,
            words::MOVE_BUSY,
            words::MOVE_DISABLED,
            words::MOVE_DENIED,
            words::MOVE_FAILED,
        ],
        Kind::Revoke => [
            words::REVOKE_CHANGED,
            words::REVOKE_GONE,
            words::REVOKE_IO,
            words::REVOKE_BUSY,
            words::REVOKE_DISABLED,
            words::REVOKE_DENIED,
            words::REVOKE_FAILED,
        ],
        Kind::Undo(Undone::Restore) => [
            words::UNDO_RESTORE_CHANGED,
            words::UNDO_RESTORE_GONE,
            words::UNDO_RESTORE_IO,
            words::UNDO_RESTORE_BUSY,
            words::UNDO_RESTORE_DISABLED,
            words::UNDO_RESTORE_DENIED,
            words::UNDO_RESTORE_FAILED,
        ],
        Kind::Folder | Kind::Undo(Undone::Folder) => {
            return match (status, reason) {
                (ResultStatus::Refused, Some(Reason::Busy)) => words::FOLDER_BUSY,
                (ResultStatus::Refused, Some(Reason::Disabled)) => words::FOLDER_DISABLED,
                (ResultStatus::Refused, Some(Reason::InvalidTarget)) => match kind {
                    Kind::Folder => words::FOLDER_INVALID,
                    _ => words::UNDO_RESTORE_GONE,
                },
                _ => calisto_client::copy::reason(status, reason),
            };
        }
        Kind::Scan | Kind::Stop => {
            return match (status, reason) {
                (ResultStatus::Refused, Some(Reason::Busy)) => words::BUSY,
                (ResultStatus::Refused, Some(Reason::Disabled)) => words::SCAN_DISABLED,
                (ResultStatus::Refused, Some(Reason::InvalidTarget)) => words::SCAN_INVALID,
                _ => calisto_client::copy::reason(status, reason),
            };
        }
    };
    let [changed, gone, io, busy, disabled, denied, other] = own;
    match (status, reason) {
        (ResultStatus::Denied, _) => denied,
        (ResultStatus::NoAgent, _) => calisto_client::copy::reason(status, reason),
        (_, Some(Reason::ChangedSince)) => changed,
        (_, Some(Reason::InvalidTarget)) => gone,
        (_, Some(Reason::Io)) => io,
        (_, Some(Reason::Busy)) => busy,
        (_, Some(Reason::Disabled)) => disabled,
        _ => other,
    }
}

pub(super) fn tell_failed(cx: &mut AppCx<'_>, text: String) {
    cx.show_notice(Notice {
        icon: "circle-alert",
        text: visible(&text),
        kind: NoticeKind::Error,
    });
}

impl Antivirus {
    pub(super) fn issue(&mut self) -> u64 {
        self.next_tag += 1;
        self.next_tag
    }

    pub(super) fn job(env: &Env, tag: u64, run: Run) -> Job {
        Job {
            source: Arc::clone(&env.source),
            tag,
            run,
        }
    }

    pub(super) fn call(
        &mut self,
        env: &Env,
        kind: Kind,
        run: Run,
        said: Option<String>,
    ) -> Handled {
        let tag = self.issue();
        self.inflight = Some(Inflight { tag, kind, said });
        Handled {
            job: Some(Self::job(env, tag, run)),
            ..Handled::taken()
        }
    }

    /// Asks for a scan. One that waits behind the arrivals shows nowhere, so a notice says it.
    pub(super) fn scan(&mut self, env: &Env, what: ScanWhat) -> Handled {
        let waits = engine(env).is_some_and(|engine| engine.job.is_some());
        let said = waits.then(|| words::SCAN_WAITS.to_owned());
        self.call(env, Kind::Scan, Run::Scan(what), said)
    }

    /// The notice's undo.
    pub(super) fn undo_last(&mut self, env: &Env) -> Handled {
        if !self.free(env) {
            return Handled::taken();
        }
        match self.undo.take() {
            Some((id, what)) => self.call(env, Kind::Undo(what), Run::Undo(id), None),
            None => Handled::taken(),
        }
    }

    /// The folder chooser answered; no path means it was dismissed.
    pub fn choose_done(&mut self, tag: u32, paths: &[PathBuf], env: &Env) -> Handled {
        let Some(path) = paths.first() else {
            return Handled::taken();
        };
        let failed = |text: &str| Handled {
            failed: Some(text.to_owned()),
            ..Handled::taken()
        };
        let Some(path) = path.to_str() else {
            return failed(words::BAD_NAME);
        };
        let free = match tag {
            PICK_SCAN => self.can_scan(env),
            _ => self.free(env),
        };
        if !free {
            return failed(words::BUSY);
        }
        match tag {
            PICK_SCAN => self.scan(env, ScanWhat::Path(path.to_owned())),
            PICK_WATCH => {
                let said = words::watching(name_of(path));
                let action = Action::ScanPathAdd {
                    path: path.to_owned(),
                };
                self.call(env, Kind::Folder, Run::Act(action), Some(said))
            }
            _ => Handled::default(),
        }
    }

    /// Does what `handled` asks of the window.
    fn apply(&mut self, handled: Handled, env: &Env, cx: &mut AppCx<'_>) -> bool {
        if let Some(job) = handled.job {
            let tag = job.tag;
            let started = env.workers.spawn(move || job.run(), Message::Acted);
            if !matches!(started, Ok(true)) {
                let lost = Acted {
                    section: Section::Antivirus,
                    tag,
                    result: Err(CallError::Dropped),
                };
                self.acted(lost, cx);
            }
        }
        if let Some(tag) = handled.choose {
            cx.choose_folder(tag);
        }
        if let Some((text, told)) = handled.copy {
            cx.copy(text);
            cx.show_notice(Notice {
                icon: "check",
                text: told.to_owned(),
                kind: NoticeKind::Info,
            });
        }
        if let Some(text) = handled.failed {
            tell_failed(cx, text);
        }
        if let Some(key) = handled.focus {
            cx.focus(key);
        }
        handled.taken
    }

    /// A click, a key or the wheel reached the page; true when it was the page's.
    pub fn event(&mut self, ev: &UiEvent, env: &Env, cx: &mut AppCx<'_>) -> bool {
        let handled = self.handle(ev, env);
        self.apply(handled, env, cx)
    }

    /// Calisto's data changed: an open dialog that lost its answer asks again.
    pub fn changed(&mut self, env: &Env, cx: &mut AppCx<'_>) {
        let handled = self.renew(env);
        self.apply(handled, env, cx);
    }

    /// The folder chooser answered.
    pub fn chosen(&mut self, tag: u32, paths: Vec<PathBuf>, env: &Env, cx: &mut AppCx<'_>) {
        let handled = self.choose_done(tag, &paths, env);
        self.apply(handled, env, cx);
    }

    /// Escape or a click outside the dialog; true when there was one.
    pub fn modal_dismissed(&mut self, env: &Env, cx: &mut AppCx<'_>) -> bool {
        let handled = self.dismiss(env);
        self.apply(handled, env, cx)
    }

    /// What a worker's answer means: a dry run's goes into its dialog when it is the newest; a real
    /// call's keeps the undo and says what happened.
    pub fn settle(&mut self, acted: Acted) -> Outcome {
        let Some(call) = self.inflight.take_if(|call| call.tag == acted.tag) else {
            self.answer_dry_run(acted);
            return Outcome::Quiet;
        };
        let result = match acted.result {
            Ok(result) => result,
            Err(error) => return Outcome::Failed(calisto_client::copy::call_error(&error)),
        };
        match result.status {
            ResultStatus::Applied => self.applied(call, &result),
            ResultStatus::Already => Outcome::Quiet,
            status => {
                Outcome::Failed(refusal(&call.kind, &status, result.reason.as_ref()).to_owned())
            }
        }
    }

    fn applied(&mut self, call: Inflight, result: &ActionResult) -> Outcome {
        let (text, undone) = match call.kind {
            Kind::Undo(_) => {
                self.undo = None;
                (Some(copy::drift::UNDONE.to_owned()), None)
            }
            Kind::Restore { id, name } => {
                // Where it went is the result's word: the place may have been taken since the
                // dry run.
                let to = result.effects.iter().find_map(|effect| match effect {
                    Effect::Quarantine { id: of, to, .. } if *of == id => Some(to.as_str()),
                    _ => None,
                });
                let text = match to {
                    Some(to) => words::restored(name_of(to), Some(&folder_of(to))),
                    None => words::restored(&name, None),
                };
                (Some(text), Some(Undone::Restore))
            }
            Kind::Folder => (call.said, Some(Undone::Folder)),
            Kind::Scan | Kind::Stop | Kind::Move | Kind::Revoke => (call.said, None),
        };
        // Only a notice with an undo button replaces what the button undoes.
        let undoable = match (undone, &result.undo_id) {
            (Some(what), Some(id)) => {
                self.undo = Some((id.clone(), what));
                true
            }
            _ => false,
        };
        text.map_or(Outcome::Quiet, |text| Outcome::Said { text, undoable })
    }

    /// A worker that ran a call of this page answered.
    pub fn acted(&mut self, acted: Acted, cx: &mut AppCx<'_>) {
        match self.settle(acted) {
            Outcome::Said { text, undoable } => {
                let notice = Notice {
                    icon: "check",
                    text: visible(&text),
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
            Outcome::Failed(text) => tell_failed(cx, text),
            Outcome::Quiet => {}
        }
    }
}
