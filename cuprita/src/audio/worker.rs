//! The audio backend's thread: it owns the backend, takes the section's
//! commands, runs them in batches (a drag's burst of volumes becomes the last
//! volume) and answers every batch with one fresh read.

use std::{
    any::Any,
    sync::mpsc::{Receiver, RecvTimeoutError, Sender},
    time::Duration,
};

use cuprita_core::{
    audio::Audio,
    error::AudioError,
    fake::FakeAudio,
    model::AudioSnapshot,
    volume::clamp_volume,
    wpctl::{self, WpctlAudio},
};

use crate::fake::Mode;

/// Whatever keeps a backend's watcher alive; dropping it stops the watcher.
pub type Keepalive = Box<dyn Any + Send>;

/// The watcher that asks for a re-read when the audio graph changes.
pub enum Watcher {
    /// The backend needs none (the fake).
    Absent,
    Running(Keepalive),
    /// It could not start; the section still reads, but nothing tells it
    /// when the graph changes.
    Failed(AudioError),
}

/// A backend and its watcher.
pub struct Connection {
    pub backend: Box<dyn Audio>,
    pub watcher: Watcher,
}

/// How the worker reaches its backend: called with the worker's own command
/// channel, which the watcher writes `Refresh` to.
pub type Connector = Box<dyn FnMut(&Sender<Command>) -> Result<Connection, AudioError> + Send>;

/// One change of the audio state.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// Make the endpoint the default of its kind.
    Default(u32),
    /// An endpoint's or a stream's volume (linear; clamped before it is sent).
    Volume(u32, f32),
    Muted(u32, bool),
    /// A card's profile, by id.
    Profile(u32, String),
}

/// What the section asks of the worker.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Read again (the watcher saw the graph change, or a section was shown).
    Refresh,
    /// Drop the backend and connect again, then read.
    Reconnect,
    /// A change; `seq` grows with every change the section makes and comes
    /// back in the answer, so the section knows which of its own edits the
    /// answer already includes.
    Change { seq: u64, change: Change },
    /// End the worker.
    Stop,
}

/// What the worker tells the section.
#[derive(Debug)]
pub enum Msg {
    /// The state after a batch: every change up to `applied` has been tried.
    /// `epoch` tells which worker answers.
    Loaded {
        epoch: u64,
        applied: u64,
        result: Result<AudioSnapshot, AudioError>,
        /// Why the connection is not being watched, if it is not.
        watch: Option<AudioError>,
    },
    /// A change the backend refused; the section says so in a notice. The
    /// `Loaded` that follows shows what is really so.
    Failed { epoch: u64, error: AudioError },
    /// The worker's thread ended without being stopped (it panicked).
    Lost { epoch: u64 },
}

/// The backends of `mode`: the scripted fake, or `wpctl` with its watcher.
pub fn connector(mode: Mode) -> Connector {
    match mode {
        Mode::Fake => Box::new(|_| {
            Ok(Connection {
                backend: Box::new(FakeAudio::scripted()),
                watcher: Watcher::Absent,
            })
        }),
        Mode::Real => Box::new(|wake| {
            let backend = WpctlAudio::connect_session()?;
            let wake = wake.clone();
            // Without the watcher the section still reads, and the worker
            // tries again to build both (`Engine::degraded`).
            let watcher = match wpctl::watch(move || {
                let _ = wake.send(Command::Refresh);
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

/// The part of a batch that matters: a refresh or a reconnect is a read the
/// batch does anyway, and of two volumes for one id only the last counts.
fn coalesce(batch: Vec<Command>) -> Vec<Command> {
    let mut kept: Vec<Command> = Vec::with_capacity(batch.len());
    for command in batch {
        match command {
            Command::Refresh | Command::Reconnect | Command::Stop => {}
            Command::Change {
                change: Change::Volume(id, _),
                ..
            } => {
                kept.retain(|c| {
                    !matches!(
                        c,
                        Command::Change { change: Change::Volume(other, _), .. } if *other == id
                    )
                });
                kept.push(command);
            }
            other => kept.push(other),
        }
    }
    kept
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

    fn watch_error(&self) -> Option<AudioError> {
        match &self.connection {
            Some(Connection {
                watcher: Watcher::Failed(error),
                ..
            }) => Some(error.clone()),
            _ => None,
        }
    }

    /// Runs one batch and returns what to tell the section: a `Failed` for
    /// each change refused, then one `Loaded`.
    pub fn run(&mut self, batch: Vec<Command>) -> Vec<Msg> {
        if self.degraded() || batch.iter().any(|c| matches!(c, Command::Reconnect)) {
            // Drops the old watcher with it.
            self.connection = None;
        }
        let mut out = Vec::new();
        for command in coalesce(batch) {
            if let Command::Change { seq, change } = command {
                // Tried, even if refused: the read below tells the truth.
                self.applied = self.applied.max(seq);
                if let Err(error) = self.apply(change) {
                    out.push(Msg::Failed {
                        epoch: self.epoch,
                        error,
                    });
                }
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
    fn backend(&mut self) -> Result<&mut dyn Audio, AudioError> {
        if self.connection.is_none() {
            self.connection = Some((self.connect)(&self.wake)?);
        }
        match self.connection.as_mut() {
            Some(connection) => Ok(&mut *connection.backend),
            None => Err(AudioError::Unavailable),
        }
    }

    fn apply(&mut self, change: Change) -> Result<(), AudioError> {
        let backend = self.backend()?;
        match change {
            Change::Default(id) => backend.set_default(id),
            // The domain clamps in `clamp_volume`; the backend takes it as is.
            Change::Volume(id, volume) => backend.set_volume(id, clamp_volume(volume)),
            Change::Muted(id, muted) => backend.set_muted(id, muted),
            Change::Profile(card, profile) => backend.set_profile(card, &profile),
        }
    }

    fn read(&mut self) -> Result<AudioSnapshot, AudioError> {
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
