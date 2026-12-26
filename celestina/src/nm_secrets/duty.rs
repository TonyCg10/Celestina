//! The `nm_secrets` duty's lifecycle on the loop's side (CEL-I-072; spec
//! §4.9): when the NetworkManager secret agent runs.
//!
//! **Off by default**, and off for a value that is neither `"on"` nor `"off"`;
//! it follows `shell.json` live. Off means no worker, no system-bus
//! connection and no agent. Switching off ([`NmSecretDuty::stop`]) refuses
//! every request and hands the worker to a reaper the loop does not wait for.
//!
//! Starting is behind [`NmSecretLauncher`], so tests never touch the system
//! bus. A worker stops publishing the moment it is dropped or retired
//! ([`Gated`]), and every launch tags its events with a generation, so what a
//! switched-off worker had queued is dropped ([`NmSecretDuty::takes`]).

use std::cell::OnceCell;
use std::io;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use celestina_paint::Theme;
use celestina_settings::shell_file::Duty;
use celestina_shell::nm_secrets::Ending;
use celestina_wayland::{OutputId, OutputInfo, Sender};

use super::{NmSecretHost, NmSecretPort, NmSecretState};
use crate::message::Message;
use crate::polkit::dumpable::DumpableWindow;
use crate::providers::nm_agent::{
    NmAgentBus, NmAgentEvent, NmAgentWorker, RequestId, SecretReply, Status,
};
use crate::providers::Reaper;

impl NmSecretPort for NmAgentWorker {
    fn answer(&self, id: RequestId, answer: Result<SecretReply, Ending>) {
        NmAgentWorker::answer(self, id, answer);
    }

    fn refuse(&self, id: RequestId) {
        NmAgentWorker::refuse(self, id);
    }

    fn retire(self: Box<Self>) -> Reaper {
        NmAgentWorker::retire(*self)
    }
}

/// What a launch produced: the worker behind its port, and the
/// non-dumpable window of the process.
pub struct Launched {
    /// The agent's worker.
    pub port: Box<dyn NmSecretPort>,
    /// The window opened while a card is up. The production launcher gives
    /// the process's real flag; a test gives an inert one.
    pub dumpable: DumpableWindow,
}

/// How a worker comes to exist: the seam between the rules and the system.
pub trait NmSecretLauncher {
    /// Starts a worker, which registers with NetworkManager on its own thread.
    /// Its events reach the loop tagged with `generation`.
    ///
    /// # Errors
    ///
    /// The failure to start a thread.
    fn launch(&self, generation: u64) -> io::Result<Launched>;
}

/// The slot the launcher is put in once the loop runs: the sender and the
/// shutdown flag exist only inside `setup`.
pub type LauncherSlot = Rc<OnceCell<Box<dyn NmSecretLauncher>>>;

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
    worker: NmAgentWorker,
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
        bus: NmAgentBus,
        publish: impl Fn(NmAgentEvent) -> bool + Send + 'static,
    ) -> io::Result<Gated> {
        let open = Arc::new(AtomicBool::new(true));
        let gate = Arc::clone(&open);
        let own = Arc::new(AtomicBool::new(false));
        let worker = NmAgentWorker::spawn(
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

impl NmSecretPort for Gated {
    fn answer(&self, id: RequestId, answer: Result<SecretReply, Ending>) {
        self.worker.answer(id, answer);
    }

    fn refuse(&self, id: RequestId) {
        self.worker.refuse(id);
    }

    fn retire(self: Box<Self>) -> Reaper {
        // What the worker says while it stops is nobody's news: the gate goes
        // down first, then the worker stops on the reaper.
        let Gated { live, worker } = *self;
        drop(live);
        worker.retire()
    }
}

/// The production launcher: the system bus, publishing into the loop.
pub struct SystemNmSecretLauncher {
    sender: Sender<Message>,
}

impl SystemNmSecretLauncher {
    /// A launcher whose workers publish through `sender`.
    #[must_use]
    pub fn new(sender: Sender<Message>) -> SystemNmSecretLauncher {
        SystemNmSecretLauncher { sender }
    }
}

impl NmSecretLauncher for SystemNmSecretLauncher {
    fn launch(&self, generation: u64) -> io::Result<Launched> {
        let sender = self.sender.clone();
        let worker = Gated::start(NmAgentBus::System, move |event| {
            sender
                .send(Message::NmAgent {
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

/// What [`NmSecretDuty::apply`] did.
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

/// The `nm_secrets` duty: nothing while off, the agent's worker and the
/// card's state while on.
pub struct NmSecretDuty {
    launcher: LauncherSlot,
    state: Option<NmSecretState>,
    /// Every output announced, kept while the duty is off so a card started
    /// later dims them all.
    outputs: Vec<OutputInfo>,
    /// Where the agent stands with NetworkManager, as last reported.
    status: Option<Status>,
    origin: Instant,
    /// The teardown of the last worker that was switched off. The loop never
    /// waits for it; only the shell's end does.
    reaper: Reaper,
    /// The generation of the last launch: the tag on its worker's events.
    generation: u64,
}

impl std::fmt::Debug for NmSecretDuty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NmSecretDuty")
            .field("running", &self.state.is_some())
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl NmSecretDuty {
    /// The duty over the slot the launcher is put in once the loop runs.
    #[must_use]
    pub fn new(launcher: LauncherSlot) -> NmSecretDuty {
        NmSecretDuty {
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
    pub fn state(&self) -> Option<&NmSecretState> {
        self.state.as_ref()
    }

    /// The card's state while the duty runs.
    pub fn state_mut(&mut self) -> Option<&mut NmSecretState> {
        self.state.as_mut()
    }

    /// Whether a worker is running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.state.is_some()
    }

    /// Where the agent stands with NetworkManager, as last reported.
    #[must_use]
    pub fn status(&self) -> Option<&Status> {
        self.status.as_ref()
    }

    /// Whether NetworkManager takes the shell as an agent now: the sheet then
    /// leaves a saved network's password to the card.
    #[must_use]
    pub fn registered(&self) -> bool {
        self.is_running() && self.status == Some(Status::Registered)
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
        host: &mut dyn NmSecretHost,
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

    fn start(&mut self, theme: &Theme, reduced: bool, host: &mut dyn NmSecretHost) -> Change {
        let Some(launcher) = self.launcher.get() else {
            tracing::warn!("nm-secrets: the shell has not finished starting; the duty waits");
            return Change::Failed;
        };
        self.generation += 1;
        let launched = match launcher.launch(self.generation) {
            Ok(launched) => launched,
            Err(err) => {
                let why = crate::error_chain(&err);
                tracing::warn!("nm-secrets: the agent did not start: {why}");
                self.status = Some(Status::Unavailable(why));
                return Change::Failed;
            }
        };
        let mut state = NmSecretState::new(launched.port, self.origin, theme.clone(), reduced);
        state.set_dumpable(launched.dumpable);
        for info in &self.outputs {
            state.output_added(info, host);
        }
        self.state = Some(state);
        self.status = None;
        tracing::info!("nm-secrets: the duty is on; the agent registers");
        Change::Started
    }

    /// Switches the duty off: every request up or waiting is refused, so
    /// NetworkManager may ask another agent, the surfaces destroyed and the
    /// worker handed to a reaper. The loop does not wait for any of that.
    /// Does nothing when it is off.
    pub fn stop(&mut self, now: Instant, host: &mut dyn NmSecretHost) {
        let Some(mut state) = self.state.take() else {
            return;
        };
        state.shut_down(now, host);
        self.reaper = state.hand_off_port();
        drop(state);
        self.status = None;
        tracing::info!("nm-secrets: the duty is off; the agent is withdrawn");
    }
}

impl Drop for NmSecretDuty {
    /// The shell is ending: the one place that waits for the reaper of the
    /// worker switched off last. A worker still running is dropped with its
    /// state and stops bounded.
    fn drop(&mut self) {
        self.reaper.wait();
    }
}

#[cfg(test)]
mod tests;
