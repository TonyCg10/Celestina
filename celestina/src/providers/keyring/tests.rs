//! The prompter's worker against a private `dbus-daemon` (plan Task 3): a
//! fake keyring daemon that reads its own stream, and gnome-keyring's real
//! daemon with a temporary home. No test touches the session bus or the
//! person's keyrings.

use std::collections::{BTreeSet, HashMap};
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use celestina_shell::keyring::exchange::{generate, SecretExchange};
use celestina_shell::keyring::prompter::{Event, PromptKind, PromptText, SessionId};
use celestina_shell::keyring::{
    BEGIN, CALLBACK_INTERFACE, DONE, ERROR_ACCESS_DENIED, KEYRING_NAME, PERFORM,
    PROMPTER_INTERFACE, PROMPTER_NAME, PROMPTER_PATH, READY, STOP,
};
use celestina_ui::Secret;
use zbus::blocking::fdo::DBusProxy;
use zbus::blocking::{Connection, MessageIterator};
use zbus::message::{Flags, Message, Type};
use zbus::names::BusName;
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

use super::{KeyringBus, KeyringEvent, KeyringWorker, Reply, Status};
use crate::providers::polkit::testing::{client, eventually, unique};
use crate::tray::test_bus::PrivateBus;

const WAIT: Duration = Duration::from_secs(5);
/// How long "nothing happens" is watched for.
const QUIET: Duration = Duration::from_millis(400);
const P0: &str = "/org/gnome/keyring/Prompt/p0";
const P1: &str = "/org/gnome/keyring/Prompt/p1";

// ---- seams --------------------------------------------------------------------------------

/// Called with the sealing buffer after it was wiped, before it is freed.
pub(super) type BytesHook = Arc<dyn Fn(&[u8]) + Send + Sync>;
/// Called with the property names of every `PerformPrompt` the owner sent.
pub(super) type NamesHook = Arc<dyn Fn(Vec<String>) + Send + Sync>;

/// What a test observes inside the bus thread.
#[derive(Clone, Default)]
pub(super) struct Seams {
    pub(super) wiped: Option<BytesHook>,
    pub(super) performed: Option<NamesHook>,
}

impl Seams {
    pub(super) fn wiped(&self, buffer: &[u8]) {
        if let Some(hook) = &self.wiped {
            hook(buffer);
        }
    }

    pub(super) fn performed(&self, properties: &HashMap<&str, Value<'_>>) {
        if let Some(hook) = &self.performed {
            hook(properties.keys().map(|name| (*name).to_owned()).collect());
        }
    }
}

// ---- helpers ------------------------------------------------------------------------------

/// A worker on `bus` and the receiver of its events.
fn worker(bus: &str, seams: Seams) -> (KeyringWorker, Receiver<KeyringEvent>) {
    let (sender, events) = mpsc::channel();
    let shutdown = Arc::new(AtomicBool::new(false));
    let started = KeyringWorker::start(
        KeyringBus::Address(bus.to_owned()),
        Box::new(move |event| sender.send(event).is_ok()),
        &shutdown,
        seams,
    );
    match started {
        Ok(worker) => (worker, events),
        Err(err) => panic!("the worker did not start: {err}"),
    }
}

/// The first event that `wanted` accepts within `wait`; others are skipped.
fn wait_for(
    events: &Receiver<KeyringEvent>,
    wait: Duration,
    mut wanted: impl FnMut(&KeyringEvent) -> bool,
) -> Option<KeyringEvent> {
    let until = Instant::now() + wait;
    loop {
        let left = until.saturating_duration_since(Instant::now());
        match events.recv_timeout(left) {
            Ok(event) if wanted(&event) => return Some(event),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
}

fn status(events: &Receiver<KeyringEvent>, status: &Status) -> bool {
    wait_for(events, WAIT, |e| e == &KeyringEvent::Status(status.clone())).is_some()
}

/// The next `Show`: its session and text.
fn shown(events: &Receiver<KeyringEvent>) -> (SessionId, PromptKind, PromptText) {
    match wait_for(events, WAIT, |e| {
        matches!(e, KeyringEvent::Prompt(Event::Show { .. }))
    }) {
        Some(KeyringEvent::Prompt(Event::Show {
            session,
            kind,
            text,
        })) => (session, kind, text),
        other => panic!("no Show: {other:?}"),
    }
}

/// The unique name that owns `name`, if any.
fn owner_of(connection: &Connection, name: &'static str) -> Option<String> {
    let dbus = DBusProxy::new(connection).ok()?;
    let name = BusName::from_static_str(name).ok()?;
    dbus.get_name_owner(name)
        .ok()
        .map(|unique| unique.as_str().to_owned())
}

fn secret(text: &str) -> Secret {
    let mut secret = Secret::new();
    for character in text.chars() {
        if secret.push(character).is_err() {
            panic!("the test secret does not fit");
        }
    }
    secret
}

fn error_name(outcome: &zbus::Result<Message>) -> String {
    match outcome {
        Ok(_) => "normal".to_owned(),
        Err(zbus::Error::MethodError(name, _, _)) => name.as_str().to_owned(),
        Err(other) => format!("other: {other}"),
    }
}

/// `key`'s value in an `sx-aes-1` text.
fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
}

/// Standard padded base64, for the test's own check of an IV.
fn unbase64(text: &str) -> Vec<u8> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0u32);
    for byte in text.bytes().filter(|&b| b != b'=') {
        let Some(value) = ALPHABET.iter().position(|&a| a == byte) else {
            panic!("not base64: {text}");
        };
        acc = (acc << 6) | u32::try_from(value).unwrap_or(0);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).unwrap_or(0));
            acc &= (1 << bits) - 1;
        }
    }
    out
}

/// A `PromptReady` body.
type ReadyBody = (String, HashMap<String, OwnedValue>, String);

fn ready_body(message: &Message) -> ReadyBody {
    match message.body().deserialize::<ReadyBody>() {
        Ok(body) => body,
        Err(err) => panic!("a PromptReady with a bad body: {err}"),
    }
}

fn member(message: &Message) -> String {
    message
        .header()
        .member()
        .map(|m| m.as_str().to_owned())
        .unwrap_or_default()
}

fn path(message: &Message) -> String {
    message
        .header()
        .path()
        .map(|p| p.as_str().to_owned())
        .unwrap_or_default()
}

// ---- the fake daemon ----------------------------------------------------------------------

/// A peer that plays gnome-keyring's daemon: it owns [`KEYRING_NAME`] (or
/// not, as a stranger), calls the prompter, and answers the calls on its
/// callback objects by reading its own stream.
struct FakeDaemon {
    connection: Connection,
    calls: Receiver<Message>,
    thread: Option<JoinHandle<()>>,
}

impl FakeDaemon {
    /// `owner`: whether it takes [`KEYRING_NAME`]. `refuse`: a callback
    /// path whose `PromptReady` it answers with an error.
    fn start(bus: &PrivateBus, owner: bool, refuse: Option<&'static str>) -> FakeDaemon {
        FakeDaemon::spawn(bus, owner, refuse, true)
    }

    /// The owner, recording the prompter's calls and answering none.
    fn silent(bus: &PrivateBus) -> FakeDaemon {
        FakeDaemon::spawn(bus, true, None, false)
    }

    fn spawn(
        bus: &PrivateBus,
        owner: bool,
        refuse: Option<&'static str>,
        answers: bool,
    ) -> FakeDaemon {
        let connection = client(bus, WAIT);
        // The stream first: calls are queued only for a stream that exists.
        let messages = MessageIterator::from(&connection);
        if owner {
            if let Err(err) = connection.request_name(KEYRING_NAME) {
                panic!("cannot own {KEYRING_NAME}: {err}");
            }
        }
        let (record, calls) = mpsc::channel();
        let own = connection.clone();
        let thread = thread::spawn(move || {
            for message in messages {
                let Ok(message) = message else { return };
                if message.header().message_type() != Type::MethodCall {
                    continue;
                }
                let header = message.header();
                let refused =
                    refuse.is_some_and(|p| path(&message) == p) && member(&message) == READY;
                if answers {
                    let _ = if refused {
                        own.reply_error(&header, "org.freedesktop.DBus.Error.Failed", &("refused",))
                    } else {
                        own.reply(&header, &())
                    };
                }
                let _ = record.send(message.clone());
            }
        });
        FakeDaemon {
            connection,
            calls,
            thread: Some(thread),
        }
    }

    fn call<B>(&self, member: &str, body: &B) -> zbus::Result<Message>
    where
        B: zbus::export::serde::ser::Serialize + zbus::zvariant::DynamicType,
    {
        self.connection.call_method(
            Some(PROMPTER_NAME),
            PROMPTER_PATH,
            Some(PROMPTER_INTERFACE),
            member,
            body,
        )
    }

    fn begin(&self, callback: &str) -> zbus::Result<Message> {
        self.call(BEGIN, &(object(callback),))
    }

    fn stop(&self, callback: &str) -> zbus::Result<Message> {
        self.call(STOP, &(object(callback),))
    }

    fn perform(
        &self,
        callback: &str,
        kind: &str,
        properties: &HashMap<&str, Value<'_>>,
        exchange: &str,
    ) -> zbus::Result<Message> {
        self.call(PERFORM, &(object(callback), kind, properties, exchange))
    }

    /// The next call the prompter made on this peer's callbacks.
    fn next(&self, wait: Duration) -> Option<Message> {
        self.calls.recv_timeout(wait).ok()
    }

    fn unique(&self) -> String {
        unique(&self.connection)
    }

    /// Closes the connection: its names vanish from the bus.
    fn quit(&mut self) {
        let _ = self.connection.clone().close();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for FakeDaemon {
    fn drop(&mut self) {
        self.quit();
    }
}

fn object(path: &str) -> ObjectPath<'_> {
    match ObjectPath::try_from(path) {
        Ok(path) => path,
        Err(err) => panic!("bad path {path}: {err}"),
    }
}

/// A connection that became a monitor of the private bus and records the
/// member of every method call sent by `sender`.
struct Monitor {
    seen: Arc<Mutex<Vec<String>>>,
    connection: Connection,
    thread: Option<JoinHandle<()>>,
}

impl Monitor {
    fn start(bus: &PrivateBus, sender: String) -> Monitor {
        let connection = client(bus, WAIT);
        let messages = MessageIterator::from(&connection);
        let rules: Vec<&str> = Vec::new();
        if let Err(err) = connection.call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus.Monitoring"),
            "BecomeMonitor",
            &(rules, 0u32),
        ) {
            panic!("the bus does not let a test monitor it: {err}");
        }
        let seen = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&seen);
        let thread = thread::spawn(move || {
            for message in messages {
                let Ok(message) = message else { return };
                let header = message.header();
                let from = header.sender().is_some_and(|s| s.as_str() == sender);
                if header.message_type() == Type::MethodCall && from {
                    if let Ok(mut seen) = record.lock() {
                        seen.push(member(&message));
                    }
                }
            }
        });
        Monitor {
            seen,
            connection,
            thread: Some(thread),
        }
    }

    fn seen(&self) -> Vec<String> {
        match self.seen.lock() {
            Ok(seen) => seen.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }
}

impl Drop for Monitor {
    fn drop(&mut self) {
        let _ = self.connection.clone().close();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A worker serving a fake daemon on a private bus. Fields drop in order:
/// the worker, the daemon, then the bus.
struct Harness {
    worker: KeyringWorker,
    events: Receiver<KeyringEvent>,
    daemon: FakeDaemon,
    bus: PrivateBus,
}

impl Harness {
    fn start(name: &str, seams: Seams, refuse: Option<&'static str>) -> Option<Harness> {
        let bus = PrivateBus::start(name)?;
        let daemon = FakeDaemon::start(&bus, true, refuse);
        let (worker, events) = worker(bus.address(), seams);
        assert!(status(&events, &Status::Owned), "the worker took the name");
        Some(Harness {
            worker,
            events,
            daemon,
            bus,
        })
    }

    /// Begins `P0`, takes the prompter's `PromptReady`, agrees on a key and
    /// performs a password prompt with `properties`: the shown session, its
    /// text and the daemon's side of the exchange.
    fn prompt(
        &self,
        properties: &HashMap<&str, Value<'_>>,
    ) -> (SessionId, PromptText, SecretExchange) {
        assert_eq!(error_name(&self.daemon.begin(P0)), "normal");
        let ready = self.daemon.next(WAIT).expect("a PromptReady");
        let (reply, _, theirs) = ready_body(&ready);
        assert_eq!(reply, "");
        let mut ours = generate().expect("a key");
        ours.receive(&theirs).expect("the prompter's public key");
        let performed = self
            .daemon
            .perform(P0, "password", properties, &ours.begin());
        assert_eq!(error_name(&performed), "normal");
        let (session, kind, text) = shown(&self.events);
        assert_eq!(kind, PromptKind::Password);
        (session, text, ours)
    }
}

/// `value` as gcr's prompter sends a property back: a variant in a variant.
fn wrapped<'a>(value: impl Into<Value<'a>>) -> OwnedValue {
    match OwnedValue::try_from(Value::Value(Box::new(value.into()))) {
        Ok(owned) => owned,
        Err(err) => panic!("not ownable: {err}"),
    }
}

fn props<'a>(pairs: &[(&'a str, Value<'a>)]) -> HashMap<&'a str, Value<'a>> {
    pairs.iter().cloned().collect()
}

// ---- tests --------------------------------------------------------------------------------

#[test]
fn the_worker_owns_the_prompter_name() {
    let Some(h) = Harness::start("keyring-owns", Seams::default(), None) else {
        return;
    };
    let owner = owner_of(&h.daemon.connection, PROMPTER_NAME).expect("an owner");
    assert_ne!(owner, h.daemon.unique());
    assert!(owner.starts_with(':'));
}

#[test]
fn it_waits_in_the_queue_while_another_holds_the_name_and_takes_it_after() {
    let Some(bus) = PrivateBus::start("keyring-queue") else {
        return;
    };
    let _daemon = FakeDaemon::start(&bus, true, None);
    let holder = client(&bus, WAIT);
    holder
        .request_name(PROMPTER_NAME)
        .expect("the holder takes the name");
    let held_by = unique(&holder);
    let (worker, events) = worker(bus.address(), Seams::default());
    assert!(status(&events, &Status::Queued));
    let _ = holder.close();
    assert!(status(&events, &Status::Owned));
    let probe = client(&bus, WAIT);
    let owner = owner_of(&probe, PROMPTER_NAME).expect("an owner");
    assert_ne!(owner, held_by);
    drop(worker);
}

#[test]
fn a_stranger_gets_access_denied_and_no_ready() {
    let Some(h) = Harness::start("keyring-stranger", Seams::default(), None) else {
        return;
    };
    let stranger = FakeDaemon::start(&h.bus, false, None);
    assert_eq!(error_name(&stranger.begin(P0)), ERROR_ACCESS_DENIED);
    let empty: HashMap<&str, Value<'_>> = HashMap::new();
    let performed = stranger.perform(P0, "password", &empty, "[sx-aes-1]\npublic=AA==\n");
    assert_eq!(error_name(&performed), ERROR_ACCESS_DENIED);
    assert!(
        stranger.next(QUIET).is_none(),
        "no PromptReady to a stranger"
    );
    assert!(wait_for(&h.events, QUIET, |_| true).is_none(), "no event");
}

#[test]
fn a_forged_owner_change_is_ignored() {
    let Some(h) = Harness::start("keyring-forged", Seams::default(), None) else {
        return;
    };
    let stranger = FakeDaemon::start(&h.bus, false, None);
    let forged = (KEYRING_NAME, h.daemon.unique(), stranger.unique());
    let worker_name = owner_of(&stranger.connection, PROMPTER_NAME).expect("the worker");
    for destination in [None, Some(worker_name.as_str())] {
        stranger
            .connection
            .emit_signal(
                destination,
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "NameOwnerChanged",
                &forged,
            )
            .expect("the forgery is sent");
    }
    thread::sleep(QUIET);
    assert_eq!(error_name(&stranger.begin(P0)), ERROR_ACCESS_DENIED);
    assert!(stranger.next(QUIET).is_none());
    // The real daemon is still obeyed.
    assert_eq!(error_name(&h.daemon.begin(P0)), "normal");
    let ready = h.daemon.next(WAIT).expect("a PromptReady to the daemon");
    assert_eq!(member(&ready), READY);
}

#[test]
fn begin_then_ready_reaches_the_callback_with_no_auto_start() {
    let Some(h) = Harness::start("keyring-ready", Seams::default(), None) else {
        return;
    };
    assert_eq!(error_name(&h.daemon.begin(P0)), "normal");
    let ready = h.daemon.next(WAIT).expect("a PromptReady");
    let header = ready.header();
    assert_eq!(member(&ready), READY);
    assert_eq!(path(&ready), P0);
    assert_eq!(
        header.interface().map(|i| i.as_str().to_owned()),
        Some(CALLBACK_INTERFACE.to_owned())
    );
    assert!(header.primary().flags().contains(Flags::NoAutoStart));
    let (reply, properties, exchange) = ready_body(&ready);
    assert_eq!(reply, "");
    assert!(properties.is_empty());
    assert!(exchange.starts_with("[sx-aes-1]\npublic="), "{exchange}");
}

#[test]
fn perform_publishes_show_with_the_sanitised_text() {
    let Some(h) = Harness::start("keyring-show", Seams::default(), None) else {
        return;
    };
    let (_, text, _) = h.prompt(&props(&[
        ("title", Value::from("Open\u{202e}gnihton\u{7}")),
        ("message", Value::from("Authentication required")),
        ("continue-label", Value::from("_Open")),
        ("choice-label", Value::from("Automatically open")),
        ("password-new", Value::from(false)),
        // Not a type the prompter reads: left out.
        ("caller-window", Value::from(7u32)),
    ]));
    assert!(text.title.starts_with("Open"), "{:?}", text.title);
    assert!(!text.title.contains('\u{202e}'));
    assert!(!text.title.contains('\u{7}'));
    assert_eq!(text.message, "Authentication required");
    assert_eq!(text.continue_label, "Open");
    assert!(text.choice_offered);
    assert!(!text.password_new);
}

#[test]
fn a_password_reply_reaches_the_daemon_sealed() {
    let Some(h) = Harness::start("keyring-sealed", Seams::default(), None) else {
        return;
    };
    let (session, _, daemon_side) = h.prompt(&props(&[("choice-label", Value::from("Auto"))]));
    h.worker.answer(
        session,
        Reply::Password {
            secret: secret("hunter2"),
            choice: Some(true),
        },
    );
    let ready = h.daemon.next(WAIT).expect("the answer");
    assert_eq!(member(&ready), READY);
    let (reply, properties, sealed) = ready_body(&ready);
    assert_eq!(reply, "yes");
    // gcr's prompter wraps each value in a second variant
    // (`prompt_build_properties`) and its client unwraps twice.
    assert_eq!(properties.get("password-strength"), Some(&wrapped(1i32)));
    assert_eq!(properties.get("choice-chosen"), Some(&wrapped(true)));
    assert!(!sealed.contains("hunter2"));
    // The daemon's side, holding the same key, seals the expected password
    // under the IV that came: AES-CBC is deterministic, so the same
    // ciphertext means the same plaintext.
    let iv: [u8; 16] = unbase64(field(&sealed, "iv").expect("an iv"))
        .try_into()
        .expect("a 16-byte iv");
    let expected = daemon_side.seal(b"hunter2", iv).expect("a seal");
    assert_eq!(field(&sealed, "secret"), field(&expected, "secret"));
    assert!(field(&sealed, "secret").is_some());
}

#[test]
fn the_sealing_buffer_is_wiped_after_the_call() {
    let seen: Arc<Mutex<Vec<(usize, bool)>>> = Arc::new(Mutex::new(Vec::new()));
    let record = Arc::clone(&seen);
    let seams = Seams {
        wiped: Some(Arc::new(move |buffer: &[u8]| {
            if let Ok(mut seen) = record.lock() {
                seen.push((buffer.len(), buffer.iter().all(|&b| b == 0)));
            }
        })),
        performed: None,
    };
    let Some(h) = Harness::start("keyring-wiped", seams, None) else {
        return;
    };
    let (session, _, _) = h.prompt(&HashMap::new());
    h.worker.answer(
        session,
        Reply::Password {
            secret: secret("hunter2"),
            choice: None,
        },
    );
    let ready = h.daemon.next(WAIT).expect("the answer");
    assert_eq!(ready_body(&ready).0, "yes");
    assert!(eventually(WAIT, || !seen
        .lock()
        .map(|s| s.is_empty())
        .unwrap_or(true)));
    let seen = seen.lock().map(|s| s.clone()).unwrap_or_default();
    // The buffer the prompter sealed from held the 7 bytes, and was all
    // zeros before it was freed.
    assert_eq!(seen, vec![(7, true)]);
}

#[test]
fn stop_sends_done_and_publishes_hide() {
    let Some(h) = Harness::start("keyring-stop", Seams::default(), None) else {
        return;
    };
    let (session, _, _) = h.prompt(&HashMap::new());
    assert_eq!(error_name(&h.daemon.stop(P0)), "normal");
    let done = h.daemon.next(WAIT).expect("a PromptDone");
    assert_eq!(member(&done), DONE);
    assert_eq!(path(&done), P0);
    assert!(done.header().primary().flags().contains(Flags::NoAutoStart));
    let hide = wait_for(&h.events, WAIT, |e| {
        matches!(e, KeyringEvent::Prompt(Event::Hide { .. }))
    });
    assert_eq!(hide, Some(KeyringEvent::Prompt(Event::Hide { session })));
}

#[test]
fn the_card_goes_when_the_daemon_quits() {
    let Some(mut h) = Harness::start("keyring-quits", Seams::default(), None) else {
        return;
    };
    let worker_name = owner_of(&h.daemon.connection, PROMPTER_NAME).expect("the worker");
    let monitor = Monitor::start(&h.bus, worker_name);
    let (session, _, _) = h.prompt(&HashMap::new());
    let before = monitor.seen().len();
    h.daemon.quit();
    let hide = wait_for(&h.events, WAIT, |e| {
        matches!(e, KeyringEvent::Prompt(Event::Hide { .. }))
    });
    assert_eq!(hide, Some(KeyringEvent::Prompt(Event::Hide { session })));
    thread::sleep(QUIET);
    let after: Vec<String> = monitor.seen().split_off(before);
    assert!(
        !after.iter().any(|m| m == READY || m == DONE),
        "no call after the daemon left: {after:?}"
    );
}

#[test]
fn a_ready_that_fails_ends_the_session() {
    let Some(h) = Harness::start("keyring-ready-fails", Seams::default(), Some(P0)) else {
        return;
    };
    assert_eq!(error_name(&h.daemon.begin(P0)), "normal");
    assert_eq!(error_name(&h.daemon.begin(P1)), "normal");
    let first = h.daemon.next(WAIT).expect("the refused PromptReady");
    assert_eq!(
        (member(&first), path(&first)),
        (READY.to_owned(), P0.to_owned())
    );
    // The refused session ended without PromptDone; the next one is ready.
    let second = h.daemon.next(WAIT).expect("the next session's PromptReady");
    assert_eq!(
        (member(&second), path(&second)),
        (READY.to_owned(), P1.to_owned())
    );
    assert!(
        h.daemon.next(QUIET).is_none(),
        "no PromptDone to the refused one"
    );
    let empty: HashMap<&str, Value<'_>> = HashMap::new();
    let performed = h
        .daemon
        .perform(P0, "password", &empty, "[sx-aes-1]\npublic=AA==\n");
    assert_eq!(error_name(&performed), "org.freedesktop.DBus.Error.Failed");
}

#[test]
fn a_reply_from_anyone_but_the_daemon_is_ignored() {
    let Some(bus) = PrivateBus::start("keyring-forged-reply") else {
        return;
    };
    let daemon = FakeDaemon::silent(&bus);
    let (_worker, events) = worker(bus.address(), Seams::default());
    assert!(status(&events, &Status::Owned), "the worker took the name");
    assert_eq!(error_name(&daemon.begin(P0)), "normal");
    let ready = daemon.next(WAIT).expect("a PromptReady");
    // A stranger answers the prompter's call in the daemon's place, by its
    // serial, while the daemon has not answered.
    let stranger = client(&bus, WAIT);
    stranger
        .reply_error(
            &ready.header(),
            "org.freedesktop.DBus.Error.Failed",
            &("forged",),
        )
        .expect("the forgery is sent");
    thread::sleep(QUIET);
    // The session lives: the daemon's prompt is still shown.
    let (_, _, theirs) = ready_body(&ready);
    let mut ours = generate().expect("a key");
    ours.receive(&theirs).expect("the prompter's public key");
    let empty: HashMap<&str, Value<'_>> = HashMap::new();
    let performed = daemon.perform(P0, "password", &empty, &ours.begin());
    assert_eq!(error_name(&performed), "normal");
    let (_, kind, _) = shown(&events);
    assert_eq!(kind, PromptKind::Password);
}

#[test]
fn retire_releases_the_name() {
    let Some(bus) = PrivateBus::start("keyring-retire") else {
        return;
    };
    let _daemon = FakeDaemon::start(&bus, true, None);
    let (first, first_events) = worker(bus.address(), Seams::default());
    assert!(status(&first_events, &Status::Owned));
    let (second, second_events) = worker(bus.address(), Seams::default());
    assert!(status(&second_events, &Status::Queued));
    first.retire().wait();
    assert!(status(&second_events, &Status::Owned));
    drop(second);
}

// ---- the real daemon ----------------------------------------------------------------------

/// gnome-keyring's daemon, killed by its pid when dropped.
struct RealDaemon(Child);

impl Drop for RealDaemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A temporary directory, removed when dropped.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The only environment the daemon and `secret-tool` see.
fn private_env(root: &Path, bus: &str) -> Vec<(&'static str, String)> {
    let at = |dir: &str| root.join(dir).display().to_string();
    vec![
        ("PATH", "/usr/bin".to_owned()),
        ("HOME", at("home")),
        ("XDG_DATA_HOME", at("data")),
        ("XDG_RUNTIME_DIR", at("run")),
        ("DBUS_SESSION_BUS_ADDRESS", bus.to_owned()),
    ]
}

/// Runs `secret-tool` with `args` and `input`, within `wait`: its exit
/// success and its output.
fn secret_tool(
    env: &[(&str, String)],
    args: &[&str],
    input: &str,
    wait: Duration,
) -> (bool, String) {
    let mut child = Command::new("/usr/bin/secret-tool")
        .args(args)
        .env_clear()
        .envs(env.iter().map(|(k, v)| (*k, v.as_str())))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("secret-tool starts");
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input.as_bytes());
    }
    let until = Instant::now() + wait;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < until => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                break;
            }
        }
    }
    match child.wait_with_output() {
        Ok(output) => {
            if !output.status.success() {
                eprintln!(
                    "secret-tool {args:?} failed: {}",
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            (
                output.status.success(),
                String::from_utf8_lossy(&output.stdout).into_owned(),
            )
        }
        Err(err) => panic!("secret-tool: {err}"),
    }
}

#[test]
fn gnome_keyring_daemon_creates_and_unlocks_through_the_shell() {
    let tools = [
        "/usr/bin/gnome-keyring-daemon",
        "/usr/bin/secret-tool",
        "/usr/bin/dbus-daemon",
    ];
    if let Some(missing) = tools.iter().find(|tool| !Path::new(tool).exists()) {
        eprintln!("{missing} is not installed: the keyring end-to-end test is skipped");
        return;
    }
    let Some(bus) = PrivateBus::start("keyring-e2e") else {
        return;
    };
    let root =
        TempDir(std::env::temp_dir().join(format!("celestina-keyring-e2e-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&root.0);
    for dir in ["home", "data", "run", "ctl"] {
        let path = root.0.join(dir);
        std::fs::create_dir_all(&path).expect("a temporary directory");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700))
            .expect("private permissions");
    }
    let env = private_env(&root.0, bus.address());
    let control = format!("--control-directory={}", root.0.join("ctl").display());

    // The shell's prompter first, answering by script.
    let names: Arc<Mutex<BTreeSet<String>>> = Arc::new(Mutex::new(BTreeSet::new()));
    let record = Arc::clone(&names);
    let seams = Seams {
        wiped: None,
        performed: Some(Arc::new(move |sent: Vec<String>| {
            if let Ok(mut names) = record.lock() {
                names.extend(sent);
            }
        })),
    };
    let (worker, events) = worker(bus.address(), seams);
    assert!(status(&events, &Status::Owned));
    let worker = Arc::new(worker);
    let shows: Arc<Mutex<Vec<(PromptKind, PromptText)>>> = Arc::new(Mutex::new(Vec::new()));
    let done = Arc::new(AtomicBool::new(false));
    let answering = {
        let worker = Arc::clone(&worker);
        let shows = Arc::clone(&shows);
        let done = Arc::clone(&done);
        thread::spawn(move || {
            while !done.load(Ordering::Acquire) {
                let Ok(event) = events.recv_timeout(Duration::from_millis(50)) else {
                    continue;
                };
                let KeyringEvent::Prompt(Event::Show {
                    session,
                    kind,
                    text,
                }) = event
                else {
                    continue;
                };
                let reply = match kind {
                    PromptKind::Confirm => Reply::Confirm { choice: None },
                    PromptKind::Password if !text.password_new && text.warning.is_empty() => {
                        Reply::Password {
                            secret: secret("wrong"),
                            choice: None,
                        }
                    }
                    PromptKind::Password => Reply::Password {
                        secret: secret("kat-pass-1"),
                        choice: None,
                    },
                };
                if let Ok(mut shows) = shows.lock() {
                    shows.push((kind, text));
                }
                worker.answer(session, reply);
            }
        })
    };

    let daemon = RealDaemon(
        Command::new("/usr/bin/gnome-keyring-daemon")
            .args(["--foreground", "--components=secrets", control.as_str()])
            .env_clear()
            .envs(env.iter().map(|(k, v)| (*k, v.as_str())))
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("gnome-keyring-daemon starts"),
    );
    let pid = daemon.0.id();
    eprintln!("gnome-keyring-daemon pid {pid} on {}", bus.address());
    let probe = client(&bus, Duration::from_secs(20));
    assert!(
        eventually(Duration::from_secs(10), || owner_of(
            &probe,
            "org.freedesktop.secrets"
        )
        .is_some()),
        "the daemon serves the secrets service"
    );
    assert!(owner_of(&probe, KEYRING_NAME).is_some());

    // Store: the daemon makes the default keyring and asks for its password.
    let started = Instant::now();
    let (stored, _) = secret_tool(
        &env,
        &["store", "--label=t", "k", "v"],
        "x",
        Duration::from_secs(20),
    );
    assert!(stored, "secret-tool store succeeded");
    eprintln!("store took {} ms", started.elapsed().as_millis());
    let keyrings = root.0.join("data").join("keyrings");
    let files: Vec<String> = std::fs::read_dir(&keyrings)
        .expect("the daemon's keyrings are in the temporary data dir")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    eprintln!("keyrings in {}: {files:?}", keyrings.display());
    let file = files
        .iter()
        .find(|f| f.ends_with(".keyring"))
        .expect("a keyring file");
    // gnome-keyring's encrypted format; a keyring stored without a
    // password is a text file that starts `[keyring]`.
    let stored = std::fs::read(keyrings.join(file)).expect("the keyring file");
    assert!(
        stored.starts_with(b"GnomeKeyring\n\r\0\n"),
        "the new keyring is encrypted"
    );

    // Lock the default collection from the test's own connection.
    let alias = probe
        .call_method(
            Some("org.freedesktop.secrets"),
            "/org/freedesktop/secrets",
            Some("org.freedesktop.Secret.Service"),
            "ReadAlias",
            &("default",),
        )
        .expect("ReadAlias");
    let collection: OwnedObjectPath = alias.body().deserialize().expect("a collection path");
    eprintln!("default collection {}", collection.as_str());
    let objects = vec![collection.clone()];
    probe
        .call_method(
            Some("org.freedesktop.secrets"),
            "/org/freedesktop/secrets",
            Some("org.freedesktop.Secret.Service"),
            "Lock",
            &(objects,),
        )
        .expect("Lock");

    // Look up: the daemon asks for the keyring's password; the script types a wrong password
    // first, then the right one when the warning comes.
    let started = Instant::now();
    let (found, output) = secret_tool(&env, &["lookup", "k", "v"], "", Duration::from_secs(20));
    eprintln!("lookup took {} ms", started.elapsed().as_millis());
    assert!(found, "secret-tool lookup succeeded");
    assert_eq!(output.trim_end(), "x");

    done.store(true, Ordering::Release);
    let _ = answering.join();
    let shows = shows.lock().map(|s| s.clone()).unwrap_or_default();
    for (kind, text) in &shows {
        eprintln!(
            "shown: {kind:?} new={} warning={:?} title={:?} message={:?} description={:?} choice={} continue={:?} cancel={:?}",
            text.password_new,
            text.warning,
            text.title,
            text.message,
            text.description,
            text.choice_offered,
            text.continue_label,
            text.cancel_label
        );
    }
    assert!(
        shows.iter().any(|(_, t)| t.password_new),
        "a new-keyring prompt"
    );
    // A non-empty new password has a strength above zero: the daemon must
    // not ask to store the keyring unencrypted.
    assert!(
        !shows.iter().any(|(kind, _)| *kind == PromptKind::Confirm),
        "no confirm after a non-empty new password"
    );
    assert!(
        shows
            .iter()
            .any(|(_, t)| !t.password_new && t.warning.is_empty()),
        "a prompt for the existing keyring"
    );
    assert!(
        shows
            .iter()
            .any(|(_, t)| !t.password_new && !t.warning.is_empty()),
        "that prompt again after the wrong password"
    );
    let names = names.lock().map(|n| n.clone()).unwrap_or_default();
    eprintln!("property names the daemon sent: {names:?}");
    for name in ["title", "description", "password-new", "warning"] {
        assert!(names.contains(name), "the daemon sent {name}: {names:?}");
    }
    drop(daemon);
    drop(probe);
    match Arc::try_unwrap(worker) {
        Ok(worker) => worker.retire().wait(),
        Err(_) => panic!("the answering thread still holds the worker"),
    }
}
