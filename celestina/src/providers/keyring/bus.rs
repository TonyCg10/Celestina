//! The prompter's bus thread (`keyring-bus`) and its reader
//! (`keyring-read`).
//!
//! As in the polkit agent (`providers::polkit::agent`), there is exactly one
//! reader of the connection: a blocking `MessageIterator`, created straight
//! after the connection and before any call, read by a thread of its own from
//! the start (a full iterator queue would stop zbus's socket reader while
//! the bus thread waits in a call). It keeps only:
//!
//! 1. the bus driver's `NameOwnerChanged` broadcasts
//!    ([`crate::bus_signal::name_owner_change`]) about [`KEYRING_NAME`] or a
//!    name that holds a prompt session;
//! 2. the driver's `NameAcquired` and `NameLost` addressed to this
//!    connection;
//! 3. the answers to this thread's own `PromptReady` and `PromptDone`, by
//!    their reply serial;
//! 4. method calls on [`PROMPTER_PATH`] and [`PROMPTER_INTERFACE`] with one
//!    of the three prompter members.
//!
//! Everything else is dropped unread. For a kept call the header decides
//! first: a sender that is not the cached owner of [`KEYRING_NAME`] is
//! answered `AccessDenied` before the body is read. Only then is the body
//! deserialised and handed to the pure [`Prompter`].

use std::collections::{HashMap, HashSet};
use std::num::NonZeroU32;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use celestina_shell::keyring::exchange;
use celestina_shell::keyring::prompter::{
    Answer, CallReply, Callback, Incoming, Outgoing, Prompter, Prop, SessionId, Step,
};
use celestina_shell::keyring::{
    BEGIN, CALLBACK_INTERFACE, DONE, ERROR_ACCESS_DENIED, ERROR_FAILED, ERROR_INVALID_ARGS,
    KEYRING_NAME, PERFORM, PROMPTER_INTERFACE, PROMPTER_NAME, PROMPTER_PATH, READY, STOP,
};
use celestina_ui::MAX_SECRET_BYTES;
use zbus::blocking::{fdo::DBusProxy, Connection, MessageIterator};
use zbus::message::{Flags, Message, Type};
use zbus::names::BusName;
use zbus::zvariant::{ObjectPath, Value};
use zbus::MatchRule;
use zeroize::{Zeroize as _, Zeroizing};

use super::{
    reason, Command, Config, KeyringBus, KeyringEvent, Publish, Reply, Shared, Status,
    CALL_TIMEOUT, CONNECT_TIMEOUT, POLL, READ_AHEAD,
};
use crate::bus_signal::{self, BUS_DRIVER};

/// The driver's reply to `RequestName`: the caller owns the name.
const PRIMARY_OWNER: u32 = 1;
/// The driver's reply to `RequestName`: the caller waits in the queue.
const IN_QUEUE: u32 = 2;
/// The driver's reply to `RequestName`: the caller already owned the name.
const ALREADY_OWNER: u32 = 4;
/// The driver's signal to this connection that it got a name.
const NAME_ACQUIRED: &str = "NameAcquired";
/// The driver's signal to this connection that it lost a name.
const NAME_LOST: &str = "NameLost";
/// The bus driver's object.
const DRIVER_PATH: &str = "/org/freedesktop/DBus";

/// The body of `PerformPrompt(o callback, s type, a{sv} properties, s
/// exchange)`, borrowed from the message.
type PerformBody<'a> = (
    ObjectPath<'a>,
    &'a str,
    HashMap<&'a str, Value<'a>>,
    &'a str,
);

/// What the reading thread hands the bus thread.
pub(super) enum Input {
    /// A message worth acting on.
    Message(Message),
    /// An answer waits in the command queue.
    Wake,
    /// The stream ended: the connection is closed.
    Ended,
}

/// What the reading thread needs to know to filter, kept by the bus thread.
#[derive(Default)]
struct Filter {
    /// This connection's unique name: the destination of the driver's
    /// `NameAcquired` and `NameLost`.
    unique: Option<String>,
    /// The serials of this thread's calls still waiting for an answer.
    pending: HashSet<NonZeroU32>,
    /// The names with a prompt session, whose departure matters.
    senders: Vec<String>,
}

type SharedFilter = Arc<Mutex<Filter>>;

fn lock(filter: &Mutex<Filter>) -> MutexGuard<'_, Filter> {
    // Plain bookkeeping: a panic elsewhere leaves it usable.
    match filter.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// The bus thread's body.
pub(super) fn run(config: Config) {
    let Config {
        bus,
        publish,
        answers,
        shared,
        shutdown,
        #[cfg(test)]
        seams,
    } = config;
    let _span = tracing::info_span!("keyring_bus", bus = %bus.label()).entered();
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
    // Before anything is asked of the bus: answers and signals are queued
    // only for an iterator that exists.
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
    let filter: SharedFilter = Arc::new(Mutex::new(Filter {
        unique: connection.unique_name().map(|u| u.as_str().to_owned()),
        ..Filter::default()
    }));
    let mut guard = BusGuard {
        shared: &shared,
        connection: connection.clone(),
        reader: None,
    };
    let (queue, inbox) = mpsc::sync_channel(READ_AHEAD);
    let reading = {
        let filter = Arc::clone(&filter);
        let queue = queue.clone();
        thread::Builder::new()
            .name("keyring-read".to_owned())
            .spawn(move || read(messages, &filter, &queue))
    };
    match reading {
        Ok(reader) => guard.reader = Some(reader),
        Err(err) => {
            let why = format!("cannot start the reading thread: {err}");
            publisher.status(Status::Unavailable(reason(&why)));
            return;
        }
    }
    let prompter = Prompter::new(Box::new(exchange::generate), Box::new(exchange::random_iv));
    let mut worker = BusThread {
        connection,
        prompter,
        publisher,
        filter,
        owner: None,
        watched: None,
        pending: HashMap::new(),
        #[cfg(test)]
        seams,
    };
    *shared.wake() = Some(queue);
    if let Err(why) = worker.setup() {
        worker.publisher.status(Status::Unavailable(reason(&why)));
        worker.finish();
        return;
    }
    let ending = loop {
        if shutdown.load(Ordering::Acquire) || shared.stopping.load(Ordering::Acquire) {
            break Ending::Stopped;
        }
        let wait = worker.next_wait(Instant::now());
        let input = inbox.recv_timeout(wait);
        match input {
            Ok(Input::Message(message)) => {
                if !worker.handle(&message) {
                    break Ending::Lost;
                }
            }
            Ok(Input::Wake) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Input::Ended) | Err(RecvTimeoutError::Disconnected) => break Ending::Closed,
        }
        while let Ok(Command::Answer(session, reply)) = answers.try_recv() {
            worker.answer(session, reply);
        }
        worker.expire(Instant::now());
    };
    worker.finish();
    match ending {
        Ending::Lost => worker.publisher.status(Status::Lost),
        Ending::Closed if !shared.stopping.load(Ordering::Acquire) => worker.publisher.status(
            Status::Unavailable(reason("the prompter's bus connection ended")),
        ),
        Ending::Closed | Ending::Stopped => {}
    }
}

/// How the bus thread's loop ended.
enum Ending {
    /// The stop was asked for.
    Stopped,
    /// The driver took the prompter's name away.
    Lost,
    /// The connection closed.
    Closed,
}

/// Closes the connection and joins the reading thread when the bus thread
/// ends, by any path, a panic included: the name and every session go back
/// to the bus with the connection.
struct BusGuard<'a> {
    shared: &'a Shared,
    connection: Connection,
    reader: Option<JoinHandle<()>>,
}

impl Drop for BusGuard<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            tracing::error!("keyring: the bus thread failed; its connection is closed");
        }
        drop(self.shared.connection().take());
        drop(self.shared.wake().take());
        let _ = self.connection.clone().close();
        if let Some(reader) = self.reader.take() {
            if reader.join().is_err() {
                tracing::error!("keyring: the reading thread failed");
            }
        }
    }
}

/// Publishes events, and a status only when it changed.
struct Publisher {
    publish: Publish,
    status: Option<Status>,
}

impl Publisher {
    fn status(&mut self, status: Status) {
        if self.status.as_ref() == Some(&status) {
            return;
        }
        self.status = Some(status.clone());
        self.send(KeyringEvent::Status(status));
    }

    fn send(&self, event: KeyringEvent) {
        if !(self.publish)(event) {
            tracing::debug!("keyring: nobody listens to the prompter's events");
        }
    }
}

/// Whether the bus thread has any use for `message`, decided on its header
/// (and, for the driver's signals, on the sender before the body).
fn worth_reading(message: &Message, filter: &Mutex<Filter>) -> bool {
    let header = message.header();
    match header.message_type() {
        Type::MethodCall => {
            header.path().is_some_and(|p| p.as_str() == PROMPTER_PATH)
                && header
                    .interface()
                    .is_some_and(|i| i.as_str() == PROMPTER_INTERFACE)
                && matches!(
                    header.member().map(|m| m.as_str()),
                    Some(BEGIN | PERFORM | STOP)
                )
        }
        Type::Signal => {
            if let Some(change) = bus_signal::name_owner_change(message) {
                return change.name == KEYRING_NAME || lock(filter).senders.contains(&change.name);
            }
            let unique = lock(filter).unique.clone();
            name_signal(message, unique.as_deref()).is_some()
        }
        Type::MethodReturn | Type::Error => header
            .reply_serial()
            .is_some_and(|serial| lock(filter).pending.contains(&serial)),
    }
}

/// Which of the driver's two name signals `message` is, when the driver
/// sent it to `unique` about [`PROMPTER_NAME`].
fn name_signal(message: &Message, unique: Option<&str>) -> Option<&'static str> {
    let header = message.header();
    let from_driver = header.sender().is_some_and(|s| s.as_str() == BUS_DRIVER)
        && header.interface().is_some_and(|i| i.as_str() == BUS_DRIVER);
    let to_us = matches!(
        (header.destination(), unique),
        (Some(destination), Some(unique)) if destination.as_str() == unique
    );
    if !from_driver || !to_us {
        return None;
    }
    let member = match header.member().map(|m| m.as_str()) {
        Some(NAME_ACQUIRED) => NAME_ACQUIRED,
        Some(NAME_LOST) => NAME_LOST,
        _ => return None,
    };
    let body = message.body();
    let (name,): (&str,) = body.deserialize().ok()?;
    (name == PROMPTER_NAME).then_some(member)
}

/// The reading thread's body: the one reader of the stream, in arrival
/// order, until the connection closes.
fn read(messages: MessageIterator, filter: &Mutex<Filter>, queue: &SyncSender<Input>) {
    for message in messages {
        match message {
            Ok(message) => {
                if worth_reading(&message, filter) && queue.send(Input::Message(message)).is_err() {
                    // The bus thread is gone.
                    return;
                }
            }
            // A closed connection ends the stream with an error.
            Err(err) => {
                tracing::debug!(error = %err, "keyring: the message stream ended");
                break;
            }
        }
    }
    let _ = queue.send(Input::Ended);
}

/// Connects to `bus` on a helper thread, waiting at most
/// [`CONNECT_TIMEOUT`]: the handshake has no timeout of its own.
fn connect(bus: &KeyringBus) -> Result<Connection, String> {
    let builder = bus
        .builder()
        .map_err(|err| format!("cannot reach the session bus: {err}"))?;
    let (done, result) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("keyring-connect".to_owned())
        .spawn(move || {
            let _ = done.send(builder.method_timeout(CALL_TIMEOUT).build());
        })
        .map_err(|err| format!("cannot start the connection helper: {err}"))?;
    match result.recv_timeout(CONNECT_TIMEOUT) {
        Ok(Ok(connection)) => Ok(connection),
        Ok(Err(err)) => Err(format!("cannot reach the session bus: {err}")),
        Err(_) => Err(format!(
            "the session bus did not answer within {} ms",
            CONNECT_TIMEOUT.as_millis()
        )),
    }
}

/// The driver's `NameOwnerChanged` broadcasts about `name`.
fn owner_rule(name: &str) -> zbus::Result<MatchRule<'_>> {
    Ok(MatchRule::builder()
        .msg_type(Type::Signal)
        .sender(BUS_DRIVER)?
        .interface(BUS_DRIVER)?
        .member("NameOwnerChanged")?
        .arg(0, name)?
        .build())
}

/// A call made on a daemon's callback object, waiting for its answer.
struct Pending {
    callback: Callback,
    /// A `PromptReady`, whose failure ends the session.
    ready: bool,
    deadline: Instant,
}

/// The bus thread's own state.
struct BusThread {
    connection: Connection,
    prompter: Prompter,
    publisher: Publisher,
    filter: SharedFilter,
    /// The unique name holding [`KEYRING_NAME`], as the driver last said.
    owner: Option<String>,
    /// The unique name whose `NameOwnerChanged` match is installed.
    watched: Option<String>,
    pending: HashMap<NonZeroU32, Pending>,
    #[cfg(test)]
    seams: super::tests::Seams,
}

impl BusThread {
    /// The match, then the daemon's owner, then the name.
    fn setup(&mut self) -> Result<(), String> {
        let dbus =
            DBusProxy::new(&self.connection).map_err(|err| format!("cannot ask the bus: {err}"))?;
        let rule = owner_rule(KEYRING_NAME).map_err(|err| format!("bad match: {err}"))?;
        // Before the owner is asked for, so a restart in between is seen.
        dbus.add_match_rule(rule)
            .map_err(|err| format!("cannot follow the keyring daemon's name: {err}"))?;
        let name = BusName::from_static_str(KEYRING_NAME).map_err(|err| format!("{err}"))?;
        let owner = match dbus.get_name_owner(name) {
            Ok(unique) => Some(unique.as_str().to_owned()),
            Err(zbus::fdo::Error::NameHasNoOwner(_)) => None,
            Err(err) => return Err(format!("cannot ask who holds the daemon's name: {err}")),
        };
        self.owner_changed(owner);
        // No flags: queued behind a running prompter, never replaceable.
        let answer = self
            .connection
            .call_method(
                Some(BUS_DRIVER),
                DRIVER_PATH,
                Some(BUS_DRIVER),
                "RequestName",
                &(PROMPTER_NAME, 0u32),
            )
            .map_err(|err| format!("cannot ask for the prompter's name: {err}"))?;
        let body = answer.body();
        let (reply,): (u32,) = body
            .deserialize()
            .map_err(|err| format!("a bad answer to RequestName: {err}"))?;
        match reply {
            PRIMARY_OWNER | ALREADY_OWNER => self.publisher.status(Status::Owned),
            IN_QUEUE => self.publisher.status(Status::Queued),
            other => return Err(format!("the bus refused the prompter's name ({other})")),
        }
        Ok(())
    }

    /// Acts on one message; `false` when the name was lost and the thread
    /// must end.
    fn handle(&mut self, message: &Message) -> bool {
        let header = message.header();
        match header.message_type() {
            Type::MethodCall => self.call(message),
            Type::Signal => {
                if let Some(change) = bus_signal::name_owner_change(message) {
                    let new = (!change.new_owner.is_empty()).then_some(change.new_owner);
                    if change.name == KEYRING_NAME {
                        self.owner_changed(new);
                    } else if new.is_none() {
                        let step = self.prompter.vanished(&change.name);
                        self.apply(step);
                    }
                    return true;
                }
                let unique = lock(&self.filter).unique.clone();
                match name_signal(message, unique.as_deref()) {
                    Some(NAME_ACQUIRED) => self.publisher.status(Status::Owned),
                    Some(_) => return false,
                    None => {}
                }
            }
            Type::MethodReturn | Type::Error => {
                let Some(serial) = header.reply_serial() else {
                    return true;
                };
                // Only the callback's own connection answers it: a reply by
                // serial from anyone else is dropped and the call still waits.
                let from_callee = self.pending.get(&serial).is_some_and(|pending| {
                    header
                        .sender()
                        .is_some_and(|sender| sender.as_str() == pending.callback.sender)
                });
                if !from_callee {
                    return true;
                }
                lock(&self.filter).pending.remove(&serial);
                if let Some(pending) = self.pending.remove(&serial) {
                    if header.message_type() == Type::Error && pending.ready {
                        tracing::info!(
                            "keyring: the daemon refused a PromptReady; its prompt ends"
                        );
                        let step = self.prompter.ready_failed(&pending.callback);
                        self.apply(step);
                    }
                }
            }
        }
        true
    }

    /// The daemon's name changed hands, as the driver broadcast it.
    fn owner_changed(&mut self, new: Option<String>) {
        if new == self.owner {
            return;
        }
        self.owner.clone_from(&new);
        self.watch(new.as_deref());
        let step = self.prompter.set_owner(new.as_deref());
        self.apply(step);
    }

    /// Follows the departure of `unique`, the daemon's connection, in place
    /// of the previous one. A failure is logged only: the daemon's name
    /// going is seen through [`KEYRING_NAME`]'s own match as well.
    fn watch(&mut self, unique: Option<&str>) {
        let Ok(dbus) = DBusProxy::new(&self.connection) else {
            return;
        };
        if let Some(old) = self.watched.take() {
            if let Ok(rule) = owner_rule(&old) {
                let _ = dbus.remove_match_rule(rule);
            }
        }
        if let Some(unique) = unique {
            let added = owner_rule(unique)
                .map_err(|err| err.to_string())
                .and_then(|rule| dbus.add_match_rule(rule).map_err(|err| err.to_string()));
            match added {
                Ok(()) => self.watched = Some(unique.to_owned()),
                Err(err) => {
                    tracing::debug!(error = %err, "keyring: cannot follow the daemon's connection");
                }
            }
        }
    }

    /// One call to the prompter: refused on its header unless it comes from
    /// the daemon, then read and handed to the [`Prompter`].
    fn call(&mut self, message: &Message) {
        let header = message.header();
        let from_owner = match (header.sender(), &self.owner) {
            (Some(sender), Some(owner)) => sender.as_str() == owner,
            _ => false,
        };
        let Some(sender) = header.sender().filter(|_| from_owner) else {
            // The header alone decided: the body is never read.
            tracing::warn!(
                "keyring: a prompter call from a peer that is not the daemon is refused"
            );
            self.reply(message, CallReply::AccessDenied);
            return;
        };
        let sender = sender.as_str().to_owned();
        let body = message.body();
        let step = match header.member().map(|m| m.as_str()) {
            Some(BEGIN) => match body.deserialize::<(ObjectPath<'_>,)>() {
                Ok((path,)) => self.prompter.call(
                    &sender,
                    Incoming::Begin {
                        path: path.as_str(),
                    },
                ),
                Err(_) => bad_body(),
            },
            Some(STOP) => match body.deserialize::<(ObjectPath<'_>,)>() {
                Ok((path,)) => self.prompter.call(
                    &sender,
                    Incoming::Stop {
                        path: path.as_str(),
                    },
                ),
                Err(_) => bad_body(),
            },
            Some(PERFORM) => match body.deserialize::<PerformBody<'_>>() {
                Ok((path, kind, properties, exchange)) => {
                    #[cfg(test)]
                    self.seams.performed(&properties);
                    let properties = properties
                        .iter()
                        .filter_map(|(name, value)| Some((*name, prop(value)?)))
                        .collect();
                    self.prompter.call(
                        &sender,
                        Incoming::Perform {
                            path: path.as_str(),
                            kind,
                            properties,
                            exchange,
                        },
                    )
                }
                Err(_) => bad_body(),
            },
            // Kept by the reader only for the three members.
            _ => return,
        };
        self.reply(message, step.reply);
        self.apply(step);
    }

    /// Sends `reply` to `call`. A failure is logged by kind only.
    fn reply(&self, call: &Message, reply: CallReply) {
        let header = call.header();
        let sent = match reply {
            CallReply::Ok => self.connection.reply(&header, &()),
            CallReply::AccessDenied => self.connection.reply_error(
                &header,
                ERROR_ACCESS_DENIED,
                &("only the keyring daemon may use the prompter",),
            ),
            CallReply::Failed(text) => self.connection.reply_error(&header, ERROR_FAILED, &(text,)),
            CallReply::InvalidArgs(text) => {
                self.connection
                    .reply_error(&header, ERROR_INVALID_ARGS, &(text,))
            }
        };
        if let Err(err) = sent {
            tracing::debug!(error = %err, "keyring: a reply could not be sent");
        }
    }

    /// The card's answer. A password is written once into a buffer that is
    /// wiped as soon as the prompter has sealed it.
    fn answer(&mut self, session: SessionId, reply: Reply) {
        let step = match reply {
            Reply::Password { secret, choice } => {
                let mut buffer = Zeroizing::new(Vec::with_capacity(MAX_SECRET_BYTES));
                let step = match secret.write_to(&mut *buffer) {
                    Ok(()) => self.prompter.answer(
                        session,
                        Answer::Password {
                            secret: &buffer,
                            choice,
                        },
                    ),
                    Err(_) => self.prompter.answer(session, Answer::Cancel),
                };
                buffer.as_mut_slice().zeroize();
                #[cfg(test)]
                self.seams.wiped(&buffer);
                drop(buffer);
                drop(secret);
                step
            }
            Reply::Confirm { choice } => self.prompter.answer(session, Answer::Confirm { choice }),
            Reply::Cancel => self.prompter.answer(session, Answer::Cancel),
            Reply::Dismiss => self.prompter.answer(session, Answer::Dismiss),
        };
        self.apply(step);
    }

    /// Carries out a step's calls and events; a call that cannot be sent
    /// ends its session as a failed one would, which may make more steps.
    fn apply(&mut self, step: Step) {
        let mut steps = vec![step];
        while let Some(step) = steps.pop() {
            for outgoing in step.outgoing {
                if let Some(failed) = self.send(outgoing) {
                    steps.push(self.prompter.ready_failed(&failed));
                }
            }
            for event in step.events {
                self.publisher.send(KeyringEvent::Prompt(event));
            }
        }
        lock(&self.filter).senders = self.prompter.senders();
    }

    /// Sends one call on a daemon's callback object, not waiting for its
    /// answer. Returns the callback of a `PromptReady` that could not be
    /// sent.
    fn send(&mut self, outgoing: Outgoing) -> Option<Callback> {
        let (callback, ready, built) = match outgoing {
            Outgoing::Ready {
                callback,
                reply,
                properties,
                exchange,
            } => {
                let properties: HashMap<&str, Value<'_>> = properties
                    .iter()
                    .map(|(name, value)| (*name, value_of(value)))
                    .collect();
                let built = call_on(&callback, READY)
                    .and_then(|b| b.build(&(reply.as_str(), properties, exchange.as_str())));
                (callback, true, built)
            }
            Outgoing::Done { callback } => {
                let built = call_on(&callback, DONE).and_then(|b| b.build(&()));
                (callback, false, built)
            }
        };
        let message = match built {
            Ok(message) => message,
            Err(err) => {
                tracing::warn!(error = %err, "keyring: a callback call could not be built");
                return ready.then_some(callback);
            }
        };
        let serial = message.primary_header().serial_num();
        // Before sending: the answer may come before `send` returns.
        lock(&self.filter).pending.insert(serial);
        if let Err(err) = self.connection.send(&message) {
            lock(&self.filter).pending.remove(&serial);
            tracing::warn!(error = %err, "keyring: a callback call could not be sent");
            return ready.then_some(callback);
        }
        self.pending.insert(
            serial,
            Pending {
                callback,
                ready,
                deadline: Instant::now() + CALL_TIMEOUT,
            },
        );
        None
    }

    /// Ends the sessions whose `PromptReady` went unanswered for
    /// [`CALL_TIMEOUT`]; a late `PromptDone` is forgotten.
    fn expire(&mut self, now: Instant) {
        let late: Vec<NonZeroU32> = self
            .pending
            .iter()
            .filter(|(_, pending)| pending.deadline <= now)
            .map(|(serial, _)| *serial)
            .collect();
        for serial in late {
            lock(&self.filter).pending.remove(&serial);
            if let Some(pending) = self.pending.remove(&serial) {
                if pending.ready {
                    tracing::info!(
                        "keyring: the daemon did not answer a PromptReady; its prompt ends"
                    );
                    let step = self.prompter.ready_failed(&pending.callback);
                    self.apply(step);
                }
            }
        }
    }

    /// How long the loop may wait for the next input.
    fn next_wait(&self, now: Instant) -> std::time::Duration {
        self.pending
            .values()
            .map(|pending| pending.deadline.saturating_duration_since(now))
            .min()
            .map_or(POLL, |soonest| soonest.min(POLL))
    }

    /// The thread ends: every session is dropped without a call (the
    /// connection goes with it), and a card still up is taken down.
    fn finish(&mut self) {
        self.owner = None;
        // Only `Hide`s: dropping a session sends nothing.
        let step = self.prompter.set_owner(None);
        for event in step.events {
            self.publisher.send(KeyringEvent::Prompt(event));
        }
    }
}

/// The answer to a call whose body does not have the member's signature.
fn bad_body() -> Step {
    Step {
        reply: CallReply::InvalidArgs("Invalid arguments"),
        outgoing: Vec::new(),
        events: Vec::new(),
    }
}

/// A method call on `callback`'s object, without bus activation.
fn call_on<'a>(
    callback: &'a Callback,
    member: &'a str,
) -> zbus::Result<zbus::message::Builder<'a>> {
    Message::method_call(callback.path.as_str(), member)?
        .destination(callback.sender.as_str())?
        .interface(CALLBACK_INTERFACE)?
        .with_flags(Flags::NoAutoStart)
}

/// A property the prompter reads: `s`, `b` and `i` only.
fn prop(value: &Value<'_>) -> Option<Prop> {
    match value {
        Value::Str(text) => Some(Prop::Str(text.as_str().to_owned())),
        Value::Bool(flag) => Some(Prop::Bool(*flag)),
        Value::I32(number) => Some(Prop::Int(*number)),
        _ => None,
    }
}

/// A property sent back in `PromptReady`, wrapped in a second variant as gcr
/// sends it (`prompt_build_properties` in `gcr/gcr-system-prompter.c` adds
/// `g_variant_new_variant` under `{sv}`): the daemon's side unwraps twice
/// (`update_properties_from_iter` in `gcr/gcr-system-prompt.c`), and reads
/// a value sent once wrapped as absent, so a typed new password would count
/// as empty.
fn value_of(prop: &Prop) -> Value<'_> {
    let inner = match prop {
        Prop::Str(text) => Value::from(text.as_str()),
        Prop::Bool(flag) => Value::from(*flag),
        Prop::Int(number) => Value::from(*number),
    };
    Value::Value(Box::new(inner))
}
