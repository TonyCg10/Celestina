//! The secret agent's bus thread and its reader: registration, held
//! `GetSecrets` calls, replies and the watch on answered activations.
//!
//! The connection has one reader, a `MessageIterator` created before any call
//! is made. For a method call the header decides first: a sender that is not
//! NetworkManager's current owner is refused with its body unread. The body
//! may carry stored secrets, so a held call keeps a bodiless copy of its
//! header ([`ticket`]), never the message.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use celestina_shell::nm_secrets::{
    self, error_name, is_secret_key, Ending, Refusal, Request, Settings, VpnDialogInput,
    AGENT_IDENTIFIER, AGENT_PATH, CAP_VPN_HINTS, ERROR_PERMISSION_DENIED, MAX_HINTS,
    MAX_HINT_BYTES, MAX_KEYS, MAX_SETTINGS, MAX_VALUE_BYTES, NM_NAME, WAITING_FOR,
};
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::{Message, Type};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};
use zbus::MatchRule;

use super::reply::{Kept, SecretReply};
use super::vpn::{self, Dialogs, Failure, Outcome};
use super::{
    reason, Command, Config, NmAgentBus, NmAgentEvent, Publish, RequestId, Shared, Status,
    CALL_TIMEOUT, CONNECT_TIMEOUT, MAX_LIVE, POLL, READ_AHEAD,
};
use crate::bus_signal::{self, BUS_DRIVER};

const DRIVER_PATH: &str = "/org/freedesktop/DBus";
const NAME_HAS_NO_OWNER: &str = "org.freedesktop.DBus.Error.NameHasNoOwner";
const ERROR_UNKNOWN_METHOD: &str = "org.freedesktop.DBus.Error.UnknownMethod";
const ERROR_INVALID_ARGS: &str = "org.freedesktop.DBus.Error.InvalidArgs";
const PEER_INTERFACE: &str = "org.freedesktop.DBus.Peer";
const PROPERTIES_INTERFACE: &str = "org.freedesktop.DBus.Properties";

/// The interface NetworkManager calls on the agent.
pub(super) const AGENT_INTERFACE: &str = "org.freedesktop.NetworkManager.SecretAgent";
pub(super) const MANAGER_PATH: &str = "/org/freedesktop/NetworkManager/AgentManager";
pub(super) const MANAGER_INTERFACE: &str = "org.freedesktop.NetworkManager.AgentManager";
pub(super) const NM_PATH: &str = "/org/freedesktop/NetworkManager";
pub(super) const ACTIVE_INTERFACE: &str = "org.freedesktop.NetworkManager.Connection.Active";
pub(super) const STATE_CHANGED: &str = "StateChanged";
/// `NM_ACTIVE_CONNECTION_STATE_ACTIVATED`.
pub(super) const ACTIVATED: u32 = 2;
/// `NM_ACTIVE_CONNECTION_STATE_DEACTIVATING`.
const DEACTIVATING: u32 = 3;
/// `NM_ACTIVE_CONNECTION_STATE_DEACTIVATED`.
const DEACTIVATED: u32 = 4;

/// `GetSecrets(connection, connection_path, setting_name, hints, flags)`.
const GET_SIGNATURE: &str = "a{sa{sv}}osasu";
/// `CancelGetSecrets(connection_path, setting_name)`.
const CANCEL_SIGNATURE: &str = "os";

/// The most VPN dialogs running at once.
const MAX_DIALOGS: usize = 2;
/// How long finding an activation may delay the reply it belongs to.
const LOOKUP_BOUND: Duration = Duration::from_secs(1);
/// The most active connections looked at.
const MAX_ACTIVE: usize = 16;
/// The most activations watched at once.
const MAX_WATCHES: usize = 16;
/// How long a watch lives: the waiting card's time and a margin.
const WATCH_FOR: Duration = WAITING_FOR.saturating_add(Duration::from_secs(5));
/// How long the first try after a refused registration waits; each one after it
/// waits twice as long, up to [`RETRY_MOST`].
const RETRY_FIRST: Duration = Duration::from_secs(2);
const RETRY_MOST: Duration = Duration::from_secs(60);
/// How much of the stop's grace, or of a new try, unregistering may use.
const UNREGISTER_BOUND: Duration = Duration::from_millis(500);

/// A connection as NetworkManager sends it, borrowed from the message.
pub(super) type Connections<'a> = HashMap<&'a str, HashMap<&'a str, Value<'a>>>;
type GetBody<'a> = (Connections<'a>, ObjectPath<'a>, &'a str, Vec<&'a str>, u32);

/// What the bus thread's queue carries.
pub(super) enum Input {
    /// A message worth acting on.
    Message(Message),
    /// A VPN dialog ended. Sent exactly once for each one started.
    Dialog(RequestId, Outcome),
    /// An answer or the stop waits.
    Wake,
    /// The stream ended: the connection is closed.
    Ended,
}

/// The bus thread's body.
pub(super) fn run(config: Config) {
    let Config {
        bus,
        dialogs,
        publish,
        answers,
        shared,
        shutdown,
    } = config;
    let _span = tracing::info_span!("nm_agent_bus", bus = %bus.label()).entered();
    let mut publisher = Publisher {
        publish,
        status: None,
    };
    if shared.stopping.load(Ordering::Acquire) {
        return;
    }
    let connection = match connect(&bus) {
        Ok(connection) => connection,
        Err(why) => {
            publisher.status(Status::Unavailable(reason(&why)));
            return;
        }
    };
    // Before anything is asked of the bus: signals are queued only for an
    // iterator that exists.
    let messages = MessageIterator::from(&connection);
    {
        let mut slot = shared.connection();
        if shared.stopping.load(Ordering::Acquire) {
            drop(slot);
            let _ = connection.close();
            return;
        }
        *slot = Some(connection.clone());
    }
    let mut guard = BusGuard {
        shared: &shared,
        connection: connection.clone(),
        reader: None,
    };
    let (queue, inbox) = mpsc::sync_channel(READ_AHEAD);
    let reading = {
        let queue = queue.clone();
        thread::Builder::new()
            .name("nm-agent-read".to_owned())
            .spawn(move || read(messages, &queue))
    };
    match reading {
        Ok(reader) => guard.reader = Some(reader),
        Err(err) => {
            let why = format!("cannot start the reading thread: {err}");
            publisher.status(Status::Unavailable(reason(&why)));
            return;
        }
    }
    *shared.wake() = Some(queue.clone());
    let mut worker = BusThread {
        connection,
        publisher,
        queue,
        dialogs,
        owner: None,
        registered: false,
        retry: None,
        live: HashMap::new(),
        running: HashMap::new(),
        watches: Vec::new(),
        next_id: 1,
    };
    let fault = match worker.setup() {
        Ok(()) => worker.serve(&inbox, &answers, &shared, &shutdown),
        Err(why) => Some(why),
    };
    worker.finish();
    // A dialog's thread may be blocked on the full queue: it is freed before
    // it is joined.
    drop(inbox);
    for (_, thread) in worker.running.drain() {
        let _ = thread.join();
    }
    if let Some(why) = fault {
        worker.publisher.status(Status::Unavailable(reason(&why)));
    }
}

/// Closes the connection and joins the reading thread when the bus thread
/// ends, by any path, a panic included.
struct BusGuard<'a> {
    shared: &'a Shared,
    connection: Connection,
    reader: Option<JoinHandle<()>>,
}

impl Drop for BusGuard<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            tracing::error!("nm-agent: the bus thread failed; its connection is closed");
        }
        drop(self.shared.wake().take());
        let _ = self.connection.clone().close();
        drop(self.shared.connection().take());
        if let Some(reader) = self.reader.take() {
            if reader.join().is_err() {
                tracing::error!("nm-agent: the reading thread failed");
            }
        }
    }
}

/// Publishes events, and a status only when it changed.
struct Publisher {
    publish: Publish,
    status: Option<Status>,
}

impl Drop for Publisher {
    fn drop(&mut self) {
        if thread::panicking() {
            // The loop must not count on an agent that is gone.
            self.status(Status::Unavailable("the bus thread failed".to_owned()));
        }
    }
}

impl Publisher {
    fn status(&mut self, status: Status) {
        if self.status.as_ref() == Some(&status) {
            return;
        }
        self.status = Some(status.clone());
        self.send(NmAgentEvent::Status(status));
    }

    fn send(&self, event: NmAgentEvent) {
        if !(self.publish)(event) {
            tracing::debug!("nm-agent: nobody listens to the agent's events");
        }
    }
}

/// Whether the bus thread has any use for `message`. Who sent a state change
/// is checked there, where the owner is known.
fn worth_reading(message: &Message) -> bool {
    match message.message_type() {
        Type::MethodCall => true,
        Type::Signal => {
            is_state_change(message)
                || bus_signal::name_owner_change(message)
                    .is_some_and(|change| change.name == NM_NAME)
        }
        // `call_method` reads its own answer apart from this stream.
        Type::MethodReturn | Type::Error => false,
    }
}

fn is_state_change(message: &Message) -> bool {
    let header = message.header();
    header
        .interface()
        .is_some_and(|name| name.as_str() == ACTIVE_INTERFACE)
        && header
            .member()
            .is_some_and(|name| name.as_str() == STATE_CHANGED)
}

/// The reading thread's body: every message in arrival order, until the
/// connection closes.
fn read(messages: MessageIterator, queue: &SyncSender<Input>) {
    for message in messages {
        match message {
            Ok(message) => {
                if worth_reading(&message) && queue.send(Input::Message(message)).is_err() {
                    // The bus thread is gone.
                    return;
                }
            }
            // A closed connection ends the stream with an error.
            Err(err) => {
                tracing::debug!(error = %err, "nm-agent: the message stream ended");
                break;
            }
        }
    }
    let _ = queue.send(Input::Ended);
}

/// Connects to `bus` on a helper thread, waiting at most
/// [`CONNECT_TIMEOUT`]: the handshake has no timeout of its own.
fn connect(bus: &NmAgentBus) -> Result<Connection, String> {
    let builder = bus
        .builder()
        .map_err(|err| format!("cannot reach the system bus: {err}"))?;
    let (done, result) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("nm-agent-dial".to_owned())
        .spawn(move || {
            let _ = done.send(builder.method_timeout(CALL_TIMEOUT).build());
        })
        .map_err(|err| format!("cannot start the connection helper: {err}"))?;
    match result.recv_timeout(CONNECT_TIMEOUT) {
        Ok(Ok(connection)) => Ok(connection),
        Ok(Err(err)) => Err(format!("cannot reach the system bus: {err}")),
        Err(_) => Err(format!(
            "the system bus did not answer within {} ms",
            CONNECT_TIMEOUT.as_millis()
        )),
    }
}

/// Raises its flag when dropped: a held call that ends, however it ends,
/// stops its dialog.
struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// Reports a dialog's outcome when dropped, so its thread cannot end, by a
/// panic either, and leave the call held.
struct Report {
    queue: SyncSender<Input>,
    id: RequestId,
    outcome: Option<Outcome>,
}

impl Drop for Report {
    fn drop(&mut self) {
        let outcome = self
            .outcome
            .take()
            .unwrap_or(Outcome::Failed(Failure::Lost));
        let _ = self.queue.send(Input::Dialog(self.id, outcome));
    }
}

/// A request the loop has not been told of: its VPN dialog runs.
struct Pending {
    request: Request,
    dialog: CancelOnDrop,
}

/// One `GetSecrets` waiting for its dialog or its card.
struct Held {
    ticket: Message,
    path: String,
    setting: String,
    vpn: bool,
    pending: Option<Pending>,
    /// What the dialog already had, merged into the reply.
    kept: Kept,
}

/// An answered request's activation.
struct Watch {
    /// NetworkManager's object for the activation.
    object: String,
    /// The request's connection path.
    path: String,
    until: Instant,
}

/// The bus thread's own state.
struct BusThread {
    connection: Connection,
    publisher: Publisher,
    /// Its own queue's sender, given to each dialog's thread.
    queue: SyncSender<Input>,
    dialogs: Dialogs,
    /// The unique name holding [`NM_NAME`], as the driver last said.
    owner: Option<String>,
    registered: bool,
    /// When to try the registration again, and how long that try waited.
    retry: Option<(Instant, Duration)>,
    live: HashMap<RequestId, Held>,
    /// The dialog threads that have not reported yet, canceled ones included.
    running: HashMap<RequestId, JoinHandle<()>>,
    watches: Vec<Watch>,
    next_id: u64,
}

impl BusThread {
    fn driver<B>(&self, member: &str, body: &B) -> zbus::Result<Message>
    where
        B: zbus::export::serde::ser::Serialize + zbus::zvariant::DynamicType,
    {
        self.connection.call_method(
            Some(BUS_DRIVER),
            DRIVER_PATH,
            Some(BUS_DRIVER),
            member,
            body,
        )
    }

    /// Both matches before the owner is asked for, so a restart in between is
    /// seen; then the registration.
    fn setup(&mut self) -> Result<(), String> {
        let owner_rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(BUS_DRIVER)
            .and_then(|b| b.interface(BUS_DRIVER))
            .and_then(|b| b.member("NameOwnerChanged"))
            .and_then(|b| b.arg(0, NM_NAME))
            .map_err(|err| format!("bad match: {err}"))?
            .build();
        let state_rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(NM_NAME)
            .and_then(|b| b.interface(ACTIVE_INTERFACE))
            .and_then(|b| b.member(STATE_CHANGED))
            .map_err(|err| format!("bad match: {err}"))?
            .build();
        for rule in [owner_rule, state_rule] {
            self.driver("AddMatch", &(rule.to_string(),))
                .map_err(|err| format!("cannot follow NetworkManager: {err}"))?;
        }
        let owner = match self.driver("GetNameOwner", &(NM_NAME,)) {
            Ok(answer) => {
                let (unique,): (String,) = answer
                    .body()
                    .deserialize()
                    .map_err(|err| format!("a bad answer to GetNameOwner: {err}"))?;
                Some(unique)
            }
            Err(zbus::Error::MethodError(name, _, _)) if name.as_str() == NAME_HAS_NO_OWNER => None,
            Err(err) => return Err(format!("cannot ask who is NetworkManager: {err}")),
        };
        self.owner = owner;
        self.register();
        Ok(())
    }

    /// Runs until a stop, `None`, or a fault, its reason.
    fn serve(
        &mut self,
        inbox: &Receiver<Input>,
        answers: &Receiver<Command>,
        shared: &Shared,
        shutdown: &AtomicBool,
    ) -> Option<String> {
        let stopping =
            || shutdown.load(Ordering::Acquire) || shared.stopping.load(Ordering::Acquire);
        loop {
            // Also right before a stop: what the person typed still goes out.
            while let Ok(command) = answers.try_recv() {
                self.command(command);
            }
            if stopping() {
                return None;
            }
            self.retry_registration();
            match inbox.recv_timeout(POLL) {
                Ok(Input::Message(message)) => self.handle(&message),
                Ok(Input::Dialog(id, outcome)) => self.dialog_ended(id, outcome),
                Ok(Input::Wake) | Err(RecvTimeoutError::Timeout) => {}
                Ok(Input::Ended) | Err(RecvTimeoutError::Disconnected) => {
                    return (!stopping()).then(|| "the agent's bus connection ended".to_owned());
                }
            }
        }
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::Answer(id, answer) => {
                let Some(held) = self.live.remove(&id) else {
                    tracing::debug!(?id, "nm-agent: an answer to a request that is gone");
                    return;
                };
                match answer {
                    Ok(reply) => self.reply(held, reply),
                    Err(ending) => self.error(
                        &held.ticket,
                        error_name(ending).unwrap_or(Refusal::NoSecrets.error_name()),
                    ),
                }
            }
            Command::Refuse(id) => {
                if let Some(held) = self.live.remove(&id) {
                    self.error(&held.ticket, Refusal::NoSecrets.error_name());
                }
            }
        }
    }

    fn handle(&mut self, message: &Message) {
        match message.message_type() {
            Type::MethodCall => self.call(message),
            Type::Signal => {
                if let Some(change) = bus_signal::name_owner_change(message) {
                    if change.name == NM_NAME {
                        let new = (!change.new_owner.is_empty()).then_some(change.new_owner);
                        self.owner_changed(new);
                    }
                } else if is_state_change(message) {
                    self.state_changed(message);
                }
            }
            Type::MethodReturn | Type::Error => {}
        }
    }

    /// NetworkManager started, stopped or restarted. The old owner's calls are
    /// dropped without a reply: their caller is gone. So are its activations.
    fn owner_changed(&mut self, new: Option<String>) {
        if new == self.owner {
            return;
        }
        self.owner = new;
        self.registered = false;
        self.retry = None;
        for (id, held) in std::mem::take(&mut self.live) {
            self.ended(id, &held);
        }
        for watch in std::mem::take(&mut self.watches) {
            self.publisher
                .send(NmAgentEvent::Settled { path: watch.path });
        }
        self.register();
    }

    /// Tries a refused registration again once its wait is over. NetworkManager
    /// takes one agent of an identifier per user, so what may stand in the way
    /// goes away on its own: its own start, or an earlier worker of the shell.
    fn retry_registration(&mut self) {
        // A held call means it does ask this agent, whatever its answer to the
        // registration was: unregistering now would leave that call dead.
        if self.live.is_empty() && self.retry.is_some_and(|(at, _)| Instant::now() >= at) {
            // Its own registration may stand behind an answer that was lost.
            let until = Instant::now() + UNREGISTER_BOUND;
            let _ = self.call_within(until, MANAGER_PATH, MANAGER_INTERFACE, "Unregister", &());
            self.register();
        }
    }

    /// Registers with the current owner; a refusal is tried again later. The
    /// call goes to its unique name, which never starts a service.
    fn register(&mut self) {
        if let Some(owner) = &self.owner {
            let answer = self.connection.call_method(
                Some(owner.as_str()),
                MANAGER_PATH,
                Some(MANAGER_INTERFACE),
                "RegisterWithCapabilities",
                &(AGENT_IDENTIFIER, CAP_VPN_HINTS),
            );
            self.registered = answer.is_ok();
            self.retry = if self.registered {
                None
            } else {
                // Once per owner: the tries after it may go on for days.
                if self.retry.is_none() {
                    tracing::warn!("nm-agent: NetworkManager did not take the registration");
                }
                let wait = self
                    .retry
                    .map_or(RETRY_FIRST, |(_, waited)| (waited * 2).min(RETRY_MOST));
                Some((Instant::now() + wait, wait))
            };
        }
        self.publisher.status(if self.registered {
            Status::Registered
        } else {
            Status::Unregistered
        });
    }

    fn sent_by_owner(&self, message: &Message) -> bool {
        match (message.header().sender(), &self.owner) {
            (Some(sender), Some(owner)) => sender.as_str() == owner,
            _ => false,
        }
    }

    /// One call: refused on its header unless it comes from NetworkManager.
    fn call(&mut self, message: &Message) {
        if !self.sent_by_owner(message) {
            tracing::warn!("nm-agent: a call from a peer that is not NetworkManager is refused");
            self.error(message, ERROR_PERMISSION_DENIED);
            return;
        }
        let header = message.header();
        let ours = header.path().is_some_and(|p| p.as_str() == AGENT_PATH);
        let interface = header.interface().map(|i| i.as_str());
        match (header.member().map(|m| m.as_str()), interface) {
            (Some("GetSecrets"), Some(AGENT_INTERFACE)) if ours => self.get_secrets(message),
            (Some("CancelGetSecrets"), Some(AGENT_INTERFACE)) if ours => self.cancel(message),
            // Nothing is stored or deleted: the body, secrets and all, is not
            // read.
            (Some("SaveSecrets" | "DeleteSecrets"), Some(AGENT_INTERFACE)) if ours => {
                self.done(message);
            }
            (Some("Ping"), Some(PEER_INTERFACE)) => self.done(message),
            _ => self.error(message, ERROR_UNKNOWN_METHOD),
        }
    }

    fn get_secrets(&mut self, message: &Message) {
        if *message.header().signature() != GET_SIGNATURE {
            self.error(message, ERROR_INVALID_ARGS);
            return;
        }
        let body = message.body();
        let Ok((connection, path, setting, hints, flags)) = body.deserialize::<GetBody<'_>>()
        else {
            self.error(message, ERROR_INVALID_ARGS);
            return;
        };
        let parsed = settings(&connection).and_then(|connection| {
            let hints = owned_hints(&hints)?;
            nm_secrets::parse(&connection, path.as_str(), setting, &hints, flags)
        });
        let parsed = match parsed {
            Ok(parsed) => parsed,
            Err(refusal) => {
                tracing::debug!("nm-agent: a request is refused: {refusal}");
                self.error(message, refusal.error_name());
                return;
            }
        };
        // A second request that may ask means NetworkManager gave up on the
        // first. One that may not (a program reading the profile's secrets) was
        // refused above and leaves the card alone.
        self.withdraw(path.as_str(), setting);
        let ticket = if self.live.len() < MAX_LIVE {
            ticket(message).ok()
        } else {
            tracing::warn!("nm-agent: too many requests are held; this one is refused");
            None
        };
        let Some(ticket) = ticket else {
            self.error(message, Refusal::NoSecrets.error_name());
            return;
        };
        let id = RequestId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        let request = parsed.request;
        let mut held = Held {
            ticket,
            path: request.path.clone(),
            setting: request.setting.clone(),
            vpn: parsed.vpn.is_some(),
            pending: None,
            kept: Kept::new(),
        };
        self.watches.retain(|watch| watch.path != held.path);
        if let Some(input) = parsed.vpn {
            let Some(dialog) = self.start_dialog(id, input) else {
                self.error(&held.ticket, Refusal::NoSecrets.error_name());
                return;
            };
            held.pending = Some(Pending { request, dialog });
            self.live.insert(id, held);
        } else {
            self.live.insert(id, held);
            self.publisher.send(NmAgentEvent::Asked { id, request });
        }
    }

    /// Runs the VPN's dialog on a thread of its own; `None` when it cannot.
    fn start_dialog(&mut self, id: RequestId, input: VpnDialogInput) -> Option<CancelOnDrop> {
        if self.running.len() >= MAX_DIALOGS {
            tracing::warn!("nm-agent: too many VPN dialogs run; this request is refused");
            return None;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let watched = Arc::clone(&cancel);
        let queue = self.queue.clone();
        let dialogs = self.dialogs.clone();
        let started = thread::Builder::new()
            .name("nm-agent-vpn".to_owned())
            .spawn(move || {
                let mut report = Report {
                    queue,
                    id,
                    outcome: None,
                };
                report.outcome = Some(vpn::ask(&dialogs, &input, &watched));
            });
        match started {
            Ok(thread) => {
                self.running.insert(id, thread);
                Some(CancelOnDrop(cancel))
            }
            Err(_) => {
                tracing::warn!("nm-agent: no thread to run a VPN dialog");
                None
            }
        }
    }

    fn dialog_ended(&mut self, id: RequestId, outcome: Outcome) {
        // Its report was the last thing it did.
        if let Some(thread) = self.running.remove(&id) {
            let _ = thread.join();
        }
        let Some(mut held) = self.live.remove(&id) else {
            return;
        };
        let Some(Pending { request, dialog }) = held.pending.take() else {
            self.error(&held.ticket, Refusal::NoSecrets.error_name());
            self.ended(id, &held);
            return;
        };
        drop(dialog);
        match outcome {
            Outcome::Wanted(wanted) if wanted.fields.is_empty() => {
                self.reply(held, SecretReply::of_kept(wanted.kept));
            }
            Outcome::Wanted(wanted) => {
                held.kept = wanted.kept;
                self.live.insert(id, held);
                self.publisher.send(NmAgentEvent::Asked {
                    id,
                    request: request.with_vpn_fields(wanted.fields),
                });
            }
            Outcome::Unsupported => {
                self.error(&held.ticket, Refusal::NoSecrets.error_name());
                if !request.no_errors {
                    self.publisher
                        .send(NmAgentEvent::Unsupported { name: request.name });
                }
            }
            Outcome::Failed(failure) => {
                tracing::warn!("nm-agent: a VPN dialog failed: {}", failure.token());
                self.error(&held.ticket, Refusal::NoSecrets.error_name());
            }
        }
    }

    fn cancel(&mut self, message: &Message) {
        if *message.header().signature() != CANCEL_SIGNATURE {
            self.error(message, ERROR_INVALID_ARGS);
            return;
        }
        let body = message.body();
        let Ok((path, setting)) = body.deserialize::<(ObjectPath<'_>, &str)>() else {
            self.error(message, ERROR_INVALID_ARGS);
            return;
        };
        self.withdraw(path.as_str(), setting);
        self.done(message);
    }

    /// NetworkManager no longer wants the held request for `path` and
    /// `setting`, if there is one.
    fn withdraw(&mut self, path: &str, setting: &str) {
        let id = self
            .live
            .iter()
            .find(|(_, held)| held.path == path && held.setting == setting)
            .map(|(id, _)| *id);
        let Some((id, held)) = id.and_then(|id| Some((id, self.live.remove(&id)?))) else {
            return;
        };
        if let Some(error) = error_name(Ending::NmCanceled) {
            self.error(&held.ticket, error);
        }
        self.ended(id, &held);
    }

    /// Tells the loop that `held` ended, if it was ever told of it.
    fn ended(&self, id: RequestId, held: &Held) {
        if held.pending.is_none() {
            self.publisher.send(NmAgentEvent::Canceled { id });
        }
    }

    /// Sends the secrets. The activation is looked up first: once the secrets
    /// are out it may end at any moment.
    fn reply(&mut self, held: Held, mut secrets: SecretReply) {
        secrets.keep(held.kept);
        let body = if held.vpn {
            secrets.vpn_body()
        } else {
            secrets.setting_body(&held.setting)
        };
        let Ok(body) = body else {
            self.error(&held.ticket, Refusal::NoSecrets.error_name());
            return;
        };
        if let Some(object) = self.activation_of(&held.path) {
            let now = Instant::now();
            self.watches.retain(|watch| watch.until > now);
            if self.watches.len() >= MAX_WATCHES {
                self.watches.remove(0);
            }
            self.watches.push(Watch {
                object,
                path: held.path,
                until: now + WATCH_FOR,
            });
        }
        if self.connection.reply(&held.ticket.header(), &body).is_err() {
            tracing::debug!("nm-agent: a reply could not be sent");
        }
    }

    /// NetworkManager's object for the live activation of the connection at
    /// `path`. Without one the waiting card closes on its own time.
    fn activation_of(&self, path: &str) -> Option<String> {
        let until = Instant::now() + LOOKUP_BOUND;
        let answer = self.call_within(
            until,
            NM_PATH,
            PROPERTIES_INTERFACE,
            "Get",
            &(NM_NAME, "ActiveConnections"),
        )?;
        let list: OwnedValue = answer.body().deserialize().ok()?;
        let list = Vec::<OwnedObjectPath>::try_from(list).ok()?;
        list.into_iter()
            .take(MAX_ACTIVE)
            .map(|object| object.as_str().to_owned())
            .find(|object| {
                let answer = self.call_within(
                    until,
                    object,
                    PROPERTIES_INTERFACE,
                    "GetAll",
                    &(ACTIVE_INTERFACE,),
                );
                let Some(answer) = answer else {
                    return false;
                };
                let body = answer.body();
                let Ok(properties) = body.deserialize::<HashMap<&str, Value<'_>>>() else {
                    return false;
                };
                let same = matches!(
                    properties.get("Connection"),
                    Some(Value::ObjectPath(connection)) if connection.as_str() == path
                );
                // An earlier activation of the same connection may still be
                // on its way out.
                let ending = matches!(
                    properties.get("State"),
                    Some(Value::U32(DEACTIVATING | DEACTIVATED))
                );
                same && !ending
            })
    }

    /// One call to NetworkManager that gives up at `until`; the connection's
    /// own timeout is far longer.
    fn call_within<B>(
        &self,
        until: Instant,
        path: &str,
        interface: &str,
        member: &str,
        body: &B,
    ) -> Option<Message>
    where
        B: zbus::export::serde::ser::Serialize + zbus::zvariant::DynamicType,
    {
        let owner = self.owner.as_deref()?;
        let call =
            self.connection
                .inner()
                .call_method(Some(owner), path, Some(interface), member, body);
        async_io::block_on(futures_lite::future::or(async { call.await.ok() }, async {
            async_io::Timer::at(until).await;
            None
        }))
    }

    /// An activation changed state. Only NetworkManager's word counts.
    fn state_changed(&mut self, message: &Message) {
        if !self.sent_by_owner(message) {
            return;
        }
        let header = message.header();
        let Some(object) = header.path() else { return };
        let Ok((state, _reason)) = message.body().deserialize::<(u32, u32)>() else {
            return;
        };
        if !matches!(state, ACTIVATED | DEACTIVATED) {
            return;
        }
        let now = Instant::now();
        self.watches.retain(|watch| watch.until > now);
        let at = self
            .watches
            .iter()
            .position(|watch| watch.object == object.as_str());
        if let Some(at) = at {
            let watch = self.watches.remove(at);
            self.publisher
                .send(NmAgentEvent::Settled { path: watch.path });
        }
    }

    fn done(&self, call: &Message) {
        if self.connection.reply(&call.header(), &()).is_err() {
            tracing::debug!("nm-agent: a reply could not be sent");
        }
    }

    /// Sends the error `name`, which says it all: NetworkManager logs the
    /// text, so it is the same for every one.
    fn error(&self, call: &Message, name: &str) {
        let text = ("The secret agent has no answer",);
        if self
            .connection
            .reply_error(&call.header(), name, &text)
            .is_err()
        {
            tracing::debug!("nm-agent: a reply could not be sent");
        }
    }

    /// The thread ends: NetworkManager is told, and every held call gets an
    /// error, `UserCanceled` when the loop had it and `NoSecrets` when only
    /// its dialog did. Dropping the calls stops their dialogs.
    fn finish(&mut self) {
        if std::mem::take(&mut self.registered) {
            let until = Instant::now() + UNREGISTER_BOUND;
            let _ = self.call_within(until, MANAGER_PATH, MANAGER_INTERFACE, "Unregister", &());
        }
        for (id, held) in std::mem::take(&mut self.live) {
            let shown = held.pending.is_none();
            let error = error_name(Ending::Unshown)
                .filter(|_| shown)
                .unwrap_or(Refusal::NoSecrets.error_name());
            self.error(&held.ticket, error);
            self.ended(id, &held);
        }
    }
}

/// A copy of `call`'s header that a reply can be made from later, without the
/// body.
fn ticket(call: &Message) -> zbus::Result<Message> {
    let header = call.header();
    let mut builder =
        Message::method_call(AGENT_PATH, "GetSecrets")?.serial(header.primary().serial_num());
    if let Some(sender) = header.sender() {
        builder = builder.sender(sender.to_owned())?;
    }
    builder.build(&())
}

/// The settings [`nm_secrets::parse`] reads; no value of another is copied.
const READ: [&str; 5] = [
    "connection",
    "802-11-wireless",
    "802-11-wireless-security",
    "802-1x",
    "vpn",
];

fn bounded(text: &str) -> Result<String, Refusal> {
    if text.len() > MAX_VALUE_BYTES {
        return Err(Refusal::InvalidConnection);
    }
    Ok(text.to_owned())
}

fn owned_hints(hints: &[&str]) -> Result<Vec<String>, Refusal> {
    if hints.len() > MAX_HINTS || hints.iter().any(|hint| hint.len() > MAX_HINT_BYTES) {
        return Err(Refusal::InvalidConnection);
    }
    Ok(hints.iter().map(|hint| (*hint).to_owned()).collect())
}

/// `connection` for the pure model, its bounds checked before anything is
/// copied. NetworkManager sends stored secrets along: a key that may hold one
/// is left out with its value unread.
pub(super) fn settings(connection: &Connections<'_>) -> Result<Settings, Refusal> {
    if connection.len() > MAX_SETTINGS || connection.values().any(|keys| keys.len() > MAX_KEYS) {
        return Err(Refusal::InvalidConnection);
    }
    connection
        .iter()
        .map(|(setting, keys)| {
            let read = READ.contains(setting);
            let keys = keys
                .iter()
                .filter(|(key, _)| !is_secret_key(setting, key))
                .map(|(key, value)| Ok((bounded(key)?, converted(setting, key, value, read)?)))
                .collect::<Result<_, Refusal>>()?;
            Ok((bounded(setting)?, keys))
        })
        .collect()
}

fn converted(
    setting: &str,
    key: &str,
    value: &Value<'_>,
    read: bool,
) -> Result<nm_secrets::Value, Refusal> {
    use nm_secrets::Value as Plain;

    Ok(match value {
        Value::Str(text) if read => Plain::Str(bounded(text)?),
        Value::Str(text) if text.len() > MAX_VALUE_BYTES => {
            return Err(Refusal::InvalidConnection);
        }
        Value::U32(number) => Plain::U32(*number),
        // The one byte array read; a certificate's may be long.
        Value::Array(bytes) if key == "ssid" && *bytes.element_signature() == "y" => {
            if bytes.len() > MAX_VALUE_BYTES {
                return Err(Refusal::InvalidConnection);
            }
            Plain::Bytes(
                bytes
                    .inner()
                    .iter()
                    .filter_map(|byte| match byte {
                        Value::U8(byte) => Some(*byte),
                        _ => None,
                    })
                    .collect(),
            )
        }
        Value::Array(list) if read && *list.element_signature() == "s" => {
            if list.len() > MAX_KEYS {
                return Err(Refusal::InvalidConnection);
            }
            let mut texts = Vec::with_capacity(list.len());
            for text in list.inner() {
                if let Value::Str(text) = text {
                    texts.push(bounded(text)?);
                }
            }
            Plain::StrList(texts)
        }
        Value::Dict(map) if read && *map.signature() == "a{ss}" => {
            let mut pairs = Vec::new();
            for (at, (name, text)) in map.iter().enumerate() {
                if at == MAX_KEYS {
                    return Err(Refusal::InvalidConnection);
                }
                if let (Value::Str(name), Value::Str(text)) = (name, text) {
                    if !is_secret_key(setting, name) {
                        pairs.push((bounded(name)?, bounded(text)?));
                    }
                }
            }
            Plain::StrMap(pairs)
        }
        _ => Plain::Other,
    })
}
