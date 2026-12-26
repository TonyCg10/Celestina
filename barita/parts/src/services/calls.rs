//! Inicio's unit calls: dry runs with a generation, the confirmed batch, the undo, and what each
//! answer of Calisto means for the page.

use std::sync::Arc;

use calisto_client::{
    Action, ActionKind, ActionResult, Area, CallError, JournalItem, Reason, ResultStatus, Scope,
    Source, Warning,
};
use celestina_app::{AppCx, Notice, NoticeAction, NoticeKind, UiEvent, View, ViewCx};

use super::{
    card::{self, Op, Protection},
    dialog::{self, Answer, Dialog, Plan},
    Services,
};
use crate::{
    copy,
    message::{Message, Section},
    source::{self, Acted, Env},
};

/// `UiEvent::NoticeAction` id of «Deshacer» on this page's notices.
pub const UNDO: u32 = 4;

enum Run {
    Dry(Vec<Action>),
    Act(Vec<Action>),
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
        let result = match self.run {
            Run::Dry(actions) => self.source.act(&actions, true),
            Run::Act(actions) => self.source.act(&actions, false),
            Run::Undo(id) => self.source.undo(&id),
        };
        Acted {
            section: Section::Services,
            tag: self.tag,
            result,
        }
    }
}

/// What the call in flight is, for the words of its answer.
#[derive(Debug)]
enum Call {
    Apply {
        op: Op,
        and_stop: bool,
        /// What the same change is from a terminal.
        command: String,
    },
    Undo {
        id: String,
        /// The commands that undo the record by hand.
        manual: String,
    },
}

/// The one call that is not a dry run and has not answered yet.
#[derive(Debug)]
pub(super) struct Inflight {
    tag: u64,
    unit: String,
    scope: Scope,
    call: Call,
}

/// The change the notice's «Deshacer» undoes.
#[derive(Debug, Clone)]
pub(super) struct Last {
    id: String,
    unit: String,
    scope: Scope,
}

/// What an answer tells the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing to say: a dialog opened, or the answer was an old one.
    Quiet,
    Notice {
        text: String,
        error: bool,
        /// The notice carries «Deshacer».
        undo: bool,
    },
}

/// What an event did.
pub struct Handled {
    pub taken: bool,
    pub job: Option<Job>,
    /// A command to put on the clipboard.
    pub copy: Option<String>,
}

impl Handled {
    fn none() -> Handled {
        Handled {
            taken: false,
            job: None,
            copy: None,
        }
    }

    fn took(job: Option<Job>) -> Handled {
        Handled {
            taken: true,
            job,
            copy: None,
        }
    }
}

/// A unit name for a command line: one that is not an option, quoted when it holds a backslash.
pub(super) fn shell_word(unit: &str) -> Option<String> {
    if !calisto_client::valid_unit_name(unit) || unit.starts_with('-') {
        return None;
    }
    Some(if unit.contains('\\') {
        format!("'{unit}'")
    } else {
        unit.to_owned()
    })
}

/// The `calisto services` line(s) that make the batch `plan` sent: the CLI joins a unit's
/// triggers unless `--only`, so a partial pick is one line per unit.
pub(super) fn command_of(plan: &Plan) -> String {
    let op = plan.op;
    let name = |a: &Action| match a {
        Action::UnitDisable { unit, .. }
        | Action::UnitMask { unit, .. }
        | Action::UnitStop { unit, .. } => Some(unit.clone()),
        _ => None,
    };
    let stop_of = |unit: &str| {
        plan.sent
            .iter()
            .any(|a| matches!(a, Action::UnitStop { unit: u, .. } if u == unit))
    };
    // The verb itself on `unit` (for «Detener», its stop).
    let verbed = |unit: &str| {
        plan.sent
            .iter()
            .any(|a| !matches!(a, Action::UnitStop { .. }) && name(a).as_deref() == Some(unit))
            || (op == Op::Stop && stop_of(unit))
    };
    let user = plan.scope == calisto_client::Scope::User;
    let line = |verb: &str, unit: &str, only: bool, now: bool| -> Option<String> {
        Some(format!(
            "calisto services {verb} {}{}{}{}",
            shell_word(unit)?,
            if user { " --user" } else { "" },
            if only { " --only" } else { "" },
            if now { " --now" } else { "" },
        ))
    };
    let free: Vec<&str> = plan
        .triggers
        .iter()
        .filter(|t| t.fit && t.lock.is_none())
        .map(|t| t.unit.as_str())
        .collect();
    let taken = free.iter().filter(|unit| verbed(unit)).count();
    let any_stop = op != Op::Stop
        && plan
            .sent
            .iter()
            .any(|a| matches!(a, Action::UnitStop { .. }));
    if verbed(&plan.unit) {
        let whole = plan.triggers.is_empty() || (taken == free.len() && taken > 0);
        if whole || taken == 0 {
            return line(op.word(), &plan.unit, !whole, any_stop).unwrap_or_default();
        }
    }
    // One line per unit, triggers first so none can start the unit again in between; a unit the
    // batch only stops gets `stop`, never the dialog's verb.
    let mut units: Vec<String> = Vec::new();
    for unit in plan.sent.iter().filter_map(name) {
        if !units.contains(&unit) {
            units.push(unit);
        }
    }
    units.sort_by_key(|unit| *unit == plan.unit);
    units
        .iter()
        .filter_map(|unit| {
            if verbed(unit) {
                line(op.word(), unit, true, op != Op::Stop && stop_of(unit))
            } else {
                line("stop", unit, true, false)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `sudo systemctl enable a b`: the commands that undo `record` by hand: files first, then start.
pub(super) fn manual_undo(record: &JournalItem) -> String {
    let mut groups: Vec<(bool, &str, Vec<String>)> = Vec::new();
    for entry in record.summary.iter().rev() {
        let Some((scope, unit)) = entry.unit.as_deref().and_then(|key| key.split_once(':')) else {
            continue;
        };
        let Some(word) = shell_word(unit).filter(|_| matches!(scope, "system" | "user")) else {
            continue;
        };
        let verb = match entry.kind {
            ActionKind::UnitDisable => "enable",
            ActionKind::UnitMask => "unmask",
            ActionKind::UnitStop => "start",
            _ => continue,
        };
        let system = scope == "system";
        match groups.iter_mut().find(|g| g.0 == system && g.1 == verb) {
            Some(group) => group.2.push(word),
            None => groups.push((system, verb, vec![word])),
        }
    }
    groups.sort_by_key(|group| group.1 == "start");
    groups
        .iter()
        .map(|(system, verb, units)| {
            format!(
                "{} {verb} {}",
                if *system {
                    "sudo systemctl"
                } else {
                    "systemctl --user"
                },
                units.join(" ")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Why Calisto refused a batch, in words.
fn refusal(result: &ActionResult) -> String {
    match (&result.status, &result.reason) {
        (_, Some(Reason::Protected)) if !result.protected_by.is_empty() => {
            copy::services::protected_by_rule(&result.protected_by, 0)
        }
        (status, reason) => calisto_client::copy::reason(status, reason.as_ref()).to_owned(),
    }
}

impl Services {
    /// Whether a dialog is over the window.
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    fn issue(&mut self) -> u64 {
        self.issued += 1;
        self.issued
    }

    fn job(env: &Env, tag: u64, run: Run) -> Job {
        Job {
            source: Arc::clone(&env.source),
            tag,
            run,
        }
    }

    /// What a click or a key on this page's dialogs and card buttons does.
    pub fn handle(&mut self, ev: &UiEvent, env: &Env) -> Handled {
        match ev {
            UiEvent::NoticeAction(id) if *id == UNDO => {
                let job = self
                    .last
                    .clone()
                    .and_then(|last| self.start_undo(env, last.id, last.unit, &last.scope));
                Handled::took(job)
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                if self.dialog.is_some() {
                    self.answer(*key, env)
                } else {
                    self.card_click(*key, env)
                }
            }
            _ => Handled::none(),
        }
    }

    fn card_click(&mut self, key: celestina_ui::Key, env: &Env) -> Handled {
        let op = if key == Self::disable_key() {
            Op::Disable
        } else if key == Self::mask_key() {
            Op::Mask
        } else if key == Self::stop_key() {
            Op::Stop
        } else if key == Self::undo_key() {
            return Handled::took(self.undo_selected(env));
        } else {
            return Handled::none();
        };
        Handled::took(self.open(op, env))
    }

    /// Opens the dialog for `op` on the selected unit and sends the first dry run.
    pub fn open(&mut self, op: Op, env: &Env) -> Option<Job> {
        if self.inflight.is_some() || !Self::can_act(env) {
            return None;
        }
        let area = env.source.area(Area::Services);
        let all = source::services(&area);
        let item = all
            .iter()
            .find(|item| Some(item.key.as_str()) == self.selected.as_deref())?;
        // «Desactivar» also works through an enabled socket or timer that starts the unit.
        let applies = match op {
            Op::Disable => card::can_disable(item, &all),
            _ => card::allows(op, item),
        };
        if !calisto_client::valid_unit_name(&item.unit)
            || !applies
            || card::protection(item) != Protection::None
            || Self::marks(env).contains_key(&item.key)
            || !Self::can_act_op(op, env)
        {
            return None;
        }
        let mut plan = Plan::new(op, item, &all);
        let tag = self.issue();
        let sent = plan.resend(tag);
        self.dialog = Some(Dialog::Batch(plan));
        (!sent.is_empty()).then(|| Self::job(env, tag, Run::Dry(sent)))
    }

    /// A switch changed: the batch is another one, so the dry run goes again.
    fn resend(&mut self, env: &Env) -> Option<Job> {
        let tag = self.issue();
        let Some(Dialog::Batch(plan)) = &mut self.dialog else {
            return None;
        };
        let sent = plan.resend(tag);
        (!sent.is_empty()).then(|| Self::job(env, tag, Run::Dry(sent)))
    }

    fn answer(&mut self, key: celestina_ui::Key, env: &Env) -> Handled {
        let is_ok = key == dialog::ok_key();
        let is_cancel = key == dialog::cancel_key();
        match &mut self.dialog {
            Some(Dialog::Batch(plan)) => {
                if is_cancel {
                    self.dialog = None;
                } else if is_ok {
                    return Handled::took(self.confirm(env));
                } else if key == dialog::now_key() {
                    plan.now = !plan.now;
                    return Handled::took(self.resend(env));
                } else if let Some(at) =
                    (0..plan.triggers.len()).find(|at| dialog::trigger_key(*at) == key)
                {
                    // A protected or unfit trigger is a disabled control: no click reaches it.
                    if plan.triggers[at].fit && plan.triggers[at].lock.is_none() {
                        plan.triggers[at].on = !plan.triggers[at].on;
                        return Handled::took(self.resend(env));
                    }
                } else {
                    return Handled::none();
                }
            }
            Some(Dialog::Wait { .. }) if is_cancel => self.dialog = None,
            Some(Dialog::NoAgent { command }) => {
                if key == dialog::copy_key() {
                    return Handled {
                        taken: true,
                        job: None,
                        copy: Some(command.clone()),
                    };
                } else if is_ok {
                    self.dialog = None;
                } else {
                    return Handled::none();
                }
            }
            Some(Dialog::Failed { .. }) if is_ok => self.dialog = None,
            _ => return Handled::none(),
        }
        Handled::took(None)
    }

    /// Sends the batch of the newest answered dry run, exactly as it was sent.
    fn confirm(&mut self, env: &Env) -> Option<Job> {
        let Some(Dialog::Batch(plan)) = &self.dialog else {
            return None;
        };
        if !plan.ready() || self.inflight.is_some() || !Self::can_act(env) {
            return None;
        }
        let (op, unit, scope) = (plan.op, plan.unit.clone(), plan.scope.clone());
        let batch = plan.sent.clone();
        let and_stop = plan.stops_unit();
        let command = command_of(plan);
        let tag = self.issue();
        self.inflight = Some(Inflight {
            tag,
            call: Call::Apply {
                op,
                and_stop,
                command,
            },
            unit: unit.clone(),
            scope: scope.clone(),
        });
        self.pending = true;
        self.dialog = (scope == Scope::System).then(|| Dialog::Wait {
            title: copy::services::wait_title(op.word(), &unit),
        });
        Some(Self::job(env, tag, Run::Act(batch)))
    }

    fn undo_selected(&mut self, env: &Env) -> Option<Job> {
        let id = self.undo_target(env)?;
        let area = env.source.area(Area::Services);
        let all = source::services(&area);
        let item = all
            .iter()
            .find(|item| Some(item.key.as_str()) == self.selected.as_deref())?;
        let label = Self::marks(env)
            .get(&item.key)
            .and_then(|mine| mine.via.clone())
            .unwrap_or_else(|| item.unit.clone());
        let scope = item.scope.clone();
        self.start_undo(env, id, label, &scope)
    }

    pub(super) fn start_undo(
        &mut self,
        env: &Env,
        id: String,
        label: String,
        scope: &Scope,
    ) -> Option<Job> {
        if self.inflight.is_some() || !Self::can_act(env) {
            return None;
        }
        let journal = env.source.area(Area::Journal);
        let manual = source::journal(&journal)
            .into_iter()
            .find(|record| record.key == id)
            .map(manual_undo)
            .unwrap_or_default();
        let tag = self.issue();
        self.inflight = Some(Inflight {
            tag,
            unit: label.clone(),
            scope: scope.clone(),
            call: Call::Undo {
                id: id.clone(),
                manual,
            },
        });
        self.pending = true;
        self.dialog = (*scope == Scope::System).then(|| Dialog::Wait {
            title: copy::services::undoing_title(&label),
        });
        Some(Self::job(env, tag, Run::Undo(id)))
    }

    /// What a worker's answer means: a dry run's answer goes into its dialog when it is the newest;
    /// the real call's answer is a notice or a dialog.
    pub fn settle(&mut self, acted: Acted) -> Outcome {
        if self
            .inflight
            .as_ref()
            .is_some_and(|call| call.tag == acted.tag)
        {
            return self.settle_call(acted);
        }
        if let Some(Dialog::Batch(plan)) = &mut self.dialog {
            if plan.tag == acted.tag {
                plan.answer = match acted.result {
                    Err(error) => Answer::Failed(calisto_client::copy::call_error(&error)),
                    Ok(result) if result.status == ResultStatus::Applied && result.dry_run => {
                        Answer::Ready(result.effects)
                    }
                    Ok(result) => Answer::Refused(refusal(&result)),
                };
            }
        }
        Outcome::Quiet
    }

    fn settle_call(&mut self, acted: Acted) -> Outcome {
        let Some(call) = self.inflight.take() else {
            return Outcome::Quiet;
        };
        self.pending = false;
        if matches!(self.dialog, Some(Dialog::Wait { .. })) {
            self.dialog = None;
        }
        let (unit, scope) = (call.unit, call.scope);
        let undoing = matches!(call.call, Call::Undo { .. });
        let failed_title = match &call.call {
            Call::Apply { op, .. } => copy::services::failed_title(op.word(), &unit),
            Call::Undo { .. } => copy::services::UNDO_FAILED_TITLE.to_owned(),
        };
        let result = match acted.result {
            Ok(result) => result,
            Err(error) => {
                self.dialog = Some(Dialog::Failed {
                    title: failed_title,
                    text: calisto_client::copy::call_error(&error),
                    detail: None,
                    manual: None,
                });
                return Outcome::Quiet;
            }
        };
        let notice = |text: String, error: bool, undo: bool| Outcome::Notice { text, error, undo };
        match &result.status {
            ResultStatus::Applied if undoing => {
                self.last = None;
                let mut text = copy::services::undone(&unit);
                if result.warnings.contains(&Warning::InstallDiffers) {
                    text = format!("{text} {}", copy::services::INSTALL_DIFFERS);
                }
                notice(text, false, false)
            }
            ResultStatus::Applied => {
                let Call::Apply { op, and_stop, .. } = call.call else {
                    return Outcome::Quiet;
                };
                self.last = result.undo_id.clone().map(|id| Last {
                    id,
                    unit: unit.clone(),
                    scope,
                });
                notice(
                    copy::services::applied(&unit, op.word(), and_stop),
                    false,
                    self.last.is_some(),
                )
            }
            ResultStatus::Already => notice(copy::services::already(&unit), false, false),
            ResultStatus::Denied => notice(copy::services::DENIED.to_owned(), true, false),
            ResultStatus::NoAgent => {
                let command = match call.call {
                    Call::Apply { command, .. } => command,
                    Call::Undo { id, .. } => format!("calisto undo {id}"),
                };
                self.dialog = Some(Dialog::NoAgent { command });
                Outcome::Quiet
            }
            status => {
                let reason = result.reason.clone();
                let changed_since = reason == Some(Reason::ChangedSince);
                let (text, detail) = match (status, &reason) {
                    (ResultStatus::Failed, Some(reason)) if !undoing => (
                        copy::services::FAILED_TEXT.to_owned(),
                        copy::services::failed_detail(reason.as_str()),
                    ),
                    (ResultStatus::Failed, None) if !undoing => (
                        copy::services::FAILED_TEXT.to_owned(),
                        copy::services::failed_detail("?"),
                    ),
                    (_, Some(reason)) if changed_since && undoing => (
                        copy::services::CHANGED_SINCE_TEXT.to_owned(),
                        reason.as_str().to_owned(),
                    ),
                    _ => (
                        refusal(&result),
                        reason.as_ref().map_or_else(
                            || status.as_str().to_owned(),
                            |reason| format!("{}: {}", status.as_str(), reason.as_str()),
                        ),
                    ),
                };
                let manual = match call.call {
                    Call::Undo { manual, .. } if changed_since && !manual.is_empty() => {
                        Some(manual)
                    }
                    _ => None,
                };
                self.dialog = Some(Dialog::Failed {
                    title: failed_title,
                    text,
                    detail: Some(detail),
                    manual,
                });
                Outcome::Quiet
            }
        }
    }

    /// A click, a key or a notice action reached the page; true when it was a unit call's.
    pub fn act_event(&mut self, ev: &UiEvent, env: &Env, cx: &mut AppCx<'_>) -> bool {
        let handled = self.handle(ev, env);
        if let Some(command) = handled.copy {
            cx.copy(command);
            cx.show_notice(Notice {
                icon: "check",
                text: copy::states::COPIED.to_owned(),
                kind: NoticeKind::Info,
            });
        }
        if let Some(job) = handled.job {
            let tag = job.tag;
            let started = env.workers.spawn(move || job.run(), Message::Acted);
            if !matches!(started, Ok(true)) {
                let lost = Acted {
                    section: Section::Services,
                    tag,
                    result: Err(CallError::Dropped),
                };
                self.acted(lost, cx);
            }
        }
        handled.taken
    }

    /// A worker that ran a call of this page answered.
    pub fn acted(&mut self, acted: Acted, cx: &mut AppCx<'_>) {
        if let Outcome::Notice { text, error, undo } = self.settle(acted) {
            let notice = Notice {
                icon: if error { "circle-alert" } else { "check" },
                text,
                kind: if error {
                    NoticeKind::Error
                } else {
                    NoticeKind::Info
                },
            };
            if undo {
                cx.show_notice_with_action(
                    notice,
                    NoticeAction {
                        label: copy::services::UNDO.to_owned(),
                        id: UNDO,
                    },
                );
            } else {
                cx.show_notice(notice);
            }
        }
    }

    /// The dialog the page shows over the window, if any.
    pub fn modal(&self, env: &Env, cx: &ViewCx<'_>) -> Option<View> {
        self.dialog
            .as_ref()
            .map(|dialog| dialog::view(dialog, env, cx))
    }

    /// Escape with a dialog open: true when the page closed it. A call in flight goes on.
    pub fn modal_dismissed(&mut self, _cx: &mut AppCx<'_>) -> bool {
        self.dismiss()
    }

    pub(super) fn dismiss(&mut self) -> bool {
        self.dialog.take().is_some()
    }
}
