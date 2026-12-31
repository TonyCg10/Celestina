//! The OBEX agent: an `org.bluez.obex.Agent1` object on the session bus that
//! obexd asks before it accepts an incoming file (`AuthorizePush`), and the
//! `Transfer1` watcher and cancel for the file once accepted. Each push
//! becomes a `PushEvent` for the shell; the call waits for its `PushAnswer`.
//! The agent never writes a file: it replies the name the shell chose and
//! obexd stores it under its own root.

use std::future::{poll_fn, Future};
use std::pin::{pin, Pin};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::task::Poll;
use std::time::{Duration, Instant};

use zbus::blocking::{connection::Builder, Connection};
use zbus::message::Type as MessageType;
use zbus::proxy::CacheProperties;
use zbus::zvariant::{ObjectPath, OwnedObjectPath};
use zbus::{interface, DBusError, MatchRule};

use super::slot::{self, claim, deliver_to, Answer, Shared};
use super::{
    map_error, text, tolerate, ManagedObjects, Props, BLUEZ, IFACE_DEVICE, IFACE_OBJECT_MANAGER,
};
use crate::bus;
use crate::error::BluetoothError;

/// Where the agent object lives on the session connection.
pub const OBEX_AGENT_PATH: &str = "/org/celestina/obex/agent";
const OBEX: &str = "org.bluez.obex";
const OBEX_MANAGER_PATH: &str = "/org/bluez/obex";
const OBEX_PATHS: &str = "/org/bluez/obex/";
const IFACE_OBEX_AGENT_MANAGER: &str = "org.bluez.obex.AgentManager1";
const IFACE_TRANSFER: &str = "org.bluez.obex.Transfer1";
const IFACE_SESSION: &str = "org.bluez.obex.Session1";
const IFACE_PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// The longest text the agent passes on from obexd or BlueZ: a file name's
/// limit on Linux, and plenty for a MIME type or a device alias.
const MAX_TEXT: usize = 255;
const MAX_PATH: usize = 4096;
/// Progress reaches the shell at most this often; obexd signals once per
/// chunk. Status changes always get through.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);
/// How long the person has to answer. obexd 5.88 gives up at 60 s and then
/// takes the file as if it had been accepted (`agent_reply` only refuses on
/// the `Rejected` error), so the refusal must reach it first.
const ANSWER_WITHIN: Duration = Duration::from_secs(50);
/// The longest a call to obexd waits: one that hangs must not hold the
/// shell's thread.
const CALL_WITHIN: Duration = Duration::from_secs(10);
/// The longest the sender's alias is waited for; its address does without.
const ALIAS_WITHIN: Duration = Duration::from_secs(2);

/// An incoming file obexd asks about. `address` is the sender's, empty when
/// obexd gives none; `device` is its `Alias`, else its address; `name`, `device` and `mime` are bounded but otherwise raw:
/// the shell cleans them before showing them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushRequest {
    /// What [`PushAnswer`] names: each push has its own.
    pub push: u64,
    /// The `Transfer1` object path: what `watch_transfer` and
    /// `ObexHandle::cancel_transfer` take.
    pub transfer: String,
    pub address: String,
    pub device: String,
    pub name: String,
    pub size: Option<u64>,
    pub mime: Option<String>,
}

/// What the agent tells the shell. `Withdrawn` is obexd's `Cancel()` (the
/// sender gave up), its `Release()`, or no answer in time: the shell drops
/// the waiting ask, if it still shows one. It follows only a push that was
/// waiting: after that push's `Ask`, or alone when no `Ask` was sent, and
/// never after a later push's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushEvent {
    Ask(PushRequest),
    Withdrawn,
}

/// The shell's answer to the push numbered `push` ([`PushRequest::push`]);
/// one for a push that no longer waits is dropped. `name` is the reply
/// obexd takes as the file's path: a bare name (no `/`) lands in obexd's root
/// folder, which obexd 5.88 does for any reply without a slash. An empty
/// `Accept` rejects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushAnswer {
    Accept { push: u64, name: String },
    Reject { push: u64 },
}

/// One accepted transfer's state as `Transfer1` reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferNews {
    Progress {
        transferred: u64,
        size: Option<u64>,
    },
    /// `filename` is where obexd left the file (`Transfer1.Filename`);
    /// `None` when a short transfer ended before it could be read, and the
    /// file is then under obexd's root with the name the shell replied.
    Complete {
        filename: Option<String>,
    },
    /// `error`, or the transfer vanished before it completed.
    Failed,
}

/// The replies obexd understands from an agent.
#[derive(Debug, DBusError)]
#[zbus(prefix = "org.bluez.obex.Error")]
enum ObexError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Rejected(String),
}

fn rejected() -> ObexError {
    ObexError::Rejected("the person refused".to_owned())
}

struct AgentObject {
    events: Sender<PushEvent>,
    /// Holds the name to reply, `None` to refuse.
    slot: Shared<Option<String>>,
    /// How long a push waits for its answer: `ANSWER_WITHIN`.
    patience: Duration,
}

/// Ends the waiting push and tells the shell, when one waited.
fn withdraw(slot: &Shared<Option<String>>, events: &Sender<PushEvent>) {
    slot::cancel_waiting_telling(slot, None, None, |waited| {
        if waited {
            let _ = events.send(PushEvent::Withdrawn);
        }
    });
}

/// The clock's end: withdraws the push numbered `push` only, unanswered.
fn give_up(slot: &Shared<Option<String>>, events: &Sender<PushEvent>, push: u64) {
    slot::expire(slot, push, None, || {
        let _ = events.send(PushEvent::Withdrawn);
    });
}

/// Hands the shell's answer to the push it names.
fn route(slot: &Shared<Option<String>>, answer: PushAnswer) {
    let (push, name) = match answer {
        PushAnswer::Accept { push, name } => (push, Some(name)),
        PushAnswer::Reject { push } => (push, None),
    };
    deliver_to(slot, push, name);
}

impl AgentObject {
    /// Sends the push `request` yields to the shell and waits for its answer.
    /// The slot is taken before the transfer is read, so a second push is
    /// refused at once, without a bus read; a cancel that lands during the
    /// read stops the push before the shell hears of it.
    async fn ask(
        &self,
        transfer: &str,
        request: impl Future<Output = Option<PushRequest>>,
    ) -> Result<String, ObexError> {
        let Some(push) = claim(&self.slot, transfer) else {
            return Err(rejected());
        };
        // From here the future frees the slot however the call ends.
        let mut answer = Answer(Arc::clone(&self.slot));
        // Dropped with the call, which ends the clock's thread.
        let Some(_clock) = self.clock(push) else {
            return Err(rejected());
        };
        // A read that hangs must not outlive the clock or a cancel.
        let mut request = pin!(request);
        let read = poll_fn(|cx| match request.as_mut().poll(cx) {
            Poll::Ready(request) => Poll::Ready(request),
            Poll::Pending => Pin::new(&mut answer).poll(cx).map(|_| None),
        });
        let Some(mut request) = read.await else {
            return Err(rejected());
        };
        request.push = push;
        {
            // Locked across the send: a withdrawal stops the `Ask` or
            // follows it.
            let slot = slot::lock(&self.slot);
            if slot.answer.is_some() {
                return Err(rejected());
            }
            if self.events.send(PushEvent::Ask(request)).is_err() {
                // No shell to ask: refuse rather than take a file blind.
                return Err(rejected());
            }
        }
        match answer.await {
            Some(name) if !name.is_empty() => Ok(name),
            _ => Err(rejected()),
        }
    }

    /// Gives up on the push numbered `push` once `patience` is over, unless what
    /// this returns is dropped first; `None` when no thread can count.
    fn clock(&self, push: u64) -> Option<Sender<()>> {
        let (running, over) = channel::<()>();
        let (slot, events, patience) = (Arc::clone(&self.slot), self.events.clone(), self.patience);
        std::thread::Builder::new()
            .name("cuprita-obex-clock".to_owned())
            .spawn(move || {
                if over.recv_timeout(patience) == Err(RecvTimeoutError::Timeout) {
                    give_up(&slot, &events, push);
                }
            })
            .ok()?;
        Some(running)
    }

    fn withdraw(&self) {
        withdraw(&self.slot, &self.events);
    }
}

#[interface(name = "org.bluez.obex.Agent1")]
impl AgentObject {
    /// obexd unregistered the agent (it is shutting down).
    async fn release(&self) {
        self.withdraw();
    }

    async fn authorize_push(
        &self,
        transfer: OwnedObjectPath,
        #[zbus(connection)] connection: &zbus::Connection,
    ) -> Result<String, ObexError> {
        let path = transfer.to_string();
        self.ask(&path, read_request(connection, &transfer)).await
    }

    /// obexd withdrew its request.
    async fn cancel(&self) {
        self.withdraw();
    }
}

/// A text cut to `max` bytes on a character boundary.
fn bounded(mut text: String, max: usize) -> String {
    if text.len() > max {
        let mut end = max;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text
}

fn number(props: &Props, key: &str) -> Option<u64> {
    props.get(key).and_then(|v| u64::try_from(v.clone()).ok())
}

/// The push a `Transfer1`'s properties describe, from `address` (the
/// session's `Destination`) and the `alias` BlueZ knows it by.
fn request_from(
    transfer: &str,
    props: &Props,
    address: Option<String>,
    alias: Option<String>,
) -> PushRequest {
    let address = bounded(address.unwrap_or_default(), MAX_TEXT);
    PushRequest {
        // Set by the call that asks.
        push: 0,
        transfer: transfer.to_owned(),
        device: alias.map_or_else(|| address.clone(), |alias| bounded(alias, MAX_TEXT)),
        address,
        name: bounded(text(props, "Name").unwrap_or_default(), MAX_TEXT),
        size: number(props, "Size"),
        mime: text(props, "Type")
            .filter(|mime| !mime.is_empty())
            .map(|mime| bounded(mime, MAX_TEXT)),
    }
}

/// The `Alias` of the device with `address` among BlueZ's objects.
fn alias_in(objects: &ManagedObjects, address: &str) -> Option<String> {
    objects
        .values()
        .filter_map(|interfaces| interfaces.get(IFACE_DEVICE))
        .find(|props| text(props, "Address").is_some_and(|a| a.eq_ignore_ascii_case(address)))
        .and_then(|props| text(props, "Alias"))
        .filter(|alias| !alias.is_empty())
}

async fn properties(
    connection: &zbus::Connection,
    destination: &'static str,
    path: &str,
    interface: &str,
) -> zbus::Result<Props> {
    zbus::proxy::Builder::<zbus::Proxy<'_>>::new(connection)
        .destination(destination)?
        .path(path)?
        .interface(IFACE_PROPERTIES)?
        .cache_properties(CacheProperties::No)
        .build()
        .await?
        .call("GetAll", &(interface,))
        .await
}

/// Reads the transfer obexd asks about and who sends it; `None` when it
/// cannot be read, which refuses the push.
async fn read_request(
    connection: &zbus::Connection,
    transfer: &ObjectPath<'_>,
) -> Option<PushRequest> {
    let props = properties(connection, OBEX, transfer.as_str(), IFACE_TRANSFER)
        .await
        .ok()?;
    let session = OwnedObjectPath::try_from(props.get("Session")?.clone()).ok()?;
    let address = properties(connection, OBEX, session.as_str(), IFACE_SESSION)
        .await
        .ok()
        .and_then(|session| text(&session, "Destination"))
        .filter(|address| !address.is_empty());
    let alias = match &address {
        Some(address) => alias_of(address).await,
        None => None,
    };
    Some(request_from(transfer.as_str(), &props, address, alias))
}

/// The device's `Alias` from BlueZ on the system bus; best effort.
async fn alias_of(address: &str) -> Option<String> {
    let system = zbus::connection::Builder::system()
        .ok()?
        .method_timeout(ALIAS_WITHIN)
        .build()
        .await
        .ok()?;
    let objects: ManagedObjects = zbus::proxy::Builder::<zbus::Proxy<'_>>::new(&system)
        .destination(BLUEZ)
        .ok()?
        .path("/")
        .ok()?
        .interface(IFACE_OBJECT_MANAGER)
        .ok()?
        .cache_properties(CacheProperties::No)
        .build()
        .await
        .ok()?
        .call("GetManagedObjects", &())
        .await
        .ok()?;
    alias_in(&objects, address)
}

/// Keeps the agent exported and registered. Dropping it unregisters the agent
/// (best effort) and closes its connection.
pub struct ObexHandle {
    connection: Connection,
    registered: bool,
}

impl ObexHandle {
    /// Cancels an accepted transfer (`Transfer1.Cancel`). One that already
    /// ended is not an error. It goes out on the agent's own connection:
    /// obexd refuses it from any other. Blocking: call it off the UI thread.
    pub fn cancel_transfer(&self, transfer: &str) -> Result<(), BluetoothError> {
        let path = transfer_path(transfer)?;
        let transfer =
            bus::proxy::<BluetoothError>(&self.connection, OBEX, path.as_str(), IFACE_TRANSFER)?;
        tolerate(transfer.call("Cancel", &()), |name, _| {
            name.ends_with(".NotInProgress")
                || name.ends_with(".DoesNotExist")
                || name.ends_with(".UnknownObject")
        })
    }
}

impl Drop for ObexHandle {
    fn drop(&mut self) {
        if !self.registered {
            return;
        }
        let unregistered = bus::proxy::<BluetoothError>(
            &self.connection,
            OBEX,
            OBEX_MANAGER_PATH,
            IFACE_OBEX_AGENT_MANAGER,
        )
        .and_then(|manager| {
            let path = ObjectPath::from_static_str_unchecked(OBEX_AGENT_PATH);
            manager
                .call::<_, _, ()>("UnregisterAgent", &(path,))
                .map_err(map_error)
        });
        if unregistered.is_err() {
            eprintln!("Cuprita: the obex agent could not be unregistered");
        }
    }
}

/// obexd takes one agent: a second registration is `Busy`.
fn register_error(error: zbus::Error) -> BluetoothError {
    match bus::error_name(&error) {
        Some((name, _)) if name.ends_with(".AlreadyExists") => BluetoothError::Busy,
        _ => map_error(error),
    }
}

/// Exports the agent at `OBEX_AGENT_PATH` on a session-bus connection of its
/// own and registers it with obexd. Each push is sent through `requests` as
/// `PushEvent::Ask` (a withdrawal as `PushEvent::Withdrawn`); each answer read
/// from `answers` replies to the push waiting for it. Registration fails with
/// `Busy` while another program is obexd's agent. Blocking: call it on a
/// worker thread.
pub fn serve_obex_agent(
    requests: Sender<PushEvent>,
    answers: Receiver<PushAnswer>,
) -> Result<ObexHandle, BluetoothError> {
    serve_on(Builder::session(), requests, answers)
}

fn serve_on(
    bus: zbus::Result<Builder<'_>>,
    requests: Sender<PushEvent>,
    answers: Receiver<PushAnswer>,
) -> Result<ObexHandle, BluetoothError> {
    let slot = Shared::<Option<String>>::default();
    let object = AgentObject {
        events: requests,
        slot: Arc::clone(&slot),
        patience: ANSWER_WITHIN,
    };
    let connection = bus
        .map(|b| b.method_timeout(CALL_WITHIN))
        .and_then(|b| b.serve_at(OBEX_AGENT_PATH, object))
        .and_then(|b| b.build())
        .map_err(map_error)?;
    let mut handle = ObexHandle {
        connection,
        registered: false,
    };
    let manager = bus::proxy::<BluetoothError>(
        &handle.connection,
        OBEX,
        OBEX_MANAGER_PATH,
        IFACE_OBEX_AGENT_MANAGER,
    )?;
    let path = ObjectPath::from_static_str_unchecked(OBEX_AGENT_PATH);
    manager
        .call::<_, _, ()>("RegisterAgent", &(&path,))
        .map_err(register_error)?;
    handle.registered = true;
    drop(manager);

    std::thread::Builder::new()
        .name("cuprita-obex-agent".to_owned())
        .spawn(move || {
            // Ends when the shell drops its sender.
            for answer in answers {
                route(&slot, answer);
            }
        })
        .map_err(|e| BluetoothError::Failed(e.to_string()))?;
    Ok(handle)
}

/// A transfer's properties as the news they carry: `queued`, `active` and
/// `suspended` are progress; `complete` is done; `error` is failed; an unknown
/// status says nothing.
fn news_from(props: &Props) -> Option<TransferNews> {
    let status = text(props, "Status")?;
    match status.as_str() {
        "queued" | "active" | "suspended" => Some(TransferNews::Progress {
            transferred: number(props, "Transferred").unwrap_or(0),
            size: number(props, "Size"),
        }),
        "complete" => Some(TransferNews::Complete {
            filename: text(props, "Filename").filter(|f| !f.is_empty() && f.len() <= MAX_PATH),
        }),
        "error" => Some(TransferNews::Failed),
        _ => None,
    }
}

fn terminal(news: &TransferNews) -> bool {
    !matches!(news, TransferNews::Progress { .. })
}

/// A path obexd gave a transfer, checked before it reaches a call.
fn transfer_path(transfer: &str) -> Result<ObjectPath<'_>, BluetoothError> {
    ObjectPath::try_from(transfer)
        .ok()
        .filter(|path| path.as_str().starts_with(OBEX_PATHS))
        .ok_or_else(|| BluetoothError::NotFound(String::new()))
}

/// Keeps a transfer watched. Dropping it stops the news at once; the thread
/// ends with the transfer's next signal.
pub struct TransferWatch {
    stopped: Arc<AtomicBool>,
}

impl Drop for TransferWatch {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}

/// Reports `transfer`'s state through `news` from a thread of its own: its
/// current state first, then each change (progress at most every 250 ms),
/// ending after `Complete` or `Failed`. A transfer that disappears reads as
/// `Failed`. `transfer` is `PushRequest::transfer`.
pub fn watch_transfer(
    transfer: &str,
    news: Sender<TransferNews>,
) -> Result<TransferWatch, BluetoothError> {
    transfer_path(transfer)?;
    let connection = Builder::session()
        .and_then(|b| b.method_timeout(CALL_WITHIN).build())
        .map_err(map_error)?;
    watch_on(connection, transfer, news)
}

fn watch_on(
    connection: Connection,
    transfer: &str,
    news: Sender<TransferNews>,
) -> Result<TransferWatch, BluetoothError> {
    let path = transfer_path(transfer)?.to_string();
    // Every signal of obexd's: the transfer's own changes, and the object
    // manager's word (from "/") that the transfer is gone.
    let rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender(OBEX)
        .map_err(map_error)?
        .build();
    // Subscribed before the first read, so no change falls between them.
    let signals = zbus::blocking::MessageIterator::for_match_rule(rule, &connection, None)
        .map_err(map_error)?;
    let stopped = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stopped);
    std::thread::Builder::new()
        .name("cuprita-obex-transfer".to_owned())
        .spawn(move || follow(&connection, &path, signals, &news, &flag))
        .map_err(|e| BluetoothError::Failed(e.to_string()))?;
    Ok(TransferWatch { stopped })
}

/// What one of obexd's signals says about the transfer at `path`.
enum Signal {
    Changed(Props),
    Gone,
}

fn signal_of(message: &zbus::Message, path: &str) -> Option<Signal> {
    let header = message.header();
    match header.member()?.as_str() {
        "PropertiesChanged" if header.path()?.as_str() == path => {
            let (interface, changed, _) = message
                .body()
                .deserialize::<(String, Props, Vec<String>)>()
                .ok()?;
            (interface == IFACE_TRANSFER).then_some(Signal::Changed(changed))
        }
        "InterfacesRemoved" => {
            let body = message.body();
            let (gone, interfaces) = body.deserialize::<(ObjectPath<'_>, Vec<String>)>().ok()?;
            (gone.as_str() == path && interfaces.iter().any(|i| i == IFACE_TRANSFER))
                .then_some(Signal::Gone)
        }
        _ => None,
    }
}

/// The news come from the signals themselves, over what was read before:
/// obexd forgets `Filename` in the same step that signals `complete`, so a
/// read made then finds no file. It is read when the transfer turns `active`,
/// as obexd never signals it.
fn follow(
    connection: &Connection,
    path: &str,
    signals: zbus::blocking::MessageIterator,
    news: &Sender<TransferNews>,
    stopped: &AtomicBool,
) {
    let read = || -> Option<Props> {
        bus::proxy::<BluetoothError>(connection, OBEX, path, IFACE_PROPERTIES)
            .ok()?
            .call("GetAll", &(IFACE_TRANSFER,))
            .ok()
    };
    let mut seen = None;
    let mut deliver = |item: Option<TransferNews>| -> bool {
        let Some(item) = item else { return true };
        if seen.as_ref() == Some(&item) {
            return true;
        }
        seen = Some(item.clone());
        news.send(item.clone()).is_ok() && !terminal(&item)
    };
    let Some(mut known) = read() else {
        deliver(Some(TransferNews::Failed));
        return;
    };
    if !deliver(news_from(&known)) {
        return;
    }
    let mut last = Instant::now();
    for message in signals {
        if stopped.load(Ordering::Relaxed) {
            return;
        }
        let Ok(message) = message else { continue };
        let changed = match signal_of(&message, path) {
            None => continue,
            Some(Signal::Gone) => {
                deliver(Some(TransferNews::Failed));
                return;
            }
            Some(Signal::Changed(changed)) => changed,
        };
        let status = text(&changed, "Status");
        known.extend(changed);
        if status.as_deref() == Some("active") {
            // Only what no signal carries: a status read now may be newer
            // than the signals still to come.
            let filename = read().and_then(|mut now| now.remove("Filename"));
            known.extend(filename.map(|value| ("Filename".to_owned(), value)));
        }
        let now = Instant::now();
        if status.is_none() && now.duration_since(last) < PROGRESS_EVERY {
            continue;
        }
        last = now;
        if !deliver(news_from(&known)) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bluez::slot::{lock, OnWake};
    use std::task::{Context, Waker};
    use zbus::zvariant::{OwnedValue, Value};

    const TRANSFER: &str = "/org/bluez/obex/server/session0/transfer0";

    fn props(entries: &[(&str, Value<'_>)]) -> Props {
        entries
            .iter()
            .map(|(key, value)| {
                let value = OwnedValue::try_from(value.clone()).expect("a plain value");
                ((*key).to_owned(), value)
            })
            .collect()
    }

    fn rig() -> (AgentObject, Receiver<PushEvent>) {
        let (events, rx) = channel();
        let object = AgentObject {
            events,
            slot: Shared::default(),
            patience: ANSWER_WITHIN,
        };
        (object, rx)
    }

    fn push(name: &str) -> PushRequest {
        PushRequest {
            push: 0,
            transfer: TRANSFER.to_owned(),
            address: "AA:BB:CC:00:00:01".to_owned(),
            device: "Phone".to_owned(),
            name: name.to_owned(),
            size: Some(3_200_000),
            mime: Some("image/jpeg".to_owned()),
        }
    }

    /// The push the shell was asked about, and its number.
    fn asked(event: PushEvent) -> (u64, PushRequest) {
        match event {
            PushEvent::Ask(request) => (request.push, PushRequest { push: 0, ..request }),
            PushEvent::Withdrawn => panic!("a push was expected"),
        }
    }

    fn accept(push: u64, name: &str) -> PushAnswer {
        let name = name.to_owned();
        PushAnswer::Accept { push, name }
    }

    #[test]
    fn push_is_asked_with_name_and_size() {
        let (object, rx) = rig();
        let request = request_from(
            TRANSFER,
            &props(&[
                ("Name", Value::from("foto.jpg")),
                ("Size", Value::from(3_200_000_u64)),
                ("Type", Value::from("image/jpeg")),
            ]),
            Some("AA:BB:CC:00:00:01".to_owned()),
            Some("Phone".to_owned()),
        );
        assert_eq!(request, push("foto.jpg"));
        let reply = std::thread::scope(|scope| {
            let call =
                scope.spawn(|| zbus::block_on(object.ask(TRANSFER, async { Some(request) })));
            let (number, shown) = asked(rx.recv().expect("the push reaches the shell"));
            assert_eq!(shown, push("foto.jpg"));
            route(&object.slot, accept(number, "foto.jpg"));
            call.join().expect("the call does not panic")
        });
        assert!(matches!(reply, Ok(name) if name == "foto.jpg"));
        assert!(lock(&object.slot).waiting.is_none());
    }

    #[test]
    fn a_rejected_or_empty_answer_replies_rejected() {
        for name in [None, Some(String::new())] {
            let (object, rx) = rig();
            let reply = std::thread::scope(|scope| {
                let call =
                    scope.spawn(|| zbus::block_on(object.ask(TRANSFER, async { Some(push("a")) })));
                let (number, _) = asked(rx.recv().expect("the push reaches the shell"));
                let answer = match name {
                    Some(name) => accept(number, &name),
                    None => PushAnswer::Reject { push: number },
                };
                route(&object.slot, answer);
                call.join().expect("the call does not panic")
            });
            assert!(matches!(reply, Err(ObexError::Rejected(_))));
        }
        // A transfer that cannot be read, or no shell to ask: refused.
        let (object, _rx) = rig();
        let reply = zbus::block_on(object.ask(TRANSFER, async { None }));
        assert!(matches!(reply, Err(ObexError::Rejected(_))));
        assert!(lock(&object.slot).waiting.is_none());
        let (object, rx) = rig();
        drop(rx);
        let reply = zbus::block_on(object.ask(TRANSFER, async { Some(push("a")) }));
        assert!(matches!(reply, Err(ObexError::Rejected(_))));
    }

    #[test]
    fn a_second_push_while_one_waits_is_rejected() {
        let (object, rx) = rig();
        let mut first = pin!(object.ask(TRANSFER, async { Some(push("uno")) }));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(first.as_mut().poll(&mut cx).is_pending());
        let (number, shown) = asked(rx.try_recv().expect("the first is asked"));
        assert_eq!(shown, push("uno"));

        let other = "/org/bluez/obex/server/session1/transfer0";
        let second = zbus::block_on(object.ask(other, async { Some(push("dos")) }));
        assert!(matches!(second, Err(ObexError::Rejected(_))));
        // The second never reached the shell, and the answer still goes to
        // the first.
        assert!(rx.try_recv().is_err());
        route(&object.slot, accept(number, "uno"));
        assert!(matches!(
            first.as_mut().poll(&mut cx),
            Poll::Ready(Ok(name)) if name == "uno"
        ));
    }

    #[test]
    fn a_dropped_push_call_frees_the_slot() {
        let (object, _rx) = rig();
        {
            let mut call = pin!(object.ask(TRANSFER, async { Some(push("uno")) }));
            let mut cx = Context::from_waker(Waker::noop());
            assert!(call.as_mut().poll(&mut cx).is_pending());
            assert!(lock(&object.slot).waiting.is_some());
        }
        assert!(lock(&object.slot).waiting.is_none());
        assert!(claim(&object.slot, TRANSFER).is_some());
    }

    #[test]
    fn cancel_withdraws_the_waiting_push() {
        let (object, rx) = rig();
        let mut call = pin!(object.ask(TRANSFER, async { Some(push("uno")) }));
        let mut cx = Context::from_waker(Waker::noop());
        assert!(call.as_mut().poll(&mut cx).is_pending());
        assert_eq!(rx.try_recv().map(|e| asked(e).1), Ok(push("uno")));

        object.withdraw();
        assert_eq!(rx.try_recv(), Ok(PushEvent::Withdrawn));
        assert!(matches!(
            call.as_mut().poll(&mut cx),
            Poll::Ready(Err(ObexError::Rejected(_)))
        ));
        // Nothing waits any more: a second cancel says nothing.
        object.withdraw();
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_withdrawal_is_told_before_the_call_is_woken() {
        let (object, rx) = rig();
        let told = Arc::new(OnWake(std::sync::Mutex::new((rx, None))));
        let waker = Waker::from(Arc::clone(&told));
        let mut cx = Context::from_waker(&waker);
        let mut call = pin!(object.ask(TRANSFER, async { Some(push("uno")) }));
        assert!(call.as_mut().poll(&mut cx).is_pending());
        let shown = told.0.lock().expect("not poisoned").0.try_recv();
        assert_eq!(shown.map(|e| asked(e).1), Ok(push("uno")));

        object.withdraw();
        let seen = told.0.lock().expect("not poisoned").1.clone();
        assert_eq!(seen, Some(PushEvent::Withdrawn));
    }

    /// Polls a new push until the shell is asked; returns its number.
    fn ask_next<F: Future<Output = Result<String, ObexError>>>(
        call: Pin<&mut F>,
        rx: &Receiver<PushEvent>,
    ) -> u64 {
        assert!(call
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_pending());
        asked(rx.try_recv().expect("the push is asked")).0
    }

    #[test]
    fn a_late_answer_never_reaches_the_next_push() {
        let (object, rx) = rig();
        let mut cx = Context::from_waker(Waker::noop());
        let mut first = pin!(object.ask(TRANSFER, async { Some(push("uno")) }));
        let old = ask_next(first.as_mut(), &rx);
        object.withdraw();
        assert!(first.as_mut().poll(&mut cx).is_ready());
        drop(rx.try_recv());

        let mut second = pin!(object.ask(TRANSFER, async { Some(push("dos")) }));
        let new = ask_next(second.as_mut(), &rx);
        assert_ne!(old, new);
        for late in [accept(old, "uno"), PushAnswer::Reject { push: old }] {
            route(&object.slot, late);
            assert!(second.as_mut().poll(&mut cx).is_pending());
        }
        route(&object.slot, accept(new, "dos"));
        assert!(matches!(
            second.as_mut().poll(&mut cx),
            Poll::Ready(Ok(name)) if name == "dos"
        ));
    }

    #[test]
    fn a_clock_that_fires_late_leaves_the_next_push_and_an_answer_alone() {
        let (object, rx) = rig();
        let mut cx = Context::from_waker(Waker::noop());
        let mut first = pin!(object.ask(TRANSFER, async { Some(push("uno")) }));
        let old = ask_next(first.as_mut(), &rx);
        route(&object.slot, accept(old, "uno"));
        // Answered and not yet resumed: the answer stands.
        give_up(&object.slot, &object.events, old);
        assert!(matches!(
            first.as_mut().poll(&mut cx),
            Poll::Ready(Ok(name)) if name == "uno"
        ));

        let mut second = pin!(object.ask(TRANSFER, async { Some(push("dos")) }));
        let new = ask_next(second.as_mut(), &rx);
        give_up(&object.slot, &object.events, old);
        assert!(second.as_mut().poll(&mut cx).is_pending());
        assert!(rx.try_recv().is_err());
        give_up(&object.slot, &object.events, new);
        assert_eq!(rx.try_recv(), Ok(PushEvent::Withdrawn));
    }

    #[test]
    fn a_cancel_during_the_read_stops_the_push_before_the_shell_hears_of_it() {
        let (object, rx) = rig();
        let slot = Arc::clone(&object.slot);
        let read = async {
            // obexd's `Cancel()` arrives while the transfer is being read.
            slot::cancel_waiting(&slot, None, None);
            Some(push("uno"))
        };
        let reply = zbus::block_on(object.ask(TRANSFER, read));
        assert!(matches!(reply, Err(ObexError::Rejected(_))));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn the_request_is_bounded() {
        let long = "\u{f1}".repeat(200);
        let request = request_from(
            TRANSFER,
            &props(&[
                ("Name", Value::from(long.as_str())),
                ("Type", Value::from("")),
            ]),
            Some("AA:BB:CC:00:00:01".to_owned()),
            None,
        );
        // 200 two-byte characters cut at 255 bytes: 127 whole ones.
        assert_eq!(request.name, "\u{f1}".repeat(127));
        assert_eq!(request.size, None);
        assert_eq!(request.mime, None);
        assert_eq!(request.device, "AA:BB:CC:00:00:01");
    }

    #[test]
    fn the_alias_is_looked_up_by_address() {
        let device = |address: &str, alias: &str| {
            let mut interfaces = std::collections::HashMap::new();
            interfaces.insert(
                IFACE_DEVICE.to_owned(),
                props(&[
                    ("Address", Value::from(address)),
                    ("Alias", Value::from(alias)),
                ]),
            );
            interfaces
        };
        let mut objects = ManagedObjects::new();
        objects.insert(
            OwnedObjectPath::try_from("/org/bluez/hci0/dev_AA_BB_CC_00_00_01")
                .expect("a valid path"),
            device("AA:BB:CC:00:00:01", "Phone"),
        );
        assert_eq!(
            alias_in(&objects, "aa:bb:cc:00:00:01").as_deref(),
            Some("Phone")
        );
        assert_eq!(alias_in(&objects, "AA:BB:CC:00:00:02"), None);
    }

    #[test]
    fn transfer_status_maps_to_news() {
        let active = props(&[
            ("Status", Value::from("active")),
            ("Transferred", Value::from(1_400_000_u64)),
            ("Size", Value::from(3_200_000_u64)),
        ]);
        assert_eq!(
            news_from(&active),
            Some(TransferNews::Progress {
                transferred: 1_400_000,
                size: Some(3_200_000)
            })
        );
        let complete = props(&[
            ("Status", Value::from("complete")),
            ("Filename", Value::from("/home/u/.cache/obexd/foto.jpg")),
        ]);
        assert_eq!(
            news_from(&complete),
            Some(TransferNews::Complete {
                filename: Some("/home/u/.cache/obexd/foto.jpg".to_owned())
            })
        );
        let error = props(&[("Status", Value::from("error"))]);
        assert_eq!(news_from(&error), Some(TransferNews::Failed));
        // A completed transfer whose file was not read in time, and a status
        // that says nothing.
        let nameless = props(&[("Status", Value::from("complete"))]);
        assert_eq!(
            news_from(&nameless),
            Some(TransferNews::Complete { filename: None })
        );
        assert_eq!(news_from(&props(&[("Status", Value::from("later"))])), None);
        assert_eq!(news_from(&Props::new()), None);
    }

    #[test]
    fn only_obex_transfer_paths_are_called() {
        assert!(transfer_path(TRANSFER).is_ok());
        assert!(transfer_path("/org/bluez/hci0/dev_A").is_err());
        assert!(transfer_path("not a path").is_err());
        let (news, _rx) = channel();
        assert!(watch_transfer("/org/bluez", news).is_err());
    }

    #[test]
    fn a_push_nobody_answers_is_rejected_before_obexd_gives_up() {
        assert!(ANSWER_WITHIN < Duration::from_secs(60));
        let (mut object, rx) = rig();
        object.patience = Duration::from_millis(20);
        let reply = zbus::block_on(object.ask(TRANSFER, async { Some(push("uno")) }));
        assert!(matches!(reply, Err(ObexError::Rejected(_))));
        // A thread held up longer than `patience` withdraws before asking.
        let told: Vec<_> = rx.try_iter().collect();
        assert!(
            matches!(
                told.as_slice(),
                [PushEvent::Withdrawn] | [PushEvent::Ask(_), PushEvent::Withdrawn]
            ),
            "{told:?}"
        );
    }

    #[test]
    fn a_read_that_never_ends_is_rejected_in_time_and_frees_the_agent() {
        let (mut object, rx) = rig();
        object.patience = Duration::from_millis(20);
        let reply = zbus::block_on(object.ask(TRANSFER, std::future::pending()));
        assert!(matches!(reply, Err(ObexError::Rejected(_))));
        // The shell never heard of it, and the next push is asked.
        assert!(!matches!(rx.try_recv(), Ok(PushEvent::Ask(_))));
        assert!(claim(&object.slot, TRANSFER).is_some());
    }

    /// obexd 5.88 as the agent meets it, on a bus of the test's own.
    mod on_a_bus {
        use super::*;
        use std::io::{BufRead, BufReader};
        use std::process::{Child, Command, Stdio};
        use std::sync::Mutex;
        use zbus::message::Header;

        const SESSION: &str = "/org/bluez/obex/server/session0";
        const WAIT: Duration = Duration::from_secs(5);
        const CONFIG: &str = r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig><type>session</type><listen>LISTEN</listen><auth>EXTERNAL</auth>
<policy context="default"><allow send_destination="*" eavesdrop="true"/>
<allow eavesdrop="true"/><allow own="*"/></policy></busconfig>"#;

        /// A `dbus-daemon` with no service to activate; never the session's.
        struct Bus {
            child: Child,
            dir: std::path::PathBuf,
            address: String,
        }

        impl Bus {
            fn start(name: &str) -> Option<Self> {
                let dir = std::env::temp_dir()
                    .join(format!("cuprita-obex-{name}-{}", std::process::id()));
                std::fs::create_dir_all(&dir).expect("a scratch folder");
                let listen = format!("unix:path={}", dir.join("bus").display());
                let config = dir.join("bus.conf");
                std::fs::write(&config, CONFIG.replace("LISTEN", &listen)).expect("a config");
                let Ok(mut child) = Command::new("dbus-daemon")
                    .arg(format!("--config-file={}", config.display()))
                    .args(["--nofork", "--print-address=1"])
                    .stdout(Stdio::piped())
                    .spawn()
                else {
                    eprintln!("dbus-daemon is not installed: the obex bus test is skipped");
                    return None;
                };
                let mut address = String::new();
                BufReader::new(child.stdout.take().expect("piped"))
                    .read_line(&mut address)
                    .expect("an address");
                Some(Self {
                    child,
                    dir,
                    address: address.trim().to_owned(),
                })
            }

            fn builder(&self) -> zbus::Result<Builder<'_>> {
                Builder::address(self.address.as_str())
            }
        }

        impl Drop for Bus {
            fn drop(&mut self) {
                let _ = self.child.kill();
                let _ = self.child.wait();
                let _ = std::fs::remove_dir_all(&self.dir);
            }
        }

        #[derive(Default)]
        struct State {
            agent: Option<String>,
            status: String,
            /// Empty until the transfer is active and again once it ended.
            filename: String,
            cancelled: bool,
        }
        type Obexd = Arc<Mutex<State>>;

        struct Manager(Obexd);
        #[interface(name = "org.bluez.obex.AgentManager1")]
        impl Manager {
            fn register_agent(
                &self,
                _agent: OwnedObjectPath,
                #[zbus(header)] header: Header<'_>,
            ) -> zbus::fdo::Result<()> {
                let mut state = self.0.lock().expect("state");
                state.agent = header.sender().map(ToString::to_string);
                Ok(())
            }
            fn unregister_agent(&self, _agent: OwnedObjectPath) {
                self.0.lock().expect("state").agent = None;
            }
        }

        struct Transfer(Obexd);
        #[interface(name = "org.bluez.obex.Transfer1")]
        impl Transfer {
            fn cancel(&self, #[zbus(header)] header: Header<'_>) -> zbus::fdo::Result<()> {
                let mut state = self.0.lock().expect("state");
                if state.agent != header.sender().map(ToString::to_string) {
                    return Err(zbus::fdo::Error::AccessDenied("not the agent".to_owned()));
                }
                state.cancelled = true;
                Ok(())
            }
            #[zbus(property)]
            fn status(&self) -> String {
                self.0.lock().expect("state").status.clone()
            }
            #[zbus(property)]
            fn filename(&self) -> String {
                self.0.lock().expect("state").filename.clone()
            }
            #[zbus(property)]
            fn name(&self) -> String {
                "foto.jpg".to_owned()
            }
            #[zbus(property)]
            fn size(&self) -> u64 {
                100
            }
            #[zbus(property)]
            fn session(&self) -> OwnedObjectPath {
                OwnedObjectPath::try_from(SESSION).expect("a path")
            }
        }

        fn signal(obexd: &Connection, key: &str, value: Value<'_>) {
            let changed = std::collections::HashMap::from([(key, value)]);
            obexd
                .emit_signal(
                    None::<&str>,
                    TRANSFER,
                    IFACE_PROPERTIES,
                    "PropertiesChanged",
                    &(IFACE_TRANSFER, changed, Vec::<String>::new()),
                )
                .expect("a signal");
        }

        fn far_end(bus: &Bus) -> (Connection, Obexd) {
            let state = Obexd::default();
            state.lock().expect("state").status = "queued".to_owned();
            let connection = bus
                .builder()
                .and_then(|b| b.serve_at(OBEX_MANAGER_PATH, Manager(Arc::clone(&state))))
                .and_then(|b| b.serve_at(TRANSFER, Transfer(Arc::clone(&state))))
                .and_then(|b| b.name(OBEX))
                .and_then(Builder::build)
                .expect("a fake obexd");
            (connection, state)
        }

        #[test]
        fn a_file_is_asked_accepted_and_completed_as_obexd_signals_it() {
            let Some(bus) = Bus::start("complete") else {
                return;
            };
            let (obexd, state) = far_end(&bus);
            let (events, asked) = channel();
            let (answers, replies) = channel();
            let _agent = serve_on(bus.builder(), events, replies).expect("registered");

            let caller = obexd.clone();
            let agent = state
                .lock()
                .expect("state")
                .agent
                .clone()
                .expect("an agent");
            let call = std::thread::spawn(move || {
                caller
                    .call_method(
                        Some(agent.as_str()),
                        OBEX_AGENT_PATH,
                        Some("org.bluez.obex.Agent1"),
                        "AuthorizePush",
                        &ObjectPath::try_from(TRANSFER).expect("a path"),
                    )
                    .and_then(|reply| reply.body().deserialize::<String>())
            });
            let Ok(PushEvent::Ask(request)) = asked.recv_timeout(WAIT) else {
                panic!("a push was expected");
            };
            assert_eq!(
                (request.name.as_str(), request.size),
                ("foto.jpg", Some(100))
            );
            let (news, arriving) = channel();
            let listener = bus.builder().and_then(Builder::build).expect("a client");
            let _watch = watch_on(listener, &request.transfer, news).expect("watched");
            answers
                .send(accept(request.push, "foto.jpg"))
                .expect("the agent listens");
            assert_eq!(call.join().expect("no panic").expect("a name"), "foto.jpg");

            let progress = |transferred| TransferNews::Progress {
                transferred,
                size: Some(100),
            };
            assert_eq!(arriving.recv_timeout(WAIT), Ok(progress(0)));
            {
                let mut state = state.lock().expect("state");
                state.status = "active".to_owned();
                state.filename = "/root/foto.jpg".to_owned();
            }
            signal(&obexd, "Status", Value::from("active"));
            // Progress is paced from when the watch handles "active", which
            // nothing tells: signal until one is let through.
            let deadline = Instant::now() + WAIT;
            let told = loop {
                signal(&obexd, "Transferred", Value::from(40_u64));
                let told = arriving.recv_timeout(PROGRESS_EVERY / 5);
                if told.is_ok() || Instant::now() > deadline {
                    break told;
                }
            };
            assert_eq!(told, Ok(progress(40)));
            // obexd signals the end and forgets the file at once.
            {
                let mut state = state.lock().expect("state");
                state.status = "complete".to_owned();
                state.filename.clear();
            }
            signal(&obexd, "Status", Value::from("complete"));
            assert_eq!(
                arriving.recv_timeout(WAIT),
                Ok(TransferNews::Complete {
                    filename: Some("/root/foto.jpg".to_owned())
                })
            );
        }

        #[test]
        fn a_cancel_comes_from_the_agent_and_a_lost_transfer_fails() {
            let Some(bus) = Bus::start("cancel") else {
                return;
            };
            let (obexd, state) = far_end(&bus);
            let (events, _asked) = channel();
            let (_answers, replies) = channel();
            let agent = serve_on(bus.builder(), events, replies).expect("registered");
            agent.cancel_transfer(TRANSFER).expect("the agent may");
            assert!(state.lock().expect("state").cancelled);
            assert!(agent.cancel_transfer("/org/freedesktop/DBus").is_err());

            let (news, arriving) = channel();
            let listener = bus.builder().and_then(Builder::build).expect("a client");
            let _watch = watch_on(listener, TRANSFER, news).expect("watched");
            assert!(matches!(
                arriving.recv_timeout(WAIT),
                Ok(TransferNews::Progress { .. })
            ));
            obexd
                .emit_signal(
                    None::<&str>,
                    "/",
                    IFACE_OBJECT_MANAGER,
                    "InterfacesRemoved",
                    &(
                        ObjectPath::try_from(TRANSFER).expect("a path"),
                        vec![IFACE_TRANSFER],
                    ),
                )
                .expect("a signal");
            assert_eq!(arriving.recv_timeout(WAIT), Ok(TransferNews::Failed));
        }
    }
}
