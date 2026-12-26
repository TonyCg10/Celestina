//! The portal access backend's session-bus worker (CEL-I-071): owns
//! `org.freedesktop.impl.portal.desktop.celestina-shell` and holds each
//! `AccessDialog` call from xdg-desktop-portal until the card answers it.
//!
//! Spec `docs/superpowers/specs/2026-12-25-celestina-portal-access-design.md`
//! §4.1, §4.6; plan Task 2. Two threads, started by [`AccessWorker::spawn`]:
//!
//! - **access-bus** ([`bus`]) owns a dedicated connection that exports
//!   nothing and serves no object server. It follows the owner of
//!   [`PORTAL_NAME`] and queues for [`BUS_NAME`] without replacing anyone. A
//!   call whose sender is not that owner is answered `AccessDenied` from its
//!   header alone. A valid `AccessDialog` is parsed into the pure
//!   [`Request`](celestina_shell::access::Request) on this thread (the
//!   `.desktop` name read included), held by a [`RequestId`] and published.
//! - **access-read** is the one reader of the connection's stream and keeps
//!   only what the bus thread can act on.
//!
//! Every ending that is not a person's answer reaches xdp as a D-Bus error:
//! xdp stores "no" for any other response (spec F4).

mod bus;
#[cfg(test)]
mod tests;

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use celestina_shell::access::{Reply, Request};
use celestina_shell::display_text::{sanitise_display, Limit};
use zbus::blocking::Connection;

use crate::providers::{Reaper, Worker};

/// The backend's well-known name, named by the `.portal` file.
pub const BUS_NAME: &str = "org.freedesktop.impl.portal.desktop.celestina-shell";
/// The object xdp calls the backend on.
pub const PATH: &str = "/org/freedesktop/portal/desktop";
/// The backend interface served.
pub const INTERFACE: &str = "org.freedesktop.impl.portal.Access";
/// The interface xdp calls `Close` on, at a request's handle.
pub const REQUEST_INTERFACE: &str = "org.freedesktop.impl.portal.Request";
/// The frontend's name: its owner is the only caller obeyed.
pub const PORTAL_NAME: &str = "org.freedesktop.portal.Desktop";
/// Every request handle xdp may give starts with this.
pub const HANDLE_PREFIX: &str = "/org/freedesktop/portal/desktop/request/";
/// The longest one of the worker's own bus calls may take.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(10);
/// How many messages the reading thread may hold for the bus thread.
pub const READ_AHEAD: usize = 64;
/// The most calls held at once; more are answered with an error unseen. The
/// loop's own queue (`MAX_QUEUED`) is far smaller, so a correct xdp never
/// reaches it.
pub const MAX_LIVE: usize = 32;
/// How many card answers may wait for the bus thread: one per held call.
pub const ANSWERS: usize = 2 * MAX_LIVE;
/// The longest connecting to the bus may take.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// How often the bus thread looks at the stop flags while nothing arrives.
pub const POLL: Duration = Duration::from_millis(100);
/// How long a stop lets the bus thread answer its held calls before the
/// connection is closed under it.
pub const STOP_GRACE: Duration = Duration::from_secs(1);
/// How long [`Drop`] waits for the bus thread (the shell's exit; the loop
/// uses [`AccessWorker::retire`] instead).
pub const STOP_WAIT: Duration = Duration::from_secs(2);
/// How long the reaper of [`AccessWorker::retire`] waits for the bus thread.
pub const REAP_WAIT: Duration = Duration::from_secs(5);
/// The most bytes of a reason (often a bus error's text) that is published.
pub const MAX_REASON: usize = 240;

/// The error xdp gets for every ending that is not a person's answer.
pub const ERROR_FAILED: &str = "org.freedesktop.DBus.Error.Failed";
/// The error a caller that is not xdp gets.
pub const ERROR_ACCESS_DENIED: &str = "org.freedesktop.DBus.Error.AccessDenied";
/// The error for a body that does not have the method's signature.
pub const ERROR_INVALID_ARGS: &str = "org.freedesktop.DBus.Error.InvalidArgs";

/// Which bus the backend is served on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccessBus {
    /// The session bus: production.
    Session,
    /// A bus at this address: tests, on a private bus.
    Address(String),
}

impl AccessBus {
    /// Which bus this is, for the journal.
    fn label(&self) -> &str {
        match self {
            Self::Session => "session",
            Self::Address(address) => address,
        }
    }

    fn builder(&self) -> zbus::Result<zbus::blocking::connection::Builder<'static>> {
        match self {
            Self::Session => zbus::blocking::connection::Builder::session(),
            Self::Address(address) => {
                zbus::blocking::connection::Builder::address(address.as_str())
            }
        }
    }
}

/// One held request, assigned by the worker. Never xdp's handle, so nothing
/// the caller chose names a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RequestId(u64);

#[cfg(test)]
impl RequestId {
    /// A request id the loop's tests hand out themselves.
    pub(crate) const fn for_test(n: u64) -> Self {
        Self(n)
    }
}

/// Where the worker stands with [`BUS_NAME`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// The shell owns [`BUS_NAME`]: xdp's access requests come here.
    Owned,
    /// Another backend holds the name; the shell waits in the queue.
    Queued,
    /// The worker could not start or ended on a fault, for this reason.
    Unavailable(String),
    /// The name was taken away; the worker ended.
    Lost,
}

impl Status {
    /// Writes the status to the journal. A reason holds no caller's text.
    pub fn log(&self) {
        match self {
            Self::Owned => tracing::info!("access: the backend owns {BUS_NAME}"),
            Self::Queued => tracing::info!("access: queued for the backend name"),
            Self::Unavailable(why) => tracing::warn!("access: the backend is unavailable: {why}"),
            Self::Lost => tracing::warn!("access: the backend's name was lost"),
        }
    }
}

/// What the loop is told by the worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccessEvent {
    /// A request to show; answer it with [`AccessWorker::answer`].
    Open { id: RequestId, request: Request },
    /// The request ended without the card: xdp closed it, its caller went,
    /// or the worker ended. Any answer to it is dropped.
    Closed { id: RequestId },
    /// Where the worker stands with the name, sent when it changes.
    Status(Status),
}

impl AccessEvent {
    /// Writes the event to the journal: a status in full, a request by its
    /// id only (its text is the caller's).
    pub fn log(&self) {
        match self {
            Self::Status(status) => status.log(),
            Self::Open { id, .. } => tracing::debug!(?id, "access: a request is opened"),
            Self::Closed { id } => tracing::debug!(?id, "access: a request is closed"),
        }
    }
}

/// What the loop asks of the bus thread.
pub(crate) enum Command {
    /// The card's reply to a held request.
    Answer(RequestId, Reply),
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

type Publish = Box<dyn Fn(AccessEvent) -> bool + Send>;

/// How the bus thread is built.
struct Config {
    bus: AccessBus,
    publish: Publish,
    answers: Receiver<Command>,
    shared: Arc<Shared>,
    shutdown: Arc<AtomicBool>,
}

/// The loop's handle on the backend: answers requests and stops the worker
/// when retired or dropped.
pub struct AccessWorker {
    answers: SyncSender<Command>,
    shared: Arc<Shared>,
    bus: Option<Worker>,
}

impl std::fmt::Debug for AccessWorker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AccessWorker")
            .field("bus", &self.bus)
            .finish_non_exhaustive()
    }
}

impl AccessWorker {
    /// Starts the backend on `bus`, publishing through `publish`, which
    /// returns `false` once nobody listens. `shutdown` is the worker's own
    /// flag (joining raises it): a duty switched off must not stop the
    /// shell.
    ///
    /// # Errors
    ///
    /// The failure to start the bus thread.
    pub fn spawn(
        bus: AccessBus,
        publish: impl Fn(AccessEvent) -> bool + Send + 'static,
        shutdown: &Arc<AtomicBool>,
    ) -> io::Result<AccessWorker> {
        let shared = Arc::new(Shared {
            connection: Mutex::new(None),
            stopping: AtomicBool::new(false),
            wake: Mutex::new(None),
        });
        let (answers, inbox) = mpsc::sync_channel(ANSWERS);
        let config = Config {
            bus,
            publish: Box::new(publish),
            answers: inbox,
            shared: Arc::clone(&shared),
            shutdown: Arc::clone(shutdown),
        };
        let bus = Worker::spawn("access-bus", shutdown, move || bus::run(config))?;
        Ok(AccessWorker {
            answers,
            shared,
            bus: Some(bus),
        })
    }

    /// Hands the card's `reply` for `id` to the bus thread. An unknown or
    /// already closed `id` is ignored there.
    pub fn answer(&self, id: RequestId, reply: Reply) {
        match self.answers.try_send(Command::Answer(id, reply)) {
            Ok(()) => self.shared.nudge(),
            Err(TrySendError::Full(_)) => {
                tracing::warn!(?id, "access: too many answers wait; this one is dropped");
            }
            Err(TrySendError::Disconnected(_)) => {
                tracing::debug!(?id, "access: the backend has ended; the answer is dropped");
            }
        }
    }

    /// Hands the stop to a reaper thread and returns at once: every held
    /// call is answered with an error, the connection is closed (the name
    /// goes back to the bus) and the bus thread is joined there, within
    /// [`REAP_WAIT`].
    pub fn retire(self) -> Reaper {
        Reaper::spawn("access", move || {
            let mut worker = self;
            if !worker.stop_and_join(REAP_WAIT) {
                tracing::warn!("access: the worker did not stop in time; it is left behind");
            }
        })
    }

    fn stop_and_join(&mut self, wait: Duration) -> bool {
        self.shared.stop();
        self.bus.take().is_none_or(|bus| bus.join_within(wait))
    }
}

impl Drop for AccessWorker {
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
