// Adapted from `celestina-qt/src/provider_adapter/notifications.rs` at
// c7fb0b5d8a48ace14d3f7e1184aa4f780d90f413 (the bus half; the halted original
// is read-only and was not edited). Changed: the state machine is
// `celestina_shell::notifications` behind one mutex owned by this worker
// instead of a process-wide static; the JSON frame is replaced by a typed
// `NotificationsSnapshot` sent into the loop; the clock is the pausable one,
// so hovering the banner stack holds expiry; the panel's string verbs are the
// typed `NotificationsCommand` over a bounded queue; a taken name is never
// asked for again; the owner of a taken name is described; signals are
// declared on the interface; the `#[allow]` on the interface is gone.

//! The session's notification server, when the session does not already have
//! one (design §5.5, §5.6).
//!
//! This is the bus half of [`celestina_shell::notifications`]: it turns a
//! `Notify` call into an [`Incoming`], hands it to the state machine and
//! reports back what the machine decided. Every rule about identity, expiry,
//! bounds and caps lives there; nothing is decided here.
//!
//! The name is claimed **only when it is free**. A shell that took
//! `org.freedesktop.Notifications` from a running server would silently break
//! every notification the person still depends on. So the object is served
//! first and the name is then requested with `DoNotQueue` alone: no
//! replacement, no queueing to inherit it later, and no second request. Any
//! answer but `PrimaryOwner` means this provider serves nothing this session;
//! it says who does ([`NotificationsEvent::Owner`]) and idles until shutdown.
//!
//! One worker ([`spawn`]) owns the connection, the machine and a
//! [`PausableClock`]. It takes [`NotificationsCommand`]s from a queue of
//! [`COMMAND_QUEUE`], expires deadlines every [`TICK`], emits the
//! specification's signals, and publishes a whole [`NotificationsSnapshot`]
//! whenever the state changed: at once after a batch of commands, and at the
//! next tick after a bus call, so a burst of `Notify` calls is one snapshot.

use super::{notification_owners, notification_picture};
use std::collections::HashMap;
use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use celestina_core::live_hint;
use celestina_shell::bounded::bounded;
use celestina_shell::notifications::{
    capabilities, CloseReason, Closed, Incoming, Notification, Notifications, Origin,
    PausableClock, ShellOrigin, Urgency, MAX_ICON_CHARS,
};
use celestina_wayland::Sender;
use zbus::blocking::{connection::Builder, fdo::DBusProxy, Connection};
use zbus::fdo::{RequestNameFlags, RequestNameReply};
use zbus::message::Header;
use zbus::names::BusName;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedValue;

use crate::message::Message;
use crate::providers::Worker;

/// The session's notification name.
pub const BUS_NAME: &str = "org.freedesktop.Notifications";
/// Where the server is served.
pub const OBJECT_PATH: &str = "/org/freedesktop/Notifications";
/// The specification's interface.
pub const INTERFACE: &str = "org.freedesktop.Notifications";
/// How many commands may wait for the worker. A person cannot click faster
/// than the worker drains; a full queue is a stuck worker, and the command
/// is refused rather than queued behind it.
pub const COMMAND_QUEUE: usize = 32;
/// How often deadlines are checked. A banner leaving a quarter of a second
/// late is imperceptible; a thread waking more often is not free.
pub const TICK: Duration = Duration::from_millis(250);
/// The longest unique name an owner description carries.
const MAX_UNIQUE_NAME_CHARS: usize = 64;
/// The longest process name an owner description carries; the kernel keeps
/// 15 bytes of it.
const MAX_COMM_CHARS: usize = 16;
/// How many bytes of `/proc/<pid>/comm` are read.
const MAX_COMM_BYTES: u64 = 64;

/// The hint of a level (volume, brightness), whose `value` is no progress.
const SYNCHRONOUS_HINT: &str = "x-canonical-private-synchronous";
/// The hint `calisto-session` puts on a notice about one application: its key in Calisto.
const APP_HINT: &str = "x-calisto-app";
/// The action of such a notice that opens Barita on that application.
const VIEW_ACTION: &str = "view";
/// The longest application key kept, in bytes: what `barita --app` accepts.
const MAX_APP_KEY_BYTES: usize = 512;
/// The hint `calisto-session` puts on a notice about a part of Calisto that is no application.
const AREA_HINT: &str = "x-calisto-area";
/// The only area read: its notice's «Ver» opens Barita on the quarantine.
const QUARANTINE_AREA: &str = "quarantine";
/// What `barita` is started with for that notice.
pub const QUARANTINE_ARGS: [&str; 2] = ["--area", QUARANTINE_AREA];

/// Where the «Ver» of a notice of Calisto leads.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ViewRoute {
    App(String),
    Quarantine,
}

/// What the loop is told about notifications.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotificationsEvent {
    /// Who holds the notifications name: `None` when this shell does, else a
    /// description of the holder (`":1.42 (noctalia)"`, or only the unique
    /// name when its process cannot be read). Sent once, after the claim.
    Owner(Option<String>),
    /// The whole state, sent whenever it changed.
    Snapshot(NotificationsSnapshot),
    /// What became of a notice the shell posted itself: told to the loop,
    /// never to the bus.
    Shell(ShellNoticeEvent),
    /// The person pressed «Ver» on a notice of Calisto about this application:
    /// the loop starts Barita on it.
    ViewApp(String),
    /// The person pressed «Ver» on a notice of Calisto about its quarantine:
    /// the loop starts Barita on it.
    ViewQuarantine,
}

/// What happened to a notice of the shell's own, for its producer to answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShellNoticeEvent {
    /// The person pressed one of its actions. The notice stays: the
    /// producer answers with a `Post` of the same origin or a `CloseOwn`.
    Invoked { origin: ShellOrigin, key: String },
    /// It ended: dismissed, expired or withdrawn by its producer. A `Post`
    /// that replaces it is not an end.
    Closed {
        origin: ShellOrigin,
        reason: CloseReason,
    },
}

/// Everything the banners and the Notifications page draw.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NotificationsSnapshot {
    /// What may interrupt now, newest first. While quiet, only critical ones.
    pub toasts: Vec<Notification>,
    /// Every live notification, newest last.
    pub live: Vec<Notification>,
    /// The page's share of the history, newest first.
    pub history: Vec<Notification>,
    /// Whether toasts are withheld.
    pub quiet: bool,
    /// How many the person has not seen.
    pub unread: usize,
    /// The wall-clock time, in Unix milliseconds, at which the worker's
    /// clock read zero: a notification's `posted_ms` plus this is when it
    /// arrived (off by the time the stack spent paused by hovering).
    /// Zero when unknown.
    pub epoch_unix_ms: u64,
}

/// What the Island asks of the server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotificationsCommand {
    /// The person dismissed one notification.
    Close(u32),
    /// The person took one notification off the list, live or finished.
    Remove(u32),
    /// The person pressed one of its actions: the key the producer offered.
    Invoke(u32, String),
    /// The person cleared the stack.
    DismissAll,
    /// Do not disturb on or off.
    SetQuiet(bool),
    /// How long, in milliseconds, a progress nobody declared an activity
    /// lasts after its last update.
    SetProgressIdle(u32),
    /// Empty the list in one step: close what is live (`Dismissed`), then
    /// forget what has ended, so no snapshot shows the half-way state.
    Clear,
    /// The pointer entered (`true`) or left the banner stack; expiry is held
    /// while it rests there.
    Hover(bool),
    /// The person looked at the page.
    MarkRead,
    /// The shell's own notice (the polkit prompt could not be shown, or is
    /// cooling down): posted like a `Notify` call, so it is a banner that
    /// takes no keyboard. Boxed: it would size every command.
    Post(Box<Incoming>),
    /// A shell producer withdraws its own notice (reason `Requested`).
    CloseOwn(ShellOrigin),
}

/// The handle the loop sends commands through.
#[derive(Clone, Debug)]
pub struct NotificationsProvider {
    commands: SyncSender<NotificationsCommand>,
}

impl NotificationsProvider {
    /// A handle and the queue it feeds, [`COMMAND_QUEUE`] deep: what the
    /// worker serves, and what a test reads the commands from.
    #[must_use]
    pub fn channel() -> (NotificationsProvider, Receiver<NotificationsCommand>) {
        let (commands, queue) = mpsc::sync_channel(COMMAND_QUEUE);
        (NotificationsProvider { commands }, queue)
    }

    /// Queues `command` without waiting.
    ///
    /// # Errors
    ///
    /// Returns the command when the queue is full or the worker serves
    /// nothing (another program holds the name, or it stopped).
    pub fn send(&self, command: NotificationsCommand) -> Result<(), NotificationsCommand> {
        self.commands.try_send(command).map_err(|err| match err {
            TrySendError::Full(command) | TrySendError::Disconnected(command) => command,
        })
    }
}

/// Which bus the server is served on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bus {
    /// The session bus: production.
    Session,
    /// A bus at this address: tests, on a private bus.
    Address(String),
}

impl Bus {
    fn builder(&self) -> zbus::Result<Builder<'static>> {
        match self {
            Self::Session => Builder::session(),
            Self::Address(address) => Builder::address(address.as_str()),
        }
    }
}

/// Starts the notification server on the session bus, publishing into the
/// loop.
///
/// # Errors
///
/// The failure to start the worker thread.
pub fn spawn(
    sender: Sender<Message>,
    shutdown: &Arc<AtomicBool>,
) -> io::Result<(NotificationsProvider, Worker)> {
    spawn_on(
        Bus::Session,
        move |event| sender.send(Message::Notifications(event)).is_ok(),
        shutdown,
    )
}

/// [`spawn`] on `bus`, publishing through `publish`, which returns `false`
/// once nobody listens (the worker then stops).
///
/// # Errors
///
/// The failure to start the worker thread.
pub fn spawn_on(
    bus: Bus,
    publish: impl FnMut(NotificationsEvent) -> bool + Send + 'static,
    shutdown: &Arc<AtomicBool>,
) -> io::Result<(NotificationsProvider, Worker)> {
    let (provider, queue) = NotificationsProvider::channel();
    let flag = Arc::clone(shutdown);
    let worker = Worker::spawn("notifications", shutdown, move || {
        run(&bus, publish, queue, &flag);
    })?;
    Ok((provider, worker))
}

/// What the server owes the bus after a change.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Signal {
    Closed(Closed),
    Action {
        id: u32,
        key: String,
    },
    /// Owed to the loop, not to the bus: a notice of the shell's own.
    Shell(ShellNoticeEvent),
    /// Owed to the loop: Barita opens on what the notice named.
    View(ViewRoute),
}

/// The machine, its clock and whether a snapshot is owed. Every method takes
/// the real milliseconds since the worker started, so it runs without a
/// clock in tests.
#[derive(Debug)]
struct Core {
    machine: Notifications,
    clock: PausableClock,
    dirty: bool,
    /// See [`NotificationsSnapshot::epoch_unix_ms`].
    epoch_unix_ms: u64,
    /// Shell notices a post pushed out into the history, owed their end;
    /// a bus `Notify` cannot publish, so the next command or tick does.
    evicted: Vec<ShellOrigin>,
    /// Where «Ver» leads, for each live bus notice whose hints named a valid place.
    routes: HashMap<u32, ViewRoute>,
    /// Ends found outside the worker's own thread, owed to the bus.
    owed: Vec<Signal>,
    /// Senders of new activities, still to be looked for on the bus: one that
    /// left before its `Notify` was handled is not announced again.
    unverified: Vec<String>,
}

impl Core {
    /// A core that owes its first, empty snapshot.
    fn new() -> Self {
        Self {
            machine: Notifications::new(),
            clock: PausableClock::new(),
            dirty: true,
            epoch_unix_ms: unix_now_ms(),
            evicted: Vec::new(),
            routes: HashMap::new(),
            owed: Vec::new(),
            unverified: Vec::new(),
        }
    }

    /// Posts a bus notice with the place its hints named, if any. The map keeps only live
    /// notices, so a hostile producer cannot grow it past the stack.
    fn post_from_bus(
        &mut self,
        incoming: &Incoming,
        route: Option<ViewRoute>,
        real_ms: u64,
    ) -> u32 {
        let known = |core: &Self, name: &str| {
            let live = core.machine.live();
            live.iter().any(|n| n.sender.as_deref() == Some(name))
        };
        let sender = incoming.sender.as_ref().filter(|_| incoming.live);
        let new_sender = sender.filter(|name| !known(self, name));
        let id = self.post(incoming, real_ms);
        if let Some(name) = new_sender {
            self.unverified.push(name.clone());
        }
        match route {
            Some(route) => self.routes.insert(id, route),
            None => self.routes.remove(&id),
        };
        let live: Vec<u32> = self.machine.live().iter().map(|entry| entry.id).collect();
        self.routes.retain(|id, _| live.contains(id));
        id
    }

    /// Posts one notice. A post may push a live shell notice, or the shell's
    /// newcomer itself, out into the history (the stack is full of sticky
    /// ones): its producer is owed the end, as for any other, so it is kept
    /// for [`Core::take_evicted`]. The
    /// one the post replaced in place keeps its origin, so it is not among
    /// them.
    fn post(&mut self, incoming: &Incoming, real_ms: u64) -> u32 {
        let now = self.clock.now_ms(real_ms);
        self.dirty = true;
        let before = self.origins();
        let id = self.machine.post(incoming, now);
        let live = self.machine.live();
        // A slot published again is live again: its owed end is void. A
        // newcomer that went straight to the history is owed its end.
        if let Origin::Shell(published) = incoming.origin {
            self.evicted.retain(|owed| *owed != published);
            if !live.iter().any(|entry| entry.origin == incoming.origin) {
                self.evicted.push(published);
            }
        }
        self.evicted
            .extend(before.into_iter().filter_map(|(_, origin)| match origin {
                Origin::Shell(shell) if !live.iter().any(|entry| entry.origin == origin) => {
                    Some(shell)
                }
                Origin::Shell(_) | Origin::Bus => None,
            }));
        id
    }

    /// The ends owed to shell notices that posts pushed out.
    fn take_evicted(&mut self) -> Vec<Signal> {
        self.evicted
            .drain(..)
            .map(|origin| {
                Signal::Shell(ShellNoticeEvent::Closed {
                    origin,
                    reason: CloseReason::Undefined,
                })
            })
            .collect()
    }

    fn close(&mut self, id: u32, reason: CloseReason) -> Option<Closed> {
        let closed = self.machine.close(id, reason);
        self.dirty |= closed.is_some();
        closed
    }

    /// A bus client's `CloseNotification`: only a bus notice can be closed
    /// this way, a shell notice is its producer's.
    fn close_from_bus(&mut self, id: u32) -> Option<Closed> {
        match self.machine.origin_of(id) {
            Some(Origin::Bus) => self.close(id, CloseReason::Requested),
            Some(Origin::Shell(_)) | None => None,
        }
    }

    /// `sender` left the bus: the activities it declared end, and the next
    /// tick says so.
    fn close_owner(&mut self, sender: &str) {
        let closed = self.machine.close_owner(sender);
        self.dirty |= !closed.is_empty();
        self.owed.extend(closed.into_iter().map(Signal::Closed));
    }

    /// The senders whose activities began since the last call.
    fn take_unverified(&mut self) -> Vec<String> {
        std::mem::take(&mut self.unverified)
    }

    /// Whether pressing an action of `id` leaves it where it is: an activity
    /// goes on, and a resident notice asked for it.
    fn stays(&self, id: u32) -> bool {
        self.machine
            .live()
            .iter()
            .any(|entry| entry.id == id && (entry.is_live() || entry.resident))
    }

    /// Who posted each live notice, to tell the end of a shell notice from
    /// the end of a bus one once the machine has forgotten the difference.
    fn origins(&self) -> Vec<(u32, Origin)> {
        self.machine
            .live()
            .iter()
            .map(|entry| (entry.id, entry.origin))
            .collect()
    }

    /// The signal owed for one end: the loop's for a shell notice, the
    /// bus's for any other.
    fn ended(origins: &[(u32, Origin)], closed: Closed) -> Signal {
        let origin = origins
            .iter()
            .find_map(|(id, origin)| (*id == closed.id).then_some(*origin));
        match origin {
            Some(Origin::Shell(origin)) => Signal::Shell(ShellNoticeEvent::Closed {
                origin,
                reason: closed.reason,
            }),
            Some(Origin::Bus) | None => Signal::Closed(closed),
        }
    }

    fn command(&mut self, command: NotificationsCommand, real_ms: u64) -> Vec<Signal> {
        match command {
            NotificationsCommand::Close(id) => {
                let origins = self.origins();
                self.close(id, CloseReason::Dismissed)
                    .map(|closed| Self::ended(&origins, closed))
                    .into_iter()
                    .collect()
            }
            NotificationsCommand::Remove(id) => {
                let origins = self.origins();
                let before = self.machine.live().len() + self.machine.history().len();
                let closed = self.machine.remove(id);
                // A history entry has no close to report, but it is gone.
                self.dirty |= self.machine.live().len() + self.machine.history().len() != before;
                closed
                    .map(|closed| Self::ended(&origins, closed))
                    .into_iter()
                    .collect()
            }
            NotificationsCommand::Invoke(id, key) => {
                // A key the producer never offered is never sent on its
                // behalf.
                if !self.machine.accepts_action(id, &key) {
                    tracing::debug!(id, "an action the notification does not offer");
                    return Vec::new();
                }
                if let Some(Origin::Shell(origin)) = self.machine.origin_of(id) {
                    // The producer answers; the bus knows nothing of it.
                    return vec![Signal::Shell(ShellNoticeEvent::Invoked { origin, key })];
                }
                let route = (key == VIEW_ACTION)
                    .then(|| self.routes.get(&id).cloned())
                    .flatten();
                let mut signals = vec![Signal::Action { id, key }];
                if !self.stays(id) {
                    self.routes.remove(&id);
                    signals.extend(self.close(id, CloseReason::Dismissed).map(Signal::Closed));
                }
                signals.extend(route.map(Signal::View));
                signals
            }
            NotificationsCommand::DismissAll => {
                let origins = self.origins();
                let closed = self.machine.dismiss_all();
                self.dirty |= !closed.is_empty();
                closed
                    .into_iter()
                    .map(|closed| Self::ended(&origins, closed))
                    .collect()
            }
            NotificationsCommand::SetQuiet(quiet) => {
                self.dirty |= self.machine.is_quiet() != quiet;
                self.machine.set_quiet(quiet);
                Vec::new()
            }
            NotificationsCommand::SetProgressIdle(ms) => {
                self.machine.set_progress_idle(ms.into());
                self.dirty = true;
                Vec::new()
            }
            NotificationsCommand::Clear => {
                let origins = self.origins();
                let closed = self.machine.dismiss_all();
                self.dirty |= !closed.is_empty() || !self.machine.history().is_empty();
                self.machine.clear_history();
                closed
                    .into_iter()
                    .map(|closed| Self::ended(&origins, closed))
                    .collect()
            }
            NotificationsCommand::Hover(hovered) => {
                self.clock.set_paused(real_ms, hovered);
                Vec::new()
            }
            NotificationsCommand::MarkRead => {
                self.dirty |= self.machine.mark_read();
                Vec::new()
            }
            NotificationsCommand::Post(notice) => {
                self.post(&notice, real_ms);
                self.take_evicted()
            }
            NotificationsCommand::CloseOwn(origin) => {
                let closed = self.machine.close_shell(origin, CloseReason::Requested);
                self.dirty |= closed.is_some();
                closed
                    .map(|closed| {
                        Signal::Shell(ShellNoticeEvent::Closed {
                            origin,
                            reason: closed.reason,
                        })
                    })
                    .into_iter()
                    .collect()
            }
        }
    }

    fn tick(&mut self, real_ms: u64) -> Vec<Signal> {
        let now = self.clock.now_ms(real_ms);
        let origins = self.origins();
        let expired = self.machine.expire(now);
        self.dirty |= !expired.is_empty();
        let mut signals = self.take_evicted();
        signals.append(&mut self.owed);
        signals.extend(
            expired
                .into_iter()
                .map(|closed| Self::ended(&origins, closed)),
        );
        signals
    }

    /// The snapshot owed since the last one, if any.
    fn take_snapshot(&mut self) -> Option<NotificationsSnapshot> {
        let epoch_unix_ms = self.epoch_unix_ms;
        std::mem::take(&mut self.dirty).then(|| NotificationsSnapshot {
            epoch_unix_ms,
            ..snapshot(&self.machine)
        })
    }
}

/// The machine's state as the loop receives it.
pub(crate) fn snapshot(machine: &Notifications) -> NotificationsSnapshot {
    NotificationsSnapshot {
        toasts: machine.toasts().into_iter().rev().cloned().collect(),
        live: machine.live().to_vec(),
        history: machine.history().to_vec(),
        quiet: machine.is_quiet(),
        unread: machine.unread(),
        epoch_unix_ms: 0,
    }
}

/// The wall clock in Unix milliseconds (0 before the epoch).
fn unix_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// The core, whatever a panicking holder left behind: every operation on it
/// leaves it consistent, so a poisoned lock is still usable.
fn lock(core: &Mutex<Core>) -> MutexGuard<'_, Core> {
    match core.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Milliseconds since `started`, the worker's own monotonic clock.
fn real_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Reads the `value` hint, whatever integer type the producer used.
fn progress_of(hints: &HashMap<String, OwnedValue>) -> Option<i64> {
    let value = hints.get("value")?;
    i32::try_from(value)
        .map(i64::from)
        .or_else(|_| u32::try_from(value).map(i64::from))
        .or_else(|_| u8::try_from(value).map(i64::from))
        .or_else(|_| i64::try_from(value))
        .ok()
}

/// Reads the flag `name`: a boolean, or the integer some producers send.
fn flag_of(hints: &HashMap<String, OwnedValue>, name: &str) -> bool {
    hints.get(name).is_some_and(|value| {
        bool::try_from(value).unwrap_or_else(|_| i32::try_from(value).is_ok_and(|n| n != 0))
    })
}

/// Reads the `urgency` hint. Anything that is not a byte leaves the urgency
/// normal.
fn urgency_of(hints: &HashMap<String, OwnedValue>) -> Urgency {
    hints
        .get("urgency")
        .and_then(|value| u8::try_from(value).ok())
        .map_or(Urgency::Normal, Urgency::from_hint)
}

/// Reads the `image-path` hint (or its older `image_path` spelling) as text.
/// A path too long for the machine to accept is not copied at all.
fn image_of(hints: &HashMap<String, OwnedValue>) -> Option<String> {
    hints
        .get("image-path")
        .or_else(|| hints.get("image_path"))
        .and_then(|value| <&str>::try_from(value).ok())
        // A char is at most four bytes, so a longer text has more chars than
        // the machine keeps; it would refuse it.
        .filter(|path| path.len() <= MAX_ICON_CHARS * 4)
        .map(ToOwned::to_owned)
}

/// Reads the `desktop-entry` hint as text no longer than the machine keeps.
fn desktop_entry_of(hints: &HashMap<String, OwnedValue>) -> Option<String> {
    hints
        .get("desktop-entry")
        .and_then(|value| <&str>::try_from(value).ok())
        .filter(|id| id.len() <= MAX_ICON_CHARS * 4)
        .map(ToOwned::to_owned)
}

/// Reads the `x-calisto-app` hint: a text of at most [`MAX_APP_KEY_BYTES`] bytes with no control
/// character, else nothing. The key only ever reaches `barita --app` as one argument.
fn calisto_app_of(hints: &HashMap<String, OwnedValue>) -> Option<String> {
    hints
        .get(APP_HINT)
        .and_then(|value| <&str>::try_from(value).ok())
        .filter(|key| {
            !key.is_empty() && key.len() <= MAX_APP_KEY_BYTES && !key.chars().any(char::is_control)
        })
        .map(ToOwned::to_owned)
}

/// Where the «Ver» of a notice with these hints leads: the application, when the hint names a
/// valid one; else the quarantine, when the area hint is that word and nothing else.
fn view_route_of(hints: &HashMap<String, OwnedValue>) -> Option<ViewRoute> {
    calisto_app_of(hints).map(ViewRoute::App).or_else(|| {
        hints
            .get(AREA_HINT)
            .and_then(|value| <&str>::try_from(value).ok())
            .filter(|area| *area == QUARANTINE_AREA)
            .map(|_| ViewRoute::Quarantine)
    })
}

/// Describes the holder of the name: its unique name, and its process name
/// when one was read.
fn owner_description(unique: &str, comm: Option<&str>) -> String {
    let unique = bounded(unique, MAX_UNIQUE_NAME_CHARS);
    let comm = comm
        .map(|comm| {
            comm.chars()
                .filter(|c| !c.is_control())
                .collect::<String>()
                .trim()
                .to_owned()
        })
        .filter(|comm| !comm.is_empty());
    match comm {
        Some(comm) => format!("{unique} ({})", bounded(&comm, MAX_COMM_CHARS)),
        None => unique,
    }
}

/// The process name of `pid`, bounded, when it can be read.
fn read_comm(pid: u32) -> Option<String> {
    let file = std::fs::File::open(format!("/proc/{pid}/comm")).ok()?;
    let mut comm = String::new();
    file.take(MAX_COMM_BYTES).read_to_string(&mut comm).ok()?;
    Some(comm)
}

/// Asks the bus who holds the name. `?` when the bus will not say (the
/// holder left between the refusal and the question).
fn describe_holder(connection: &Connection) -> String {
    let unique = DBusProxy::new(connection).and_then(|proxy| {
        let unique = proxy.get_name_owner(BusName::from_static_str(BUS_NAME)?)?;
        let pid = BusName::try_from(unique.as_str())
            .ok()
            .and_then(|owner| proxy.get_connection_unix_process_id(owner).ok());
        Ok((unique, pid))
    });
    match unique {
        Ok((unique, pid)) => {
            let comm = pid.and_then(read_comm);
            owner_description(unique.as_str(), comm.as_deref())
        }
        Err(err) => {
            tracing::debug!(%err, "asking who owns {BUS_NAME}");
            "?".to_owned()
        }
    }
}

/// The served interface. It holds no state of its own: every method is a
/// translation into the core and back.
struct Server {
    core: Arc<Mutex<Core>>,
    started: Instant,
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Server {
    /// The specification's `Notify`. Returns the id the notification is
    /// known by, which is `replaces_id` when that named something still
    /// live. The texts zbus decoded are moved into the machine, never copied
    /// whole: it keeps a bounded prefix of each.
    fn notify(
        &self,
        app_name: String,
        replaces_id: u32,
        app_icon: String,
        summary: String,
        body: String,
        actions: Vec<String>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
        #[zbus(header)] header: Header<'_>,
    ) -> u32 {
        let route = view_route_of(&hints);
        // Decoded before the lock, on this thread, never on the loop's.
        let image = image_of(&hints);
        let sent = notification_picture::sent(&hints, image.as_deref(), &app_icon);
        let incoming = Incoming {
            picture: sent.picture,
            icon_picture: sent.icon_picture,
            last_picture: sent.last_picture,
            desktop_entry: desktop_entry_of(&hints),
            progress: progress_of(&hints),
            transient: flag_of(&hints, "transient"),
            live: flag_of(&hints, live_hint::HINT),
            resident: flag_of(&hints, "resident"),
            synchronous: hints.contains_key(SYNCHRONOUS_HINT),
            sender: header.sender().map(|name| name.as_str().to_owned()),
            app_name,
            replaces_id,
            app_icon,
            summary,
            body,
            actions,
            urgency: urgency_of(&hints),
            image,
            expire_timeout,
            ..Incoming::default()
        };
        lock(&self.core).post_from_bus(&incoming, route, real_ms(self.started))
    }

    /// The specification's `CloseNotification`. A producer withdrawing its
    /// own notification is `Requested`, which is not the person having dealt
    /// with it. An id that is not live is answered without a signal.
    async fn close_notification(
        &self,
        id: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        let closed = lock(&self.core).close_from_bus(id);
        if let Some(closed) = closed {
            if let Err(err) =
                Self::notification_closed(&emitter, closed.id, closed.reason as u32).await
            {
                tracing::debug!(%err, "emitting NotificationClosed");
            }
        }
    }

    /// What the machine admits it can do.
    fn get_capabilities(&self) -> Vec<String> {
        capabilities()
            .iter()
            .map(|entry| (*entry).to_owned())
            .collect()
    }

    /// Name, vendor, version, specification version.
    fn get_server_information(&self) -> (String, String, String, String) {
        (
            "Celestina".to_owned(),
            "celestina".to_owned(),
            env!("CARGO_PKG_VERSION").to_owned(),
            "1.2".to_owned(),
        )
    }

    /// A notification ended, with the specification's reason.
    #[zbus(signal)]
    async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    /// A person pressed one of a notification's actions.
    #[zbus(signal)]
    async fn action_invoked(
        emitter: &SignalEmitter<'_>,
        id: u32,
        action_key: &str,
    ) -> zbus::Result<()>;
}

/// What asking for the name ended in.
enum Claim {
    /// This shell is the session's notification server.
    Owned(Connection),
    /// Somebody else is; the description of the holder.
    Taken(String),
    /// The bus could not be reached or served.
    Failed(zbus::Error),
}

/// Serves the object, then asks for the name once, only if it is free. A
/// connection that does not end up owning the name is dropped on return,
/// taking the served object with it: nothing is served under its unique
/// name either.
fn claim(bus: &Bus, core: &Arc<Mutex<Core>>, started: Instant) -> Claim {
    let server = Server {
        core: Arc::clone(core),
        started,
    };
    let built = bus
        .builder()
        .and_then(|builder| builder.serve_at(OBJECT_PATH, server))
        .and_then(Builder::build);
    let connection = match built {
        Ok(connection) => connection,
        Err(err) => return Claim::Failed(err),
    };
    // No ReplaceExisting and no queueing. A name somebody else holds comes
    // back as a plain reply from the bus or as an error from zbus; both mean
    // the same, and neither is a reason to ask again.
    match connection.request_name_with_flags(BUS_NAME, RequestNameFlags::DoNotQueue.into()) {
        Ok(RequestNameReply::PrimaryOwner) => Claim::Owned(connection),
        Ok(_) | Err(zbus::Error::NameTaken) => Claim::Taken(describe_holder(&connection)),
        Err(err) => Claim::Failed(err),
    }
}

/// Sends each signal where it is owed: the bus's to the bus, a shell
/// notice's to the loop. Whether the loop still listens.
fn deliver(
    connection: &Connection,
    publish: &mut impl FnMut(NotificationsEvent) -> bool,
    signals: Vec<Signal>,
) -> bool {
    for signal in signals {
        let sent = match signal {
            Signal::Shell(event) => {
                if !publish(NotificationsEvent::Shell(event)) {
                    return false;
                }
                continue;
            }
            Signal::View(route) => {
                let event = match route {
                    ViewRoute::App(app) => NotificationsEvent::ViewApp(app),
                    ViewRoute::Quarantine => NotificationsEvent::ViewQuarantine,
                };
                if !publish(event) {
                    return false;
                }
                continue;
            }
            Signal::Closed(closed) => connection.emit_signal(
                Option::<&str>::None,
                OBJECT_PATH,
                INTERFACE,
                "NotificationClosed",
                &(closed.id, closed.reason as u32),
            ),
            Signal::Action { id, key } => connection.emit_signal(
                Option::<&str>::None,
                OBJECT_PATH,
                INTERFACE,
                "ActionInvoked",
                &(id, key.as_str()),
            ),
        };
        if let Err(err) = sent {
            tracing::debug!(%err, "emitting a notification signal");
        }
    }
    true
}

fn run(
    bus: &Bus,
    mut publish: impl FnMut(NotificationsEvent) -> bool,
    queue: Receiver<NotificationsCommand>,
    shutdown: &AtomicBool,
) {
    let started = Instant::now();
    let core = Arc::new(Mutex::new(Core::new()));
    let connection = match claim(bus, &core, started) {
        Claim::Owned(connection) => connection,
        Claim::Taken(holder) => {
            tracing::info!("{holder} serves {BUS_NAME}; this shell serves no notifications");
            // Commands to a server that serves nothing fail at the sender.
            drop(queue);
            if publish(NotificationsEvent::Owner(Some(holder))) {
                while !shutdown.load(Ordering::Acquire) {
                    thread::sleep(TICK);
                }
            }
            return;
        }
        Claim::Failed(err) => {
            tracing::warn!(%err, "the notification server cannot use the bus");
            return;
        }
    };
    let owners = notification_owners::watch(&connection, {
        let core = Arc::clone(&core);
        move |gone| lock(&core).close_owner(gone)
    });
    if let Err(err) = &owners {
        tracing::warn!(%err, "live notifications will not end when their sender leaves the bus");
    }
    if publish(NotificationsEvent::Owner(None)) {
        serve(&connection, &core, started, &mut publish, &queue, shutdown);
    }
    if let Err(err) = connection.release_name(BUS_NAME) {
        tracing::debug!(%err, "releasing {BUS_NAME}");
    }
    // The watch holds the connection too: closing it ends its thread.
    if let Err(err) = connection.close() {
        tracing::debug!(%err, "closing the notifications connection");
    }
    if let Ok(watch) = owners {
        watch.join_within(Duration::from_secs(1));
    }
}

fn serve(
    connection: &Connection,
    core: &Mutex<Core>,
    started: Instant,
    publish: &mut impl FnMut(NotificationsEvent) -> bool,
    queue: &Receiver<NotificationsCommand>,
    shutdown: &AtomicBool,
) {
    let mut queue_open = true;
    let mut next_tick = Instant::now() + TICK;
    while !shutdown.load(Ordering::Acquire) {
        let wait = next_tick.saturating_duration_since(Instant::now());
        let received = if queue_open {
            match queue.recv_timeout(wait) {
                Ok(command) => Some(command),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => {
                    // The loop dropped its handle; time still passes.
                    queue_open = false;
                    None
                }
            }
        } else {
            thread::sleep(wait);
            None
        };
        if let Some(command) = received {
            let mut held = lock(core);
            let mut signals = held.command(command, real_ms(started));
            // What else is already queued joins the same snapshot; bounded,
            // so a flood cannot keep the worker from its tick.
            for more in queue.try_iter().take(COMMAND_QUEUE) {
                signals.extend(held.command(more, real_ms(started)));
            }
            drop(held);
            if !deliver(connection, publish, signals) {
                return;
            }
        }
        if Instant::now() >= next_tick {
            let senders = lock(core).take_unverified();
            for sender in senders {
                if !notification_owners::is_on_bus(connection, &sender) {
                    lock(core).close_owner(&sender);
                }
            }
            let signals = lock(core).tick(real_ms(started));
            if !deliver(connection, publish, signals) {
                return;
            }
            next_tick = Instant::now() + TICK;
        }
        let owed = lock(core).take_snapshot();
        if let Some(snapshot) = owed {
            if !publish(NotificationsEvent::Snapshot(snapshot)) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use celestina_shell::notifications::{NoticeSource, MAX_ACTIONS, MAX_BODY_CHARS, MAX_HISTORY};
    use zbus::zvariant::Value;

    fn hint(key: &str, value: Value<'static>) -> HashMap<String, OwnedValue> {
        let mut hints = HashMap::new();
        match OwnedValue::try_from(value) {
            Ok(value) => hints.insert(key.to_owned(), value),
            Err(err) => panic!("a hint: {err}"),
        };
        hints
    }

    fn incoming(summary: &str, urgency: Urgency, expire_timeout: i32) -> Incoming {
        Incoming {
            app_name: "Test".to_owned(),
            summary: summary.to_owned(),
            urgency,
            expire_timeout,
            ..Incoming::default()
        }
    }

    fn with_action(summary: &str, key: &str) -> Incoming {
        Incoming {
            actions: vec![key.to_owned(), "Label".to_owned()],
            ..incoming(summary, Urgency::Normal, 0)
        }
    }

    fn closed(id: u32, reason: CloseReason) -> Signal {
        Signal::Closed(Closed { id, reason })
    }

    #[test]
    fn an_urgency_hint_is_read_and_anything_else_is_normal() {
        assert_eq!(urgency_of(&hint("urgency", 0u8.into())), Urgency::Low);
        assert_eq!(urgency_of(&hint("urgency", 2u8.into())), Urgency::Critical);
        assert_eq!(urgency_of(&hint("urgency", 7u8.into())), Urgency::Normal);
        assert_eq!(
            urgency_of(&hint("urgency", Value::from("critical"))),
            Urgency::Normal
        );
        assert_eq!(urgency_of(&HashMap::new()), Urgency::Normal);
    }

    #[test]
    fn only_an_image_path_is_read_as_text_and_pixels_are_ignored() {
        assert_eq!(
            image_of(&hint("image-path", Value::from("/usr/share/a.png"))),
            Some("/usr/share/a.png".to_owned())
        );
        assert_eq!(
            image_of(&hint("image_path", Value::from("dialog-information"))),
            Some("dialog-information".to_owned())
        );
        assert_eq!(
            image_of(&hint("image-data", Value::from(vec![1u8, 2, 3]))),
            None
        );
        assert_eq!(image_of(&hint("image-path", Value::from(7u32))), None);
        // Too long for the machine to keep: never copied.
        let long = "a".repeat(MAX_ICON_CHARS * 4 + 1);
        assert_eq!(image_of(&hint("image-path", Value::from(long))), None);
    }

    #[test]
    fn an_owner_is_described_by_unique_name_and_process() {
        assert_eq!(
            owner_description(":1.42", Some("noctalia\n")),
            ":1.42 (noctalia)"
        );
        assert_eq!(owner_description(":1.42", None), ":1.42");
        assert_eq!(owner_description(":1.42", Some(" \n")), ":1.42");
        assert_eq!(
            owner_description(":1.7", Some("a\u{1b}[31mb")),
            ":1.7 (a[31mb)"
        );
        let long = "x".repeat(200);
        let described = owner_description(&long, Some(&long));
        assert!(described.chars().count() <= MAX_UNIQUE_NAME_CHARS + MAX_COMM_CHARS + 3);
    }

    #[test]
    fn the_snapshot_carries_toasts_newest_first_and_quiet_keeps_critical() {
        let mut machine = Notifications::new();
        let low = machine.post(&incoming("low", Urgency::Low, -1), 0);
        let critical = machine.post(&incoming("critical", Urgency::Critical, -1), 1);
        let ids = |list: &[Notification]| list.iter().map(|n| n.id).collect::<Vec<_>>();

        let shown = snapshot(&machine);
        assert_eq!(ids(&shown.toasts), vec![critical, low]);
        assert_eq!(ids(&shown.live), vec![low, critical]);
        assert_eq!(shown.unread, 2);
        assert!(!shown.quiet);

        machine.set_quiet(true);
        let quiet = snapshot(&machine);
        assert_eq!(ids(&quiet.toasts), vec![critical]);
        assert_eq!(quiet.live.len(), 2);
        assert!(quiet.quiet);

        for n in 0..(MAX_HISTORY + 5) {
            let id = machine.post(&incoming(&format!("n{n}"), Urgency::Normal, 0), 2);
            machine.close(id, CloseReason::Dismissed);
        }
        assert_eq!(snapshot(&machine).history.len(), MAX_HISTORY);
    }

    #[test]
    fn the_calisto_app_hint_is_text_without_controls_and_bounded() {
        let read = |value: Value<'static>| calisto_app_of(&hint(APP_HINT, value));
        assert_eq!(
            read(Value::from("exe:/usr/bin/x")),
            Some("exe:/usr/bin/x".to_owned())
        );
        let longest = "k".repeat(MAX_APP_KEY_BYTES);
        assert_eq!(read(Value::from(longest.clone())), Some(longest));
        assert_eq!(read(Value::from("k".repeat(MAX_APP_KEY_BYTES + 1))), None);
        assert_eq!(read(Value::from("")), None);
        assert_eq!(read(Value::from("a\nb")), None);
        assert_eq!(read(Value::from("a\u{1b}[31m")), None);
        assert_eq!(read(Value::from(7u32)), None);
        assert_eq!(calisto_app_of(&HashMap::new()), None);
    }

    #[test]
    fn view_asks_for_one_launch_with_the_key_and_other_actions_for_none() {
        let notice = Incoming {
            actions: vec![
                VIEW_ACTION.to_owned(),
                "View".to_owned(),
                "other".to_owned(),
                "Other".to_owned(),
            ],
            ..incoming("new destination", Urgency::Normal, 0)
        };
        let mut core = Core::new();
        let id = core.post_from_bus(
            &notice,
            Some(ViewRoute::App("user:a@b.service".to_owned())),
            0,
        );
        let other = core.command(NotificationsCommand::Invoke(id, "other".to_owned()), 1);
        assert!(!other.iter().any(|s| matches!(s, Signal::View(_))));

        let id = core.post_from_bus(
            &notice,
            Some(ViewRoute::App("user:a@b.service".to_owned())),
            2,
        );
        let view = core.command(NotificationsCommand::Invoke(id, VIEW_ACTION.to_owned()), 3);
        assert_eq!(
            view,
            vec![
                Signal::Action {
                    id,
                    key: VIEW_ACTION.to_owned()
                },
                closed(id, CloseReason::Dismissed),
                Signal::View(ViewRoute::App("user:a@b.service".to_owned())),
            ]
        );

        // A notice without the hint, or whose hint was refused, launches nothing.
        let id = core.post_from_bus(&notice, None, 4);
        let none = core.command(NotificationsCommand::Invoke(id, VIEW_ACTION.to_owned()), 5);
        assert!(!none.iter().any(|s| matches!(s, Signal::View(_))));
    }

    #[test]
    fn the_area_hint_is_read_only_as_the_word_quarantine() {
        let read = |value: Value<'static>| view_route_of(&hint(AREA_HINT, value));
        assert_eq!(read(Value::from("quarantine")), Some(ViewRoute::Quarantine));
        let long = "quarantine".repeat(100);
        for other in [
            "",
            "Quarantine",
            "quarantine ",
            "quarantine\n",
            "scans",
            &long,
        ] {
            assert_eq!(read(Value::from(other.to_owned())), None, "{other:?}");
        }
        assert_eq!(read(Value::from(7u32)), None);
        assert_eq!(read(Value::from(true)), None);
        assert_eq!(view_route_of(&HashMap::new()), None);
    }

    #[test]
    fn a_valid_app_hint_wins_and_a_refused_one_leaves_the_area() {
        let both = |app: &'static str| {
            let mut hints = hint(APP_HINT, Value::from(app));
            hints.extend(hint(AREA_HINT, Value::from("quarantine")));
            view_route_of(&hints)
        };
        assert_eq!(
            both("exe:/usr/bin/x"),
            Some(ViewRoute::App("exe:/usr/bin/x".to_owned()))
        );
        assert_eq!(both("a\nb"), Some(ViewRoute::Quarantine));
    }

    #[test]
    fn view_on_a_quarantine_notice_asks_for_the_quarantine() {
        // Calisto posts a detection as critical: it stays up, and «Ver» works an hour later.
        for (urgency, pressed_at) in [(Urgency::Normal, 1), (Urgency::Critical, 3_600_000)] {
            let notice = Incoming {
                actions: vec![VIEW_ACTION.to_owned(), "View".to_owned()],
                ..incoming("found", urgency, -1)
            };
            let mut core = Core::new();
            let id = core.post_from_bus(&notice, Some(ViewRoute::Quarantine), 0);
            assert!(core.tick(pressed_at).is_empty(), "{urgency:?}");
            let press = NotificationsCommand::Invoke(id, VIEW_ACTION.to_owned());
            let view = core.command(press, pressed_at);
            assert_eq!(view.last(), Some(&Signal::View(ViewRoute::Quarantine)));
        }
        assert_eq!(QUARANTINE_ARGS, ["--area", "quarantine"]);
    }

    #[test]
    fn the_kept_keys_never_outnumber_the_live_notices() {
        let mut core = Core::new();
        for n in 0..200 {
            let notice = incoming(&format!("n{n}"), Urgency::Normal, 0);
            core.post_from_bus(&notice, Some(ViewRoute::App(format!("exe:/{n}"))), n);
        }
        assert!(core.routes.len() <= core.machine.live().len());
    }

    #[test]
    fn the_first_snapshot_carries_the_wall_clock_epoch() {
        let mut core = Core::new();
        let first = core.take_snapshot();
        assert!(first.is_some_and(|s| s.epoch_unix_ms > 0));
    }

    #[test]
    fn a_snapshot_is_owed_only_after_a_change() {
        let mut core = Core::new();
        assert!(core.take_snapshot().is_some(), "the first, empty one");
        assert!(core.take_snapshot().is_none());
        assert!(core.tick(10).is_empty());
        assert!(core.take_snapshot().is_none());
        assert!(core
            .command(NotificationsCommand::Hover(true), 10)
            .is_empty());
        assert!(core.take_snapshot().is_none());
        core.post(&incoming("a", Urgency::Normal, -1), 20);
        assert!(core.take_snapshot().is_some());
        core.command(NotificationsCommand::SetQuiet(false), 30);
        assert!(core.take_snapshot().is_none(), "already not quiet");
    }

    #[test]
    fn a_notice_the_shell_posts_itself_is_shown_like_any_other() {
        let mut core = Core::new();
        let _ = core.take_snapshot();
        let notice = Incoming {
            app_name: "Shell".to_owned(),
            summary: "Own notice".to_owned(),
            urgency: Urgency::Critical,
            expire_timeout: 0,
            ..Incoming::default()
        };
        assert!(core
            .command(NotificationsCommand::Post(Box::new(notice)), 5)
            .is_empty());
        let snapshot = core.take_snapshot();
        assert!(
            snapshot.is_some_and(|s| s.toasts.len() == 1 && s.toasts[0].summary == "Own notice")
        );
    }

    #[test]
    fn hovering_holds_expiry_and_leaving_releases_it() {
        let mut core = Core::new();
        let id = core.post(&incoming("a", Urgency::Normal, 1_000), 0);
        core.command(NotificationsCommand::Hover(true), 500);
        assert!(core.tick(5_000).is_empty(), "held while hovered");
        core.command(NotificationsCommand::Hover(false), 5_000);
        assert!(core.tick(5_400).is_empty(), "900 ms of logical time");
        assert_eq!(core.tick(5_500), vec![closed(id, CloseReason::Expired)]);
    }

    #[test]
    fn invoking_an_offered_action_announces_it_then_closes_as_dismissed() {
        let mut core = Core::new();
        let id = core.post(&with_action("a", "open"), 0);
        assert!(core
            .command(NotificationsCommand::Invoke(id, "other".to_owned()), 1)
            .is_empty());
        assert_eq!(
            core.command(NotificationsCommand::Invoke(id, "open".to_owned()), 2),
            vec![
                Signal::Action {
                    id,
                    key: "open".to_owned()
                },
                closed(id, CloseReason::Dismissed),
            ]
        );
        assert!(core.machine.live().is_empty());
    }

    #[test]
    fn invoking_a_live_action_keeps_the_notice() {
        let pause = |incoming: Incoming| {
            let mut core = Core::new();
            let id = core.post(&incoming, 0);
            let signals = core.command(NotificationsCommand::Invoke(id, "pause".to_owned()), 1);
            assert_eq!(
                signals[0],
                Signal::Action {
                    id,
                    key: "pause".to_owned()
                }
            );
            (signals.len(), core.machine.live().len())
        };
        let plain = with_action("copy", "pause");
        assert_eq!(pause(plain.clone()), (2, 0), "a message closes");
        for stays in [
            Incoming {
                live: true,
                ..plain.clone()
            },
            Incoming {
                progress: Some(40),
                ..plain.clone()
            },
            Incoming {
                resident: true,
                ..plain
            },
        ] {
            assert_eq!(pause(stays), (1, 1));
        }
    }

    #[test]
    fn a_sender_that_left_takes_its_activities_at_the_next_tick() {
        let mut core = Core::new();
        let declared = Incoming {
            live: true,
            sender: Some(":1.7".to_owned()),
            ..incoming("copy", Urgency::Normal, -1)
        };
        let id = core.post_from_bus(&declared, None, 0);
        assert_eq!(core.take_unverified(), [":1.7"]);
        let update = Incoming {
            replaces_id: id,
            ..declared
        };
        assert_eq!(core.post_from_bus(&update, None, 10), id);
        assert!(core.take_unverified().is_empty(), "known already");
        let _ = core.take_snapshot();
        core.close_owner(":1.8");
        assert!(core.take_snapshot().is_none());
        core.close_owner(":1.7");
        assert!(core.take_snapshot().is_some_and(|s| s.live.is_empty()));
        assert_eq!(core.tick(250), vec![closed(id, CloseReason::Undefined)]);
        assert!(core.tick(500).is_empty());
    }

    #[test]
    fn the_live_hints_are_flags() {
        assert!(flag_of(
            &hint(live_hint::HINT, Value::from(true)),
            live_hint::HINT
        ));
        assert!(flag_of(&hint("resident", Value::from(1_i32)), "resident"));
        assert!(!flag_of(&hint("resident", Value::from("yes")), "resident"));
        assert!(!flag_of(&HashMap::new(), live_hint::HINT));
    }

    fn shell_origin(slot: u64) -> ShellOrigin {
        ShellOrigin {
            source: NoticeSource::Polkit,
            slot,
        }
    }

    fn shell_notice(summary: &str, slot: u64, expire_timeout: i32) -> Incoming {
        Incoming {
            origin: Origin::Shell(shell_origin(slot)),
            actions: vec!["go".to_owned(), "Go".to_owned()],
            ..incoming(summary, Urgency::Normal, expire_timeout)
        }
    }

    fn shell_closed(slot: u64, reason: CloseReason) -> Signal {
        Signal::Shell(ShellNoticeEvent::Closed {
            origin: shell_origin(slot),
            reason,
        })
    }

    #[test]
    fn invoking_a_shell_action_reports_it_and_keeps_the_notice() {
        let mut core = Core::new();
        let id = core.post(&shell_notice("s", 1, 0), 0);
        assert_eq!(
            core.command(NotificationsCommand::Invoke(id, "go".to_owned()), 1),
            vec![Signal::Shell(ShellNoticeEvent::Invoked {
                origin: shell_origin(1),
                key: "go".to_owned()
            })]
        );
        assert_eq!(core.machine.live().len(), 1, "the producer answers");
        assert!(core
            .command(NotificationsCommand::Invoke(id, "other".to_owned()), 2)
            .is_empty());
    }

    #[test]
    fn invoking_a_bus_action_still_signals_the_bus() {
        let mut core = Core::new();
        let shell = core.post(&shell_notice("s", 1, 0), 0);
        let bus = core.post(&with_action("b", "open"), 0);
        assert_ne!(shell, bus);
        assert_eq!(
            core.command(NotificationsCommand::Invoke(bus, "open".to_owned()), 1),
            vec![
                Signal::Action {
                    id: bus,
                    key: "open".to_owned()
                },
                closed(bus, CloseReason::Dismissed),
            ]
        );
    }

    #[test]
    fn closing_a_shell_notice_reports_it_and_sends_no_bus_signal() {
        let mut core = Core::new();
        let one = core.post(&shell_notice("one", 1, 0), 0);
        let _two = core.post(&shell_notice("two", 2, 0), 0);
        let bus = core.post(&incoming("bus", Urgency::Normal, 0), 0);
        assert_eq!(
            core.command(NotificationsCommand::Close(one), 1),
            vec![shell_closed(1, CloseReason::Dismissed)]
        );
        assert_eq!(
            core.command(NotificationsCommand::DismissAll, 2),
            vec![
                shell_closed(2, CloseReason::Dismissed),
                closed(bus, CloseReason::Dismissed)
            ]
        );
        let again = core.post(&shell_notice("three", 3, 0), 3);
        assert_eq!(
            core.command(NotificationsCommand::Remove(again), 4),
            vec![shell_closed(3, CloseReason::Dismissed)]
        );
        core.post(&shell_notice("four", 4, 0), 5);
        assert_eq!(
            core.command(NotificationsCommand::Clear, 6),
            vec![shell_closed(4, CloseReason::Dismissed)]
        );
    }

    #[test]
    fn replacing_a_shell_notice_reports_nothing() {
        let mut core = Core::new();
        let first = core.post(&shell_notice("one", 1, 0), 0);
        assert!(core
            .command(
                NotificationsCommand::Post(Box::new(shell_notice("two", 1, 0))),
                1
            )
            .is_empty());
        assert_eq!(core.machine.live().len(), 1);
        assert_eq!(core.machine.live()[0].id, first);
    }

    #[test]
    fn an_evicted_shell_notice_is_reported_closed() {
        let mut core = Core::new();
        for slot in 1..=celestina_shell::notifications::MAX_VISIBLE as u64 {
            assert!(core
                .command(
                    NotificationsCommand::Post(Box::new(shell_notice("s", slot, 0))),
                    slot
                )
                .is_empty());
        }
        // Every live notice is sticky: the oldest goes to the history.
        let over = celestina_shell::notifications::MAX_VISIBLE as u64 + 1;
        assert_eq!(
            core.command(
                NotificationsCommand::Post(Box::new(shell_notice("s", over, 0))),
                over
            ),
            vec![shell_closed(1, CloseReason::Undefined)]
        );
        // A bus `Notify`, critical or not, never pushes a persistent shell
        // notice out (the author's rule): it goes to the history and no end
        // is owed.
        core.post(&incoming("bus", Urgency::Critical, 0), over + 1);
        assert!(core.tick(over + 1).is_empty());
        assert!(core.machine.find_shell(shell_origin(2)).is_some());
        // Replacing one in place evicts nobody.
        assert!(core
            .command(
                NotificationsCommand::Post(Box::new(shell_notice("again", over, 0))),
                over + 1
            )
            .is_empty());
    }

    #[test]
    fn republishing_an_evicted_slot_before_the_tick_reports_nothing_for_it() {
        let mut core = Core::new();
        for slot in 1..=celestina_shell::notifications::MAX_VISIBLE as u64 {
            core.post(&shell_notice("s", slot, 0), slot);
        }
        // A post outside a command pushes slot 1 out; its end waits in the
        // outbox for the next drain.
        let over = celestina_shell::notifications::MAX_VISIBLE as u64 + 1;
        core.post(&shell_notice("s", over, 0), 10);
        assert!(core.machine.find_shell(shell_origin(1)).is_none());
        // The producer publishes slot 1 again first: the new notice is live,
        // so no end for slot 1 is sent; only slot 2, which it pushed out.
        assert_eq!(
            core.command(
                NotificationsCommand::Post(Box::new(shell_notice("again", 1, 0))),
                11
            ),
            vec![shell_closed(2, CloseReason::Undefined)]
        );
        assert!(core.tick(12).is_empty());
        assert!(core.machine.find_shell(shell_origin(1)).is_some());
    }

    #[test]
    fn a_shell_newcomer_pushed_straight_out_is_reported_closed() {
        let mut core = Core::new();
        for at in 1..=celestina_shell::notifications::MAX_VISIBLE as u64 {
            core.post(&incoming("alarm", Urgency::Critical, 0), at);
        }
        // A stack of critical notices keeps them all: the shell's own goes
        // straight to the history, and its producer is owed the end.
        core.post(&shell_notice("s", 1, 0), 10);
        assert!(core.machine.find_shell(shell_origin(1)).is_none());
        assert_eq!(
            core.tick(11),
            vec![Signal::Shell(ShellNoticeEvent::Closed {
                origin: shell_origin(1),
                reason: CloseReason::Undefined,
            })]
        );
    }

    #[test]
    fn invoking_any_action_of_a_busy_shell_notice_is_ignored() {
        let mut core = Core::new();
        let mut busy = shell_notice("working", 1, 0);
        busy.actions = ["default", "Open", "go", "Go"].map(str::to_owned).to_vec();
        busy.busy = true;
        let id = core.post(&busy, 0);
        for key in ["default", "go"] {
            assert!(core
                .command(NotificationsCommand::Invoke(id, key.to_owned()), 1)
                .is_empty());
        }
        busy.busy = false;
        core.post(&busy, 2);
        assert_eq!(
            core.command(NotificationsCommand::Invoke(id, "default".to_owned()), 3),
            vec![Signal::Shell(ShellNoticeEvent::Invoked {
                origin: shell_origin(1),
                key: "default".to_owned()
            })]
        );
    }

    #[test]
    fn expiry_of_a_shell_notice_is_reported() {
        let mut core = Core::new();
        core.post(&shell_notice("s", 1, 1_000), 0);
        assert!(core.tick(500).is_empty());
        assert_eq!(
            core.tick(1_500),
            vec![shell_closed(1, CloseReason::Expired)]
        );
    }

    #[test]
    fn invoke_on_a_closed_shell_notice_is_ignored() {
        let mut core = Core::new();
        let id = core.post(&shell_notice("s", 1, 0), 0);
        core.command(NotificationsCommand::Close(id), 1);
        assert!(core
            .command(NotificationsCommand::Invoke(id, "go".to_owned()), 2)
            .is_empty());
    }

    #[test]
    fn close_own_withdraws_the_notice() {
        let mut core = Core::new();
        core.post(&shell_notice("s", 1, 0), 0);
        let _ = core.take_snapshot();
        assert_eq!(
            core.command(NotificationsCommand::CloseOwn(shell_origin(1)), 1),
            vec![shell_closed(1, CloseReason::Requested)]
        );
        assert!(core.machine.live().is_empty());
        assert!(core.take_snapshot().is_some());
        assert!(core
            .command(NotificationsCommand::CloseOwn(shell_origin(1)), 2)
            .is_empty());
    }

    #[test]
    fn a_bus_client_cannot_close_a_shell_notice() {
        let mut core = Core::new();
        let id = core.post(&shell_notice("s", 1, 0), 0);
        assert_eq!(core.close_from_bus(id), None);
        assert_eq!(core.machine.live().len(), 1);
        let bus = core.post(&incoming("b", Urgency::Normal, 0), 0);
        assert_eq!(
            core.close_from_bus(bus),
            Some(Closed {
                id: bus,
                reason: CloseReason::Requested
            })
        );
    }

    #[test]
    fn closing_and_dismissing_all_are_dismissals() {
        let mut core = Core::new();
        let a = core.post(&incoming("a", Urgency::Normal, 0), 0);
        let b = core.post(&incoming("b", Urgency::Critical, 0), 0);
        let c = core.post(&incoming("c", Urgency::Low, 0), 0);
        assert_eq!(
            core.command(NotificationsCommand::Close(a), 1),
            vec![closed(a, CloseReason::Dismissed)]
        );
        assert!(core.command(NotificationsCommand::Close(a), 1).is_empty());
        assert_eq!(
            core.command(NotificationsCommand::DismissAll, 2),
            vec![
                closed(b, CloseReason::Dismissed),
                closed(c, CloseReason::Dismissed)
            ]
        );
        core.command(NotificationsCommand::MarkRead, 3);
        let _ = core.take_snapshot();
        core.command(NotificationsCommand::Clear, 4);
        let cleared = core.take_snapshot();
        assert!(cleared.is_some_and(|s| s.history.is_empty() && s.unread == 0));
    }

    #[test]
    fn clear_closes_what_is_live_and_empties_the_history_in_one_snapshot() {
        let mut core = Core::new();
        let a = core.post(&incoming("a", Urgency::Normal, 100), 0);
        core.tick(1_000);
        let b = core.post(&incoming("b", Urgency::Normal, 0), 2_000);
        let _ = core.take_snapshot();
        assert!(!core.machine.history().is_empty() && !core.machine.live().is_empty());
        assert_eq!(
            core.command(NotificationsCommand::Clear, 3_000),
            vec![closed(b, CloseReason::Dismissed)],
            "only the live one is closed; {a} had ended"
        );
        let only = core.take_snapshot();
        assert!(only.is_some_and(|s| s.live.is_empty() && s.history.is_empty()));
        assert!(
            core.take_snapshot().is_none(),
            "one snapshot, no half-way state"
        );
    }

    #[test]
    fn mark_read_publishes_when_only_the_history_was_unread() {
        let mut core = Core::new();
        core.post(&incoming("a", Urgency::Normal, 100), 0);
        core.tick(1_000);
        assert!(core.machine.live().is_empty());
        let _ = core.take_snapshot();

        core.command(NotificationsCommand::MarkRead, 3);
        let published = core.take_snapshot();
        assert!(published.is_some_and(|s| s.unread == 0 && s.history[0].read));

        // Nothing unread: no snapshot, so the app's mark-when-viewed cannot loop.
        core.command(NotificationsCommand::MarkRead, 4);
        assert!(core.take_snapshot().is_none());
    }

    #[test]
    fn remove_command_reaches_the_domain() {
        let mut core = Core::new();
        let live = core.post(&incoming("live", Urgency::Normal, 0), 0);
        let gone = core.post(&incoming("gone", Urgency::Normal, 0), 0);
        core.close(gone, CloseReason::Expired);
        let _ = core.take_snapshot();

        assert_eq!(
            core.command(NotificationsCommand::Remove(live), 1),
            vec![closed(live, CloseReason::Dismissed)]
        );
        assert!(core.take_snapshot().is_some_and(|s| s.live.is_empty()));

        assert!(core
            .command(NotificationsCommand::Remove(gone), 2)
            .is_empty());
        assert!(core.take_snapshot().is_some_and(|s| s.history.is_empty()));

        assert!(core
            .command(NotificationsCommand::Remove(gone), 3)
            .is_empty());
        assert!(
            core.take_snapshot().is_none(),
            "an unknown id changes nothing"
        );
    }

    #[test]
    fn hostile_notify_arguments_are_bounded_by_the_machine() {
        let mut core = Core::new();
        let incoming = Incoming {
            body: "x".repeat(50_000),
            actions: (0..1_000).map(|i| format!("a{i}")).collect(),
            image: image_of(&hint("image-path", Value::from("../../etc/passwd"))),
            ..incoming("s", Urgency::Normal, 0)
        };
        core.post(&incoming, 0);
        let posted = &core.machine.live()[0];
        assert!(posted.body.chars().count() <= MAX_BODY_CHARS);
        assert!(posted.actions.len() <= MAX_ACTIONS);
        assert_eq!(posted.image, None);
    }

    #[test]
    fn a_full_command_queue_refuses_and_returns_the_command() {
        let (commands, queue) = mpsc::sync_channel(COMMAND_QUEUE);
        let provider = NotificationsProvider { commands };
        for _ in 0..COMMAND_QUEUE {
            assert_eq!(provider.send(NotificationsCommand::MarkRead), Ok(()));
        }
        assert_eq!(
            provider.send(NotificationsCommand::Close(7)),
            Err(NotificationsCommand::Close(7))
        );
        drop(queue);
        assert_eq!(
            provider.send(NotificationsCommand::DismissAll),
            Err(NotificationsCommand::DismissAll)
        );
    }
}
