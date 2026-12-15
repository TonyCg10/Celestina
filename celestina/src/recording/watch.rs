//! The recording watcher: Selenita's `State` and `Elapsed`, read from the
//! session bus off the event loop's thread, and the capsule's commands sent
//! back.
//!
//! Selenita serves `org.celestina.Selenita1` at its name's object path (the
//! name with its dots as slashes) under one of [`SELENITA_NAMES`]: the Qt build
//! under `org.celestina.Selenita`, which publishes no state, and the Rust build
//! under `org.celestina.SelenitaRust` until it replaces the Qt one.
//!
//! Three named threads, all stopped by the shell's shutdown flag:
//!
//! - **Reader** (`recording-signals`). Blocks on the connection's message
//!   stream and turns a `PropertiesChanged` of the interface or a change of
//!   owner of one of the names into a wake-up. It ends when the connection
//!   is closed.
//! - **Session** (`recording`). Connects, installs the match rules, reads, and
//!   reads again on every wake-up once the bus has been quiet for
//!   [`COALESCE`]. A reading asks the bus who owns each name (the shell never
//!   starts a service) and the first owner whose `GetAll` has a `State`
//!   publishes. The signal is never trusted for its values: it only says to
//!   read, from the name, so a peer cannot forge a recording. The session
//!   publishes only what changed.
//! - **Actions** (`recording-actions`). [`RecordingHandle::command`] queues a
//!   [`Command`] (at most [`COMMAND_QUEUE`] wait); this thread calls the
//!   publisher of the last reading, bounded by [`CALL_TIMEOUT`].
//!
//! **Absent is a state.** No Selenita, an unreachable bus or a failing read
//! all publish the idle default, and the session connects again after
//! [`RETRY`]. **Hostile input**: a `State` that is not a known word is idle, an
//! `Elapsed` of another type is 0.

use std::collections::HashMap;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use zbus::blocking::connection::Builder;
use zbus::blocking::fdo::{DBusProxy, PropertiesProxy};
use zbus::blocking::{Connection, MessageIterator, Proxy};
use zbus::message::Type as MessageType;
use zbus::names::{BusName, InterfaceName};
use zbus::zvariant::OwnedValue;
use zbus::MatchRule;

use super::{Command, Phase, Published};
use crate::providers::Worker;

/// The names a Selenita owns on the session bus, the Qt build's first. The
/// second goes when the Rust build becomes the installed one.
pub const SELENITA_NAMES: [&str; 2] = ["org.celestina.Selenita", "org.celestina.SelenitaRust"];
/// The interface that publishes the recording.
pub const INTERFACE: &str = "org.celestina.Selenita1";
/// The suite's activation interface, whose `Activate` raises the window.
const ACTIVATION_INTERFACE: &str = "org.celestina.Application1";
/// The longest one call to Selenita may take.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(2);
/// How often a blocked wait looks at the shutdown flag.
const POLL: Duration = Duration::from_millis(100);
/// The bus must be quiet this long before a burst of wake-ups is read.
const COALESCE: Duration = Duration::from_millis(30);
/// A burst that never goes quiet is read after this long anyway.
const MAX_COALESCE: Duration = Duration::from_millis(300);
/// How long the session waits before it connects again.
pub const RETRY: Duration = Duration::from_secs(5);
/// The commands that may wait for the action thread.
pub const COMMAND_QUEUE: usize = 8;

/// The object path a Selenita serves its interfaces at under `name`.
#[must_use]
pub fn object_path(name: &str) -> String {
    format!("/{}", name.replace('.', "/"))
}

/// The loop's side of the watcher: the command queue.
#[derive(Debug)]
pub struct RecordingHandle {
    commands: SyncSender<Command>,
}

impl RecordingHandle {
    /// Queues `command` for the publisher Selenita; false when the queue is
    /// full or the thread is gone (the press is then dropped and logged).
    pub fn command(&self, command: Command) -> bool {
        match self.commands.try_send(command) {
            Ok(()) => true,
            Err(err) => {
                tracing::warn!(?command, %err, "recording: the command was dropped");
                false
            }
        }
    }
}

/// Starts the session and action threads. `publish` takes each new reading
/// and returns false once the loop is gone.
///
/// # Errors
///
/// The failure to start a thread.
pub fn spawn(
    publish: impl Fn(Published) -> bool + Send + 'static,
    shutdown: &Arc<AtomicBool>,
) -> io::Result<(RecordingHandle, [Worker; 2])> {
    let publisher: Arc<Mutex<Option<usize>>> = Arc::new(Mutex::new(None));
    let (commands, queued) = mpsc::sync_channel(COMMAND_QUEUE);
    let session = {
        let (flag, publisher) = (Arc::clone(shutdown), Arc::clone(&publisher));
        Worker::spawn("recording", shutdown, move || {
            watch(&flag, &publisher, &publish);
        })?
    };
    let actions = {
        let flag = Arc::clone(shutdown);
        Worker::spawn("recording-actions", shutdown, move || {
            act(&flag, &publisher, &queued);
        })?
    };
    Ok((RecordingHandle { commands }, [session, actions]))
}

fn running(shutdown: &AtomicBool) -> bool {
    !shutdown.load(Ordering::Relaxed)
}

/// Sleeps `wait` in [`POLL`] slices; false when the shell stops meanwhile.
fn pause(shutdown: &AtomicBool, wait: Duration) -> bool {
    let end = Instant::now() + wait;
    while running(shutdown) {
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return true;
        }
        thread::sleep(left.min(POLL));
    }
    false
}

fn connect() -> zbus::Result<Connection> {
    Builder::session()?.method_timeout(CALL_TIMEOUT).build()
}

/// The rules whose messages wake the reader: a change of the interface's
/// properties, and a change of owner of each name.
fn match_rules() -> zbus::Result<Vec<MatchRule<'static>>> {
    let mut rules = vec![MatchRule::builder()
        .msg_type(MessageType::Signal)
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .arg(0, INTERFACE)?
        .build()];
    for name in SELENITA_NAMES {
        rules.push(
            MatchRule::builder()
                .msg_type(MessageType::Signal)
                .sender("org.freedesktop.DBus")?
                .interface("org.freedesktop.DBus")?
                .member("NameOwnerChanged")?
                .arg(0, name)?
                .build(),
        );
    }
    Ok(rules)
}

/// Whether `message` says the recording may have changed.
fn wakes(message: &zbus::Message) -> bool {
    let header = message.header();
    if header.message_type() != MessageType::Signal {
        return false;
    }
    match (
        header.interface().map(|i| i.as_str()),
        header.member().map(|m| m.as_str()),
    ) {
        (Some("org.freedesktop.DBus.Properties"), Some("PropertiesChanged")) => message
            .body()
            .deserialize::<(String, HashMap<String, OwnedValue>, Vec<String>)>()
            .is_ok_and(|(interface, _, _)| interface == INTERFACE),
        (Some("org.freedesktop.DBus"), Some("NameOwnerChanged")) => message
            .body()
            .deserialize::<(String, String, String)>()
            .is_ok_and(|(name, _, _)| SELENITA_NAMES.contains(&name.as_str())),
        _ => false,
    }
}

/// Turns the bus's messages into wake-ups until the connection closes.
fn reader(messages: MessageIterator, wake: &SyncSender<()>) {
    for message in messages {
        match message {
            Ok(message) if wakes(&message) => {
                if let Err(TrySendError::Disconnected(())) = wake.try_send(()) {
                    return;
                }
            }
            Ok(_) => {}
            Err(_) => return,
        }
    }
}

/// The session thread: connects, follows, and connects again after a loss.
fn watch(
    shutdown: &AtomicBool,
    publisher: &Mutex<Option<usize>>,
    publish: &dyn Fn(Published) -> bool,
) {
    let mut last: Option<Published> = None;
    let mut report = |next: Published| -> bool {
        *publisher.lock().unwrap_or_else(PoisonError::into_inner) = next.publisher;
        if last == Some(next) {
            return true;
        }
        last = Some(next);
        publish(next)
    };
    while running(shutdown) {
        match follow(shutdown, &mut report) {
            Ok(()) => return,
            Err(err) => {
                tracing::debug!(%err, "recording: the bus is not followed; trying again later");
                if !report(Published::default()) || !pause(shutdown, RETRY) {
                    return;
                }
            }
        }
    }
}

/// One connection's life: `Ok` when the shell stops or the loop is gone.
fn follow(shutdown: &AtomicBool, report: &mut dyn FnMut(Published) -> bool) -> zbus::Result<()> {
    let connection = connect()?;
    // The stream exists before the rules do, so no wake-up is missed.
    let messages = MessageIterator::from(&connection);
    let dbus = DBusProxy::new(&connection)?;
    for rule in match_rules()? {
        dbus.add_match_rule(rule)?;
    }
    let (wake, woken) = mpsc::sync_channel(1);
    let signals = thread::Builder::new()
        .name("recording-signals".to_owned())
        .spawn(move || reader(messages, &wake))
        .map_err(|err| zbus::Error::Failure(err.to_string()))?;
    let ended = serve(shutdown, &connection, &dbus, &woken, report);
    // Closing the connection ends the reader's stream.
    if let Err(err) = connection.close() {
        tracing::debug!(%err, "recording: closing the bus connection");
    }
    if signals.join().is_err() {
        tracing::error!("the recording signal reader panicked");
    }
    ended
}

fn serve(
    shutdown: &AtomicBool,
    connection: &Connection,
    dbus: &DBusProxy<'_>,
    woken: &Receiver<()>,
    report: &mut dyn FnMut(Published) -> bool,
) -> zbus::Result<()> {
    let mut read_now = true;
    while running(shutdown) {
        if read_now {
            let reading = read(connection, dbus)?;
            if !running(shutdown) || !report(reading) {
                return Ok(());
            }
            read_now = false;
        }
        match woken.recv_timeout(POLL) {
            Ok(()) => {
                settle(woken);
                read_now = true;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                return Err(zbus::Error::Failure("the signal reader ended".to_owned()));
            }
        }
    }
    Ok(())
}

/// Swallows the wake-ups of a burst.
fn settle(woken: &Receiver<()>) {
    let deadline = Instant::now() + MAX_COALESCE;
    while woken.recv_timeout(COALESCE).is_ok() {
        if Instant::now() >= deadline {
            break;
        }
    }
}

/// Who publishes and what: the first owned name whose properties have a
/// `State`. A name that fails to answer is skipped; the bus failing is an
/// error.
fn read(connection: &Connection, dbus: &DBusProxy<'_>) -> zbus::Result<Published> {
    for (index, name) in SELENITA_NAMES.into_iter().enumerate() {
        if !dbus.name_has_owner(BusName::try_from(name)?)? {
            continue;
        }
        let properties = PropertiesProxy::builder(connection)
            .destination(name)?
            .path(object_path(name))?
            .build()?;
        match properties.get_all(InterfaceName::try_from(INTERFACE)?) {
            Ok(all) => {
                if let Some(published) = parse(&all, index) {
                    return Ok(published);
                }
            }
            Err(err) => tracing::debug!(%name, %err, "recording: no state from this name"),
        }
    }
    Ok(Published::default())
}

/// The reading of `all`, from the name at `index`; `None` without a string
/// `State` (the Qt build).
pub(super) fn parse(all: &HashMap<String, OwnedValue>, index: usize) -> Option<Published> {
    let state = all.get("State").and_then(|v| <&str>::try_from(v).ok())?;
    let elapsed = all
        .get("Elapsed")
        .and_then(|v| u32::try_from(v).ok())
        .unwrap_or(0);
    Some(Published {
        phase: Phase::parse(state),
        elapsed,
        publisher: Some(index),
    })
}

/// The action thread: each command to the publisher of the last reading.
fn act(shutdown: &AtomicBool, publisher: &Mutex<Option<usize>>, queued: &Receiver<Command>) {
    let mut connection: Option<Connection> = None;
    while running(shutdown) {
        let command = match queued.recv_timeout(POLL) {
            Ok(command) => command,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let index = *publisher.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(name) = index.and_then(|i| SELENITA_NAMES.get(i).copied()) else {
            tracing::info!(
                ?command,
                "recording: no Selenita publishes; the command is dropped"
            );
            continue;
        };
        if connection.is_none() {
            connection = connect()
                .map_err(|err| tracing::warn!(%err, "recording: no bus for the command"))
                .ok();
        }
        let Some(bus) = connection.as_ref() else {
            continue;
        };
        if let Err(err) = call(bus, name, command) {
            tracing::warn!(?command, %name, %err, "recording: the command failed");
            // A broken connection is made again for the next command.
            connection = None;
        }
    }
}

/// The method `command` calls, on which interface.
#[must_use]
pub(super) fn method(command: Command) -> (&'static str, &'static str) {
    match command {
        Command::Pause => (INTERFACE, "Pause"),
        Command::Resume => (INTERFACE, "Resume"),
        Command::Stop => (INTERFACE, "StopRecording"),
        Command::Discard => (INTERFACE, "Discard"),
        Command::Raise => (ACTIVATION_INTERFACE, "Activate"),
    }
}

fn call(connection: &Connection, name: &str, command: Command) -> zbus::Result<()> {
    let (interface, member) = method(command);
    let proxy = Proxy::new(connection, name, object_path(name), interface)?;
    proxy.call::<_, _, ()>(member, &())
}
