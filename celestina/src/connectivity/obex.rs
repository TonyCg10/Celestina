//! The shell's obex agent: obexd's question about an incoming file becomes a
//! push ask, an accepted transfer is watched, and a finished file moves into
//! the downloads folder (BT-1; incoming Bluetooth files, obex agent).
//!
//! Cuprita's client serves `org.bluez.obex.Agent1`
//! (`cuprita_core::bluez::serve_obex_agent`) and hands each push over as a
//! [`PushEvent`]. [`Obex`] runs one thread (`celestina-obex`) that registers
//! the agent through [`Seams`], publishes each push as
//! [`PairingAsk::Push`], and answers obexd with the person's yes or no.
//!
//! - **One transfer at a time.** A push that arrives while one is accepted
//!   and running is rejected at once.
//! - **The name is ours.** `Accept` replies the sanitised bare name
//!   ([`sanitise_name`]); obexd 5.88 writes a reply with no `/` under its own
//!   root. A finished file is trusted only when its path is directly under
//!   that root, and only a transfer the person accepted is ever moved.
//! - **Moving never overwrites and never loses.** [`move_into`] places the
//!   file under a name that did not exist (`name (1).ext` on a clash) and
//!   removes the source only after the destination exists; across file
//!   systems it copies to a temporary name, syncs, and publishes that.
//! - **A failed or cancelled transfer leaves nothing**: the partial file of
//!   the name we replied is deleted from obexd's root.
//! - **Registration degrades.** While another program is obexd's agent
//!   (`Busy`), or obexd is absent, the failure is journalled once and
//!   [`ConnectivityEvent::ObexUnavailable`] is published once; the next owner
//!   of `org.bluez.obex` triggers another try. An owner change also ends any
//!   ask or transfer that the old obexd had.
//!
//! The journal carries fixed tokens only: no alias, address, file name or
//! path.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

use celestina_shell::bluetooth_files::{clash_name, sanitise_name, FileKind};
use celestina_shell::connectivity::{clean_text, BtAddress};
use cuprita_core::bluez::{ObexHandle, PushAnswer, PushEvent, PushRequest, TransferNews};
use cuprita_core::error::BluetoothError;
use zbus::blocking::{fdo::DBusProxy, Connection, MessageIterator};
use zbus::message::Type as MessageType;
use zbus::MatchRule;

use super::bluetooth::error_kind;
use super::pairing::{AskAgent, PairingAsk, PushAsk};
use super::{ConnectivityEvent, Publish, TransferEnd};
use crate::bus_signal::name_owner_change;
use crate::providers::worker::Worker;

/// The name of the agent's thread.
const WHAT: &str = "celestina-obex";
/// The bus name of obexd.
const OBEX_NAME: &str = "org.bluez.obex";
/// The longest the thread sleeps before it looks at its shutdown flag.
const IDLE: Duration = Duration::from_secs(1);
/// How many `name (n).ext` names a clash tries before giving up.
const MAX_CLASH: u32 = 1000;
/// The address a push from a sender that names no device is keyed by.
const NO_DEVICE: &str = "00:00:00:00:00:00";

/// What the ask of an accepted file shows while it arrives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferState {
    /// The sender's alias, cleaned; may be empty.
    pub alias: String,
    /// The name the file is written under, sanitised.
    pub name: String,
    /// Bytes received so far.
    pub transferred: u64,
    /// The size, from obexd when it reports one, else the announced one.
    pub size: Option<u64>,
}

/// The agent registered with obexd; dropping it unregisters.
pub trait ObexAgent: Send {
    /// `Transfer1.Cancel` for the transfer at an object path. Blocking.
    fn cancel(&self, transfer: &str);
}

impl ObexAgent for ObexHandle {
    fn cancel(&self, transfer: &str) {
        if let Err(err) = self.cancel_transfer(transfer) {
            tracing::warn!(
                kind = error_kind(&err),
                "bluetooth: a transfer was not cancelled"
            );
        }
    }
}

/// Starts the obex agent: it sends each push through the sender and reads
/// the answers from the receiver. Blocking, so it is called on the agent's
/// thread.
pub type ObexStarter = Box<
    dyn FnMut(Sender<PushEvent>, Receiver<PushAnswer>) -> Result<Box<dyn ObexAgent>, BluetoothError>
        + Send,
>;
/// Watches the transfer at an object path; news arrives on the sender.
pub type WatchStarter =
    Box<dyn FnMut(&str, Sender<TransferNews>) -> Result<Box<dyn Send>, BluetoothError> + Send>;
/// Tells the agent's thread that obexd's name changed hands: `true` when it
/// has a new owner, `false` when it has none. Any thread may call it.
pub type Wake = Arc<dyn Fn(bool) + Send + Sync>;
/// Calls the callback whenever `org.bluez.obex` changes owner; what it
/// returns keeps the watch alive, `None` when none could be set up.
pub type OwnerWatch = Box<dyn FnOnce(Wake) -> Option<Box<dyn Send>> + Send>;

/// What the agent's thread does on the bus; tests replace each part.
pub struct Seams {
    pub start: ObexStarter,
    pub watch: WatchStarter,
    pub owner: OwnerWatch,
}

/// The seams over the session bus: Cuprita's `serve_obex_agent` and
/// `watch_transfer`, and a `NameOwnerChanged` watch.
#[must_use]
pub fn system_seams() -> Seams {
    Seams {
        start: Box::new(|requests, answers| {
            cuprita_core::bluez::serve_obex_agent(requests, answers)
                .map(|agent| Box::new(agent) as Box<dyn ObexAgent>)
        }),
        watch: Box::new(|transfer, news| {
            cuprita_core::bluez::watch_transfer(transfer, news)
                .map(|watch| Box::new(watch) as Box<dyn Send>)
        }),
        owner: Box::new(watch_owner),
    }
}

/// Where files are read from and written to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// obexd's own folder: a file lands here first.
    pub root: PathBuf,
    /// Where a finished file goes.
    pub downloads: PathBuf,
}

impl Layout {
    /// obexd's default root (`$XDG_CACHE_HOME/obexd`) and the person's
    /// downloads folder; `None` when the home directory is unknown.
    #[must_use]
    pub fn system() -> Option<Self> {
        Some(Self {
            root: celestina_core::xdg::cache_home()?.join("obexd"),
            downloads: celestina_core::xdg::download_dir()?,
        })
    }
}

/// What the agent's thread hears.
enum Msg {
    Push(PushEvent),
    Answer {
        device: BtAddress,
        push: u64,
        accept: bool,
    },
    Cancel,
    News(u64, TransferNews),
    Owner(bool),
    Stop,
}

/// The running obex agent.
pub struct Obex {
    msgs: Sender<Msg>,
    worker: Option<Worker>,
}

impl std::fmt::Debug for Obex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Obex")
            .field("running", &self.worker.is_some())
            .finish_non_exhaustive()
    }
}

impl Obex {
    /// Starts the agent's thread, which registers through `seams` and then
    /// serves until `shutdown` is raised or nobody listens to `publish`. A
    /// thread that cannot start publishes
    /// [`ConnectivityEvent::ObexUnavailable`].
    #[must_use]
    pub fn start(
        seams: Seams,
        layout: Layout,
        publish: Publish,
        shutdown: &Arc<AtomicBool>,
    ) -> Self {
        let (msgs, incoming) = mpsc::channel();
        let (push_events, pushes) = mpsc::channel();
        let feed = msgs.clone();
        let agent = Agent {
            seams,
            layout,
            publish: Arc::clone(&publish),
            msgs: msgs.clone(),
            push_events,
            registered: None,
            reported: false,
            state: State::Idle,
            cancelled: None,
            generation: 0,
            owner_watch: None,
        };
        let shutdown_flag = Arc::clone(shutdown);
        let spawned = Worker::spawn(WHAT, shutdown, move || {
            if forward(pushes, feed, Msg::Push, "celestina-obex-feed") {
                agent.run(&incoming, &shutdown_flag);
            } else {
                (agent.publish)(ConnectivityEvent::ObexUnavailable);
            }
        });
        let worker = match spawned {
            Ok(worker) => Some(worker),
            Err(err) => {
                tracing::error!(%err, "the {WHAT} worker did not start");
                publish(ConnectivityEvent::ObexUnavailable);
                None
            }
        };
        Self { msgs, worker }
    }

    /// Answers the push numbered `push` of `device`. Dropped when no push
    /// waits or the one that does is another.
    pub fn answer(&self, device: &BtAddress, push: u64, accept: bool) {
        let device = device.clone();
        // A stopped thread has nobody to answer to.
        let _ = self.msgs.send(Msg::Answer {
            device,
            push,
            accept,
        });
    }

    /// Cancels the file that is arriving, if one is.
    pub fn cancel(&self) {
        let _ = self.msgs.send(Msg::Cancel);
    }

    /// Wakes the thread for it to see the raised shutdown flag, and hands its
    /// worker over to be joined.
    pub(super) fn into_worker(self) -> Option<Worker> {
        let _ = self.msgs.send(Msg::Stop);
        self.worker
    }
}

/// Moves what arrives on `from` into the agent's inbox as `wrap` says, on a
/// thread of its own that ends with either end. `false` when the thread did
/// not start.
fn forward<T: Send + 'static>(
    from: Receiver<T>,
    to: Sender<Msg>,
    wrap: impl Fn(T) -> Msg + Send + 'static,
    name: &str,
) -> bool {
    let spawned = std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            while let Ok(item) = from.recv() {
                if to.send(wrap(item)).is_err() {
                    return;
                }
            }
        });
    match spawned {
        Ok(_) => true,
        Err(err) => {
            tracing::error!(%err, "a {WHAT} feed did not start");
            false
        }
    }
}

/// The agent registered with obexd, and the way to answer it.
struct Registered {
    answers: Sender<PushAnswer>,
    agent: Box<dyn ObexAgent>,
}

/// A push the person is asked about.
struct Asked {
    transfer: String,
    ask: PushAsk,
}

/// The file being received.
struct Receiving {
    transfer: String,
    /// What it shows; its name is also the one replied, under which the
    /// partial file lies in obexd's root.
    state: TransferState,
    generation: u64,
    /// Dropping it stops the news.
    _watch: Box<dyn Send>,
}

enum State {
    Idle,
    Asking(Asked),
    Receiving(Receiving),
}

struct Agent {
    seams: Seams,
    layout: Layout,
    publish: Publish,
    msgs: Sender<Msg>,
    /// The sender every registration hands obexd's pushes to.
    push_events: Sender<PushEvent>,
    registered: Option<Registered>,
    /// Whether the failure to register was already journalled and published.
    reported: bool,
    state: State,
    /// The last transfer the person cancelled, until obexd ends it.
    cancelled: Option<Receiving>,
    generation: u64,
    owner_watch: Option<Box<dyn Send>>,
}

impl Agent {
    fn run(mut self, incoming: &Receiver<Msg>, shutdown: &AtomicBool) {
        let wake = self.msgs.clone();
        let wake: Wake = Arc::new(move |owned| {
            // A thread that ended has nobody to wake.
            let _ = wake.send(Msg::Owner(owned));
        });
        let owner = std::mem::replace(&mut self.seams.owner, Box::new(|_| None));
        self.owner_watch = owner(wake);
        if self.owner_watch.is_none() {
            tracing::warn!("bluetooth: obexd's owner is not watched; a retry waits for a restart");
        }
        let mut listened = self.register();
        while listened && !shutdown.load(Ordering::Acquire) {
            match incoming.recv_timeout(IDLE) {
                Ok(Msg::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                Ok(msg) => listened = self.take(msg),
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
        self.finish();
    }

    /// Registers the agent unless it is; `false` once nobody listens.
    fn register(&mut self) -> bool {
        if self.registered.is_some() {
            return true;
        }
        let (answers, replies) = mpsc::channel();
        match (self.seams.start)(self.push_events.clone(), replies) {
            Ok(agent) => {
                tracing::info!("bluetooth: the obex agent is registered");
                self.reported = false;
                self.registered = Some(Registered { answers, agent });
                true
            }
            Err(err) => {
                if std::mem::replace(&mut self.reported, true) {
                    return true;
                }
                if err == BluetoothError::Busy {
                    tracing::info!("bluetooth: another program receives files (obex agent taken)");
                } else {
                    tracing::warn!(
                        kind = error_kind(&err),
                        "bluetooth: no obex agent; incoming files are unavailable"
                    );
                }
                (self.publish)(ConnectivityEvent::ObexUnavailable)
            }
        }
    }

    /// Serves one message; `false` once nobody listens.
    fn take(&mut self, msg: Msg) -> bool {
        match msg {
            Msg::Push(PushEvent::Ask(request)) => self.ask(request),
            Msg::Push(PushEvent::Withdrawn) => self.withdrawn(),
            Msg::Answer {
                device,
                push,
                accept,
            } => self.answered(&device, push, accept),
            Msg::Cancel => self.cancel(),
            Msg::News(generation, news) => self.news(generation, news),
            Msg::Owner(owned) => self.owner_changed(owned),
            Msg::Stop => false,
        }
    }

    fn reply(&self, answer: PushAnswer) {
        if let Some(registered) = &self.registered {
            // An agent that ended reads no answer.
            let _ = registered.answers.send(answer);
        }
    }

    fn ask(&mut self, request: PushRequest) -> bool {
        match self.state {
            State::Receiving(_) => {
                tracing::info!("bluetooth: a push during a transfer was rejected");
                self.reply(PushAnswer::Reject { push: request.push });
                return true;
            }
            // The agent answers one push at a time: an older ask that was
            // never withdrawn is over.
            State::Asking(_) => {
                self.state = State::Idle;
                if !(self.publish)(ConnectivityEvent::Pairing(PairingAsk::Withdrawn(
                    AskAgent::Files,
                ))) {
                    return false;
                }
            }
            State::Idle => {}
        }
        let device =
            BtAddress::parse(request.address.trim()).or_else(|| BtAddress::parse(NO_DEVICE));
        let Some(device) = device else {
            self.reply(PushAnswer::Reject { push: request.push });
            return true;
        };
        let mut name = sanitise_name(&request.name);
        if self
            .cancelled
            .as_ref()
            .is_some_and(|over| over.state.name == name)
        {
            // obexd deletes the cancelled transfer's file by its path when it
            // ends, which would be this one's.
            name = clash_name(&name, 1);
        }
        let ask = PushAsk {
            push: request.push,
            device,
            alias: clean_text(&request.device),
            name,
            size: request.size,
            kind: request
                .mime
                .as_deref()
                .map_or(FileKind::Other, FileKind::from_mime),
        };
        self.state = State::Asking(Asked {
            transfer: request.transfer,
            ask: ask.clone(),
        });
        let listened = (self.publish)(ConnectivityEvent::Pairing(PairingAsk::Push(ask)));
        if !listened {
            self.state = State::Idle;
            self.reply(PushAnswer::Reject { push: request.push });
        }
        listened
    }

    fn withdrawn(&mut self) -> bool {
        if !matches!(self.state, State::Asking(_)) {
            return true;
        }
        self.state = State::Idle;
        (self.publish)(ConnectivityEvent::Pairing(PairingAsk::Withdrawn(
            AskAgent::Files,
        )))
    }

    fn answered(&mut self, device: &BtAddress, push: u64, accept: bool) -> bool {
        let waits = |asked: &Asked| asked.ask.device == *device && asked.ask.push == push;
        let Some(asked) = self.take_asked(waits) else {
            tracing::debug!("bluetooth: a push answer no waiting push asked for was dropped");
            return true;
        };
        if !accept {
            self.reply(PushAnswer::Reject { push });
            return true;
        }
        self.accept(asked)
    }

    /// The waiting ask, taken when `wanted`; any other state is left as it is.
    fn take_asked(&mut self, wanted: impl FnOnce(&Asked) -> bool) -> Option<Asked> {
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Asking(asked) if wanted(&asked) => Some(asked),
            other => {
                self.state = other;
                None
            }
        }
    }

    /// Starts watching the accepted transfer, then tells obexd the name: the
    /// watch exists first, so no news falls between.
    fn accept(&mut self, asked: Asked) -> bool {
        let push = asked.ask.push;
        self.generation += 1;
        let generation = self.generation;
        let (news, arriving) = mpsc::channel();
        let watched = forward(
            arriving,
            self.msgs.clone(),
            move |news| Msg::News(generation, news),
            "celestina-obex-news",
        )
        .then(|| (self.seams.watch)(&asked.transfer, news));
        let watch = match watched {
            Some(Ok(watch)) => watch,
            Some(Err(err)) => {
                tracing::warn!(
                    kind = error_kind(&err),
                    "bluetooth: a transfer could not be watched"
                );
                self.reply(PushAnswer::Reject { push });
                return true;
            }
            None => {
                self.reply(PushAnswer::Reject { push });
                return true;
            }
        };
        let state = TransferState {
            alias: asked.ask.alias,
            name: asked.ask.name,
            transferred: 0,
            size: asked.ask.size,
        };
        let name = state.name.clone();
        self.reply(PushAnswer::Accept { push, name });
        let listened = (self.publish)(ConnectivityEvent::Transfer(state.clone()));
        self.state = State::Receiving(Receiving {
            transfer: asked.transfer,
            state,
            generation,
            _watch: watch,
        });
        listened
    }

    /// The transfer is over for the person at once: obexd 5.88 only ends it
    /// at the sender's next packet, which a stalled sender never sends.
    fn cancel(&mut self) -> bool {
        // A late cancel of an ended transfer leaves the ask that followed it.
        if !matches!(self.state, State::Receiving(_)) {
            return true;
        }
        let State::Receiving(receiving) = std::mem::replace(&mut self.state, State::Idle) else {
            return true;
        };
        let listened = self.failure(&receiving, TransferEnd::Person);
        if let Some(registered) = &self.registered {
            registered.agent.cancel(&receiving.transfer);
        }
        self.cancelled = Some(receiving);
        listened
    }

    /// obexd ended a cancelled transfer: what it wrote after the cancel goes.
    /// No newer transfer writes under that name ([`Agent::ask`]).
    fn cancelled_ended(&mut self, generation: u64) {
        if let Some(over) = self.cancelled.take_if(|c| c.generation == generation) {
            remove_partial(&self.layout.root, &over.state.name);
        }
    }

    fn news(&mut self, generation: u64, news: TransferNews) -> bool {
        if !matches!(news, TransferNews::Progress { .. }) {
            self.cancelled_ended(generation);
        }
        let State::Receiving(receiving) = &mut self.state else {
            return true;
        };
        if receiving.generation != generation {
            return true;
        }
        match news {
            TransferNews::Progress { transferred, size } => {
                receiving.state.transferred = transferred;
                receiving.state.size = size.or(receiving.state.size);
                let state = receiving.state.clone();
                (self.publish)(ConnectivityEvent::Transfer(state))
            }
            TransferNews::Complete { filename } => self.complete(filename),
            TransferNews::Failed => self.failed(),
        }
    }

    fn complete(&mut self, filename: Option<String>) -> bool {
        let State::Receiving(receiving) = std::mem::replace(&mut self.state, State::Idle) else {
            return true;
        };
        // obexd did not say where: it writes our bare name under its root.
        let written = filename.map_or_else(
            || self.layout.root.join(&receiving.state.name),
            PathBuf::from,
        );
        let moved = received_file(&self.layout.root, written)
            .ok_or(MoveError::Outside)
            .and_then(|source| {
                move_into(&source, &self.layout.downloads, &receiving.state.name)
                    .map_err(MoveError::Io)
            });
        match moved {
            Ok(path) => {
                let size = fs::metadata(&path).map_or(0, |meta| meta.len());
                let name = path.file_name().map_or_else(
                    || receiving.state.name.clone(),
                    |n| n.to_string_lossy().into_owned(),
                );
                (self.publish)(ConnectivityEvent::TransferDone { name, size, path })
            }
            Err(MoveError::Outside) => {
                tracing::warn!("bluetooth: a received file was not in obexd's folder; not moved");
                self.failure(&receiving, TransferEnd::NotSaved)
            }
            Err(MoveError::Io(err)) => {
                tracing::warn!(kind = ?err.kind(), "bluetooth: a received file could not be moved");
                self.failure(&receiving, TransferEnd::NotSaved)
            }
        }
    }

    fn failed(&mut self) -> bool {
        let State::Receiving(receiving) = std::mem::replace(&mut self.state, State::Idle) else {
            return true;
        };
        self.failure(&receiving, TransferEnd::Sender)
    }

    /// Ends a transfer that did not arrive: nothing of it stays in obexd's
    /// folder.
    fn failure(&self, receiving: &Receiving, end: TransferEnd) -> bool {
        remove_partial(&self.layout.root, &receiving.state.name);
        (self.publish)(ConnectivityEvent::TransferFailed {
            name: receiving.state.name.clone(),
            alias: receiving.state.alias.clone(),
            end,
        })
    }

    /// obexd's name changed hands: what the old obexd had is over, and the
    /// agent is registered with a new one. With no new one the old
    /// registration stays until there is: dropping it calls obexd, which
    /// would start it again.
    fn owner_changed(&mut self, owned: bool) -> bool {
        self.cancelled = None;
        let listened = match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle => true,
            State::Asking(asked) => {
                // Frees the call the old obexd left behind.
                self.reply(PushAnswer::Reject {
                    push: asked.ask.push,
                });
                (self.publish)(ConnectivityEvent::Pairing(PairingAsk::Withdrawn(
                    AskAgent::Files,
                )))
            }
            State::Receiving(receiving) => self.failure(&receiving, TransferEnd::Broken),
        };
        if !owned {
            tracing::info!("bluetooth: obexd is gone; no file arrives until it runs again");
            return listened;
        }
        self.registered = None;
        listened && self.register()
    }

    /// The thread ends: an ask is rejected and a transfer cancelled, so
    /// obexd is not left waiting on, or writing for, nobody.
    fn finish(&mut self) {
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle => {}
            State::Asking(asked) => self.reply(PushAnswer::Reject {
                push: asked.ask.push,
            }),
            State::Receiving(receiving) => {
                if let Some(registered) = &self.registered {
                    registered.agent.cancel(&receiving.transfer);
                }
                remove_partial(&self.layout.root, &receiving.state.name);
            }
        }
        self.owner_watch = None;
        self.registered = None;
    }
}

enum MoveError {
    Outside,
    Io(io::Error),
}

/// `path`, where obexd wrote the file, when it is a regular file directly under
/// `root`; `None` for any other path (another folder, a link, a name with
/// `..`).
fn received_file(root: &Path, path: PathBuf) -> Option<PathBuf> {
    let direct = path.parent() == Some(root) && path.file_name().is_some();
    let regular = direct && fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file());
    regular.then_some(path)
}

/// Deletes the partial file `name` in obexd's `root`: a regular file only,
/// never a link or a folder. `name` is a sanitised bare name.
fn remove_partial(root: &Path, name: &str) {
    let path = root.join(name);
    if fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file()) {
        if let Err(err) = fs::remove_file(&path) {
            tracing::warn!(kind = ?err.kind(), "bluetooth: a partial file was not deleted");
        }
    }
}

static NEXT_STAGE: AtomicU64 = AtomicU64::new(1);

/// Puts `source` in `dir` under `name`, or `name (n).ext` when that exists,
/// and removes `source` once the new file exists. Never overwrites: a name is
/// taken with a hard link, which fails when the name exists. When the folder
/// is on another file system (or cannot hold links) the file is copied to a
/// temporary name in `dir`, synced, and that name is linked or renamed into
/// place. Returns the path it took.
fn move_into(source: &Path, dir: &Path, name: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let mut staged: Option<PathBuf> = None;
    let mut attempt = 0;
    let placed = loop {
        if attempt > MAX_CLASH {
            break Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "no free name in the downloads folder",
            ));
        }
        let target = dir.join(clash_name(name, attempt));
        let from = staged.as_deref().unwrap_or(source);
        match fs::hard_link(from, &target) {
            Ok(()) => break Ok(target),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => attempt += 1,
            Err(_) if staged.is_none() => match stage_copy(source, dir) {
                Ok(copy) => staged = Some(copy),
                Err(err) => break Err(err),
            },
            Err(_) => {
                // The folder holds no links (a FAT drive): rename, after a
                // look that nothing took the name.
                match target.try_exists() {
                    Ok(false) => {
                        let rename = fs::rename(from, &target);
                        if rename.is_ok() {
                            staged = None;
                        }
                        break rename.map(|()| target);
                    }
                    Ok(true) => attempt += 1,
                    Err(err) => break Err(err),
                }
            }
        }
    };
    if let Some(copy) = &staged {
        // The copy is only a way there; the destination holds the file.
        let _ = fs::remove_file(copy);
    }
    let target = placed?;
    if let Err(err) = fs::remove_file(source) {
        tracing::warn!(kind = ?err.kind(), "bluetooth: a received file's source was not removed");
    }
    Ok(target)
}

/// Copies `source` to a new hidden file in `dir` and syncs it.
fn stage_copy(source: &Path, dir: &Path) -> io::Result<PathBuf> {
    let mut input = File::open(source)?;
    for _ in 0..100 {
        let n = NEXT_STAGE.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(format!(
            ".celestina-receive-{}-{n}.part",
            std::process::id()
        ));
        let mut output = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        };
        let copied = io::copy(&mut input, &mut output)
            .and_then(|_| output.flush())
            .and_then(|()| output.sync_all());
        return match copied {
            Ok(()) => Ok(path),
            Err(err) => {
                let _ = fs::remove_file(&path);
                Err(err)
            }
        };
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free temporary name",
    ))
}

/// Closes the watch's connection when dropped, which ends its thread.
struct OwnerGuard {
    connection: Connection,
    worker: Option<Worker>,
}

impl Drop for OwnerGuard {
    fn drop(&mut self) {
        // Closing ends the iterator the thread reads.
        let _ = self.connection.clone().close();
        if let Some(worker) = self.worker.take() {
            worker.join_within(Duration::from_secs(1));
        }
    }
}

/// `NameOwnerChanged` for `org.bluez.obex` on the session bus: `wake` runs
/// whenever the name changes owner.
fn watch_owner(wake: Wake) -> Option<Box<dyn Send>> {
    let connection = Connection::session().ok()?;
    // The stream exists before the rule, so nothing is missed between them.
    let messages = MessageIterator::from(&connection);
    let rule = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender("org.freedesktop.DBus")
        .ok()?
        .interface("org.freedesktop.DBus")
        .ok()?
        .member("NameOwnerChanged")
        .ok()?
        .arg(0, OBEX_NAME)
        .ok()?
        .build();
    DBusProxy::new(&connection)
        .ok()?
        .add_match_rule(rule)
        .ok()?;
    let stop = Arc::new(AtomicBool::new(false));
    let worker = Worker::spawn("celestina-obex-names", &stop, move || {
        for message in messages {
            let Ok(message) = message else { return };
            if let Some(change) = name_owner_change(&message).filter(|c| c.name == OBEX_NAME) {
                wake(!change.new_owner.is_empty());
            }
        }
    })
    .ok()?;
    Some(Box::new(OwnerGuard {
        connection,
        worker: Some(worker),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    const WAIT: Duration = Duration::from_secs(5);
    const QUIET: Duration = Duration::from_millis(150);
    const PHONE: &str = "AA:BB:CC:00:00:02";
    const TRANSFER: &str = "/org/bluez/obex/server/session0/transfer0";

    /// The number of the push the rig sends.
    const PUSH: u64 = 7;

    fn accept_reply(name: &str) -> PushAnswer {
        let name = name.to_owned();
        PushAnswer::Accept { push: PUSH, name }
    }

    /// A folder under the temporary directory, removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(label: &str) -> Self {
            static N: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "celestina-obex-{label}-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).expect("a scratch folder");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn address(raw: &str) -> BtAddress {
        BtAddress::parse(raw).expect("address")
    }

    /// The far end of a started agent.
    struct FakeObexd {
        pushes: Sender<PushEvent>,
        answers: Receiver<PushAnswer>,
        dropped: Arc<AtomicBool>,
        cancelled: Receiver<String>,
    }

    struct Gone(Arc<AtomicBool>, Sender<String>);

    impl ObexAgent for Gone {
        fn cancel(&self, transfer: &str) {
            let _ = self.1.send(transfer.to_owned());
        }
    }

    impl Drop for Gone {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }

    /// A starter that registers, and where its far end arrives.
    fn fake_starter() -> (ObexStarter, Receiver<FakeObexd>) {
        let (started, ends) = mpsc::channel();
        let starter: ObexStarter = Box::new(move |pushes, answers| {
            let dropped = Arc::new(AtomicBool::new(false));
            let (cancel_log, cancelled) = mpsc::channel();
            let _ = started.send(FakeObexd {
                pushes,
                answers,
                dropped: Arc::clone(&dropped),
                cancelled,
            });
            Ok(Box::new(Gone(dropped, cancel_log)) as Box<dyn ObexAgent>)
        });
        (starter, ends)
    }

    struct Rig {
        obex: Obex,
        far: FakeObexd,
        events: Receiver<ConnectivityEvent>,
        watched: Receiver<(String, Sender<TransferNews>)>,
        owner: Arc<Mutex<Option<Wake>>>,
        shutdown: Arc<AtomicBool>,
        scratch: Scratch,
    }

    impl Rig {
        fn start() -> Self {
            let (start, ends) = fake_starter();
            Self::start_with(start, ends)
        }

        fn start_with(start: ObexStarter, ends: Receiver<FakeObexd>) -> Self {
            let scratch = Scratch::new("rig");
            let layout = Layout {
                root: scratch.path().join("root"),
                downloads: scratch.path().join("downloads"),
            };
            fs::create_dir_all(&layout.root).expect("root");
            let (watch_log, watched) = mpsc::channel();
            let owner = Arc::new(Mutex::new(None));
            let slot = Arc::clone(&owner);
            let seams = Seams {
                start,
                watch: Box::new(move |transfer, news| {
                    let _ = watch_log.send((transfer.to_owned(), news));
                    Ok(Box::new(()) as Box<dyn Send>)
                }),
                owner: Box::new(move |wake| {
                    *slot.lock().expect("slot") = Some(wake);
                    Some(Box::new(()) as Box<dyn Send>)
                }),
            };
            let (sender, events) = mpsc::channel();
            let shutdown = Arc::new(AtomicBool::new(false));
            let obex = Obex::start(
                seams,
                layout,
                Arc::new(move |event| sender.send(event).is_ok()),
                &shutdown,
            );
            // With a refusing starter no far end arrives.
            let far = ends
                .recv_timeout(WAIT)
                .unwrap_or_else(|_| FakeObexd::detached());
            Self {
                obex,
                far,
                events,
                watched,
                owner,
                shutdown,
                scratch,
            }
        }

        fn root(&self) -> PathBuf {
            self.scratch.path().join("root")
        }

        fn downloads(&self) -> PathBuf {
            self.scratch.path().join("downloads")
        }

        fn push(&self, name: &str) {
            self.push_numbered(PUSH, name);
        }

        fn push_numbered(&self, push: u64, name: &str) {
            self.far
                .pushes
                .send(PushEvent::Ask(PushRequest {
                    push,
                    transfer: TRANSFER.to_owned(),
                    address: PHONE.to_owned(),
                    device: "Phone".to_owned(),
                    name: name.to_owned(),
                    size: Some(3_200_000),
                    mime: Some("image/jpeg".to_owned()),
                }))
                .expect("the agent listens");
        }

        fn published(&self) -> ConnectivityEvent {
            self.events.recv_timeout(WAIT).expect("an event")
        }

        fn answered(&self) -> PushAnswer {
            self.far.answers.recv_timeout(WAIT).expect("an answer")
        }

        /// Pushes `name`, accepts it and returns the news sender of its
        /// watch.
        fn accepted(&self, name: &str) -> Sender<TransferNews> {
            self.push(name);
            assert!(matches!(
                self.published(),
                ConnectivityEvent::Pairing(PairingAsk::Push(_))
            ));
            self.obex.answer(&address(PHONE), PUSH, true);
            assert!(matches!(self.answered(), PushAnswer::Accept { .. }));
            let (transfer, news) = self.watched.recv_timeout(WAIT).expect("a watch");
            assert_eq!(transfer, TRANSFER);
            assert!(matches!(self.published(), ConnectivityEvent::Transfer(_)));
            news
        }

        fn stop(self) {
            self.shutdown.store(true, Ordering::Release);
            let worker = self.obex.into_worker().expect("a worker");
            assert!(worker.join_within(WAIT));
        }
    }

    impl FakeObexd {
        fn detached() -> Self {
            let (pushes, _) = mpsc::channel();
            let (_, answers) = mpsc::channel();
            Self {
                pushes,
                answers,
                dropped: Arc::new(AtomicBool::new(false)),
                cancelled: mpsc::channel().1,
            }
        }
    }

    #[test]
    fn a_push_becomes_an_ask_with_its_kind_and_size() {
        let rig = Rig::start();
        rig.push("foto.jpg");
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Push(PushAsk {
                push: PUSH,
                device: address(PHONE),
                alias: "Phone".to_owned(),
                name: "foto.jpg".to_owned(),
                size: Some(3_200_000),
                kind: FileKind::Image,
            }))
        );
        rig.obex.answer(&address(PHONE), PUSH, false);
        assert_eq!(rig.answered(), PushAnswer::Reject { push: PUSH });
        rig.stop();
    }

    #[test]
    fn a_push_from_an_unlisted_sender_is_keyed_by_what_it_gave() {
        let rig = Rig::start();
        rig.far
            .pushes
            .send(PushEvent::Ask(PushRequest {
                push: PUSH,
                transfer: TRANSFER.to_owned(),
                address: "11:22:33:44:55:66".to_owned(),
                device: "11:22:33:44:55:66".to_owned(),
                name: "a.txt".to_owned(),
                size: None,
                mime: None,
            }))
            .expect("listens");
        let ConnectivityEvent::Pairing(PairingAsk::Push(ask)) = rig.published() else {
            panic!("a push ask");
        };
        assert_eq!(ask.device, address("11:22:33:44:55:66"));
        assert_eq!(ask.kind, FileKind::Other);
        rig.far.pushes.send(PushEvent::Withdrawn).expect("listens");
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Withdrawn(AskAgent::Files))
        );
        rig.stop();
    }

    #[test]
    fn accept_replies_the_sanitised_name() {
        let rig = Rig::start();
        rig.push("../../.bashrc");
        let ConnectivityEvent::Pairing(PairingAsk::Push(ask)) = rig.published() else {
            panic!("a push ask");
        };
        // Another device's answer is dropped; the right one goes through.
        rig.obex.answer(&address("AA:BB:CC:00:00:99"), PUSH, true);
        rig.obex.answer(&ask.device, PUSH, true);
        assert_eq!(rig.answered(), accept_reply("bashrc"));
        rig.stop();
    }

    #[test]
    fn complete_moves_into_downloads() {
        let rig = Rig::start();
        let news = rig.accepted("foto.jpg");
        let partial = rig.root().join("foto.jpg");
        fs::write(&partial, b"jpeg bytes").expect("partial");
        news.send(TransferNews::Progress {
            transferred: 5,
            size: Some(10),
        })
        .expect("listens");
        let ConnectivityEvent::Transfer(state) = rig.published() else {
            panic!("progress");
        };
        assert_eq!((state.transferred, state.size), (5, Some(10)));
        news.send(TransferNews::Complete {
            filename: Some(partial.to_string_lossy().into_owned()),
        })
        .expect("listens");
        let ConnectivityEvent::TransferDone { name, size, path } = rig.published() else {
            panic!("done");
        };
        assert_eq!(name, "foto.jpg");
        assert_eq!(size, 10);
        assert_eq!(path, rig.downloads().join("foto.jpg"));
        assert_eq!(fs::read(&path).expect("moved"), b"jpeg bytes");
        assert!(!partial.exists(), "the source is removed once placed");
        rig.stop();
    }

    #[test]
    fn move_never_overwrites() {
        let rig = Rig::start();
        fs::create_dir_all(rig.downloads()).expect("downloads");
        fs::write(rig.downloads().join("foto.jpg"), b"mine").expect("old");
        let news = rig.accepted("foto.jpg");
        let partial = rig.root().join("foto.jpg");
        fs::write(&partial, b"theirs").expect("partial");
        news.send(TransferNews::Complete {
            // Too short a transfer for obexd to say where it wrote.
            filename: None,
        })
        .expect("listens");
        let ConnectivityEvent::TransferDone { path, .. } = rig.published() else {
            panic!("done");
        };
        assert_eq!(path, rig.downloads().join("foto (1).jpg"));
        assert_eq!(
            fs::read(rig.downloads().join("foto.jpg")).expect("old"),
            b"mine"
        );
        assert_eq!(fs::read(&path).expect("new"), b"theirs");
        rig.stop();
    }

    fn failed(name: &str, end: TransferEnd) -> ConnectivityEvent {
        ConnectivityEvent::TransferFailed {
            name: name.to_owned(),
            alias: "Phone".to_owned(),
            end,
        }
    }

    #[test]
    fn a_cancel_ends_at_once_and_leaves_nothing_when_obexd_follows() {
        let rig = Rig::start();
        let news = rig.accepted("foto.jpg");
        let partial = rig.root().join("foto.jpg");
        fs::write(&partial, b"half").expect("partial");
        rig.obex.cancel();
        // The sender stalls: obexd says nothing, and it is over all the same.
        assert_eq!(rig.published(), failed("foto.jpg", TransferEnd::Person));
        assert!(!partial.exists());
        assert_eq!(
            rig.far.cancelled.recv_timeout(WAIT).expect("cancelled"),
            TRANSFER
        );
        // The next file is asked and received meanwhile, under a name that
        // obexd's late delete of the first does not reach.
        let next = rig.accepted("foto.jpg");
        // The late end removes what came after, and nothing is moved.
        fs::write(&partial, b"late").expect("late");
        news.send(TransferNews::Complete {
            filename: Some(partial.to_string_lossy().into_owned()),
        })
        .expect("listens");
        next.send(TransferNews::Failed).expect("listens");
        assert_eq!(rig.published(), failed("foto (1).jpg", TransferEnd::Sender));
        let gone = std::time::Instant::now() + WAIT;
        while partial.exists() && std::time::Instant::now() < gone {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!partial.exists());
        assert!(!rig.downloads().exists(), "nothing was moved");
        rig.stop();
    }

    #[test]
    fn the_ask_shows_the_whole_name_the_file_is_written_under() {
        let rig = Rig::start();
        let raw = format!(
            "factura{}.pdf{}.desktop",
            "-2026".repeat(20),
            " ".repeat(40)
        );
        rig.push(&raw);
        let ConnectivityEvent::Pairing(PairingAsk::Push(ask)) = rig.published() else {
            panic!("a push ask");
        };
        assert!(ask.name.ends_with(".pdf .desktop"), "{}", ask.name);
        rig.obex.answer(&ask.device, PUSH, true);
        assert_eq!(rig.answered(), accept_reply(&ask.name));
        rig.stop();
    }

    #[test]
    fn a_file_that_cannot_be_placed_says_so_and_leaves_nothing() {
        let rig = Rig::start();
        // A file where the downloads folder should be.
        fs::write(rig.downloads(), b"in the way").expect("blocker");
        let news = rig.accepted("foto.jpg");
        let partial = rig.root().join("foto.jpg");
        fs::write(&partial, b"whole").expect("whole");
        news.send(TransferNews::Complete { filename: None })
            .expect("listens");
        assert_eq!(rig.published(), failed("foto.jpg", TransferEnd::NotSaved));
        assert!(!partial.exists());
        rig.stop();
    }

    #[test]
    fn a_lost_obexd_ends_its_transfer_and_waits_for_the_next() {
        let rig = Rig::start();
        let _news = rig.accepted("foto.jpg");
        let wake = rig.owner.lock().expect("slot").clone().expect("watching");
        wake(false);
        assert_eq!(rig.published(), failed("foto.jpg", TransferEnd::Broken));
        // Unregistering would start obexd again.
        std::thread::sleep(QUIET);
        assert!(!rig.far.dropped.load(Ordering::Acquire));
        rig.stop();
    }

    #[test]
    fn a_rejected_or_failed_transfer_is_never_moved() {
        let rig = Rig::start();
        // Rejected: nothing is watched and nothing arrives.
        rig.push("no.jpg");
        rig.published();
        rig.obex.answer(&address(PHONE), PUSH, false);
        assert_eq!(rig.answered(), PushAnswer::Reject { push: PUSH });
        assert!(rig.watched.recv_timeout(QUIET).is_err());
        // Failed by the device: the partial file goes, nothing is moved.
        let news = rig.accepted("yes.jpg");
        let partial = rig.root().join("yes.jpg");
        fs::write(&partial, b"half").expect("partial");
        news.send(TransferNews::Failed).expect("listens");
        assert_eq!(
            rig.published(),
            ConnectivityEvent::TransferFailed {
                name: "yes.jpg".to_owned(),
                alias: "Phone".to_owned(),
                end: TransferEnd::Sender,
            }
        );
        assert!(!partial.exists());
        assert!(!rig.downloads().join("yes.jpg").exists());
        // A late completion of the ended transfer moves nothing.
        let _ = news.send(TransferNews::Complete {
            filename: Some(partial.to_string_lossy().into_owned()),
        });
        assert!(rig.events.recv_timeout(QUIET).is_err());
        rig.stop();
    }

    #[test]
    fn a_file_outside_obexds_folder_is_never_moved() {
        let rig = Rig::start();
        let news = rig.accepted("foto.jpg");
        let elsewhere = rig.scratch.path().join("elsewhere.txt");
        fs::write(&elsewhere, b"not obexd's").expect("file");
        news.send(TransferNews::Complete {
            filename: Some(elsewhere.to_string_lossy().into_owned()),
        })
        .expect("listens");
        assert!(matches!(
            rig.published(),
            ConnectivityEvent::TransferFailed { .. }
        ));
        assert!(elsewhere.exists(), "the source stays");
        assert!(!rig.downloads().join("foto.jpg").exists());
        rig.stop();
    }

    #[test]
    fn a_push_while_one_runs_is_rejected_at_once() {
        let rig = Rig::start();
        let _news = rig.accepted("one.jpg");
        rig.push("two.jpg");
        assert_eq!(rig.answered(), PushAnswer::Reject { push: PUSH });
        assert!(rig.events.recv_timeout(QUIET).is_err(), "no second ask");
        rig.stop();
    }

    #[test]
    fn an_answer_to_a_withdrawn_push_never_accepts_the_next() {
        let rig = Rig::start();
        rig.push("one.jpg");
        rig.published();
        rig.far.pushes.send(PushEvent::Withdrawn).expect("listens");
        rig.published();
        rig.push_numbered(PUSH + 1, "two.jpg");
        rig.published();
        // The yes given to the first push, arriving late.
        rig.obex.answer(&address(PHONE), PUSH, true);
        assert!(rig.far.answers.recv_timeout(QUIET).is_err());
        rig.obex.answer(&address(PHONE), PUSH + 1, false);
        assert_eq!(rig.answered(), PushAnswer::Reject { push: PUSH + 1 });
        rig.stop();
    }

    #[test]
    fn a_late_cancel_or_answer_leaves_what_came_after() {
        let rig = Rig::start();
        rig.push("one.jpg");
        rig.published();
        // A cancel of a transfer that already ended.
        rig.obex.cancel();
        rig.obex.answer(&address(PHONE), PUSH, true);
        assert_eq!(rig.answered(), accept_reply("one.jpg"));
        rig.published();
        // A second answer while the file arrives.
        rig.obex.answer(&address(PHONE), PUSH, true);
        let (_, news) = rig.watched.recv_timeout(WAIT).expect("a watch");
        news.send(TransferNews::Failed).expect("listens");
        assert_eq!(rig.published(), failed("one.jpg", TransferEnd::Sender));
        rig.stop();
    }

    #[test]
    fn a_withdrawn_push_closes_its_ask() {
        let rig = Rig::start();
        rig.push("one.jpg");
        rig.published();
        rig.far.pushes.send(PushEvent::Withdrawn).expect("listens");
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Withdrawn(AskAgent::Files))
        );
        // Nothing waits any more: an answer is dropped, and a stray
        // withdrawal says nothing.
        rig.obex.answer(&address(PHONE), PUSH, true);
        rig.far.pushes.send(PushEvent::Withdrawn).expect("listens");
        assert!(rig.events.recv_timeout(QUIET).is_err());
        assert!(rig.far.answers.try_recv().is_err());
        rig.stop();
    }

    #[test]
    fn obex_already_exists_degrades_once() {
        let (started, ends) = mpsc::channel();
        let attempts = Arc::new(AtomicU64::new(0));
        let count = Arc::clone(&attempts);
        let start: ObexStarter = Box::new(move |pushes, answers| {
            // Busy for the first two tries, then free.
            if count.fetch_add(1, Ordering::AcqRel) < 2 {
                return Err(BluetoothError::Busy);
            }
            let dropped = Arc::new(AtomicBool::new(false));
            let (cancel_log, cancelled) = mpsc::channel();
            let _ = started.send(FakeObexd {
                pushes,
                answers,
                dropped: Arc::clone(&dropped),
                cancelled,
            });
            Ok(Box::new(Gone(dropped, cancel_log)) as Box<dyn ObexAgent>)
        });
        let (sender, events) = mpsc::channel();
        let (unused, _) = mpsc::channel();
        let shutdown = Arc::new(AtomicBool::new(false));
        let owner = Arc::new(Mutex::new(None::<Wake>));
        let slot = Arc::clone(&owner);
        let scratch = Scratch::new("busy");
        let seams = Seams {
            start,
            watch: Box::new(move |transfer, news| {
                let _ = unused.send((transfer.to_owned(), news));
                Ok(Box::new(()) as Box<dyn Send>)
            }),
            owner: Box::new(move |wake| {
                *slot.lock().expect("slot") = Some(wake);
                Some(Box::new(()) as Box<dyn Send>)
            }),
        };
        let obex = Obex::start(
            seams,
            Layout {
                root: scratch.path().join("root"),
                downloads: scratch.path().join("downloads"),
            },
            Arc::new(move |event| sender.send(event).is_ok()),
            &shutdown,
        );
        assert_eq!(
            events.recv_timeout(WAIT).expect("an event"),
            ConnectivityEvent::ObexUnavailable
        );
        // The second Busy changes nothing: told once.
        let wake = loop {
            if let Some(wake) = owner.lock().expect("slot").clone() {
                break wake;
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        wake(true);
        assert!(events.recv_timeout(QUIET).is_err(), "told once");
        assert_eq!(attempts.load(Ordering::Acquire), 2);
        // The next owner finds the slot free: registered, nothing more said.
        wake(true);
        let far = ends.recv_timeout(WAIT).expect("registered");
        assert_eq!(attempts.load(Ordering::Acquire), 3);
        assert!(events.recv_timeout(QUIET).is_err());
        shutdown.store(true, Ordering::Release);
        let worker = obex.into_worker().expect("a worker");
        assert!(worker.join_within(WAIT));
        assert!(
            far.dropped.load(Ordering::Acquire),
            "unregistered at the end"
        );
    }

    #[test]
    fn a_refused_registration_that_is_not_busy_degrades_the_same_way() {
        let start: ObexStarter = Box::new(|_, _| Err(BluetoothError::Unavailable));
        let (_, ends) = mpsc::channel();
        let rig = Rig::start_with(start, ends);
        assert_eq!(rig.published(), ConnectivityEvent::ObexUnavailable);
        rig.stop();
    }

    #[test]
    fn a_new_owner_ends_what_the_old_one_had_and_registers_again() {
        let (start, ends) = fake_starter();
        let rig = Rig::start_with(start, ends);
        rig.push("one.jpg");
        rig.published();
        let wake = rig.owner.lock().expect("slot").clone().expect("watching");
        wake(true);
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Withdrawn(AskAgent::Files))
        );
        assert!(
            rig.far.dropped.load(Ordering::Acquire) || {
                std::thread::sleep(QUIET);
                rig.far.dropped.load(Ordering::Acquire)
            }
        );
        rig.stop();
    }

    #[test]
    fn move_into_places_the_file_and_never_overwrites() {
        let scratch = Scratch::new("move");
        let source = scratch.path().join("src.bin");
        let dir = scratch.path().join("dl");
        fs::write(&source, b"data").expect("source");
        let first = move_into(&source, &dir, "a.bin").expect("moved");
        assert_eq!(first, dir.join("a.bin"));
        assert!(!source.exists());
        fs::write(&source, b"more").expect("source");
        let second = move_into(&source, &dir, "a.bin").expect("moved");
        assert_eq!(second, dir.join("a (1).bin"));
        assert_eq!(fs::read(&first).expect("first"), b"data");
        assert_eq!(fs::read(&second).expect("second"), b"more");
    }

    #[test]
    fn a_staged_copy_leaves_the_source_and_a_synced_file() {
        let scratch = Scratch::new("stage");
        let source = scratch.path().join("src.bin");
        fs::write(&source, b"payload").expect("source");
        let copy = stage_copy(&source, scratch.path()).expect("copy");
        assert_eq!(fs::read(&copy).expect("copy"), b"payload");
        assert!(source.exists(), "a copy never removes its source");
    }

    #[test]
    fn only_a_regular_file_directly_under_the_root_is_received() {
        let scratch = Scratch::new("received");
        let root = scratch.path().join("root");
        fs::create_dir_all(root.join("sub")).expect("root");
        fs::write(root.join("a.txt"), b"a").expect("file");
        fs::write(root.join("sub").join("b.txt"), b"b").expect("file");
        std::os::unix::fs::symlink("/etc/hostname", root.join("link")).expect("link");
        let under = |name: &str| received_file(&root, root.join(name));
        assert!(under("a.txt").is_some());
        assert!(under("sub/b.txt").is_none(), "a deeper path");
        assert!(under("link").is_none(), "a link");
        assert!(under("missing").is_none());
        assert!(received_file(&root, "/etc/hostname".into()).is_none());
        assert!(received_file(&root, root.join("../a.txt")).is_none());
    }
}
