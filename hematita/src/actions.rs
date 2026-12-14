//! The window's one door to what changes the machine: signals, unit actions
//! and the storage actions. [`Actions::Real`] goes through `hematita-engine`;
//! [`Actions::Fake`] (`HEMATITA_FAKE=1`) records each request and acts on
//! nothing, so the smoke and the screenshots can press every button. The
//! sections of H3 to H5 call only this.

use std::{
    io,
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
};

use hematita_engine::{
    sampler::{ProcessSnapshot, ServiceSnapshot},
    scan::{AnalysisEvent, WorkerHandle},
    signal::{self, Gated, Refusal, Signal, SignalOutcome},
    storage_actions::{self, outcome_of, ActionKind, ActionReport, Item},
    units::{self, Action, Outcome, Scope},
};

use crate::fake::Mode;

/// What a fake action was asked to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    Signal {
        pid: u32,
        signal: Signal,
    },
    Unit {
        name: String,
        scope: Scope,
        action: Action,
    },
    Open {
        path: PathBuf,
    },
    Trash {
        paths: Vec<PathBuf>,
    },
    Delete {
        paths: Vec<PathBuf>,
        within: PathBuf,
    },
}

/// The requests fake mode received, in order.
#[derive(Clone, Debug, Default)]
pub struct Recorder {
    requests: Arc<Mutex<Vec<Request>>>,
}

impl Recorder {
    fn push(&self, request: Request) {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request);
    }

    /// Every request so far.
    pub fn requests(&self) -> Vec<Request> {
        self.requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// A process the gate let through: the engine's own, or fake mode's, which
/// no `/proc` read stands behind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Real(Gated),
    Fake { pid: u32, foreign: bool },
}

impl Target {
    pub fn pid(self) -> u32 {
        match self {
            Target::Real(gated) => gated.pid(),
            Target::Fake { pid, .. } => pid,
        }
    }

    /// Another user's process: the confirm dialog says so.
    pub fn is_foreign(self) -> bool {
        match self {
            Target::Real(gated) => gated.is_foreign(),
            Target::Fake { foreign, .. } => foreign,
        }
    }
}

/// The engine, or the recorder in its place.
#[derive(Clone, Debug)]
pub enum Actions {
    Real,
    Fake(Recorder),
}

impl Actions {
    /// The actions of `mode`.
    pub fn of(mode: Mode) -> Actions {
        match mode {
            Mode::Real => Actions::Real,
            Mode::Fake => Actions::Fake(Recorder::default()),
        }
    }

    /// Whether `pid` may be signalled, against the `latest` listing. Fake
    /// mode applies the engine's listing rule (never PID 1, never this
    /// process, only a listed PID) without reading `/proc`.
    ///
    /// # Errors
    ///
    /// [`Refusal`] says why the PID is not a target.
    pub fn gate(&self, latest: &ProcessSnapshot, pid: i32) -> Result<Target, Refusal> {
        match self {
            Actions::Real => signal::gate(latest, pid).map(Target::Real),
            Actions::Fake(_) => {
                let pid = u32::try_from(pid).map_err(|_| Refusal::NotAllowed)?;
                if pid <= 1 || pid == std::process::id() {
                    return Err(Refusal::NotAllowed);
                }
                let reading = latest
                    .readings
                    .iter()
                    .find(|reading| reading.pid == pid)
                    .ok_or(Refusal::NotAllowed)?;
                Ok(Target::Fake {
                    pid,
                    foreign: reading.uid != latest.own_uid,
                })
            }
        }
    }

    /// Sends `signal` to `target`. Blocks on a foreign real target (`pkexec`):
    /// run it on a worker.
    pub fn send(&self, target: Target, signal: Signal) -> SignalOutcome {
        match (self, target) {
            (Actions::Real, Target::Real(gated)) => signal::send(gated, signal),
            (Actions::Fake(recorder), target) => {
                recorder.push(Request::Signal {
                    pid: target.pid(),
                    signal,
                });
                SignalOutcome::Done
            }
            // A fake target never reaches the engine.
            (Actions::Real, Target::Fake { .. }) => SignalOutcome::Refused,
        }
    }

    /// Starts, stops or restarts a listed unit. Blocks: run it on a worker.
    pub fn unit(
        &self,
        listing: &ServiceSnapshot,
        name: &str,
        scope: Scope,
        action: Action,
    ) -> Outcome {
        match self {
            Actions::Real => units::act(listing, name, scope, action),
            Actions::Fake(recorder) => {
                if !units::admits(listing, name, scope) {
                    return Outcome::Refused;
                }
                recorder.push(Request::Unit {
                    name: name.to_owned(),
                    scope,
                    action,
                });
                Outcome::Done
            }
        }
    }

    /// Opens `path` in Siderita.
    ///
    /// # Errors
    ///
    /// The thread could not be created.
    pub fn open(
        &self,
        path: PathBuf,
        generation: u64,
        epoch: u64,
        sink: impl Fn(AnalysisEvent) + Send + 'static,
    ) -> io::Result<()> {
        match self {
            Actions::Real => storage_actions::spawn_open(path, generation, epoch, sink),
            Actions::Fake(recorder) => {
                recorder.push(Request::Open { path });
                sink(fake_report(ActionKind::Open, &[], generation, epoch));
                Ok(())
            }
        }
    }

    /// Moves `items` to the trash.
    ///
    /// # Errors
    ///
    /// The thread could not be created.
    pub fn trash(
        &self,
        items: Vec<Item>,
        generation: u64,
        epoch: u64,
        sink: impl Fn(AnalysisEvent) + Send + 'static,
    ) -> io::Result<WorkerHandle> {
        match self {
            Actions::Real => storage_actions::spawn_trash(items, generation, epoch, sink),
            Actions::Fake(recorder) => {
                recorder.push(Request::Trash {
                    paths: items.iter().map(|item| item.path.clone()).collect(),
                });
                sink(fake_report(ActionKind::Trash, &items, generation, epoch));
                Ok(WorkerHandle::pair().0)
            }
        }
    }

    /// Deletes `items` permanently, bounded by `within`.
    ///
    /// # Errors
    ///
    /// The thread could not be created.
    pub fn delete(
        &self,
        items: Vec<Item>,
        within: PathBuf,
        generation: u64,
        epoch: u64,
        sink: impl Fn(AnalysisEvent) + Send + 'static,
    ) -> io::Result<WorkerHandle> {
        match self {
            Actions::Real => storage_actions::spawn_delete(items, within, generation, epoch, sink),
            Actions::Fake(recorder) => {
                recorder.push(Request::Delete {
                    paths: items.iter().map(|item| item.path.clone()).collect(),
                    within,
                });
                sink(fake_report(ActionKind::Delete, &items, generation, epoch));
                Ok(WorkerHandle::pair().0)
            }
        }
    }
}

/// The report a fake action answers with: every item done, so the page
/// behaves as after a real success, though nothing on disk changed.
fn fake_report(kind: ActionKind, items: &[Item], generation: u64, epoch: u64) -> AnalysisEvent {
    let total = items.len().max(usize::from(kind == ActionKind::Open));
    AnalysisEvent::Action {
        generation,
        epoch,
        report: ActionReport {
            kind,
            done: total,
            total,
            outcome: outcome_of(total, 0, total, false, false),
            removed: items.iter().map(|item| (item.id, item.allocated)).collect(),
            partial: Vec::new(),
            partial_bytes: 0,
        },
    }
}
