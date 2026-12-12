//! The network backend's thread: it owns the backend, takes the section's
//! commands, runs them in order and answers every batch with one fresh read.
//! A join's secret arrives inside its command by value and is dropped, so
//! zeroed, right after the backend's call returns. The call itself is not
//! clean: `cuprita-core`'s `nm/mod.rs` hands the passphrase to the bus as a
//! `Value::from(password)`, which copies it into a `String` that nobody
//! zeroes, and zbus does not wipe it either. That copy is a debt of the core,
//! not of this worker.

use std::{
    any::Any,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender},
    time::Duration,
};

use cuprita_core::{
    error::NetworkError,
    fake::FakeNetwork,
    model::{Network as Row, NetworkKind, NetworkSnapshot, NetworkState, Security},
    network::Network,
    nm::{self, NmNetwork},
};

use super::password::JoinSecret;
use crate::fake::Mode;

/// Whatever keeps a backend's watcher alive; dropping it stops the watcher.
pub type Keepalive = Box<dyn Any + Send>;

/// The watcher that asks for a re-read when NetworkManager reports a change.
pub enum Watcher {
    /// The backend needs none (the fake).
    Absent,
    Running(Keepalive),
    /// It could not start; the section still reads, but nothing tells it
    /// when the network changes.
    Failed(NetworkError),
}

/// A backend and its watcher.
pub struct Connection {
    pub backend: Box<dyn Network>,
    pub watcher: Watcher,
}

/// How the worker reaches its backend: called with the worker's own command
/// channel, which the watcher and the backend's notices write to.
pub type Connector = Box<dyn FnMut(&Sender<Command>) -> Result<Connection, NetworkError> + Send>;

/// One change of the network state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Wifi(bool),
    Airplane(bool),
    /// Leave the connection `id`.
    Disconnect(String),
    /// Delete the saved profile `id`.
    Forget(String),
    /// Bring the VPN `id` up or down.
    Vpn(String, bool),
}

/// What the section asks of the worker. It has no `Clone` and no `PartialEq`:
/// a join carries a secret, and its `Debug` redacts it.
#[derive(Debug)]
pub enum Command {
    /// Read again (the watcher saw a change, or the section was shown).
    Refresh,
    /// Drop the backend and connect again, then read.
    Reconnect,
    /// A change; `seq` grows with every change the section makes and comes
    /// back in the answer, so the section knows which of its own edits the
    /// answer already includes.
    Change { seq: u64, change: Change },
    /// Join the network `id`. `rejoin` enters the secret again into a saved
    /// profile. The secret is moved in and never kept.
    Join {
        seq: u64,
        id: String,
        rejoin: bool,
        secret: Option<JoinSecret>,
    },
    /// What the backend said outside a command (a join that failed after its
    /// call returned).
    Say(String),
    /// End the worker.
    Stop,
}

/// What the worker tells the section. Nothing in it carries a secret.
#[derive(Debug)]
pub enum Msg {
    /// The state after a batch: every change up to `applied` has been tried.
    /// `epoch` tells which worker answers.
    Loaded {
        epoch: u64,
        applied: u64,
        result: Result<NetworkSnapshot, NetworkError>,
        /// Why the connection is not being watched, if it is not.
        watch: Option<NetworkError>,
    },
    /// A change or a join the backend refused; the section says so in a
    /// notice. The `Loaded` that follows shows what is really so.
    Failed { epoch: u64, error: NetworkError },
    /// What the backend said outside a command.
    Said { epoch: u64, text: String },
    /// The worker's thread ended without being stopped (it panicked).
    Lost { epoch: u64 },
}

/// The scripted backend the captures and the fake mode use: the domain's, plus
/// two protected networks nobody has joined, so the password dialog and the
/// refusal of an enterprise network can be seen.
pub fn scripted() -> FakeNetwork {
    let mut fake = FakeNetwork::scripted();
    let row = |id: &str, name: &str, signal: u8, security: Security| Row {
        id: id.to_owned(),
        kind: NetworkKind::Wifi,
        name: name.to_owned(),
        state: NetworkState::Disconnected,
        signal: Some(signal),
        security,
        known: false,
        address: None,
    };
    fake.state
        .networks
        .push(row("guest-wifi", "Guest Net", 45, Security::Psk));
    fake.state
        .networks
        .push(row("campus-wifi", "Campus", 45, Security::Enterprise));
    fake
}

/// The backends of `mode`: the scripted fake, or NetworkManager with its
/// watcher.
pub fn connector(mode: Mode) -> Connector {
    match mode {
        Mode::Fake => Box::new(|_| {
            Ok(Connection {
                backend: Box::new(scripted()),
                watcher: Watcher::Absent,
            })
        }),
        Mode::Real => Box::new(|wake| {
            let mut backend = NmNetwork::connect_system()?;
            let say = wake.clone();
            backend.set_notify(move |text| {
                // A worker that is gone has nobody to tell.
                let _ = say.send(Command::Say(text));
            });
            let refresh = wake.clone();
            // Without the watcher the section still reads, and the worker
            // tries again to build both (`Engine::degraded`).
            let watcher = match nm::watch(move || {
                let _ = refresh.send(Command::Refresh);
            }) {
                Ok(handle) => Watcher::Running(Box::new(handle)),
                Err(error) => Watcher::Failed(error),
            };
            Ok(Connection {
                backend: Box::new(backend),
                watcher,
            })
        }),
    }
}

/// How long a worker that cannot read, or read without a watcher, waits
/// before it tries again.
pub const RETRY_EVERY: Duration = Duration::from_secs(2);

/// The worker's state: its backend, when it has one.
pub struct Engine {
    connect: Connector,
    wake: Sender<Command>,
    connection: Option<Connection>,
    epoch: u64,
    applied: u64,
    /// The last read failed.
    unread: bool,
    retry: Duration,
}

impl Engine {
    pub fn new(connect: Connector, wake: Sender<Command>, epoch: u64) -> Engine {
        Engine {
            connect,
            wake,
            connection: None,
            epoch,
            applied: 0,
            unread: false,
            retry: RETRY_EVERY,
        }
    }

    /// The wait before a degraded worker tries again (the tests').
    #[must_use]
    pub fn retrying_every(mut self, retry: Duration) -> Engine {
        self.retry = retry;
        self
    }

    /// The last read failed, or the connection is not watched: the next batch
    /// builds the connection and its watcher anew, and nothing but a timer
    /// brings that batch.
    pub fn degraded(&self) -> bool {
        self.unread || self.watch_error().is_some()
    }

    fn watch_error(&self) -> Option<NetworkError> {
        match &self.connection {
            Some(Connection {
                watcher: Watcher::Failed(error),
                ..
            }) => Some(error.clone()),
            _ => None,
        }
    }

    /// Runs one batch and returns what to tell the section: a `Failed` for
    /// each change refused and a `Said` for each notice, then one `Loaded`.
    pub fn run(&mut self, batch: Vec<Command>) -> Vec<Msg> {
        if self.degraded() || batch.iter().any(|c| matches!(c, Command::Reconnect)) {
            // Drops the old watcher with it.
            self.connection = None;
        }
        let mut out = Vec::new();
        for command in batch {
            let result = match command {
                Command::Change { seq, change } => {
                    // Tried, even if refused: the read below tells the truth.
                    self.applied = self.applied.max(seq);
                    self.apply(change)
                }
                Command::Join {
                    seq,
                    id,
                    rejoin,
                    secret,
                } => {
                    self.applied = self.applied.max(seq);
                    self.join(&id, rejoin, secret)
                }
                Command::Say(text) => {
                    out.push(Msg::Said {
                        epoch: self.epoch,
                        text,
                    });
                    Ok(())
                }
                Command::Refresh | Command::Reconnect | Command::Stop => Ok(()),
            };
            if let Err(error) = result {
                out.push(Msg::Failed {
                    epoch: self.epoch,
                    error,
                });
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

    /// The connection, made now if there is none.
    fn backend(&mut self) -> Result<&mut dyn Network, NetworkError> {
        if self.connection.is_none() {
            self.connection = Some((self.connect)(&self.wake)?);
        }
        match self.connection.as_mut() {
            Some(connection) => Ok(&mut *connection.backend),
            None => Err(NetworkError::Unavailable),
        }
    }

    fn apply(&mut self, change: Change) -> Result<(), NetworkError> {
        let backend = self.backend()?;
        match change {
            Change::Wifi(on) => backend.set_wifi_enabled(on),
            Change::Airplane(on) => backend.set_airplane(on),
            Change::Disconnect(id) => backend.disconnect(&id),
            Change::Forget(id) => backend.forget(&id),
            Change::Vpn(id, on) => backend.set_vpn_active(&id, on),
        }
    }

    /// The join, with the secret dropped (zeroed) the moment the call
    /// returns, whatever it answered.
    fn join(
        &mut self,
        id: &str,
        rejoin: bool,
        secret: Option<JoinSecret>,
    ) -> Result<(), NetworkError> {
        let result = self.join_with(id, rejoin, secret.as_ref());
        drop(secret);
        result
    }

    fn join_with(
        &mut self,
        id: &str,
        rejoin: bool,
        secret: Option<&JoinSecret>,
    ) -> Result<(), NetworkError> {
        let password = match secret {
            Some(secret) => Some(
                secret
                    .as_str()
                    .ok_or_else(NetworkError::invalid_passphrase)?,
            ),
            None => None,
        };
        let backend = self.backend()?;
        if rejoin {
            backend.rejoin(id, password.ok_or_else(NetworkError::password_required)?)
        } else {
            backend.connect(id, password)
        }
    }

    fn read(&mut self) -> Result<NetworkSnapshot, NetworkError> {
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
/// panic posts `Lost`. What is left unrun when the worker ends drops, and a
/// join's secret with it.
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
        if batch.iter().any(|c| matches!(c, Command::Stop)) {
            break;
        }
        for msg in engine.run(batch) {
            post(msg);
        }
    }
    watchdog.clean = true;
}
