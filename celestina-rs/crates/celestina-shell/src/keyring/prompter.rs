//! gcr's prompter protocol as a state machine without a bus.
//!
//! The worker that owns [`PROMPTER_NAME`](super::PROMPTER_NAME) feeds every
//! call, every vanished name and every failed `PromptReady` into a
//! [`Prompter`]; each input returns a [`Step`]: the reply to send, the calls
//! to make on the callers' callback objects, and the [`Event`]s for the card.
//! The card answers with [`Prompter::answer`]. The rules are
//! `gcr/gcr-system-prompter.c` of gcr 3.41.2 in single mode (plan
//! `docs/superpowers/plans/2026-12-04-celestina-keyring-prompter-plan.md`,
//! "The protocol, fixed from gcr 3.41.2"), with one addition: only the owner
//! of [`KEYRING_NAME`](super::KEYRING_NAME), given by [`Prompter::set_owner`],
//! is obeyed.
//!
//! The typed password passes through [`Prompter::answer`] by reference and
//! leaves only sealed; nothing here keeps it.

use core::fmt;
use std::collections::VecDeque;

use super::exchange::{ExchangeError, SecretExchange};
use super::CALLBACK_PREFIX;
use crate::display_text::{sanitise_display, Limit};

/// The most prompt sessions held at once, the active one included.
pub const MAX_SESSIONS: usize = 8;
/// The longest callback object path accepted, in bytes.
const MAX_PATH_BYTES: usize = 255;
/// The most properties read from one `PerformPrompt`; the rest are ignored.
const MAX_PROPERTIES: usize = 64;

const TITLE: Limit = Limit::new(120, 512);
const MESSAGE: Limit = Limit::new(300, 1024);
const DESCRIPTION: Limit = Limit::new(600, 2048);
const WARNING: Limit = Limit::new(200, 512);
const LABEL: Limit = Limit::new(40, 256);

/// gcr's error texts (`gcr/gcr-system-prompter.c:772-778, 888-943`).
const ALREADY_BEGUN: &str = "Already begun prompting for this prompt callback";
const NOT_BEGUN: &str = "Not begun prompting for this prompt callback";
const ALREADY_PERFORMING: &str = "Already performing a prompt for this prompt callback";
const BAD_EXCHANGE: &str = "Invalid secret exchange received";
const BAD_TYPE: &str = "Invalid type argument";
/// The shell's own error texts.
const BAD_PATH: &str = "Invalid prompt callback path";
const TOO_MANY: &str = "Too many prompts";

/// A caller's callback object: the session's key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Callback {
    /// The caller's unique bus name.
    pub sender: String,
    /// The callback object's path, under [`CALLBACK_PREFIX`].
    pub path: String,
}

/// One prompt session, never reused within a [`Prompter`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SessionId(u64);

/// What a prompt asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptKind {
    /// A password (gcr's `password`).
    Password,
    /// A yes or no (gcr's `confirm`).
    Confirm,
}

/// A property value of the types gcr's prompt uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Prop {
    /// `s`.
    Str(String),
    /// `b`.
    Bool(bool),
    /// `i`.
    Int(i32),
}

/// What the card shows, sanitised; `""` means absent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PromptText {
    pub title: String,
    pub message: String,
    pub description: String,
    pub warning: String,
    /// The caller sent a non-empty `choice-label`: show the checkbox.
    pub choice_offered: bool,
    pub choice_chosen: bool,
    pub password_new: bool,
    /// Without GTK mnemonic underscores.
    pub continue_label: String,
    /// Without GTK mnemonic underscores.
    pub cancel_label: String,
}

/// What the card must do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Show (or update) the prompt of `session` and take its answer.
    Show {
        session: SessionId,
        kind: PromptKind,
        text: PromptText,
    },
    /// Take the prompt of `session` down and wipe what was typed.
    Hide { session: SessionId },
}

/// A call to the prompter, its arguments already read from the bus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Incoming<'a> {
    /// `BeginPrompting(o callback)`.
    Begin { path: &'a str },
    /// `PerformPrompt(o callback, s type, a{sv} properties, s exchange)`;
    /// properties of other types are left out by the reader.
    Perform {
        path: &'a str,
        kind: &'a str,
        properties: Vec<(&'a str, Prop)>,
        exchange: &'a str,
    },
    /// `StopPrompting(o callback)`.
    Stop { path: &'a str },
}

/// The reply to an [`Incoming`] call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallReply {
    /// `()`.
    Ok,
    /// [`ERROR_ACCESS_DENIED`](super::ERROR_ACCESS_DENIED).
    AccessDenied,
    /// [`ERROR_FAILED`](super::ERROR_FAILED) with this text.
    Failed(&'static str),
    /// [`ERROR_INVALID_ARGS`](super::ERROR_INVALID_ARGS) with this text.
    InvalidArgs(&'static str),
}

/// `PromptReady`'s `reply`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadyReply {
    /// Ready for a prompt (`""`).
    None,
    /// Answered (`"yes"`).
    Yes,
    /// Refused (`"no"`).
    No,
}

impl ReadyReply {
    /// The text on the wire.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Yes => "yes",
            Self::No => "no",
        }
    }
}

/// A call to make on a caller's callback object (with `NoAutoStart`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outgoing {
    /// `PromptReady(s reply, a{sv} properties, s exchange)`.
    Ready {
        callback: Callback,
        reply: ReadyReply,
        properties: Vec<(&'static str, Prop)>,
        exchange: String,
    },
    /// `PromptDone()`.
    Done { callback: Callback },
}

/// What one input produced, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// The reply to the call; [`CallReply::Ok`] for inputs that are not
    /// calls, where it means nothing.
    pub reply: CallReply,
    pub outgoing: Vec<Outgoing>,
    pub events: Vec<Event>,
}

impl Step {
    fn reply(reply: CallReply) -> Self {
        Self {
            reply,
            outgoing: Vec::new(),
            events: Vec::new(),
        }
    }

    fn ok() -> Self {
        Self::reply(CallReply::Ok)
    }
}

/// The card's answer. It has no `Debug`: it may hold the password.
pub enum Answer<'a> {
    /// A password was given; `choice` is the checkbox, if shown.
    Password {
        secret: &'a [u8],
        choice: Option<bool>,
    },
    /// A confirm was accepted; `choice` is the checkbox, if shown.
    Confirm { choice: Option<bool> },
    /// The prompt was refused: reply `no`, the session goes on.
    Cancel,
    /// The prompt was closed: the session ends with `PromptDone`, as closing
    /// gcr's window does. Taken whenever the session is active, also while
    /// the caller checks an answer.
    Dismiss,
}

/// Makes a fresh exchange for each activated session.
pub type KeySource = Box<dyn FnMut() -> Result<SecretExchange, ExchangeError> + Send>;
/// Makes a fresh IV for each sealed secret.
pub type IvSource = Box<dyn FnMut() -> Result<[u8; 16], ExchangeError> + Send>;

/// A session waiting its turn.
struct Queued {
    id: SessionId,
    callback: Callback,
}

/// The one session that may prompt.
struct Active {
    id: SessionId,
    callback: Callback,
    exchange: SecretExchange,
    text: PromptText,
    /// A prompt of this kind is shown and its answer not sent yet.
    answering: Option<PromptKind>,
    /// A `Show` went out and no `Hide` yet.
    shown: bool,
}

/// gcr's system prompter in single mode, without a bus.
pub struct Prompter {
    keys: KeySource,
    ivs: IvSource,
    owner: Option<String>,
    next_id: u64,
    active: Option<Active>,
    queue: VecDeque<Queued>,
}

impl fmt::Debug for Prompter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Prompter")
            .field("owner", &self.owner)
            .field("active", &self.active.as_ref().map(|active| active.id))
            .field("queued", &self.queue.len())
            .finish_non_exhaustive()
    }
}

impl Prompter {
    /// A prompter with no owner: nothing is obeyed until [`Self::set_owner`].
    #[must_use]
    pub fn new(keys: KeySource, ivs: IvSource) -> Self {
        Self {
            keys,
            ivs,
            owner: None,
            next_id: 0,
            active: None,
            queue: VecDeque::new(),
        }
    }

    /// The unique name that owns [`KEYRING_NAME`](super::KEYRING_NAME)
    /// changed. Every session of another sender is dropped without
    /// `PromptDone`.
    pub fn set_owner(&mut self, owner: Option<&str>) -> Step {
        let mut step = Step::ok();
        if self.owner.as_deref() == owner {
            return step;
        }
        self.owner = owner.map(str::to_owned);
        self.queue
            .retain(|queued| Some(queued.callback.sender.as_str()) == owner);
        if self
            .active
            .as_ref()
            .is_some_and(|active| Some(active.callback.sender.as_str()) != owner)
        {
            self.end_active(&mut step, false);
        }
        step
    }

    /// A call from `sender`. A sender that is not the owner is refused
    /// before anything else is read.
    pub fn call(&mut self, sender: &str, call: Incoming<'_>) -> Step {
        if self.owner.as_deref() != Some(sender) {
            return Step::reply(CallReply::AccessDenied);
        }
        match call {
            Incoming::Begin { path } => self.begin(sender, path),
            Incoming::Perform {
                path,
                kind,
                properties,
                exchange,
            } => self.perform(sender, path, kind, properties, exchange),
            Incoming::Stop { path } => self.stop(sender, path),
        }
    }

    /// `name` left the bus: its sessions are dropped without `PromptDone`.
    pub fn vanished(&mut self, name: &str) -> Step {
        let mut step = Step::ok();
        self.queue.retain(|queued| queued.callback.sender != name);
        if self
            .active
            .as_ref()
            .is_some_and(|active| active.callback.sender == name)
        {
            self.end_active(&mut step, false);
        }
        step
    }

    /// A `PromptReady` to `callback` returned an error: its session is
    /// dropped without `PromptDone`.
    pub fn ready_failed(&mut self, callback: &Callback) -> Step {
        let mut step = Step::ok();
        if self
            .active
            .as_ref()
            .is_some_and(|active| &active.callback == callback)
        {
            self.end_active(&mut step, false);
        }
        step
    }

    /// The card's answer for `session`. Nothing happens unless `session` is
    /// the active one and, but for [`Answer::Dismiss`], its prompt waits for
    /// an answer of that kind.
    pub fn answer(&mut self, session: SessionId, answer: Answer<'_>) -> Step {
        let mut step = Step::ok();
        let Some(active) = self.active.as_mut().filter(|active| active.id == session) else {
            return step;
        };
        if matches!(answer, Answer::Dismiss) {
            self.end_active(&mut step, true);
            return step;
        }
        let Some(kind) = active.answering else {
            return step;
        };
        let (reply, properties, exchange) = match (answer, kind) {
            (Answer::Password { secret, choice }, PromptKind::Password) => {
                match (self.ivs)().and_then(|iv| active.exchange.seal(secret, iv)) {
                    Ok(sealed) => {
                        let mut properties = active.text.choose(choice);
                        let strength = i32::from(!secret.is_empty());
                        properties.push(("password-strength", Prop::Int(strength)));
                        (ReadyReply::Yes, properties, sealed)
                    }
                    Err(_) => (ReadyReply::No, Vec::new(), plain(&active.exchange)),
                }
            }
            (Answer::Confirm { choice }, PromptKind::Confirm) => (
                ReadyReply::Yes,
                active.text.choose(choice),
                plain(&active.exchange),
            ),
            (Answer::Cancel, _) => (ReadyReply::No, Vec::new(), plain(&active.exchange)),
            _ => return step,
        };
        active.answering = None;
        step.outgoing.push(Outgoing::Ready {
            callback: active.callback.clone(),
            reply,
            properties,
            exchange,
        });
        step
    }

    /// The names whose departure matters: every sender with a session.
    #[must_use]
    pub fn senders(&self) -> Vec<String> {
        let mut senders: Vec<String> = Vec::new();
        let active = self.active.iter().map(|active| &active.callback);
        for callback in active.chain(self.queue.iter().map(|queued| &queued.callback)) {
            if !senders.contains(&callback.sender) {
                senders.push(callback.sender.clone());
            }
        }
        senders
    }

    fn begin(&mut self, sender: &str, path: &str) -> Step {
        if path.len() > MAX_PATH_BYTES || !path.starts_with(CALLBACK_PREFIX) {
            return Step::reply(CallReply::InvalidArgs(BAD_PATH));
        }
        let active = self
            .active
            .as_ref()
            .is_some_and(|active| is(&active.callback, sender, path));
        if active || self.queued(sender, path).is_some() {
            return Step::reply(CallReply::Failed(ALREADY_BEGUN));
        }
        if self.queue.len() + usize::from(self.active.is_some()) >= MAX_SESSIONS {
            return Step::reply(CallReply::Failed(TOO_MANY));
        }
        let id = SessionId(self.next_id);
        self.next_id = self.next_id.wrapping_add(1);
        self.queue.push_back(Queued {
            id,
            callback: Callback {
                sender: sender.to_owned(),
                path: path.to_owned(),
            },
        });
        let mut step = Step::ok();
        self.activate_next(&mut step);
        step
    }

    fn perform(
        &mut self,
        sender: &str,
        path: &str,
        kind: &str,
        properties: Vec<(&str, Prop)>,
        exchange: &str,
    ) -> Step {
        let Some(active) = self
            .active
            .as_mut()
            .filter(|active| is(&active.callback, sender, path))
        else {
            return Step::reply(CallReply::Failed(NOT_BEGUN));
        };
        if active.answering.is_some() {
            return Step::reply(CallReply::Failed(ALREADY_PERFORMING));
        }
        for (name, value) in properties.into_iter().take(MAX_PROPERTIES) {
            active.text.merge(name, value);
        }
        if active.exchange.receive(exchange).is_err() {
            return Step::reply(CallReply::InvalidArgs(BAD_EXCHANGE));
        }
        let kind = match kind {
            "password" => PromptKind::Password,
            "confirm" => PromptKind::Confirm,
            _ => return Step::reply(CallReply::InvalidArgs(BAD_TYPE)),
        };
        active.answering = Some(kind);
        active.shown = true;
        let mut step = Step::ok();
        step.events.push(Event::Show {
            session: active.id,
            kind,
            text: active.text.clone(),
        });
        step
    }

    fn stop(&mut self, sender: &str, path: &str) -> Step {
        let mut step = Step::ok();
        if self
            .active
            .as_ref()
            .is_some_and(|active| is(&active.callback, sender, path))
        {
            self.end_active(&mut step, true);
        } else if let Some(index) = self.queued(sender, path) {
            if let Some(queued) = self.queue.remove(index) {
                step.outgoing.push(Outgoing::Done {
                    callback: queued.callback,
                });
            }
        }
        step
    }

    fn queued(&self, sender: &str, path: &str) -> Option<usize> {
        self.queue
            .iter()
            .position(|queued| is(&queued.callback, sender, path))
    }

    /// Ends the active session (a `Hide` if shown, a `PromptDone` if
    /// `done`) and activates the next.
    fn end_active(&mut self, step: &mut Step, done: bool) {
        if let Some(active) = self.active.take() {
            if active.shown {
                step.events.push(Event::Hide { session: active.id });
            }
            if done {
                step.outgoing.push(Outgoing::Done {
                    callback: active.callback,
                });
            }
        }
        self.activate_next(step);
    }

    /// With no active session, the first queued one becomes active with a
    /// fresh exchange and is sent `PromptReady("", {}, begin())`. One whose
    /// exchange cannot be made is ended with `PromptDone`, so its caller
    /// does not wait for ever.
    fn activate_next(&mut self, step: &mut Step) {
        while self.active.is_none() {
            let Some(queued) = self.queue.pop_front() else {
                return;
            };
            match (self.keys)() {
                Ok(exchange) => {
                    step.outgoing.push(Outgoing::Ready {
                        callback: queued.callback.clone(),
                        reply: ReadyReply::None,
                        properties: Vec::new(),
                        exchange: exchange.begin(),
                    });
                    self.active = Some(Active {
                        id: queued.id,
                        callback: queued.callback,
                        exchange,
                        text: PromptText::default(),
                        answering: None,
                        shown: false,
                    });
                }
                Err(_) => step.outgoing.push(Outgoing::Done {
                    callback: queued.callback,
                }),
            }
        }
    }
}

impl PromptText {
    /// Stores one property; an unknown name or a wrong type is ignored.
    fn merge(&mut self, name: &str, value: Prop) {
        match (name, value) {
            ("title", Prop::Str(text)) => self.title = sanitise_display(&text, TITLE),
            ("message", Prop::Str(text)) => self.message = sanitise_display(&text, MESSAGE),
            ("description", Prop::Str(text)) => {
                self.description = sanitise_display(&text, DESCRIPTION);
            }
            ("warning", Prop::Str(text)) => self.warning = sanitise_display(&text, WARNING),
            ("choice-label", Prop::Str(text)) => self.choice_offered = !text.is_empty(),
            ("choice-chosen", Prop::Bool(chosen)) => self.choice_chosen = chosen,
            ("password-new", Prop::Bool(new)) => self.password_new = new,
            ("continue-label", Prop::Str(text)) => self.continue_label = label(&text),
            ("cancel-label", Prop::Str(text)) => self.cancel_label = label(&text),
            _ => {}
        }
    }

    /// Records the checkbox's state and returns the property to send back:
    /// `choice-chosen` when the choice was offered, nothing otherwise.
    fn choose(&mut self, choice: Option<bool>) -> Vec<(&'static str, Prop)> {
        if !self.choice_offered {
            return Vec::new();
        }
        if let Some(chosen) = choice {
            self.choice_chosen = chosen;
        }
        vec![("choice-chosen", Prop::Bool(self.choice_chosen))]
    }
}

/// Whether `callback` is the session (`sender`, `path`).
fn is(callback: &Callback, sender: &str, path: &str) -> bool {
    callback.sender == sender && callback.path == path
}

/// A button label sanitised and without GTK mnemonics: `_X` is `X`, `__` is
/// `_`.
fn label(text: &str) -> String {
    let clean = sanitise_display(text, LABEL);
    let mut out = String::with_capacity(clean.len());
    let mut chars = clean.chars();
    while let Some(character) = chars.next() {
        if character == '_' {
            out.push(chars.next().unwrap_or('_'));
        } else {
            out.push(character);
        }
    }
    out.trim().to_owned()
}

/// The reply that carries no secret. The key is always agreed by then (a
/// prompt is shown only after a good exchange); were it not, the bare
/// public key is the same text.
fn plain(exchange: &SecretExchange) -> String {
    exchange
        .reply_without_secret()
        .unwrap_or_else(|_| exchange.begin())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use super::*;
    use crate::keyring::exchange::{from_private_key, MAX_EXCHANGE_BYTES};

    const OWNER: &str = ":1.7";
    const OTHER: &str = ":1.9";
    const OURS: [u8; 192] = [0x11; 192];
    const THEIRS: [u8; 192] = [0x22; 192];
    const IV: [u8; 16] = [7; 16];

    fn path(n: usize) -> String {
        format!("{CALLBACK_PREFIX}p{n}")
    }

    fn callback(path: &str) -> Callback {
        Callback {
            sender: OWNER.to_owned(),
            path: path.to_owned(),
        }
    }

    fn fixed_keys() -> KeySource {
        Box::new(|| from_private_key(&OURS))
    }

    fn fixed_ivs() -> IvSource {
        Box::new(|| Ok(IV))
    }

    fn unowned() -> Prompter {
        Prompter::new(fixed_keys(), fixed_ivs())
    }

    fn prompter() -> Prompter {
        let mut prompter = unowned();
        prompter.set_owner(Some(OWNER));
        prompter
    }

    fn our_begin() -> String {
        from_private_key(&OURS).unwrap().begin()
    }

    fn empty() -> Step {
        Step {
            reply: CallReply::Ok,
            outgoing: Vec::new(),
            events: Vec::new(),
        }
    }

    fn ready_none(path: &str) -> Outgoing {
        Outgoing::Ready {
            callback: callback(path),
            reply: ReadyReply::None,
            properties: Vec::new(),
            exchange: our_begin(),
        }
    }

    fn done(path: &str) -> Outgoing {
        Outgoing::Done {
            callback: callback(path),
        }
    }

    fn begin(prompter: &mut Prompter, path: &str) -> Step {
        prompter.call(OWNER, Incoming::Begin { path })
    }

    fn stop(prompter: &mut Prompter, path: &str) -> Step {
        prompter.call(OWNER, Incoming::Stop { path })
    }

    fn perform(
        prompter: &mut Prompter,
        path: &str,
        kind: &str,
        properties: Vec<(&str, Prop)>,
        exchange: &str,
    ) -> Step {
        prompter.call(
            OWNER,
            Incoming::Perform {
                path,
                kind,
                properties,
                exchange,
            },
        )
    }

    /// The daemon's side, which has read the prompter's first `PromptReady`.
    fn peer() -> SecretExchange {
        let mut peer = from_private_key(&THEIRS).unwrap();
        peer.receive(&our_begin()).unwrap();
        peer
    }

    fn shown(step: &Step) -> (SessionId, PromptKind, PromptText) {
        match step.events.as_slice() {
            [Event::Show {
                session,
                kind,
                text,
            }] => (*session, *kind, text.clone()),
            other => panic!("expected one Show, got {other:?}"),
        }
    }

    /// Begins `path` (the first session, so it activates) and performs a
    /// prompt of `kind` with `properties`.
    fn started(
        prompter: &mut Prompter,
        path: &str,
        kind: &str,
        properties: Vec<(&str, Prop)>,
    ) -> (SecretExchange, SessionId, PromptText) {
        assert_eq!(begin(prompter, path).outgoing, vec![ready_none(path)]);
        let peer = peer();
        let step = perform(prompter, path, kind, properties, &peer.begin());
        assert_eq!(step.reply, CallReply::Ok);
        let (session, _, text) = shown(&step);
        (peer, session, text)
    }

    fn str(text: &str) -> Prop {
        Prop::Str(text.to_owned())
    }

    fn ready_of(step: &Step) -> (ReadyReply, Vec<(&'static str, Prop)>, String) {
        match step.outgoing.as_slice() {
            [Outgoing::Ready {
                callback: _,
                reply,
                properties,
                exchange,
            }] => (*reply, properties.clone(), exchange.clone()),
            other => panic!("expected one Ready, got {other:?}"),
        }
    }

    #[test]
    fn a_caller_that_is_not_the_owner_is_refused() {
        let mut prompter = prompter();
        let (peer, _, _) = started(&mut prompter, &path(1), "password", Vec::new());
        let denied = Step {
            reply: CallReply::AccessDenied,
            ..empty()
        };
        let p2 = path(2);
        assert_eq!(prompter.call(OTHER, Incoming::Begin { path: &p2 }), denied);
        let p1 = path(1);
        assert_eq!(prompter.call(OTHER, Incoming::Stop { path: &p1 }), denied);
        assert_eq!(
            prompter.call(
                OTHER,
                Incoming::Perform {
                    path: &p1,
                    kind: "password",
                    properties: Vec::new(),
                    exchange: &peer.begin(),
                }
            ),
            denied
        );
        assert_eq!(prompter.senders(), vec![OWNER.to_owned()]);
        // The stranger's Begin queued nothing: stopping the owner's session
        // activates no other.
        let step = stop(&mut prompter, &p1);
        assert_eq!(step.outgoing, vec![done(&p1)]);
        assert!(prompter.senders().is_empty());
    }

    #[test]
    fn nothing_is_obeyed_before_the_owner_is_known() {
        let mut prompter = unowned();
        let p1 = path(1);
        assert_eq!(
            begin(&mut prompter, &p1),
            Step {
                reply: CallReply::AccessDenied,
                ..empty()
            }
        );
        assert!(prompter.senders().is_empty());
    }

    #[test]
    fn begin_replies_at_once_and_sends_ready_with_the_public_key() {
        let mut prompter = prompter();
        let p1 = path(1);
        assert_eq!(
            begin(&mut prompter, &p1),
            Step {
                outgoing: vec![ready_none(&p1)],
                ..empty()
            }
        );
        assert_eq!(ReadyReply::None.as_str(), "");
        assert_eq!(ReadyReply::Yes.as_str(), "yes");
        assert_eq!(ReadyReply::No.as_str(), "no");
        assert_eq!(prompter.senders(), vec![OWNER.to_owned()]);
    }

    #[test]
    fn a_second_begin_for_the_same_callback_fails() {
        let mut prompter = prompter();
        let p1 = path(1);
        begin(&mut prompter, &p1);
        assert_eq!(
            begin(&mut prompter, &p1),
            Step {
                reply: CallReply::Failed("Already begun prompting for this prompt callback"),
                ..empty()
            }
        );
    }

    #[test]
    fn a_callback_path_outside_the_prefix_is_refused() {
        let mut prompter = prompter();
        for bad in [
            "/org/gnome/keyring/Prompter".to_owned(),
            "/org/other/Prompt/p1".to_owned(),
            format!(
                "{CALLBACK_PREFIX}{}",
                "p".repeat(256 - CALLBACK_PREFIX.len())
            ),
        ] {
            let step = begin(&mut prompter, &bad);
            assert!(
                matches!(step.reply, CallReply::InvalidArgs(_)),
                "{bad}: {step:?}"
            );
            assert!(step.outgoing.is_empty() && step.events.is_empty());
        }
        assert!(prompter.senders().is_empty());
        let longest = format!(
            "{CALLBACK_PREFIX}{}",
            "p".repeat(255 - CALLBACK_PREFIX.len())
        );
        assert_eq!(begin(&mut prompter, &longest).reply, CallReply::Ok);
    }

    #[test]
    fn only_one_session_is_active_and_the_next_waits() {
        let mut prompter = prompter();
        let (p1, p2) = (path(1), path(2));
        begin(&mut prompter, &p1);
        assert_eq!(begin(&mut prompter, &p2), empty());
        let peer = peer();
        assert_eq!(
            perform(&mut prompter, &p2, "password", Vec::new(), &peer.begin()).reply,
            CallReply::Failed("Not begun prompting for this prompt callback")
        );
        assert_eq!(
            stop(&mut prompter, &p1).outgoing,
            vec![done(&p1), ready_none(&p2)]
        );
    }

    #[test]
    fn perform_before_ready_or_twice_fails() {
        let mut prompter = prompter();
        let p1 = path(1);
        let theirs = peer().begin();
        assert_eq!(
            perform(&mut prompter, &p1, "password", Vec::new(), &theirs),
            Step {
                reply: CallReply::Failed("Not begun prompting for this prompt callback"),
                ..empty()
            }
        );
        started(&mut prompter, &p1, "password", Vec::new());
        assert_eq!(
            perform(&mut prompter, &p1, "password", Vec::new(), &theirs),
            Step {
                reply: CallReply::Failed("Already performing a prompt for this prompt callback"),
                ..empty()
            }
        );
    }

    #[test]
    fn a_bad_exchange_is_invalid_args() {
        let mut prompter = prompter();
        let p1 = path(1);
        begin(&mut prompter, &p1);
        let long = format!("[sx-aes-1]\npublic={}\n", "A".repeat(MAX_EXCHANGE_BYTES));
        for bad in ["garbage", "[sx-aes-1]\npublic=AQ==\n", long.as_str()] {
            assert_eq!(
                perform(&mut prompter, &p1, "password", Vec::new(), bad),
                Step {
                    reply: CallReply::InvalidArgs("Invalid secret exchange received"),
                    ..empty()
                }
            );
        }
        // The session still waits for a good one.
        let step = perform(&mut prompter, &p1, "password", Vec::new(), &peer().begin());
        assert_eq!(step.reply, CallReply::Ok);
        assert_eq!(shown(&step).1, PromptKind::Password);
    }

    #[test]
    fn an_unknown_type_is_invalid_args() {
        let mut prompter = prompter();
        let p1 = path(1);
        begin(&mut prompter, &p1);
        let theirs = peer().begin();
        assert_eq!(
            perform(&mut prompter, &p1, "pin", Vec::new(), &theirs),
            Step {
                reply: CallReply::InvalidArgs("Invalid type argument"),
                ..empty()
            }
        );
        let step = perform(&mut prompter, &p1, "confirm", Vec::new(), &theirs);
        assert_eq!(shown(&step).1, PromptKind::Confirm);
    }

    #[test]
    fn properties_persist_across_performs_and_empty_clears() {
        let mut prompter = prompter();
        let p1 = path(1);
        let (peer, session, text) = started(
            &mut prompter,
            &p1,
            "password",
            vec![
                ("title", str("Unlock")),
                ("message", str("The login keyring")),
                ("password-new", Prop::Bool(true)),
                ("caller-window", str("x11:42")),
            ],
        );
        assert_eq!(text.title, "Unlock");
        assert_eq!(text.message, "The login keyring");
        assert!(text.password_new);
        prompter.answer(session, Answer::Cancel);
        let step = perform(
            &mut prompter,
            &p1,
            "password",
            vec![("message", str("")), ("warning", str("Wrong"))],
            &peer.begin(),
        );
        let (again, _, text) = shown(&step);
        assert_eq!(again, session);
        assert_eq!(text.title, "Unlock");
        assert_eq!(text.message, "");
        assert_eq!(text.warning, "Wrong");
        assert!(text.password_new);
    }

    #[test]
    fn wrong_typed_properties_are_ignored() {
        let mut prompter = prompter();
        let mut properties = vec![
            ("title", Prop::Bool(true)),
            ("message", Prop::Int(3)),
            ("password-new", str("yes")),
            ("choice-chosen", Prop::Int(1)),
            ("choice-label", Prop::Bool(true)),
            ("colour", str("red")),
            ("password-strength", Prop::Int(1)),
        ];
        while properties.len() < 64 {
            properties.push(("filler", Prop::Int(0)));
        }
        // Beyond the 64th entry nothing is read.
        properties.push(("description", str("late")));
        let (_, _, text) = started(&mut prompter, &path(1), "password", properties);
        assert_eq!(text, PromptText::default());
    }

    #[test]
    fn long_or_hostile_text_is_sanitised() {
        let mut prompter = prompter();
        let (_, _, text) = started(
            &mut prompter,
            &path(1),
            "password",
            vec![
                ("title", str("\u{202E}evil\u{2066} title")),
                ("message", str(&"a".repeat(10 * 1024))),
                ("description", str("one\ntwo\u{0}three")),
                ("warning", str(&"\u{200B}w".repeat(5 * 1024))),
                ("continue-label", str(&"c".repeat(10 * 1024))),
            ],
        );
        assert_eq!(text.title, "evil title");
        assert!(text.message.len() <= 1024);
        assert!(text.message.chars().count() <= 300);
        assert!(text.message.ends_with('\u{2026}'));
        assert_eq!(text.description, "one twothree");
        assert!(!text.warning.contains('\u{200B}'));
        assert!(text.warning.chars().count() <= 200 && text.warning.len() <= 512);
        assert!(text.continue_label.chars().count() <= 40);
    }

    #[test]
    fn mnemonic_underscores_are_removed() {
        let mut prompter = prompter();
        let (_, _, text) = started(
            &mut prompter,
            &path(1),
            "password",
            vec![
                ("title", str("_Title")),
                ("continue-label", str("_Unlock")),
                ("cancel-label", str("Save__as_x")),
            ],
        );
        assert_eq!(text.title, "_Title");
        assert_eq!(text.continue_label, "Unlock");
        assert_eq!(text.cancel_label, "Save_asx");
    }

    #[test]
    fn a_password_answer_sends_yes_strength_and_a_sealed_secret() {
        let mut prompter = prompter();
        let p1 = path(1);
        let (peer, session, _) = started(&mut prompter, &p1, "password", Vec::new());
        let step = prompter.answer(
            session,
            Answer::Password {
                secret: b"hunter2",
                choice: None,
            },
        );
        assert!(step.events.is_empty());
        match step.outgoing.as_slice() {
            [Outgoing::Ready { callback: to, .. }] => assert_eq!(to, &callback(&p1)),
            other => panic!("{other:?}"),
        }
        let (reply, properties, exchange) = ready_of(&step);
        assert_eq!(reply, ReadyReply::Yes);
        assert_eq!(properties, vec![("password-strength", Prop::Int(1))]);
        assert!(exchange.contains("iv=BwcHBwcHBwcHBwcHBwcHBw==\n"));
        assert_eq!(peer.open(&exchange).unwrap().as_slice(), b"hunter2");
        // Answered: a second answer before the next PerformPrompt does nothing.
        assert_eq!(prompter.answer(session, Answer::Cancel), empty());
    }

    #[test]
    fn an_empty_password_is_yes_with_strength_zero() {
        let mut prompter = prompter();
        let (peer, session, _) = started(&mut prompter, &path(1), "password", Vec::new());
        let step = prompter.answer(
            session,
            Answer::Password {
                secret: b"",
                choice: None,
            },
        );
        let (reply, properties, exchange) = ready_of(&step);
        assert_eq!(reply, ReadyReply::Yes);
        assert_eq!(properties, vec![("password-strength", Prop::Int(0))]);
        assert!(peer.open(&exchange).unwrap().is_empty());
    }

    #[test]
    fn the_choice_is_sent_only_when_offered() {
        let mut prompter = prompter();
        let p1 = path(1);
        let (peer, session, text) = started(&mut prompter, &p1, "password", Vec::new());
        assert!(!text.choice_offered);
        let step = prompter.answer(
            session,
            Answer::Password {
                secret: b"x",
                choice: Some(true),
            },
        );
        assert_eq!(ready_of(&step).1, vec![("password-strength", Prop::Int(1))]);

        let step = perform(
            &mut prompter,
            &p1,
            "password",
            vec![
                ("choice-label", str("Unlock automatically")),
                ("choice-chosen", Prop::Bool(false)),
            ],
            &peer.begin(),
        );
        let (_, _, text) = shown(&step);
        assert!(text.choice_offered);
        assert!(!text.choice_chosen);
        let step = prompter.answer(
            session,
            Answer::Password {
                secret: b"x",
                choice: Some(true),
            },
        );
        assert_eq!(
            ready_of(&step).1,
            vec![
                ("choice-chosen", Prop::Bool(true)),
                ("password-strength", Prop::Int(1)),
            ]
        );

        // A confirm keeps the offer and the last choice when none is given.
        let step = perform(&mut prompter, &p1, "confirm", Vec::new(), &peer.begin());
        let (_, kind, text) = shown(&step);
        assert_eq!(kind, PromptKind::Confirm);
        assert!(text.choice_chosen);
        let step = prompter.answer(session, Answer::Confirm { choice: None });
        let (reply, properties, exchange) = ready_of(&step);
        assert_eq!(reply, ReadyReply::Yes);
        assert_eq!(properties, vec![("choice-chosen", Prop::Bool(true))]);
        assert!(!exchange.contains("secret="));
    }

    #[test]
    fn cancel_sends_no_without_a_secret() {
        let mut prompter = prompter();
        let (_, session, _) = started(&mut prompter, &path(1), "password", Vec::new());
        let step = prompter.answer(session, Answer::Cancel);
        assert!(step.events.is_empty());
        assert_eq!(ready_of(&step), (ReadyReply::No, Vec::new(), our_begin()));
    }

    #[test]
    fn a_failed_iv_sends_no_without_a_secret() {
        let mut prompter = Prompter::new(fixed_keys(), Box::new(|| Err(ExchangeError::Random)));
        prompter.set_owner(Some(OWNER));
        let (_, session, _) = started(&mut prompter, &path(1), "password", Vec::new());
        let step = prompter.answer(
            session,
            Answer::Password {
                secret: b"hunter2",
                choice: None,
            },
        );
        assert_eq!(ready_of(&step), (ReadyReply::No, Vec::new(), our_begin()));
    }

    #[test]
    fn dismiss_sends_done_and_activates_the_next() {
        let mut prompter = prompter();
        let (p1, p2) = (path(1), path(2));
        let (_, session, _) = started(&mut prompter, &p1, "password", Vec::new());
        begin(&mut prompter, &p2);
        let step = prompter.answer(session, Answer::Dismiss);
        assert_eq!(
            step,
            Step {
                outgoing: vec![done(&p1), ready_none(&p2)],
                events: vec![Event::Hide { session }],
                ..empty()
            }
        );
    }

    #[test]
    fn stop_hides_sends_done_and_activates_the_next() {
        let mut prompter = prompter();
        let (p1, p2, p3) = (path(1), path(2), path(3));
        let (_, session, _) = started(&mut prompter, &p1, "password", Vec::new());
        begin(&mut prompter, &p2);
        begin(&mut prompter, &p3);
        assert_eq!(
            stop(&mut prompter, &p1),
            Step {
                outgoing: vec![done(&p1), ready_none(&p2)],
                events: vec![Event::Hide { session }],
                ..empty()
            }
        );
        // A queued session stops without a Hide.
        assert_eq!(
            stop(&mut prompter, &p3),
            Step {
                outgoing: vec![done(&p3)],
                ..empty()
            }
        );
        // An active session never shown stops without a Hide.
        assert_eq!(
            stop(&mut prompter, &p2),
            Step {
                outgoing: vec![done(&p2)],
                ..empty()
            }
        );
        assert_eq!(stop(&mut prompter, &path(9)), empty());
    }

    #[test]
    fn a_vanished_caller_ends_without_done() {
        let mut prompter = prompter();
        let (p1, p2) = (path(1), path(2));
        let (_, session, _) = started(&mut prompter, &p1, "password", Vec::new());
        begin(&mut prompter, &p2);
        assert_eq!(prompter.vanished(OTHER), empty());
        assert_eq!(
            prompter.vanished(OWNER),
            Step {
                events: vec![Event::Hide { session }],
                ..empty()
            }
        );
        assert!(prompter.senders().is_empty());
        assert_eq!(prompter.answer(session, Answer::Cancel), empty());
    }

    #[test]
    fn a_failed_ready_ends_without_done() {
        let mut prompter = prompter();
        let (p1, p2) = (path(1), path(2));
        let (_, session, _) = started(&mut prompter, &p1, "password", Vec::new());
        begin(&mut prompter, &p2);
        assert_eq!(prompter.ready_failed(&callback(&path(9))), empty());
        assert_eq!(
            prompter.ready_failed(&callback(&p1)),
            Step {
                outgoing: vec![ready_none(&p2)],
                events: vec![Event::Hide { session }],
                ..empty()
            }
        );
    }

    #[test]
    fn a_new_owner_drops_the_old_owners_sessions() {
        let mut prompter = prompter();
        let (p1, p2) = (path(1), path(2));
        let (_, session, _) = started(&mut prompter, &p1, "password", Vec::new());
        begin(&mut prompter, &p2);
        assert_eq!(prompter.set_owner(Some(OWNER)), empty());
        assert_eq!(
            prompter.set_owner(Some(OTHER)),
            Step {
                events: vec![Event::Hide { session }],
                ..empty()
            }
        );
        assert!(prompter.senders().is_empty());
        assert_eq!(begin(&mut prompter, &p1).reply, CallReply::AccessDenied);
        let step = prompter.call(OTHER, Incoming::Begin { path: &p1 });
        assert_eq!(step.reply, CallReply::Ok);
        assert_eq!(step.outgoing.len(), 1);
        assert_eq!(prompter.senders(), vec![OTHER.to_owned()]);
        // No owner at all: everything goes, nothing is obeyed.
        prompter.set_owner(None);
        assert!(prompter.senders().is_empty());
        assert_eq!(
            prompter.call(OTHER, Incoming::Begin { path: &p2 }).reply,
            CallReply::AccessDenied
        );
    }

    #[test]
    fn an_answer_for_a_stale_session_does_nothing() {
        let mut prompter = prompter();
        let (p1, p2) = (path(1), path(2));
        let (_, old, _) = started(&mut prompter, &p1, "password", Vec::new());
        begin(&mut prompter, &p2);
        stop(&mut prompter, &p1);
        let peer = peer();
        let step = perform(&mut prompter, &p2, "password", Vec::new(), &peer.begin());
        let (new, _, _) = shown(&step);
        assert_ne!(old, new);
        for answer in [
            Answer::Cancel,
            Answer::Dismiss,
            Answer::Confirm { choice: None },
            Answer::Password {
                secret: b"x",
                choice: None,
            },
        ] {
            assert_eq!(prompter.answer(old, answer), empty());
        }
        // The answer of the wrong kind does nothing either.
        assert_eq!(
            prompter.answer(new, Answer::Confirm { choice: None }),
            empty()
        );
        assert_eq!(
            ready_of(&prompter.answer(new, Answer::Cancel)).0,
            ReadyReply::No
        );
    }

    #[test]
    fn the_ninth_session_fails() {
        let mut prompter = prompter();
        for n in 1..=MAX_SESSIONS {
            assert_eq!(begin(&mut prompter, &path(n)).reply, CallReply::Ok);
        }
        assert_eq!(
            begin(&mut prompter, &path(MAX_SESSIONS + 1)),
            Step {
                reply: CallReply::Failed("Too many prompts"),
                ..empty()
            }
        );
    }

    #[test]
    fn each_activated_session_gets_a_fresh_exchange() {
        let made = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&made);
        let mut prompter = Prompter::new(
            Box::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
                from_private_key(&OURS)
            }),
            fixed_ivs(),
        );
        prompter.set_owner(Some(OWNER));
        let (p1, p2) = (path(1), path(2));
        begin(&mut prompter, &p1);
        begin(&mut prompter, &p2);
        assert_eq!(made.load(Ordering::SeqCst), 1);
        stop(&mut prompter, &p1);
        assert_eq!(made.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn a_failed_key_source_ends_the_session_with_done() {
        let mut prompter = Prompter::new(Box::new(|| Err(ExchangeError::Random)), fixed_ivs());
        prompter.set_owner(Some(OWNER));
        let p1 = path(1);
        assert_eq!(
            begin(&mut prompter, &p1),
            Step {
                outgoing: vec![done(&p1)],
                ..empty()
            }
        );
        assert!(prompter.senders().is_empty());
    }
}
