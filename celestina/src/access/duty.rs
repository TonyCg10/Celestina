//! The `access` duty's lifecycle on the loop's side (CEL-I-071; spec §4.9).
//!
//! The duty is **off by default** until `VAL-CEL-I-071` passes, and a value
//! that is neither `"on"` nor `"off"` reads as off. It follows `shell.json`
//! live. **Off** means no worker, no bus connection and no claim on
//! `org.freedesktop.impl.portal.desktop.celestina-shell`. **On** starts the
//! backend's worker ([`crate::providers::access`]) and the card's state over
//! it. Switched off again, [`AccessDuty::stop`] tears the state down: a card
//! up is answered with an error (never a stored "no"), the surfaces are
//! destroyed and the worker goes to a reaper thread, which closes the
//! connection and joins the bus thread. The loop waits for none of that.
//!
//! Starting is behind [`AccessLauncher`], the seam the polkit duty has, so
//! the rules are tested without a compositor and without the session bus.
//!
//! **Stale news is dropped.** The events of a worker that was switched off
//! must not reach the next one, so every worker is wrapped in a [`Gated`]
//! that stops publishing the moment it is dropped or retired, and every
//! launch tags its events with a generation: what was already queued when a
//! worker was switched off is dropped on the loop ([`AccessDuty::takes`]).

use std::cell::OnceCell;
use std::io;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use celestina_paint::Theme;
use celestina_settings::shell_file::Duty;
use celestina_shell::access::Reply;
use celestina_wayland::{OutputId, OutputInfo, Sender};

use super::{AccessHost, AccessPort, AccessState};
use crate::message::Message;
use crate::polkit::dumpable::DumpableWindow;
use crate::providers::access::{AccessBus, AccessEvent, AccessWorker, RequestId, Status};
use crate::providers::Reaper;

impl AccessPort for AccessWorker {
    fn answer(&self, id: RequestId, reply: Reply) {
        AccessWorker::answer(self, id, reply);
    }

    fn retire(self: Box<Self>) -> Reaper {
        AccessWorker::retire(*self)
    }
}

/// What a launch produced: the worker behind its port, and the
/// non-dumpable window of the process.
pub struct Launched {
    /// The backend's worker.
    pub port: Box<dyn AccessPort>,
    /// The window opened while a card is up. The production launcher gives
    /// the process's real flag; a test gives an inert one.
    pub dumpable: DumpableWindow,
}

/// How a worker comes to exist: the seam between the rules and the system.
pub trait AccessLauncher {
    /// Starts a worker, which asks for the backend's name on its own thread.
    /// Its events reach the loop tagged with `generation`.
    ///
    /// # Errors
    ///
    /// The failure to start a thread.
    fn launch(&self, generation: u64) -> io::Result<Launched>;
}

/// The slot the launcher is put in once the loop runs: the sender and the
/// shutdown flag exist only inside `setup`.
pub type LauncherSlot = Rc<OnceCell<Box<dyn AccessLauncher>>>;

/// The gate in front of a worker's events: open while it lives, closed the
/// moment it is dropped.
struct Gate(Arc<AtomicBool>);

impl Drop for Gate {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// A worker that stops publishing when it is dropped or retired.
pub struct Gated {
    // Declared first, so it drops (closes) before the worker stops and joins.
    live: Gate,
    worker: AccessWorker,
}

impl Gated {
    /// Starts a worker on `bus` whose events go to `publish` while this value
    /// lives. The worker's shutdown flag is its own: a duty switched off must
    /// not stop the shell.
    ///
    /// # Errors
    ///
    /// The failure to start a thread.
    pub fn start(
        bus: AccessBus,
        publish: impl Fn(AccessEvent) -> bool + Send + 'static,
    ) -> io::Result<Gated> {
        let open = Arc::new(AtomicBool::new(true));
        let gate = Arc::clone(&open);
        let own = Arc::new(AtomicBool::new(false));
        let worker = AccessWorker::spawn(
            bus,
            move |event| gate.load(Ordering::Acquire) && publish(event),
            &own,
        )?;
        Ok(Gated {
            live: Gate(open),
            worker,
        })
    }
}

impl AccessPort for Gated {
    fn answer(&self, id: RequestId, reply: Reply) {
        self.worker.answer(id, reply);
    }

    fn retire(self: Box<Self>) -> Reaper {
        // What the worker says while it stops is nobody's news: the gate goes
        // down first, then the worker stops on the reaper.
        let Gated { live, worker } = *self;
        drop(live);
        worker.retire()
    }
}

/// The production launcher: the session bus, publishing into the loop.
pub struct SystemAccessLauncher {
    sender: Sender<Message>,
}

impl SystemAccessLauncher {
    /// A launcher whose workers publish through `sender`.
    #[must_use]
    pub fn new(sender: Sender<Message>) -> SystemAccessLauncher {
        SystemAccessLauncher { sender }
    }
}

impl AccessLauncher for SystemAccessLauncher {
    fn launch(&self, generation: u64) -> io::Result<Launched> {
        let sender = self.sender.clone();
        let worker = Gated::start(AccessBus::Session, move |event| {
            sender
                .send(Message::Access {
                    generation,
                    event: Box::new(event),
                })
                .is_ok()
        })?;
        Ok(Launched {
            port: Box::new(worker),
            // The same process counter as polkit's window: the process stays
            // non-dumpable while any card is up.
            dumpable: DumpableWindow::process(),
        })
    }
}

/// What [`AccessDuty::apply`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The duty is as it should be.
    Unchanged,
    /// The worker and the card's state were started.
    Started,
    /// The card's state was torn down and the worker dropped.
    Stopped,
    /// The duty is on and the worker did not start; nothing retries.
    Failed,
}

/// The `access` duty: nothing while off, the worker and the card's state
/// while on.
pub struct AccessDuty {
    launcher: LauncherSlot,
    state: Option<AccessState>,
    /// Every output announced, kept while the duty is off so a card started
    /// later dims them all.
    outputs: Vec<OutputInfo>,
    /// Where the worker stands with the backend's name, as last reported.
    status: Option<Status>,
    origin: Instant,
    /// The teardown of the last worker that was switched off. The loop never
    /// waits for it; only the shell's end does.
    reaper: Reaper,
    /// The generation of the last launch: the tag on its worker's events.
    generation: u64,
}

impl std::fmt::Debug for AccessDuty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccessDuty")
            .field("running", &self.state.is_some())
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl AccessDuty {
    /// The duty over the slot the launcher is put in once the loop runs.
    #[must_use]
    pub fn new(launcher: LauncherSlot) -> AccessDuty {
        AccessDuty {
            launcher,
            state: None,
            outputs: Vec::new(),
            status: None,
            origin: Instant::now(),
            reaper: Reaper::default(),
            generation: 0,
        }
    }

    /// Whether an event tagged `generation` is the running worker's. An
    /// event of a worker switched off, still queued behind the switch, is
    /// not: its request ids are numbered from 1 like the next worker's.
    #[must_use]
    pub fn takes(&self, generation: u64) -> bool {
        self.state.is_some() && generation == self.generation
    }

    /// The card's state while the duty runs.
    #[must_use]
    pub fn state(&self) -> Option<&AccessState> {
        self.state.as_ref()
    }

    /// The card's state while the duty runs.
    pub fn state_mut(&mut self) -> Option<&mut AccessState> {
        self.state.as_mut()
    }

    /// Whether a worker is running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.state.is_some()
    }

    /// Where the worker stands with the backend's name, as last reported.
    #[must_use]
    pub fn status(&self) -> Option<&Status> {
        self.status.as_ref()
    }

    /// The worker reported where it stands. Ignored when no worker runs: it
    /// is the last word of one that was switched off.
    pub fn status_reported(&mut self, status: Status) {
        if self.state.is_some() {
            self.status = Some(status);
        }
    }

    /// An output appeared or changed: remembered for a card started later.
    pub fn note_output(&mut self, info: &OutputInfo) {
        match self.outputs.iter_mut().find(|known| known.id == info.id) {
            Some(known) => *known = info.clone(),
            None => self.outputs.push(info.clone()),
        }
    }

    /// An output went away.
    pub fn forget_output(&mut self, id: OutputId) {
        self.outputs.retain(|known| known.id != id);
    }

    /// Brings the duty to `want`: starts it when it is on and not running,
    /// tears it down when it is off and running, and does nothing otherwise.
    pub fn apply(
        &mut self,
        want: Duty,
        theme: &Theme,
        reduced: bool,
        now: Instant,
        host: &mut dyn AccessHost,
    ) -> Change {
        match (want, self.state.is_some()) {
            (Duty::On, false) => self.start(theme, reduced, host),
            (Duty::Off, true) => {
                self.stop(now, host);
                Change::Stopped
            }
            _ => Change::Unchanged,
        }
    }

    fn start(&mut self, theme: &Theme, reduced: bool, host: &mut dyn AccessHost) -> Change {
        let Some(launcher) = self.launcher.get() else {
            tracing::warn!("access: the shell has not finished starting; the duty waits");
            return Change::Failed;
        };
        self.generation += 1;
        let launched = match launcher.launch(self.generation) {
            Ok(launched) => launched,
            Err(err) => {
                let why = crate::error_chain(&err);
                tracing::warn!("access: the backend did not start: {why}");
                self.status = Some(Status::Unavailable(why));
                return Change::Failed;
            }
        };
        let mut state = AccessState::new(launched.port, self.origin, theme.clone(), reduced);
        state.set_dumpable(launched.dumpable);
        for info in &self.outputs {
            state.output_added(info, host);
        }
        self.state = Some(state);
        self.status = None;
        tracing::info!("access: the duty is on; the backend asks for its name");
        Change::Started
    }

    /// Switches the duty off: every card up or waiting is answered with an
    /// error (never a stored "no"), the surfaces destroyed and the worker
    /// handed to a reaper. The loop does not wait for any of that. Does nothing when
    /// it is off.
    pub fn stop(&mut self, now: Instant, host: &mut dyn AccessHost) {
        let Some(mut state) = self.state.take() else {
            return;
        };
        state.shut_down(now, host);
        self.reaper = state.hand_off_port();
        drop(state);
        self.status = None;
        tracing::info!("access: the duty is off; the backend's name is released");
    }
}

impl Drop for AccessDuty {
    /// The shell is ending: the one place that waits for the reaper of the
    /// worker switched off last. A worker still running is dropped with its
    /// state and stops bounded.
    fn drop(&mut self) {
        self.reaper.wait();
    }
}

#[cfg(test)]
mod tests;
