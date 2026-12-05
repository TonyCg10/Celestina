//! The keyring prompter's session-bus side (CEL-I-047; plan
//! `docs/superpowers/plans/2026-12-04-celestina-keyring-prompter-plan.md`,
//! Task 3).
//!
//! gnome-keyring's daemon asks the session's system prompter for passwords
//! over gcr's private protocol. With the `keyring` duty on, the shell owns
//! [`PROMPTER_NAME`] and plays that prompter: the pure
//! [`Prompter`](celestina_shell::keyring::prompter::Prompter) decides, and
//! this module carries its steps to and from the bus.
//!
//! Two threads, started by [`KeyringWorker::spawn`]:
//!
//! - **keyring-bus** ([`bus`]) owns a dedicated connection that exports
//!   nothing and serves no interface. It follows the owner of
//!   [`KEYRING_NAME`] (seeded by `GetNameOwner` after the bus driver's
//!   `NameOwnerChanged` match is installed), queues for [`PROMPTER_NAME`]
//!   without replacing anyone, and answers the prompter calls it reads. A
//!   call whose sender is not that owner is answered `AccessDenied` from its
//!   header alone, before its body is read. Its own calls on the daemon's
//!   callback objects (`PromptReady`, `PromptDone`) go out with
//!   `NoAutoStart` and are not waited for: an error answer or none within
//!   [`CALL_TIMEOUT`] ends that session.
//! - **keyring-read** is the one reader of the connection's message stream
//!   and keeps only what the bus thread can act on (see [`bus`]), so a peer
//!   that floods the shell with anything else costs one header check each.
//!
//! The card answers through [`KeyringWorker::answer`]: the [`Reply`] moves
//! into a bounded queue and on to the bus thread, where a password is
//! written once into a wiped buffer, sealed for the daemon and dropped. The
//! password is never in a [`KeyringEvent`], in a log line or in a `Debug`.

mod bus;
#[cfg(test)]
mod tests;

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use celestina_shell::display_text::{sanitise_display, Limit};
use celestina_shell::keyring::prompter::{Event, SessionId};
#[cfg(doc)]
use celestina_shell::keyring::{KEYRING_NAME, PROMPTER_NAME};
use celestina_ui::Secret;
use zbus::blocking::Connection;

use crate::providers::{Reaper, Worker};

/// The longest a `PromptReady` or `PromptDone` may go unanswered before its
/// session is ended, and the longest one of the worker's own bus calls may
/// take.
pub const CALL_TIMEOUT: Duration = Duration::from_secs(10);
/// How many messages the reading thread may hold for the bus thread.
pub const READ_AHEAD: usize = 64;
/// How many card answers may wait for the bus thread.
pub const ANSWERS: usize = 4;
/// The longest connecting to the bus may take.
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(2);
/// How often the bus thread looks at the stop flags and the pending calls'
/// deadlines while nothing arrives.
pub const POLL: Duration = Duration::from_millis(100);
/// How long [`Drop`] waits for the bus thread (the shell's exit; the loop
/// uses [`KeyringWorker::retire`] instead).
pub const STOP_WAIT: Duration = Duration::from_secs(2);
/// How long the reaper of [`KeyringWorker::retire`] waits for the bus thread.
pub const REAP_WAIT: Duration = Duration::from_secs(5);
/// The most bytes of a reason (often a bus error's text) that is published.
pub const MAX_REASON: usize = 240;

/// Which bus the prompter is served on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyringBus {
    /// The session bus: production.
    Session,
    /// A bus at this address: tests, on a private bus.
    Address(String),
}

impl KeyringBus {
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

/// The card's answer to the prompt of one session. It may hold the
/// password: its `Debug` names the variant only, and it is moved, never
/// copied, until the bus thread seals it.
pub enum Reply {
    /// A password was given; `choice` is the checkbox, if shown.
    Password {
        secret: Secret,
        choice: Option<bool>,
    },
    /// A confirm was accepted; `choice` is the checkbox, if shown.
    Confirm { choice: Option<bool> },
    /// The prompt was refused: the daemon is told `no`.
    Cancel,
    /// The prompt was closed: the session ends.
    Dismiss,
}

impl std::fmt::Debug for Reply {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Password { .. } => "Password",
            Self::Confirm { .. } => "Confirm",
            Self::Cancel => "Cancel",
            Self::Dismiss => "Dismiss",
        })
    }
}

/// Where the worker stands with the prompter's name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// The shell owns [`PROMPTER_NAME`]: the daemon's prompts come here.
    Owned,
    /// Another prompter holds the name; the shell waits in the queue.
    Queued,
    /// The worker could not start or ended on a fault, for this reason.
    Unavailable(String),
    /// The name was taken away; the worker ended.
    Lost,
}

impl Status {
    /// Writes the status to the journal. A reason holds no secret and no
    /// caller's text.
    pub fn log(&self) {
        match self {
            Self::Owned => {
                tracing::info!("keyring: the prompter owns org.gnome.keyring.SystemPrompter")
            }
            Self::Queued => {
                tracing::info!("keyring: queued for the prompter name");
            }
            Self::Unavailable(why) => tracing::warn!("keyring: the prompter is unavailable: {why}"),
            Self::Lost => tracing::warn!("keyring: the prompter's name was lost"),
        }
    }
}

/// What the loop is told by the worker. A prompt's text is the daemon's,
/// sanitised; never a secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyringEvent {
    /// Show or take down a prompt.
    Prompt(Event),
    /// Where the worker stands with the name, sent when it changes.
    Status(Status),
}

impl KeyringEvent {
    /// Writes the event to the journal: a status in full, a prompt by its
    /// session only.
    pub fn log(&self) {
        match self {
            Self::Status(status) => status.log(),
            Self::Prompt(Event::Show { session, kind, .. }) => {
                tracing::debug!(?session, ?kind, "keyring: a prompt is shown");
            }
            Self::Prompt(Event::Hide { session }) => {
                tracing::debug!(?session, "keyring: a prompt is taken down");
            }
        }
    }
}

/// What the loop asks of the bus thread.
pub(crate) enum Command {
    /// The card's reply to `session`.
    Answer(SessionId, Reply),
}

/// What the worker's handle and its bus thread share.
struct Shared {
    /// The connection, once the bus thread made it: closed by the stop.
    connection: Mutex<Option<Connection>>,
    /// A stop was asked for.
    stopping: AtomicBool,
    /// Wakes the bus thread when an answer is queued, while it runs.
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

    /// Raises the stop and closes the connection, which ends the reading
    /// thread's stream and with it the bus thread.
    fn stop(&self) {
        self.stopping.store(true, Ordering::Release);
        if let Some(connection) = self.connection().take() {
            let _ = connection.close();
        }
    }
}

type Publish = Box<dyn Fn(KeyringEvent) -> bool + Send>;

/// How the bus thread is built.
struct Config {
    bus: KeyringBus,
    publish: Publish,
    answers: Receiver<Command>,
    shared: Arc<Shared>,
    shutdown: Arc<AtomicBool>,
    #[cfg(test)]
    seams: tests::Seams,
}

/// The loop's handle on the prompter: answers prompts and stops the worker
/// when retired or dropped.
pub struct KeyringWorker {
    answers: SyncSender<Command>,
    shared: Arc<Shared>,
    bus: Option<Worker>,
}

impl std::fmt::Debug for KeyringWorker {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("KeyringWorker")
            .field("bus", &self.bus)
            .finish_non_exhaustive()
    }
}

impl KeyringWorker {
    /// Starts the prompter on `bus`, publishing through `publish`, which
    /// returns `false` once nobody listens. `shutdown` is the worker's own
    /// flag (joining raises it): a duty switched off must not stop the
    /// shell.
    ///
    /// # Errors
    ///
    /// The failure to start the bus thread.
    pub fn spawn(
        bus: KeyringBus,
        publish: impl Fn(KeyringEvent) -> bool + Send + 'static,
        shutdown: &Arc<AtomicBool>,
    ) -> io::Result<KeyringWorker> {
        Self::start(
            bus,
            Box::new(publish),
            shutdown,
            #[cfg(test)]
            tests::Seams::default(),
        )
    }

    fn start(
        bus: KeyringBus,
        publish: Publish,
        shutdown: &Arc<AtomicBool>,
        #[cfg(test)] seams: tests::Seams,
    ) -> io::Result<KeyringWorker> {
        let shared = Arc::new(Shared {
            connection: Mutex::new(None),
            stopping: AtomicBool::new(false),
            wake: Mutex::new(None),
        });
        let (answers, inbox) = mpsc::sync_channel(ANSWERS);
        let config = Config {
            bus,
            publish,
            answers: inbox,
            shared: Arc::clone(&shared),
            shutdown: Arc::clone(shutdown),
            #[cfg(test)]
            seams,
        };
        let bus = Worker::spawn("keyring-bus", shutdown, move || bus::run(config))?;
        Ok(KeyringWorker {
            answers,
            shared,
            bus: Some(bus),
        })
    }

    /// Hands the card's `reply` for `session` to the bus thread. A full or
    /// closed queue drops it, and a password in it is wiped by its `Drop`.
    pub fn answer(&self, session: SessionId, reply: Reply) {
        match self.answers.try_send(Command::Answer(session, reply)) {
            Ok(()) => {
                if let Some(wake) = self.shared.wake().as_ref() {
                    // A full queue holds messages: the answer is taken
                    // after the next one.
                    let _ = wake.try_send(bus::Input::Wake);
                }
            }
            Err(TrySendError::Full(Command::Answer(_, reply))) => {
                tracing::warn!(reply = ?reply, "keyring: too many answers wait; this one is dropped");
            }
            Err(TrySendError::Disconnected(_)) => {
                tracing::debug!("keyring: the prompter has ended; the answer is dropped");
            }
        }
    }

    /// Hands the stop to a reaper thread and returns at once: the connection
    /// is closed (the name goes back to the bus, the daemon's sessions end
    /// with it) and the bus thread is joined there, within [`REAP_WAIT`].
    pub fn retire(self) -> Reaper {
        Reaper::spawn("keyring", move || {
            let mut worker = self;
            if !worker.stop_and_join(REAP_WAIT) {
                tracing::warn!("keyring: the worker did not stop in time; it is left behind");
            }
        })
    }

    fn stop_and_join(&mut self, wait: Duration) -> bool {
        self.shared.stop();
        self.bus.take().is_none_or(|bus| bus.join_within(wait))
    }
}

impl Drop for KeyringWorker {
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
