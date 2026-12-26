//! The access backend's bus thread (`access-bus`) and its reader
//! (`access-read`).
//!
//! As in the keyring prompter (`providers::keyring::bus`), there is exactly
//! one reader of the connection: a blocking `MessageIterator`, created
//! straight after the connection and before any call, read by a thread of its
//! own from the start. It keeps only:
//!
//! 1. the bus driver's `NameOwnerChanged` broadcasts
//!    ([`crate::bus_signal::name_owner_change`]) about [`PORTAL_NAME`];
//! 2. the driver's `NameAcquired` and `NameLost` addressed to this
//!    connection;
//! 3. every method call: a caller waits for its reply, so none is left
//!    unanswered.
//!
//! Everything else is dropped unread (this thread's own calls read their
//! answers in `call_method`). For a call the header decides first: a sender
//! that is not the cached owner of [`PORTAL_NAME`] is answered
//! `AccessDenied` before the body is read. Only `AccessDialog` on [`PATH`]
//! and [`INTERFACE`] and `Close` under [`HANDLE_PREFIX`] on
//! [`REQUEST_INTERFACE`] are read; `Peer.Ping` returns `()` and any other
//! call gets `UnknownMethod`, from its header alone.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::thread::{self, JoinHandle};

use celestina_shell::access::{
    self, AppId, Locale, RawChoice, Refusal, Reply, Request, SystemFiles, MAX_CHOICES, MAX_OPTIONS,
};
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::{Message, Type};
use zbus::zvariant::{ObjectPath, Value};
use zbus::MatchRule;

use super::{
    reason, AccessBus, AccessEvent, Command, Config, Publish, RequestId, Shared, Status, BUS_NAME,
    CALL_TIMEOUT, CONNECT_TIMEOUT, ERROR_ACCESS_DENIED, ERROR_FAILED, ERROR_INVALID_ARGS,
    HANDLE_PREFIX, INTERFACE, MAX_LIVE, PATH, POLL, PORTAL_NAME, READ_AHEAD, REQUEST_INTERFACE,
};
use crate::bus_signal::{self, BUS_DRIVER};

/// The driver's reply to `RequestName`: the caller owns the name.
const PRIMARY_OWNER: u32 = 1;
/// The driver's reply to `RequestName`: the caller waits in the queue.
const IN_QUEUE: u32 = 2;
/// The driver's reply to `RequestName`: the caller already owned the name.
const ALREADY_OWNER: u32 = 4;
const NAME_ACQUIRED: &str = "NameAcquired";
const NAME_LOST: &str = "NameLost";
const NAME_HAS_NO_OWNER: &str = "org.freedesktop.DBus.Error.NameHasNoOwner";
const DRIVER_PATH: &str = "/org/freedesktop/DBus";
const ACCESS_DIALOG: &str = "AccessDialog";
const CLOSE: &str = "Close";
const PING: &str = "Ping";
const PEER_INTERFACE: &str = "org.freedesktop.DBus.Peer";
const ERROR_UNKNOWN_METHOD: &str = "org.freedesktop.DBus.Error.UnknownMethod";
/// `AccessDialog(o handle, s app_id, s parent_window, s title, s subtitle,
/// s body, a{sv} options)`.
const DIALOG_SIGNATURE: &str = "osssssa{sv}";
const CHOICE_SIGNATURE: &str = "(ssa(ss)s)";

/// The body of `AccessDialog`, borrowed from the message.
type DialogBody<'a> = (
    ObjectPath<'a>,
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    &'a str,
    HashMap<&'a str, Value<'a>>,
);

/// What the reading thread hands the bus thread.
pub(super) enum Input {
    /// A message worth acting on.
    Message(Message),
    /// An answer or the stop waits.
    Wake,
    /// The stream ended: the connection is closed.
    Ended,
}

/// The bus thread's body.
pub(super) fn run(config: Config) {
    let Config {
        bus,
        publish,
        answers,
        shared,
        shutdown,
    } = config;
    let _span = tracing::info_span!("access_bus", bus = %bus.label()).entered();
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
    let unique = connection.unique_name().map(|u| u.as_str().to_owned());
    let mut guard = BusGuard {
        shared: &shared,
        connection: connection.clone(),
        reader: None,
    };
    let (queue, inbox) = mpsc::sync_channel(READ_AHEAD);
    let reading = {
        let queue = queue.clone();
        let unique = unique.clone();
        thread::Builder::new()
            .name("access-read".to_owned())
            .spawn(move || read(messages, unique.as_deref(), &queue))
    };
    match reading {
        Ok(reader) => guard.reader = Some(reader),
        Err(err) => {
            let why = format!("cannot start the reading thread: {err}");
            publisher.status(Status::Unavailable(reason(&why)));
            return;
        }
    }
    *shared.wake() = Some(queue);
    let mut worker = BusThread {
        connection,
        publisher,
        unique,
        owner: None,
        live: HashMap::new(),
        next_id: 1,
        locale: Locale::from_env().unwrap_or_else(|| Locale {
            lang: "C".to_owned(),
            country: None,
            modifier: None,
        }),
    };
    if let Err(why) = worker.setup() {
        worker.publisher.status(Status::Unavailable(reason(&why)));
        worker.finish();
        return;
    }
    let ending = loop {
        if shutdown.load(Ordering::Acquire) || shared.stopping.load(Ordering::Acquire) {
            break Ending::Stopped;
        }
        match inbox.recv_timeout(POLL) {
            Ok(Input::Message(message)) => {
                if !worker.handle(&message) {
                    break Ending::Lost;
                }
            }
            Ok(Input::Wake) | Err(RecvTimeoutError::Timeout) => {}
            Ok(Input::Ended) | Err(RecvTimeoutError::Disconnected) => break Ending::Closed,
        }
        while let Ok(Command::Answer(id, reply)) = answers.try_recv() {
            worker.answer(id, &reply);
        }
    };
    // Answers the loop gave before the stop still reach xdp.
    while let Ok(Command::Answer(id, reply)) = answers.try_recv() {
        worker.answer(id, &reply);
    }
    worker.finish();
    match ending {
        Ending::Lost => worker.publisher.status(Status::Lost),
        Ending::Closed if !shared.stopping.load(Ordering::Acquire) => worker.publisher.status(
            Status::Unavailable(reason("the backend's bus connection ended")),
        ),
        Ending::Closed | Ending::Stopped => {}
    }
}

/// How the bus thread's loop ended.
enum Ending {
    /// The stop was asked for.
    Stopped,
    /// The driver took the backend's name away.
    Lost,
    /// The connection closed.
    Closed,
}

/// Closes the connection and joins the reading thread when the bus thread
/// ends, by any path, a panic included: the name goes back to the bus with
/// the connection.
struct BusGuard<'a> {
    shared: &'a Shared,
    connection: Connection,
    reader: Option<JoinHandle<()>>,
}

impl Drop for BusGuard<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            tracing::error!("access: the bus thread failed; its connection is closed");
        }
        drop(self.shared.wake().take());
        let _ = self.connection.clone().close();
        drop(self.shared.connection().take());
        if let Some(reader) = self.reader.take() {
            if reader.join().is_err() {
                tracing::error!("access: the reading thread failed");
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
        self.send(AccessEvent::Status(status));
    }

    fn send(&self, event: AccessEvent) {
        if !(self.publish)(event) {
            tracing::debug!("access: nobody listens to the backend's events");
        }
    }
}

/// Whether the bus thread has any use for `message`, decided on its header
/// (and, for the driver's signals, on the sender before the body).
fn worth_reading(message: &Message, unique: Option<&str>) -> bool {
    let header = message.header();
    match header.message_type() {
        Type::MethodCall => true,
        Type::Signal => {
            if let Some(change) = bus_signal::name_owner_change(message) {
                return change.name == PORTAL_NAME;
            }
            name_signal(message, unique).is_some()
        }
        // Every call of this thread waits for its own answer in
        // `call_method`, which reads it apart from this stream.
        Type::MethodReturn | Type::Error => false,
    }
}

/// Which of the driver's two name signals `message` is, when the driver
/// sent it to `unique` about [`BUS_NAME`].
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
    (name == BUS_NAME).then_some(member)
}

/// The reading thread's body: the one reader of the stream, in arrival
/// order, until the connection closes.
fn read(messages: MessageIterator, unique: Option<&str>, queue: &SyncSender<Input>) {
    for message in messages {
        match message {
            Ok(message) => {
                if worth_reading(&message, unique) && queue.send(Input::Message(message)).is_err() {
                    // The bus thread is gone.
                    return;
                }
            }
            // A closed connection ends the stream with an error.
            Err(err) => {
                tracing::debug!(error = %err, "access: the message stream ended");
                break;
            }
        }
    }
    let _ = queue.send(Input::Ended);
}

/// Connects to `bus` on a helper thread, waiting at most
/// [`CONNECT_TIMEOUT`]: the handshake has no timeout of its own.
fn connect(bus: &AccessBus) -> Result<Connection, String> {
    let builder = bus
        .builder()
        .map_err(|err| format!("cannot reach the session bus: {err}"))?;
    let (done, result) = mpsc::sync_channel(1);
    thread::Builder::new()
        .name("access-connect".to_owned())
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

/// One `AccessDialog` waiting for the card: its message, for the deferred
/// reply, and its handle, for `Close`.
struct Held {
    call: Message,
    handle: String,
}

/// The bus thread's own state.
struct BusThread {
    connection: Connection,
    publisher: Publisher,
    /// This connection's unique name.
    unique: Option<String>,
    /// The unique name holding [`PORTAL_NAME`], as the driver last said.
    owner: Option<String>,
    live: HashMap<RequestId, Held>,
    next_id: u64,
    locale: Locale,
}

impl BusThread {
    /// One call to the driver, bounded by the connection's `method_timeout`
    /// (a proxy's `call_with_flags` is not).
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

    /// The match, then the portal's owner, then the name.
    fn setup(&mut self) -> Result<(), String> {
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(BUS_DRIVER)
            .and_then(|b| b.interface(BUS_DRIVER))
            .and_then(|b| b.member("NameOwnerChanged"))
            .and_then(|b| b.arg(0, PORTAL_NAME))
            .map_err(|err| format!("bad match: {err}"))?
            .build();
        // Before the owner is asked for, so a restart in between is seen.
        self.driver("AddMatch", &(rule.to_string(),))
            .map_err(|err| format!("cannot follow the portal's name: {err}"))?;
        let owner = match self.driver("GetNameOwner", &(PORTAL_NAME,)) {
            Ok(answer) => {
                let (unique,): (String,) = answer
                    .body()
                    .deserialize()
                    .map_err(|err| format!("a bad answer to GetNameOwner: {err}"))?;
                Some(unique)
            }
            Err(zbus::Error::MethodError(name, _, _)) if name.as_str() == NAME_HAS_NO_OWNER => None,
            Err(err) => return Err(format!("cannot ask who holds the portal's name: {err}")),
        };
        self.owner_changed(owner);
        // No flags: queued behind another backend, never replaceable.
        let answer = self
            .driver("RequestName", &(BUS_NAME, 0u32))
            .map_err(|err| format!("cannot ask for the backend's name: {err}"))?;
        let (reply,): (u32,) = answer
            .body()
            .deserialize()
            .map_err(|err| format!("a bad answer to RequestName: {err}"))?;
        match reply {
            PRIMARY_OWNER | ALREADY_OWNER => self.publisher.status(Status::Owned),
            IN_QUEUE => self.publisher.status(Status::Queued),
            other => return Err(format!("the bus refused the backend's name ({other})")),
        }
        Ok(())
    }

    /// Acts on one message; `false` when the name was lost and the thread
    /// must end.
    fn handle(&mut self, message: &Message) -> bool {
        match message.header().message_type() {
            Type::MethodCall => self.call(message),
            Type::Signal => {
                if let Some(change) = bus_signal::name_owner_change(message) {
                    if change.name == PORTAL_NAME {
                        let new = (!change.new_owner.is_empty()).then_some(change.new_owner);
                        self.owner_changed(new);
                    }
                    return true;
                }
                match name_signal(message, self.unique.as_deref()) {
                    Some(NAME_ACQUIRED) => self.publisher.status(Status::Owned),
                    Some(_) => return false,
                    None => {}
                }
            }
            Type::MethodReturn | Type::Error => {}
        }
        true
    }

    /// The portal's name changed hands. The old owner's calls are dropped
    /// without a reply: their caller is gone, or no longer xdp.
    fn owner_changed(&mut self, new: Option<String>) {
        if new == self.owner {
            return;
        }
        self.owner = new;
        for (id, _) in self.live.drain() {
            self.publisher.send(AccessEvent::Closed { id });
        }
    }

    /// One call: refused on its header unless it comes from xdp, then read.
    fn call(&mut self, message: &Message) {
        let header = message.header();
        let from_owner = match (header.sender(), &self.owner) {
            (Some(sender), Some(owner)) => sender.as_str() == owner,
            _ => false,
        };
        if !from_owner {
            // The header alone decided: the body is never read.
            tracing::warn!("access: a call from a peer that is not the portal is refused");
            self.error(
                message,
                ERROR_ACCESS_DENIED,
                "only the portal may call the backend",
            );
            return;
        }
        let path = header.path().map(|p| p.as_str());
        let interface = header.interface().map(|i| i.as_str());
        match (header.member().map(|m| m.as_str()), interface) {
            (Some(ACCESS_DIALOG), Some(INTERFACE)) if path == Some(PATH) => self.dialog(message),
            (Some(CLOSE), Some(REQUEST_INTERFACE))
                if path.is_some_and(|p| p.starts_with(HANDLE_PREFIX)) =>
            {
                self.close(message);
            }
            (Some(PING), Some(PEER_INTERFACE)) => {
                if let Err(err) = self.connection.reply(&header, &()) {
                    tracing::debug!(error = %err, "access: a reply could not be sent");
                }
            }
            _ => self.error(message, ERROR_UNKNOWN_METHOD, "Unknown method"),
        }
    }

    fn dialog(&mut self, message: &Message) {
        if *message.header().signature() != DIALOG_SIGNATURE {
            self.error(message, ERROR_INVALID_ARGS, "Invalid arguments");
            return;
        }
        let body = message.body();
        let Ok((handle, app_id, _parent, title, subtitle, text, options)) =
            body.deserialize::<DialogBody<'_>>()
        else {
            self.error(message, ERROR_INVALID_ARGS, "Invalid arguments");
            return;
        };
        let handle = handle.as_str();
        let valid_handle = handle.len() > HANDLE_PREFIX.len() && handle.starts_with(HANDLE_PREFIX);
        let duplicate = self.live.values().any(|held| held.handle == handle);
        if !valid_handle || duplicate {
            self.refuse(message, Refusal::BadHandle);
            return;
        }
        if self.live.len() >= MAX_LIVE {
            tracing::warn!("access: too many requests are held; this one is refused");
            self.error(message, ERROR_FAILED, "too many access requests");
            return;
        }
        let request = match parse(app_id, title, subtitle, text, &options, &self.locale) {
            Ok(request) => request,
            Err(refusal) => {
                self.refuse(message, refusal);
                return;
            }
        };
        let id = RequestId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        self.live.insert(
            id,
            Held {
                call: message.clone(),
                handle: handle.to_owned(),
            },
        );
        self.publisher.send(AccessEvent::Open { id, request });
    }

    /// `Close` at a request's handle: a live request ends with an error, and
    /// `Close` returns `()` either way.
    fn close(&mut self, message: &Message) {
        let path = message.header().path().map(|p| p.as_str().to_owned());
        let id = self
            .live
            .iter()
            .find(|(_, held)| Some(held.handle.as_str()) == path.as_deref())
            .map(|(id, _)| *id);
        if let Some(id) = id {
            if let Some(held) = self.live.remove(&id) {
                self.error(&held.call, ERROR_FAILED, "the request was closed");
            }
            self.publisher.send(AccessEvent::Closed { id });
        }
        if let Err(err) = self.connection.reply(&message.header(), &()) {
            tracing::debug!(error = %err, "access: a reply could not be sent");
        }
    }

    /// The card's answer to `id`; an unknown `id` (closed, or answered
    /// already) is ignored.
    fn answer(&mut self, id: RequestId, reply: &Reply) {
        let Some(held) = self.live.remove(&id) else {
            tracing::debug!(?id, "access: an answer to a request that is gone");
            return;
        };
        match reply {
            Reply::Response { code, choices } => {
                let mut results: HashMap<&str, Value<'_>> = HashMap::new();
                if let Some(choices) = choices {
                    results.insert("choices", Value::from(choices.clone()));
                }
                if let Err(err) = self
                    .connection
                    .reply(&held.call.header(), &(*code, results))
                {
                    tracing::debug!(error = %err, "access: a reply could not be sent");
                }
            }
            Reply::Error => self.error(&held.call, ERROR_FAILED, "the request was not answered"),
        }
    }

    fn refuse(&self, call: &Message, refusal: Refusal) {
        tracing::info!("access: a request is refused: {refusal}");
        self.error(call, ERROR_FAILED, &refusal.to_string());
    }

    /// Sends the error `name` to `call`. A failure is logged by kind only.
    fn error(&self, call: &Message, name: &str, text: &str) {
        if let Err(err) = self.connection.reply_error(&call.header(), name, &(text,)) {
            tracing::debug!(error = %err, "access: a reply could not be sent");
        }
    }

    /// The thread ends: every held call gets an error (nothing is stored)
    /// and its card is taken down.
    fn finish(&mut self) {
        let live: Vec<(RequestId, Held)> = self.live.drain().collect();
        for (id, held) in live {
            self.error(&held.call, ERROR_FAILED, "the access backend stopped");
            self.publisher.send(AccessEvent::Closed { id });
        }
    }
}

/// The pure model of one `AccessDialog`. `icon` selects the kind only; it
/// and the button labels are never shown.
fn parse(
    app_id: &str,
    title: &str,
    subtitle: &str,
    body: &str,
    options: &HashMap<&str, Value<'_>>,
    locale: &Locale,
) -> Result<Request, Refusal> {
    let app_id = AppId::parse(app_id)?;
    let raw = match options.get("choices") {
        Some(value) => raw_choices(value)?,
        None => Vec::new(),
    };
    let choices = access::choices(&raw)?;
    let icon = match options.get("icon") {
        Some(Value::Str(icon)) => Some(icon.as_str()),
        _ => None,
    };
    let modal = !matches!(options.get("modal"), Some(Value::Bool(false)));
    // The `.desktop` read stays on this thread, never the loop's.
    let identity = access::identity(app_id, &SystemFiles, locale);
    Ok(Request {
        identity,
        kind: access::kind(icon, title, subtitle, body),
        modal,
        choices,
    })
}

/// `choices` as `a(ssa(ss)s)`, its sizes checked before anything is copied.
fn raw_choices(value: &Value<'_>) -> Result<Vec<RawChoice>, Refusal> {
    let Value::Array(list) = value else {
        return Err(Refusal::BadChoices);
    };
    if *list.element_signature() != CHOICE_SIGNATURE || list.len() > MAX_CHOICES {
        return Err(Refusal::BadChoices);
    }
    list.inner().iter().map(raw_choice).collect()
}

fn raw_choice(value: &Value<'_>) -> Result<RawChoice, Refusal> {
    let Value::Structure(fields) = value else {
        return Err(Refusal::BadChoices);
    };
    let [Value::Str(id), Value::Str(label), Value::Array(options), Value::Str(initial)] =
        fields.fields()
    else {
        return Err(Refusal::BadChoices);
    };
    if options.len() > MAX_OPTIONS {
        return Err(Refusal::BadChoices);
    }
    let options = options
        .inner()
        .iter()
        .map(|option| match option {
            Value::Structure(pair) => match pair.fields() {
                [Value::Str(option), Value::Str(text)] => {
                    Ok((option.as_str().to_owned(), text.as_str().to_owned()))
                }
                _ => Err(Refusal::BadChoices),
            },
            _ => Err(Refusal::BadChoices),
        })
        .collect::<Result<_, _>>()?;
    Ok((
        id.as_str().to_owned(),
        label.as_str().to_owned(),
        options,
        initial.as_str().to_owned(),
    ))
}
