//! The Bluetooth backend's thread: it owns the backend and the watcher, takes
//! the section's commands in batches and answers every batch with one fresh
//! read. A `pair` call blocks this thread until the pairing ends; the codes
//! of a pairing are the shell's agent's to ask, not this window's.

use std::{
    any::Any,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender},
    time::Duration,
};

use cuprita_core::{
    bluetooth::Bluetooth,
    bluez::{self, BluezBluetooth},
    error::BluetoothError,
    fake::FakeBluetooth,
    model::{BluetoothDevice, BluetoothSnapshot, DeviceKind},
};

use crate::fake::Mode;

/// Whatever keeps a watcher alive; dropping it ends it.
pub type Keepalive = Box<dyn Any + Send>;

/// The part of the connection the backend works without but that the section
/// wants: the change watcher.
pub enum Part {
    /// The backend has none (the fake's watcher).
    Absent,
    Running(Keepalive),
    /// It could not start; the section still reads, but changes are not
    /// seen.
    Failed(BluetoothError),
}

/// A backend with its watcher.
pub struct Connection {
    pub backend: Box<dyn Bluetooth>,
    pub watcher: Part,
}

/// What a connection is built with: the worker's own command channel (the
/// watcher writes `Refresh` to it).
pub struct Wiring {
    pub wake: Sender<Command>,
}

/// How the worker reaches its backend; called again after a failure.
pub type Connector = Box<dyn FnMut(&Wiring) -> Result<Connection, BluetoothError> + Send>;

/// Starts the watcher again.
pub type Rebuilder = Box<dyn FnMut(&Wiring) -> Part + Send>;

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
    /// The worker's thread ended without being stopped (it panicked).
    Lost { epoch: u64 },
}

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

/// The backends of `mode`: the scripted adapter, or BlueZ with its watcher.
pub fn connector(mode: Mode) -> Connector {
    match mode {
        Mode::Fake => Box::new(|_| {
            Ok(Connection {
                backend: Box::new(scripted()),
                watcher: Part::Absent,
            })
        }),
        Mode::Real => Box::new(|wiring| {
            let backend = BluezBluetooth::connect_system()?;
            // Without it the section still reads, and the worker starts it
            // again (`Engine::degraded`).
            Ok(Connection {
                backend: Box::new(backend),
                watcher: start_watcher(wiring),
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

/// The rebuilder of `mode`.
pub fn rebuilder(mode: Mode) -> Rebuilder {
    match mode {
        Mode::Fake => Box::new(|_| Part::Absent),
        Mode::Real => Box::new(start_watcher),
    }
}

/// How long a worker that cannot read, or read without its watcher, waits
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

    /// How to start the watcher again alone. Without it the whole connection
    /// is built anew.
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

    /// The last read failed, or the watcher did not start: the next batch
    /// builds the connection anew, and nothing but a timer brings that
    /// batch.
    pub fn degraded(&self) -> bool {
        self.unread || self.watch_error().is_some()
    }

    fn watch_error(&self) -> Option<BluetoothError> {
        match &self.connection.as_ref()?.watcher {
            Part::Failed(error) => Some(error.clone()),
            _ => None,
        }
    }

    /// Runs one batch and returns what to tell the section: a `Failed` for
    /// each change refused, a `PairEnded` for each pairing, then one
    /// `Loaded`.
    pub fn run(&mut self, batch: Vec<Command>) -> Vec<Msg> {
        if self.unread || batch.iter().any(|c| matches!(c, Command::Reconnect)) {
            // Drops the old watcher with it.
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

    /// Starts the watcher again if it failed and leaves the rest of the
    /// connection as it is.
    fn repair(&mut self) {
        let Some(connection) = self.connection.as_mut() else {
            return;
        };
        if !matches!(connection.watcher, Part::Failed(_)) {
            return;
        }
        let Some(parts) = self.parts.as_mut() else {
            self.connection = None;
            return;
        };
        connection.watcher = parts(&self.wiring);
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
