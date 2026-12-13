//! The Bluetooth backend's thread: it owns the backend, the watcher and the
//! pairing agent's registration, takes the section's commands in batches and
//! answers every batch with one fresh read.
//!
//! The pairing agent does not go through the command loop: a `pair` call
//! blocks this thread until the pairing ends, and the agent's questions
//! arrive meanwhile. They travel on a channel of their own to a forwarder
//! thread that posts them to the window; the window's answer goes back
//! through the [`Port`], which the page holds.

use std::{
    any::Any,
    fmt,
    sync::{
        mpsc::{channel, Receiver, RecvTimeoutError, Sender},
        Arc, Mutex, PoisonError,
    },
    time::Duration,
};

use cuprita_core::{
    agent::{AgentAnswer, AgentRequest},
    bluetooth::Bluetooth,
    bluez::{self, BluezBluetooth},
    error::BluetoothError,
    fake::FakeBluetooth,
    model::{BluetoothDevice, BluetoothSnapshot, DeviceKind},
};

use crate::fake::Mode;

/// Whatever keeps a watcher or an agent registration alive; dropping it ends
/// it.
pub type Keepalive = Box<dyn Any + Send>;

/// A part of the connection the backend works without but that the section
/// wants: the change watcher, the pairing agent.
pub enum Part {
    /// The backend has none (the fake's watcher).
    Absent,
    Running(Keepalive),
    /// It could not start; the section still reads, but changes are not
    /// seen or pairing cannot ask for codes.
    Failed(BluetoothError),
}

/// A backend with its watcher and its agent.
pub struct Connection {
    pub backend: Box<dyn Bluetooth>,
    pub watcher: Part,
    pub agent: Part,
}

/// What a question of the agent is: a request that nobody may read in a
/// log. `Debug` names the kind and never the device or the code.
#[derive(Clone, PartialEq, Eq)]
pub struct Request(pub AgentRequest);

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let kind = match self.0 {
            AgentRequest::Pin { .. } => "pin",
            AgentRequest::Confirm { .. } => "confirm",
            AgentRequest::DisplayPasskey { .. } => "display",
            AgentRequest::Cancel => "cancel",
        };
        write!(f, "Request({kind}, redacted)")
    }
}

/// Where the page's answers go to the agent of the current connection. The
/// page holds one for its whole life; each connection that registers an
/// agent installs a fresh channel, so an answer never reaches the agent of
/// a connection that was dropped.
#[derive(Clone, Default)]
pub struct Port(Arc<Mutex<Option<Sender<AgentAnswer>>>>);

impl Port {
    pub fn new() -> Port {
        Port::default()
    }

    /// A channel for the agent that starts now; the old one is dropped, which
    /// ends its delivery thread.
    pub fn open(&self) -> Receiver<AgentAnswer> {
        let (answers, inbox) = channel();
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(answers);
        inbox
    }

    /// Sends `answer` to the agent; `false` when there is no agent to hear
    /// it.
    pub fn answer(&self, answer: AgentAnswer) -> bool {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(|answers| answers.send(answer).is_ok())
    }
}

impl fmt::Debug for Port {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Port")
    }
}

/// What a connection is built with: the worker's own command channel (the
/// watcher writes `Refresh` to it), the channel the agent's questions go
/// down, and the port its answers come back through.
pub struct Wiring {
    pub wake: Sender<Command>,
    pub requests: Sender<AgentRequest>,
    pub port: Port,
}

/// How the worker reaches its backend; called again after a failure.
pub type Connector = Box<dyn FnMut(&Wiring) -> Result<Connection, BluetoothError> + Send>;

/// Which parts of a connection to start again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Want {
    pub watcher: bool,
    pub agent: bool,
}

/// Starts again only the parts `Want` names and gives them back as
/// `(watcher, agent)`; the part not wanted comes back `Part::Absent` and is
/// ignored. A healthy agent keeps its registration and its pending request.
pub type Rebuilder = Box<dyn FnMut(&Wiring, Want) -> (Part, Part) + Send>;

/// One change of the Bluetooth state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Powered(bool),
    Discovering(bool),
    /// Pair with the device at this address; blocks until the pairing ends.
    Pair(String),
    Connect(String),
    Disconnect(String),
    /// Forget the device at this address, called `name` in the notice.
    Forget {
        address: String,
        name: String,
    },
}

/// What the section asks of the worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Read again (the watcher saw a change, or the section was shown).
    Refresh,
    /// Drop the backend and connect again, then read.
    Reconnect,
    /// A change; `seq` grows with every change and comes back in the
    /// answer.
    Change { seq: u64, change: Change },
    /// End the worker.
    Stop,
}

/// What the worker tells the section.
#[derive(Debug)]
pub enum Msg {
    /// The state after a batch: every change up to `applied` was tried.
    /// `epoch` tells which worker answers.
    Loaded {
        epoch: u64,
        applied: u64,
        result: Result<BluetoothSnapshot, BluetoothError>,
        /// Why the connection is not fully served, if it is not.
        watch: Option<BluetoothError>,
    },
    /// A change the backend refused; the section says so in a notice.
    Failed { epoch: u64, error: BluetoothError },
    /// A pairing ended, however it did: whatever it showed is over.
    PairEnded { epoch: u64, address: String },
    /// A device was forgotten, called `name`.
    Forgotten { epoch: u64, name: String },
    /// The agent asks something. Never printed: see [`Request`].
    Agent { epoch: u64, request: Request },
    /// Abandoning a pairing under way finished.
    CancelDone {
        epoch: u64,
        result: Result<(), BluetoothError>,
    },
    /// The worker's thread ended without being stopped (it panicked).
    Lost { epoch: u64 },
}

/// The passkey the fake shows (the preview's).
pub const FAKE_PASSKEY: u32 = 482_913;
/// How long the fake waits for the person's answer.
pub const FAKE_ANSWER_WAIT: Duration = Duration::from_secs(60);

/// The scripted adapter of the preview: connected headphones, a mouse that
/// is paired and a phone that is not.
pub fn scripted() -> FakeBluetooth {
    let mut fake = FakeBluetooth::scripted();
    let device = |address: &str, name: &str, kind, paired, connected, battery| BluetoothDevice {
        address: address.to_owned(),
        name: name.to_owned(),
        kind,
        paired,
        connected,
        trusted: paired,
        battery,
    };
    fake.state.devices = vec![
        device(
            "AA:BB:CC:00:00:01",
            "WH-1000XM5",
            DeviceKind::Audio,
            true,
            true,
            Some(80),
        ),
        device(
            "AA:BB:CC:00:00:03",
            "MX Master 3S",
            DeviceKind::Input,
            true,
            false,
            None,
        ),
        device(
            "AA:BB:CC:00:00:02",
            "Pixel 8",
            DeviceKind::Phone,
            false,
            false,
            None,
        ),
    ];
    fake
}

/// The fake adapter that pairs the way BlueZ does: it asks the agent to
/// confirm a passkey and waits for the answer.
pub struct Asking {
    inner: FakeBluetooth,
    requests: Sender<AgentRequest>,
    answers: Receiver<AgentAnswer>,
    wait: Duration,
}

impl Asking {
    pub fn new(
        inner: FakeBluetooth,
        requests: Sender<AgentRequest>,
        answers: Receiver<AgentAnswer>,
    ) -> Asking {
        Asking {
            inner,
            requests,
            answers,
            wait: FAKE_ANSWER_WAIT,
        }
    }
}

impl Bluetooth for Asking {
    fn snapshot(&mut self) -> Result<BluetoothSnapshot, BluetoothError> {
        self.inner.snapshot()
    }

    fn set_powered(&mut self, on: bool) -> Result<(), BluetoothError> {
        self.inner.set_powered(on)
    }

    fn set_discovering(&mut self, on: bool) -> Result<(), BluetoothError> {
        self.inner.set_discovering(on)
    }

    fn pair(&mut self, address: &str) -> Result<(), BluetoothError> {
        let device = self
            .inner
            .state
            .devices
            .iter()
            .find(|d| d.address == address)
            .map(|d| d.name.clone())
            .ok_or_else(|| BluetoothError::NotFound(address.to_owned()))?;
        // An answer left from an earlier pairing is not this one's.
        while self.answers.try_recv().is_ok() {}
        let asked = AgentRequest::Confirm {
            device,
            passkey: FAKE_PASSKEY,
        };
        if self.requests.send(asked).is_err() {
            return Err(BluetoothError::pairing_cancelled());
        }
        match self.answers.recv_timeout(self.wait) {
            Ok(AgentAnswer::Confirmed) => self.inner.pair(address),
            _ => Err(BluetoothError::pairing_cancelled()),
        }
    }

    fn connect(&mut self, address: &str) -> Result<(), BluetoothError> {
        self.inner.connect(address)
    }

    fn disconnect(&mut self, address: &str) -> Result<(), BluetoothError> {
        self.inner.disconnect(address)
    }

    fn forget(&mut self, address: &str) -> Result<(), BluetoothError> {
        self.inner.forget(address)
    }
}

/// The backends of `mode`: the scripted adapter, or BlueZ with its watcher
/// and its pairing agent.
pub fn connector(mode: Mode) -> Connector {
    match mode {
        Mode::Fake => Box::new(|wiring| {
            let answers = wiring.port.open();
            Ok(Connection {
                backend: Box::new(Asking::new(scripted(), wiring.requests.clone(), answers)),
                watcher: Part::Absent,
                agent: Part::Absent,
            })
        }),
        Mode::Real => Box::new(|wiring| {
            let backend = BluezBluetooth::connect_system()?;
            // Without them the section still reads, and the worker starts
            // the missing part again (`Engine::degraded`).
            Ok(Connection {
                backend: Box::new(backend),
                watcher: start_watcher(wiring),
                agent: start_agent(wiring),
            })
        }),
    }
}

fn start_watcher(wiring: &Wiring) -> Part {
    let wake = wiring.wake.clone();
    match bluez::watch(move || {
        let _ = wake.send(Command::Refresh);
    }) {
        Ok(handle) => Part::Running(Box::new(handle)),
        Err(error) => Part::Failed(error),
    }
}

fn start_agent(wiring: &Wiring) -> Part {
    match bluez::serve_agent(wiring.requests.clone(), wiring.port.open()) {
        Ok(handle) => Part::Running(Box::new(handle)),
        Err(error) => Part::Failed(error),
    }
}

/// The rebuilder of `mode`.
pub fn rebuilder(mode: Mode) -> Rebuilder {
    match mode {
        Mode::Fake => Box::new(|_, _| (Part::Absent, Part::Absent)),
        Mode::Real => Box::new(|wiring, want| {
            (
                if want.watcher {
                    start_watcher(wiring)
                } else {
                    Part::Absent
                },
                if want.agent {
                    start_agent(wiring)
                } else {
                    Part::Absent
                },
            )
        }),
    }
}

/// Abandons the pairing under way with `address` (a shown passkey has no
/// waiting call to answer, so BlueZ is told directly).
pub type Canceller = fn(&str) -> Result<(), BluetoothError>;

/// The canceller of `mode`.
pub fn canceller(mode: Mode) -> Canceller {
    match mode {
        Mode::Fake => |_| Ok(()),
        Mode::Real => bluez::cancel_pairing,
    }
}

/// How long a worker that cannot read, or read without all its parts, waits
/// before it tries again.
pub const RETRY_EVERY: Duration = Duration::from_secs(2);

/// The worker's state: its backend, when it has one.
pub struct Engine {
    connect: Connector,
    parts: Option<Rebuilder>,
    wiring: Wiring,
    connection: Option<Connection>,
    epoch: u64,
    applied: u64,
    /// The last read failed.
    unread: bool,
    retry: Duration,
}

impl Engine {
    pub fn new(connect: Connector, wiring: Wiring, epoch: u64) -> Engine {
        Engine {
            connect,
            parts: None,
            wiring,
            connection: None,
            epoch,
            applied: 0,
            unread: false,
            retry: RETRY_EVERY,
        }
    }

    /// How to start again only the part of a connection that failed, so a
    /// healthy agent and its pending request survive. Without it the whole
    /// connection is built anew.
    #[must_use]
    pub fn rebuilding_with(mut self, parts: Rebuilder) -> Engine {
        self.parts = Some(parts);
        self
    }

    /// The wait before a degraded worker tries again (the tests').
    #[must_use]
    pub fn retrying_every(mut self, retry: Duration) -> Engine {
        self.retry = retry;
        self
    }

    /// The last read failed, or a part of the connection did not start: the
    /// next batch builds the connection anew, and nothing but a timer brings
    /// that batch.
    pub fn degraded(&self) -> bool {
        self.unread || self.watch_error().is_some()
    }

    fn watch_error(&self) -> Option<BluetoothError> {
        let connection = self.connection.as_ref()?;
        [&connection.watcher, &connection.agent]
            .into_iter()
            .find_map(|part| match part {
                Part::Failed(error) => Some(error.clone()),
                _ => None,
            })
    }

    /// Runs one batch and returns what to tell the section: a `Failed` for
    /// each change refused, a `PairEnded` for each pairing, then one
    /// `Loaded`.
    pub fn run(&mut self, batch: Vec<Command>) -> Vec<Msg> {
        if self.unread || batch.iter().any(|c| matches!(c, Command::Reconnect)) {
            // Drops the old watcher and agent with it.
            self.connection = None;
        } else {
            self.repair();
        }
        let mut out = Vec::new();
        for command in batch {
            let Command::Change { seq, change } = command else {
                continue;
            };
            // Tried, even if refused: the read below tells the truth.
            self.applied = self.applied.max(seq);
            let result = self.apply(&change);
            let epoch = self.epoch;
            if let Err(error) = result {
                out.push(Msg::Failed { epoch, error });
            } else if let Change::Forget { name, .. } = &change {
                out.push(Msg::Forgotten {
                    epoch,
                    name: name.clone(),
                });
            }
            if let Change::Pair(address) = change {
                out.push(Msg::PairEnded { epoch, address });
            }
        }
        let result = self.read();
        self.unread = result.is_err();
        out.push(Msg::Loaded {
            epoch: self.epoch,
            applied: self.applied,
            result,
            watch: self.watch_error(),
        });
        out
    }

    /// Starts again the watcher or the agent that failed and leaves the rest
    /// of the connection as it is.
    fn repair(&mut self) {
        let Some(connection) = self.connection.as_mut() else {
            return;
        };
        let want = Want {
            watcher: matches!(connection.watcher, Part::Failed(_)),
            agent: matches!(connection.agent, Part::Failed(_)),
        };
        if !want.watcher && !want.agent {
            return;
        }
        let Some(parts) = self.parts.as_mut() else {
            self.connection = None;
            return;
        };
        let (watcher, agent) = parts(&self.wiring, want);
        if want.watcher {
            connection.watcher = watcher;
        }
        if want.agent {
            connection.agent = agent;
        }
    }

    /// The connection, made now if there is none.
    fn backend(&mut self) -> Result<&mut dyn Bluetooth, BluetoothError> {
        if self.connection.is_none() {
            self.connection = Some((self.connect)(&self.wiring)?);
        }
        match self.connection.as_mut() {
            Some(connection) => Ok(&mut *connection.backend),
            None => Err(BluetoothError::Unavailable),
        }
    }

    fn apply(&mut self, change: &Change) -> Result<(), BluetoothError> {
        let backend = self.backend()?;
        match change {
            Change::Powered(on) => backend.set_powered(*on),
            Change::Discovering(on) => backend.set_discovering(*on),
            Change::Pair(address) => backend.pair(address),
            Change::Connect(address) => backend.connect(address),
            Change::Disconnect(address) => backend.disconnect(address),
            Change::Forget { address, .. } => backend.forget(address),
        }
    }

    fn read(&mut self) -> Result<BluetoothSnapshot, BluetoothError> {
        self.backend()?.snapshot()
    }
}

/// Tells the section the thread ended without `Stop` (it unwound).
struct Watchdog<'a, F: Fn(Msg)> {
    post: &'a F,
    epoch: u64,
    clean: bool,
}

impl<F: Fn(Msg)> Drop for Watchdog<'_, F> {
    fn drop(&mut self) {
        if !self.clean {
            (self.post)(Msg::Lost { epoch: self.epoch });
        }
    }
}

/// Takes commands until `Stop` (or every sender is gone) and posts the
/// answers. While the engine is degraded, a quiet `retry` is a `Refresh`. A
/// panic posts `Lost`.
pub fn serve(engine: &mut Engine, commands: &Receiver<Command>, post: impl Fn(Msg)) {
    let mut watchdog = Watchdog {
        post: &post,
        epoch: engine.epoch,
        clean: false,
    };
    loop {
        let first = if engine.degraded() {
            match commands.recv_timeout(engine.retry) {
                Ok(command) => command,
                Err(RecvTimeoutError::Timeout) => Command::Refresh,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        } else {
            match commands.recv() {
                Ok(command) => command,
                Err(_) => break,
            }
        };
        let mut batch = vec![first];
        batch.extend(commands.try_iter());
        // The section is gone: nobody is left to read the answers.
        if batch.contains(&Command::Stop) {
            break;
        }
        for msg in engine.run(batch) {
            post(msg);
        }
    }
    watchdog.clean = true;
}

/// Carries the agent's questions to the window until the agent is gone. A
/// question the window cannot take (the loop is gone) is answered as
/// cancelled when something waits for it, so BlueZ never waits for a person
/// who cannot answer. A shown passkey and a withdrawal wait for nothing:
/// answering them would reach the next request that does.
pub fn forward(
    requests: &Receiver<AgentRequest>,
    deliver: impl Fn(AgentRequest) -> bool,
    port: &Port,
) {
    for request in requests {
        let waits = matches!(
            request,
            AgentRequest::Pin { .. } | AgentRequest::Confirm { .. }
        );
        if !deliver(request) && waits {
            port.answer(AgentAnswer::Cancelled);
        }
    }
}
