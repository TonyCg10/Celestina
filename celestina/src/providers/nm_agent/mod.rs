//! The shell's NetworkManager secret agent on the system bus (CEL-I-072; spec
//! `docs/superpowers/specs/2026-12-25-celestina-nm-secrets-design.md` §4.1,
//! §4.4–§4.6).
//!
//! **nm-agent-bus** ([`bus`]) owns the connection, registers with
//! NetworkManager, holds each `GetSecrets` until the loop answers it and
//! watches the activation an answer belongs to. **nm-agent-read** is the one
//! reader of its stream. **nm-agent-vpn** runs one VPN dialog ([`vpn`]).

mod bus;
mod reply;
#[cfg(test)]
mod tests;
mod vpn;

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use celestina_shell::display_text::{sanitise_display, Limit};
use celestina_shell::nm_secrets::{Ending, Request};
use zbus::blocking::Connection;

use crate::providers::{Reaper, Worker};

pub use reply::SecretReply;

/// The longest one of the worker's own bus calls may take.
const CALL_TIMEOUT: Duration = Duration::from_secs(10);
/// The longest connecting to the bus may take.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// How many messages the reading thread may hold for the bus thread.
const READ_AHEAD: usize = 64;
/// The most calls held at once; the loop's own queue is far smaller.
const MAX_LIVE: usize = 32;
/// How many answers may wait for the bus thread.
const ANSWERS: usize = 2 * MAX_LIVE;
/// How often the bus thread looks at the stop flags while nothing arrives.
const POLL: Duration = Duration::from_millis(100);
/// How long a stop lets the bus thread unregister and answer its held calls
/// before the connection is closed under it.
const STOP_GRACE: Duration = Duration::from_secs(1);
/// How long [`Drop`] waits for the bus thread (the shell's exit).
const STOP_WAIT: Duration = Duration::from_secs(2);
/// How long the reaper of [`NmAgentWorker::retire`] waits for the bus thread.
const REAP_WAIT: Duration = Duration::from_secs(5);
/// The most bytes of a published reason.
const MAX_REASON: usize = 240;

/// Which bus the agent is served on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NmAgentBus {
    /// The system bus: production.
    System,
    /// A bus at this address: tests, on a private bus.
    Address(String),
}

impl NmAgentBus {
    fn label(&self) -> &str {
        match self {
            Self::System => "system",
            Self::Address(address) => address,
        }
    }

    fn builder(&self) -> zbus::Result<zbus::blocking::connection::Builder<'static>> {
        match self {
            Self::System => zbus::blocking::connection::Builder::system(),
            Self::Address(address) => {
                zbus::blocking::connection::Builder::address(address.as_str())
            }
        }
    }
}

/// One held `GetSecrets`, numbered by the worker. Never a path or a serial of
/// the caller's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RequestId(u64);

#[cfg(test)]
impl RequestId {
    /// A request id the loop's tests hand out themselves.
    pub(crate) const fn for_test(n: u64) -> Self {
        Self(n)
    }
}

/// Where the worker stands with NetworkManager.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// NetworkManager takes the shell as an agent.
    Registered,
    /// NetworkManager is not running, or refused the registration; the worker
    /// waits for its next owner, or tries again.
    Unregistered,
    /// The worker could not start or ended on a fault, for this reason.
    Unavailable(String),
}

impl Status {
    /// Writes the status to the journal. A reason holds no caller's text.
    pub fn log(&self) {
        match self {
            Self::Registered => tracing::info!("nm-agent: registered with NetworkManager"),
            Self::Unregistered => tracing::info!("nm-agent: not registered with NetworkManager"),
            Self::Unavailable(why) => tracing::warn!("nm-agent: the agent is unavailable: {why}"),
        }
    }
}

/// What the loop is told by the worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NmAgentEvent {
    /// A request to show, its VPN fields included. Answer it with
    /// `answer` or `refuse`.
    Asked { id: RequestId, request: Request },
    /// The request ended without the card (NetworkManager withdrew it, or
    /// went). Any answer to it is dropped.
    Canceled { id: RequestId },
    /// The activation an answered request belonged to ended, connected or
    /// not: a card that waits for this connection path closes.
    Settled { path: String },
    /// A VPN whose plugin the shell cannot ask through; it was answered
    /// `NoSecrets`. `name` is the connection's, sanitised.
    Unsupported { name: Option<String> },
    /// Where the worker stands, sent when it changes.
    Status(Status),
}

impl NmAgentEvent {
    /// Writes the event to the journal: a request by its id only, since every
    /// text in it is the caller's.
    pub fn log(&self) {
        match self {
            Self::Status(status) => status.log(),
            Self::Asked { id, .. } => tracing::debug!(?id, "nm-agent: secrets are asked for"),
            Self::Canceled { id } => tracing::debug!(?id, "nm-agent: a request is withdrawn"),
            Self::Settled { .. } => tracing::debug!("nm-agent: an answered activation ended"),
            Self::Unsupported { .. } => {
                tracing::info!("nm-agent: a VPN has no dialog the shell can use");
            }
        }
    }
}

/// What the loop asks of the bus thread.
pub(crate) enum Command {
    /// The card's answer to a held request. A command that is dropped, by a
    /// full or a closed queue, wipes its secrets.
    Answer(RequestId, Result<SecretReply, Ending>),
    /// The held request is not going to be shown.
    Refuse(RequestId),
}

/// What the worker's handle and its bus thread share.
struct Shared {
    /// The connection, once the bus thread made it; the bus thread takes it
    /// back when it ends.
    connection: Mutex<Option<Connection>>,
    /// A stop was asked for.
    stopping: AtomicBool,
    /// Wakes the bus thread when an answer or the stop is queued.
    wake: Mutex<Option<SyncSender<bus::Input>>>,
}

impl Shared {
    fn connection(&self) -> MutexGuard<'_, Option<Connection>> {
        // A plain slot: a panic elsewhere leaves it usable.
        match self.connection.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn wake(&self) -> MutexGuard<'_, Option<SyncSender<bus::Input>>> {
        match self.wake.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn nudge(&self) {
        if let Some(wake) = self.wake().as_ref() {
            // A full queue holds messages: the bus thread looks again after
            // the next one, or within `POLL`.
            let _ = wake.try_send(bus::Input::Wake);
        }
    }

    /// Raises the stop, lets the bus thread answer its held calls for up to
    /// [`STOP_GRACE`], then closes the connection, which ends a call it may
    /// be blocked in, the reading thread's stream and the bus thread.
    fn stop(&self) {
        self.stopping.store(true, Ordering::Release);
        self.nudge();
        let until = Instant::now() + STOP_GRACE;
        while self.connection().is_some() && Instant::now() < until {
            thread::sleep(Duration::from_millis(10));
        }
        if let Some(connection) = self.connection().take() {
            let _ = connection.close();
        }
    }
}

type Publish = Box<dyn Fn(NmAgentEvent) -> bool + Send>;

/// How the bus thread is built.
struct Config {
    bus: NmAgentBus,
    dialogs: vpn::Dialogs,
    publish: Publish,
    answers: Receiver<Command>,
    shared: Arc<Shared>,
    shutdown: Arc<AtomicBool>,
}

/// The loop's handle on the agent: answers requests and stops the worker
/// when retired or dropped.
pub struct NmAgentWorker {
    answers: SyncSender<Command>,
    shared: Arc<Shared>,
    bus: Option<Worker>,
}

impl std::fmt::Debug for NmAgentWorker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("NmAgentWorker")
            .field("bus", &self.bus)
            .finish_non_exhaustive()
    }
}

impl NmAgentWorker {
    /// Starts the agent on `bus`, publishing through `publish`, which
    /// returns `false` once nobody listens. `shutdown` is the worker's own
    /// flag (joining raises it): a duty switched off must not stop the
    /// shell.
    ///
    /// # Errors
    ///
    /// The failure to start the bus thread.
    pub fn spawn(
        bus: NmAgentBus,
        publish: impl Fn(NmAgentEvent) -> bool + Send + 'static,
        shutdown: &Arc<AtomicBool>,
    ) -> io::Result<NmAgentWorker> {
        Self::spawn_with(bus, vpn::Dialogs::system(), Box::new(publish), shutdown)
    }

    fn spawn_with(
        bus: NmAgentBus,
        dialogs: vpn::Dialogs,
        publish: Publish,
        shutdown: &Arc<AtomicBool>,
    ) -> io::Result<NmAgentWorker> {
        let shared = Arc::new(Shared {
            connection: Mutex::new(None),
            stopping: AtomicBool::new(false),
            wake: Mutex::new(None),
        });
        let (answers, inbox) = mpsc::sync_channel(ANSWERS);
        let config = Config {
            bus,
            dialogs,
            publish,
            answers: inbox,
            shared: Arc::clone(&shared),
            shutdown: Arc::clone(shutdown),
        };
        let bus = Worker::spawn("nm-agent-bus", shutdown, move || bus::run(config))?;
        Ok(NmAgentWorker {
            answers,
            shared,
            bus: Some(bus),
        })
    }

    /// Hands the card's `answer` for `id` to the bus thread. An unknown or
    /// already ended `id` is ignored there and the secrets are wiped.
    pub fn answer(&self, id: RequestId, answer: Result<SecretReply, Ending>) {
        self.send(id, Command::Answer(id, answer));
    }

    /// Answers `NoSecrets` for `id`: the shell is locked, or its gate refused
    /// the card.
    pub fn refuse(&self, id: RequestId) {
        self.send(id, Command::Refuse(id));
    }

    fn send(&self, id: RequestId, command: Command) {
        match self.answers.try_send(command) {
            Ok(()) => self.shared.nudge(),
            Err(TrySendError::Full(_)) => {
                tracing::warn!(?id, "nm-agent: too many answers wait; this one is dropped");
            }
            Err(TrySendError::Disconnected(_)) => {
                tracing::debug!(?id, "nm-agent: the agent has ended; the answer is dropped");
            }
        }
    }

    /// Hands the stop to a reaper thread and returns at once: every held
    /// call is answered with an error, the agent is unregistered, the
    /// connection is closed and the bus thread is joined there, within
    /// [`REAP_WAIT`].
    pub fn retire(self) -> Reaper {
        Reaper::spawn("nm-agent", move || {
            let mut worker = self;
            if !worker.stop_and_join(REAP_WAIT) {
                tracing::warn!("nm-agent: the worker did not stop in time; it is left behind");
            }
        })
    }

    fn stop_and_join(&mut self, wait: Duration) -> bool {
        self.shared.stop();
        self.bus.take().is_none_or(|bus| bus.join_within(wait))
    }
}

impl Drop for NmAgentWorker {
    fn drop(&mut self) {
        if self.bus.is_some() {
            self.stop_and_join(STOP_WAIT);
        }
    }
}

/// `text`, cleaned and bounded for publishing: part of a reason is a bus
/// error's own text.
fn reason(text: &str) -> String {
    sanitise_display(text, Limit::new(MAX_REASON, MAX_REASON))
}
