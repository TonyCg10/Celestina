//! Block calls: block, remove, keep, revert and resume on a worker, what each answer and refusal of
//! Calisto says, and the notices with «Deshacer».

use std::sync::Arc;

use calisto_client::{
    CallError, ErrorCode, NetRequest, NetResult, NetRuleItem, RefusalReason, RuleDest, Source,
    RESUME_RULE,
};
use celestina_app::{AppCx, Notice, NoticeAction, NoticeKind, UiEvent};

use super::{app_name, dest_text, keep_key, rule, undo_key, Bar, Blocks, Control, Ended, Held};
use crate::{
    app::Message,
    copy::blocks as words,
    source::{Env, NetDone},
};

/// `UiEvent::NoticeAction` id of the undo button on the notice of a removed rule.
pub const UNDO: u32 = 6;

/// What a page asks of the network blocks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Block application `app` (a `connections` key); `dest: None` is its whole network. Also what
    /// «Volver a aplicar» sends.
    Block { app: String, dest: Option<RuleDest> },
    /// Take the rule `id` away.
    Remove { id: String },
    /// Apply the paused rules again.
    Resume,
}

/// What a call is, for the words of its answer.
#[derive(Debug)]
enum Call {
    Block {
        app: String,
        dest: Option<RuleDest>,
    },
    Resume,
    Keep {
        rule: String,
        said: String,
    },
    /// Takes back the running window.
    Revert {
        rule: String,
    },
    Remove {
        rule: String,
        said: String,
        again: Option<(String, Option<RuleDest>)>,
    },
}

/// The one call that has not answered yet.
#[derive(Debug)]
pub(super) struct Inflight {
    tag: u64,
    call: Call,
    /// The application's name, for a refusal that names it.
    name: String,
}

impl Inflight {
    /// Calisto asks for the password before it opens a window or removes a rule.
    pub(super) fn asks_password(&self) -> bool {
        !matches!(self.call, Call::Keep { .. } | Call::Revert { .. })
    }

    /// Whether the running window is the one this call is opening.
    pub(super) fn opens(&self, of: Option<&NetRuleItem>, resume: bool) -> bool {
        match &self.call {
            Call::Block { app, dest } => {
                of.is_some_and(|rule| rule.app == *app && rule.dest == *dest)
            }
            Call::Resume => resume,
            _ => false,
        }
    }

    /// Whether this call undoes the window of `rule`.
    pub(super) fn takes_back(&self, rule: &str) -> bool {
        match &self.call {
            Call::Revert { rule: of } | Call::Remove { rule: of, .. } => of == rule,
            _ => false,
        }
    }
}

/// A request on its way to a worker.
pub struct Job {
    source: Arc<dyn Source>,
    tag: u64,
    request: NetRequest,
}

impl Job {
    pub fn request(&self) -> &NetRequest {
        &self.request
    }

    /// Asks Calisto. Blocks until it answers, password prompt included: a worker's.
    pub fn run(self) -> NetDone {
        NetDone {
            tag: self.tag,
            result: self.source.net(&self.request),
        }
    }
}

/// What the window is asked to tell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Said { text: String, undoable: bool },
    Failed(String),
}

impl Outcome {
    pub(super) fn said(text: &str) -> Outcome {
        Outcome::Said {
            text: text.to_owned(),
            undoable: false,
        }
    }
}

/// Whether the session takes no more keeps or reverts for this change from this window: the
/// client drops the held connection on each of these (`calisto_client`'s `net_on_held`).
fn connection_lost(error: &CallError) -> bool {
    match error {
        CallError::ChangeLost
        | CallError::Timeout
        | CallError::Dropped
        | CallError::Write(_)
        | CallError::Unexpected => true,
        CallError::Service(service) => matches!(
            service.code,
            ErrorCode::Unauthorized | ErrorCode::InvalidRequest
        ),
        _ => false,
    }
}

/// Why a request got no `net_result`.
fn failure(call: &Call, name: &str, error: &CallError) -> String {
    match call {
        Call::Keep { .. } if connection_lost(error) => return words::KEEP_LOST.to_owned(),
        Call::Revert { .. } if connection_lost(error) => return words::REVERT_LOST.to_owned(),
        _ => {}
    }
    let CallError::Service(service) = error else {
        return calisto_client::copy::call_error(error);
    };
    let text = match service.code {
        ErrorCode::Busy => words::BUSY,
        ErrorCode::Unauthorized => words::UNAUTHORIZED,
        ErrorCode::Unavailable => words::UNAVAILABLE,
        ErrorCode::Refused => match &service.reason {
            Some(RefusalReason::Protected) => return words::protected(name),
            Some(RefusalReason::SelfApp) => return words::own(name),
            Some(RefusalReason::UnblockableKind) => return words::unblockable(name),
            Some(RefusalReason::NeverDestination) => words::NEVER_DESTINATION,
            Some(RefusalReason::BadName) => words::BAD_NAME,
            Some(RefusalReason::Limit) => words::LIMIT,
            Some(RefusalReason::Duplicate) => words::DUPLICATE,
            Some(RefusalReason::Other(_)) | None => words::REFUSED,
        },
        _ => return calisto_client::copy::call_error(error),
    };
    text.to_owned()
}

impl Blocks {
    /// The job of `call`; refused here while another has not answered.
    fn start(
        &mut self,
        env: &Env,
        call: Call,
        name: String,
        request: NetRequest,
    ) -> Result<Job, Outcome> {
        if self.inflight.is_some() {
            return Err(Outcome::Failed(words::IN_FLIGHT.to_owned()));
        }
        self.next_tag += 1;
        let tag = self.next_tag;
        self.inflight = Some(Inflight { tag, call, name });
        Ok(Job {
            source: Arc::clone(&env.source),
            tag,
            request,
        })
    }

    /// The job for what a page asks.
    pub(crate) fn prepare(&mut self, env: &Env, ask: Ask) -> Result<Job, Outcome> {
        match ask {
            Ask::Block { app, dest } => {
                let name = app_name(env, &app, None);
                let request = NetRequest::Add {
                    app: app.clone(),
                    dest: dest.clone(),
                };
                // A new window's end is news again, whatever the last one was.
                self.ended_here = None;
                self.start(env, Call::Block { app, dest }, name, request)
            }
            Ask::Resume => {
                self.ended_here = None;
                self.start(env, Call::Resume, String::new(), NetRequest::Resume)
            }
            Ask::Remove { id } => {
                let found = rule(env, &id);
                let name = found.as_ref().map_or_else(String::new, |rule| {
                    app_name(env, &rule.app, rule.name.as_deref())
                });
                let said = found.as_ref().map_or_else(
                    || words::UNDONE.to_owned(),
                    |rule| words::removed(&name, dest_text(rule.dest.as_ref()).as_deref()),
                );
                let call = Call::Remove {
                    rule: id.clone(),
                    said,
                    again: found.map(|rule| (rule.app, rule.dest)),
                };
                self.start(env, call, name, NetRequest::Remove { id })
            }
        }
    }

    /// The job of a click on the bar or on the notice's «Deshacer»; `None` when the event is not
    /// the blocks'.
    pub(crate) fn handle(&mut self, ev: &UiEvent, env: &Env) -> Option<Result<Job, Outcome>> {
        let key = match ev {
            UiEvent::NoticeAction(id) if *id == UNDO => {
                let (app, dest) = self.removed.take()?;
                return Some(self.prepare(env, Ask::Block { app, dest }));
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => *key,
            _ => return None,
        };
        if key != keep_key() && key != undo_key() {
            return None;
        }
        let Some(Bar::Open {
            app, dest, control, ..
        }) = self.bar(env)
        else {
            return None;
        };
        match control {
            Control::Held => {
                let held = self.held.as_ref()?;
                let (change, rule) = (held.change.clone(), held.rule.clone());
                if key == keep_key() {
                    let said = app.as_deref().map_or_else(
                        || words::RESUME_KEPT.to_owned(),
                        |app| words::kept(app, dest.as_deref()),
                    );
                    let request = NetRequest::Keep { change };
                    let name = app.unwrap_or_default();
                    Some(self.start(env, Call::Keep { rule, said }, name, request))
                } else {
                    let request = NetRequest::Revert { change };
                    let name = app.unwrap_or_default();
                    Some(self.start(env, Call::Revert { rule }, name, request))
                }
            }
            // Another client's window: taking the rule away is the only way to undo it.
            Control::Elsewhere { rule: Some(id) } if key == undo_key() => {
                let name = app.unwrap_or_default();
                // A removal: it asks for the password, and Deshacer does not block it again.
                let call = Call::Remove {
                    rule: id.clone(),
                    said: words::UNDONE.to_owned(),
                    again: None,
                };
                Some(self.start(env, call, name, NetRequest::Remove { id }))
            }
            Control::Elsewhere { .. } => None,
        }
    }

    /// What a worker's answer means.
    pub(crate) fn settle(&mut self, done: NetDone) -> Option<Outcome> {
        let Inflight { call, name, .. } = self.inflight.take_if(|call| call.tag == done.tag)?;
        match done.result {
            Ok(result) => self.answered(call, result),
            Err(error) => {
                if matches!(call, Call::Keep { .. } | Call::Revert { .. })
                    && connection_lost(&error)
                {
                    self.held = None;
                }
                Some(Outcome::Failed(failure(&call, &name, &error)))
            }
        }
    }

    fn answered(&mut self, call: Call, result: NetResult) -> Option<Outcome> {
        match call {
            Call::Block { .. } | Call::Resume => {
                let rule = result.rule.unwrap_or_else(|| RESUME_RULE.to_owned());
                self.held = result.change.map(|change| Held { change, rule });
                None
            }
            Call::Keep { rule, said } => {
                self.close(rule);
                Some(Outcome::Said {
                    text: said,
                    undoable: false,
                })
            }
            Call::Revert { rule } => {
                self.close(rule);
                Some(Outcome::said(words::UNDONE))
            }
            Call::Remove { rule, said, again } => {
                // Only a removal that ends the window silences the window's end.
                if self.watched.as_ref().is_some_and(|w| w.rule == rule) {
                    self.close(rule);
                }
                let undoable = again.is_some();
                self.removed = again;
                Some(Outcome::Said {
                    text: said,
                    undoable,
                })
            }
        }
    }

    fn close(&mut self, rule: String) {
        self.held.take_if(|held| held.rule == rule);
        let stamp = self
            .watched
            .take_if(|watched| watched.rule == rule)
            .map(|watched| watched.stamp);
        self.ended_here = Some(Ended { rule, stamp });
    }

    fn run(&mut self, started: Result<Job, Outcome>, env: &Env, cx: &mut AppCx<'_>) {
        let job = match started {
            Ok(job) => job,
            Err(outcome) => return tell(cx, outcome),
        };
        let tag = job.tag;
        let spawned = env.workers.spawn(move || job.run(), Message::Net);
        if !matches!(spawned, Ok(true)) {
            // Nothing was sent, so the held connection, if any, is still the client's.
            let lost = NetDone {
                tag,
                result: Err(CallError::Invalid("no worker could start the request")),
            };
            self.done(lost, env, cx);
        }
    }

    /// Starts what a page asks; the person is told when it cannot be done.
    pub fn ask(&mut self, ask: Ask, env: &Env, cx: &mut AppCx<'_>) {
        let started = self.prepare(env, ask);
        self.run(started, env, cx);
        cx.redraw();
    }

    /// A click on the bar or on a removal's «Deshacer»; true when it was the blocks'.
    pub fn event(&mut self, ev: &UiEvent, env: &Env, cx: &mut AppCx<'_>) -> bool {
        match self.handle(ev, env) {
            Some(started) => {
                self.run(started, env, cx);
                true
            }
            None => false,
        }
    }

    /// A worker answered.
    pub fn done(&mut self, done: NetDone, env: &Env, cx: &mut AppCx<'_>) {
        if let Some(outcome) = self.settle(done) {
            tell(cx, outcome);
        }
        self.changed(env, cx);
    }

    /// Calisto's data changed.
    pub fn changed(&mut self, env: &Env, cx: &mut AppCx<'_>) {
        if let Some(outcome) = self.sync(env) {
            tell(cx, outcome);
        }
        self.keep_time(env);
    }

    /// A second of the window went by.
    pub fn countdown(&mut self, env: &Env, cx: &mut AppCx<'_>) {
        self.ticking = false;
        self.changed(env, cx);
    }
}

fn tell(cx: &mut AppCx<'_>, outcome: Outcome) {
    match outcome {
        Outcome::Said { text, undoable } => {
            let notice = Notice {
                icon: "check",
                text,
                kind: NoticeKind::Info,
            };
            if undoable {
                cx.show_notice_with_action(
                    notice,
                    NoticeAction {
                        label: words::UNDO.to_owned(),
                        id: UNDO,
                    },
                );
            } else {
                cx.show_notice(notice);
            }
        }
        Outcome::Failed(text) => cx.show_notice(Notice {
            icon: "circle-alert",
            text,
            kind: NoticeKind::Error,
        }),
    }
}
