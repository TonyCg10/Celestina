//! Selenita's own bus interface, `org.celestina.Selenita1`, served beside the
//! shared `Application1` at the object path of the app's name.
//!
//! The methods only hand requests to the loop: `Capture(s)` takes `screen`,
//! `window` or `region`; `ToggleRecording()`, `RecordFocused()`,
//! `RecordWindow()`, `RecordRegion()`,
//! `StopRecording()`, `Pause()`, `Resume()` and `Discard()` drive the
//! recording; `Adopt(s key)` hands back a file another application wrote,
//! whose `pathkey` key goes on to the capture worker, which keeps it only
//! under the `history::adopted` rule; `OpenCapture(s key)` asks for the
//! corner preview of a capture (`--open-capture`), under the rule of
//! `selenita_engine::preview::open_capture`. Two properties say the recording:
//! `State` (`record::State::as_str`) and `Elapsed` (whole seconds, pauses
//! excluded), each with its change signal, emitted by a thread of its own so
//! the loop never writes to the bus.
//!
//! [`send`] is the other side: a key binding's launch asks a running
//! instance through it.

use std::sync::{
    mpsc::{self, Receiver, SyncSender},
    Arc, Mutex, PoisonError,
};

use celestina_core::{
    activation::{self, ActivationError, Owner},
    pathkey,
};
use selenita_core::{record::State, TargetKind};
use selenita_engine::flags::Launch;

use crate::app::{BUS_NAME, NAME};

#[cfg(test)]
mod tests;

/// The interface's name.
pub const INTERFACE: &str = "org.celestina.Selenita1";

/// How many requests may wait for the loop: a key held down must not grow
/// memory without bound.
const WAITING_LIMIT: usize = 4;

/// A request of the bus, as the loop receives it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Capture(TargetKind),
    ToggleRecording,
    RecordFocused,
    RecordWindow,
    RecordRegion,
    StopRecording,
    Pause,
    Resume,
    Discard,
    /// A file handed back, by its `pathkey` key.
    Adopt(String),
    /// A capture to show in the corner preview, by its `pathkey` key.
    OpenCapture(String),
}

impl Request {
    /// What a key binding's `launch` asks a running instance, if anything.
    pub fn of_launch(launch: Launch) -> Option<Request> {
        match launch {
            Launch::Screenshot(kind) => Some(Request::Capture(kind)),
            Launch::Record => Some(Request::ToggleRecording),
            Launch::RecordFocused => Some(Request::RecordFocused),
            Launch::RecordWindow => Some(Request::RecordWindow),
            Launch::RecordRegion => Some(Request::RecordRegion),
            Launch::Stop => Some(Request::StopRecording),
            Launch::OpenCapture(path) => Some(Request::OpenCapture(pathkey::encode(&path))),
            Launch::Window | Launch::PickOutput => None,
        }
    }

    /// The method that carries it.
    fn method(&self) -> &'static str {
        match self {
            Request::Capture(_) => "Capture",
            Request::ToggleRecording => "ToggleRecording",
            Request::RecordFocused => "RecordFocused",
            Request::RecordWindow => "RecordWindow",
            Request::RecordRegion => "RecordRegion",
            Request::StopRecording => "StopRecording",
            Request::Pause => "Pause",
            Request::Resume => "Resume",
            Request::Discard => "Discard",
            Request::Adopt(_) => "Adopt",
            Request::OpenCapture(_) => "OpenCapture",
        }
    }
}

/// What the properties say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub state: State,
    /// Whole seconds recorded, pauses excluded.
    pub elapsed: u32,
}

impl Default for Snapshot {
    fn default() -> Self {
        Snapshot {
            state: State::Idle,
            elapsed: 0,
        }
    }
}

type Post = Box<dyn Fn(Request) + Send>;

/// Where the bus's requests wait until the loop runs, and go once it does.
#[derive(Clone, Default)]
pub struct Inbox {
    slot: Arc<Mutex<Slot>>,
}

#[derive(Default)]
struct Slot {
    waiting: Vec<Request>,
    post: Option<Post>,
}

impl Inbox {
    /// The loop runs: the requests that waited go to `post` now, every later
    /// one at once.
    pub fn connect(&self, post: impl Fn(Request) + Send + 'static) {
        let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        for request in std::mem::take(&mut slot.waiting) {
            post(request);
        }
        slot.post = Some(Box::new(post));
    }

    /// Hands `request` on, or keeps it while the loop does not run yet.
    pub fn hand(&self, request: Request) {
        let mut slot = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(post) = &slot.post {
            post(request);
        } else if slot.waiting.len() < WAITING_LIMIT {
            slot.waiting.push(request);
        }
    }
}

/// The served object: it hands requests on and reads the snapshot.
pub struct Selenita1 {
    inbox: Inbox,
    snapshot: Arc<Mutex<Snapshot>>,
}

impl Selenita1 {
    /// The object over `inbox`, reading what `publisher` publishes.
    pub fn new(inbox: Inbox, publisher: &Publisher) -> Selenita1 {
        Selenita1 {
            inbox,
            snapshot: Arc::clone(&publisher.snapshot),
        }
    }

    fn read(&self) -> Snapshot {
        *self.snapshot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hands on a key that names a path; anything else is ignored, so a
    /// stray caller learns nothing and changes nothing.
    fn hand_back(&self, key: &str) {
        self.hand_key(key, Request::Adopt);
    }

    fn hand_key(&self, key: &str, request: fn(String) -> Request) {
        if pathkey::decode(key).is_ok() {
            self.inbox.hand(request(key.to_owned()));
        }
    }
}

#[zbus::interface(name = "org.celestina.Selenita1")]
impl Selenita1 {
    fn capture(&self, target: &str) -> zbus::fdo::Result<()> {
        let kind = target
            .parse::<TargetKind>()
            .map_err(|error| zbus::fdo::Error::InvalidArgs(error.to_string()))?;
        self.inbox.hand(Request::Capture(kind));
        Ok(())
    }

    fn toggle_recording(&self) {
        self.inbox.hand(Request::ToggleRecording);
    }

    fn record_focused(&self) {
        self.inbox.hand(Request::RecordFocused);
    }

    fn record_window(&self) {
        self.inbox.hand(Request::RecordWindow);
    }

    fn record_region(&self) {
        self.inbox.hand(Request::RecordRegion);
    }

    fn stop_recording(&self) {
        self.inbox.hand(Request::StopRecording);
    }

    fn pause(&self) {
        self.inbox.hand(Request::Pause);
    }

    fn resume(&self) {
        self.inbox.hand(Request::Resume);
    }

    fn discard(&self) {
        self.inbox.hand(Request::Discard);
    }

    fn adopt(&self, key: &str) {
        self.hand_back(key);
    }

    fn open_capture(&self, key: &str) {
        self.hand_key(key, Request::OpenCapture);
    }

    #[zbus(property)]
    fn state(&self) -> String {
        self.read().state.as_str().to_owned()
    }

    #[zbus(property)]
    fn elapsed(&self) -> u32 {
        self.read().elapsed
    }
}

/// The loop's side of the properties: it writes the snapshot and nudges the
/// thread that emits the change signals.
pub struct Publisher {
    snapshot: Arc<Mutex<Snapshot>>,
    nudge: Option<SyncSender<()>>,
}

impl Default for Publisher {
    fn default() -> Self {
        Publisher::detached()
    }
}

impl Publisher {
    /// A publisher with no bus: the snapshot is kept and told to nobody.
    pub fn detached() -> Publisher {
        Publisher {
            snapshot: Arc::default(),
            nudge: None,
        }
    }

    /// What the properties say now.
    pub fn snapshot(&self) -> Snapshot {
        *self.snapshot.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Publishes `now`; whether it changed anything.
    pub fn publish(&self, now: Snapshot) -> bool {
        {
            let mut slot = self.snapshot.lock().unwrap_or_else(PoisonError::into_inner);
            if *slot == now {
                return false;
            }
            *slot = now;
        }
        if let Some(nudge) = &self.nudge {
            // A full channel already has a nudge waiting; a closed one means
            // the thread is gone and nobody hears the bus any more.
            let _ = nudge.try_send(());
        }
        true
    }
}

/// Serves [`Selenita1`] over `inbox` on the connection that owns the name,
/// at the object path of [`NAME`], and starts the thread that emits its
/// change signals. Without the interface (said on stderr) the publisher
/// keeps its snapshot for nobody.
pub fn serve(owner: &Owner, inbox: Inbox) -> Publisher {
    let mut publisher = Publisher::detached();
    let path = activation::object_path(&NAME);
    let server = owner.connection().object_server();
    let served = server
        .at(path.as_str(), Selenita1::new(inbox, &publisher))
        .and_then(|_| server.interface::<_, Selenita1>(path.as_str()));
    let interface = match served {
        Ok(interface) => interface,
        Err(error) => {
            eprintln!("selenita: {INTERFACE} is unavailable: {error}");
            return publisher;
        }
    };
    let (nudge, woken) = mpsc::sync_channel(1);
    let snapshot = Arc::clone(&publisher.snapshot);
    let started = std::thread::Builder::new()
        .name("selenita-bus".to_owned())
        .spawn(move || announce(&interface, &snapshot, &woken));
    match started {
        Ok(_) => publisher.nudge = Some(nudge),
        Err(error) => eprintln!("selenita: the bus's change signals are off: {error}"),
    }
    publisher
}

/// Emits the change signals of what changed since the last nudge, until the
/// publisher is gone.
fn announce(
    interface: &zbus::blocking::object_server::InterfaceRef<Selenita1>,
    snapshot: &Mutex<Snapshot>,
    woken: &Receiver<()>,
) {
    let mut told = Snapshot::default();
    while woken.recv().is_ok() {
        let now = *snapshot.lock().unwrap_or_else(PoisonError::into_inner);
        let emitter = interface.signal_emitter();
        let served = interface.get();
        // A failed emit leaves the property readable; the next change tells
        // it again.
        if now.state != told.state {
            let _ = zbus::block_on(served.state_changed(emitter));
        }
        if now.elapsed != told.elapsed {
            let _ = zbus::block_on(served.elapsed_changed(emitter));
        }
        told = now;
    }
}

/// Asks a running instance for `request`: `Ok(true)` when it answered,
/// `Ok(false)` when none runs.
///
/// # Errors
///
/// The bus failed, or the running instance refused.
pub fn send(request: &Request) -> Result<bool, ActivationError> {
    let connection = zbus::blocking::connection::Builder::session()
        .map(|builder| builder.method_timeout(activation::HAND_OFF_TIMEOUT))
        .and_then(zbus::blocking::connection::Builder::build)?;
    let bus = zbus::blocking::fdo::DBusProxy::new(&connection)?;
    let name = zbus::names::BusName::try_from(BUS_NAME)
        .map_err(|error| ActivationError::Bus(error.to_string()))?;
    if !bus.name_has_owner(name).map_err(zbus::Error::from)? {
        return Ok(false);
    }
    let path = activation::object_path(&NAME);
    let proxy = zbus::blocking::Proxy::new(&connection, BUS_NAME, path.as_str(), INTERFACE)?;
    match request {
        Request::Capture(kind) => proxy.call::<_, _, ()>(request.method(), &(kind.as_str(),))?,
        Request::Adopt(key) | Request::OpenCapture(key) => {
            proxy.call::<_, _, ()>(request.method(), &(key.as_str(),))?
        }
        _ => proxy.call::<_, _, ()>(request.method(), &())?,
    }
    Ok(true)
}
