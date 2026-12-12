//! The `keyring` duty's lifecycle on the loop's side (CEL-I-047; decision 8
//! of the plan).
//!
//! The duty is **off by default** until its live row (`VAL-CEL-I-047`)
//! passes, and a value that is neither `"on"` nor `"off"` reads as off. It
//! follows `shell.json` live. **Off** means no worker, no bus connection and
//! no claim on `org.gnome.keyring.SystemPrompter`, so `gcr-prompter` serves
//! the daemon as before. **On** starts the prompter's worker
//! ([`crate::providers::keyring`]) and the card's state over it. Switched off
//! again, [`KeyringDuty::stop`] tears the state down on purpose: a card up is
//! answered `Dismiss`, the typed text is wiped, the surfaces are destroyed and
//! the worker is handed to a reaper thread, which closes the connection (the
//! name goes back to the bus, the daemon's sessions end with it) and joins the
//! bus thread. The loop waits for none of that.
//!
//! Starting is behind [`KeyringLauncher`], the seam the polkit duty has, so
//! the rules are tested without a compositor and without the session bus.
//!
//! **Stale news is dropped.** The events of a worker that was switched off
//! must not reach the next one, so every worker is wrapped in a [`Gated`]
//! that stops publishing the moment it is dropped or retired, and every
//! launch tags its events with a generation: what was already queued when a
//! worker was switched off is dropped on the loop ([`KeyringDuty::takes`]).

use std::cell::OnceCell;
use std::io;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use celestina_paint::Theme;
use celestina_settings::shell_file::Duty;
use celestina_shell::keyring::prompter::SessionId;
use celestina_wayland::{OutputId, OutputInfo, Sender};

use super::{KeyringPort, KeyringState};
use crate::message::Message;
use crate::polkit::dumpable::DumpableWindow;
use crate::polkit::PromptHost;
use crate::providers::keyring::{KeyringBus, KeyringEvent, KeyringWorker, Reply, Status};
use crate::providers::Reaper;

impl KeyringPort for KeyringWorker {
    fn answer(&self, session: SessionId, reply: Reply) {
        KeyringWorker::answer(self, session, reply);
    }

    fn retire(self: Box<Self>) -> Reaper {
        KeyringWorker::retire(*self)
    }
}

/// What a launch produced: the worker behind its port, and the
/// non-dumpable window of the process.
pub struct Launched {
    /// The prompter's worker.
    pub port: Box<dyn KeyringPort>,
    /// The window opened while a card is up. The production launcher gives
    /// the process's real flag; a test gives an inert one.
    pub dumpable: DumpableWindow,
}

/// How a worker comes to exist: the seam between the rules and the system.
pub trait KeyringLauncher {
    /// Starts a worker, which asks for the prompter's name on its own thread.
    /// Its events reach the loop tagged with `generation`.
    ///
    /// # Errors
    ///
    /// The failure to start a thread.
    fn launch(&self, generation: u64) -> io::Result<Launched>;
}

/// The slot the launcher is put in once the loop runs: the sender and the
/// shutdown flag exist only inside `setup`.
pub type LauncherSlot = Rc<OnceCell<Box<dyn KeyringLauncher>>>;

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
    worker: KeyringWorker,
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
        bus: KeyringBus,
        publish: impl Fn(KeyringEvent) -> bool + Send + 'static,
    ) -> io::Result<Gated> {
        let open = Arc::new(AtomicBool::new(true));
        let gate = Arc::clone(&open);
        let own = Arc::new(AtomicBool::new(false));
        let worker = KeyringWorker::spawn(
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

impl KeyringPort for Gated {
    fn answer(&self, session: SessionId, reply: Reply) {
        self.worker.answer(session, reply);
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
pub struct SystemKeyringLauncher {
    sender: Sender<Message>,
}

impl SystemKeyringLauncher {
    /// A launcher whose workers publish through `sender`.
    #[must_use]
    pub fn new(sender: Sender<Message>) -> SystemKeyringLauncher {
        SystemKeyringLauncher { sender }
    }
}

impl KeyringLauncher for SystemKeyringLauncher {
    fn launch(&self, generation: u64) -> io::Result<Launched> {
        let sender = self.sender.clone();
        let worker = Gated::start(KeyringBus::Session, move |event| {
            sender
                .send(Message::Keyring {
                    generation,
                    event: Box::new(event),
                })
                .is_ok()
        })?;
        Ok(Launched {
            port: Box::new(worker),
            // The same process counter as polkit's window: the process stays
            // non-dumpable while either card is up.
            dumpable: DumpableWindow::process(),
        })
    }
}

/// What [`KeyringDuty::apply`] did.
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

/// The `keyring` duty: nothing while off, the worker and the card's state
/// while on.
pub struct KeyringDuty {
    launcher: LauncherSlot,
    state: Option<KeyringState>,
    /// Every output announced, kept while the duty is off so a card started
    /// later dims them all.
    outputs: Vec<OutputInfo>,
    /// Where the worker stands with the prompter's name, as last reported.
    status: Option<Status>,
    origin: Instant,
    /// The teardown of the last worker that was switched off. The loop never
    /// waits for it; only the shell's end does.
    reaper: Reaper,
    /// The generation of the last launch: the tag on its worker's events.
    generation: u64,
}

impl std::fmt::Debug for KeyringDuty {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyringDuty")
            .field("running", &self.state.is_some())
            .field("status", &self.status)
            .finish_non_exhaustive()
    }
}

impl KeyringDuty {
    /// The duty over the slot the launcher is put in once the loop runs.
    #[must_use]
    pub fn new(launcher: LauncherSlot) -> KeyringDuty {
        KeyringDuty {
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
    /// not: its sessions are numbered from 0 like the next worker's.
    #[must_use]
    pub fn takes(&self, generation: u64) -> bool {
        self.state.is_some() && generation == self.generation
    }

    /// The card's state while the duty runs.
    #[must_use]
    pub fn state(&self) -> Option<&KeyringState> {
        self.state.as_ref()
    }

    /// The card's state while the duty runs.
    pub fn state_mut(&mut self) -> Option<&mut KeyringState> {
        self.state.as_mut()
    }

    /// Whether a worker is running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.state.is_some()
    }

    /// Where the worker stands with the prompter's name, as last reported.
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
        host: &mut dyn PromptHost,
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

    fn start(&mut self, theme: &Theme, reduced: bool, host: &mut dyn PromptHost) -> Change {
        let Some(launcher) = self.launcher.get() else {
            tracing::warn!("keyring: the shell has not finished starting; the duty waits");
            return Change::Failed;
        };
        self.generation += 1;
        let launched = match launcher.launch(self.generation) {
            Ok(launched) => launched,
            Err(err) => {
                let why = crate::error_chain(&err);
                tracing::warn!("keyring: the prompter did not start: {why}");
                self.status = Some(Status::Unavailable(why));
                return Change::Failed;
            }
        };
        let mut state = KeyringState::new(launched.port, self.origin, theme.clone(), reduced);
        state.set_dumpable(launched.dumpable);
        for info in &self.outputs {
            state.output_added(info, host);
        }
        self.state = Some(state);
        self.status = None;
        tracing::info!("keyring: the duty is on; the prompter asks for its name");
        Change::Started
    }

    /// Switches the duty off: the card is taken down (answered `Dismiss`),
    /// the typed text wiped, the surfaces destroyed and the worker handed to
    /// a reaper. The loop does not wait for any of that. Does nothing when
    /// it is off.
    pub fn stop(&mut self, now: Instant, host: &mut dyn PromptHost) {
        let Some(mut state) = self.state.take() else {
            return;
        };
        state.shut_down(now, host);
        self.reaper = state.hand_off_port();
        drop(state);
        self.status = None;
        tracing::info!("keyring: the duty is off; the prompter's name is released");
    }
}

impl Drop for KeyringDuty {
    /// The shell is ending: the one place that waits for the reaper of the
    /// worker switched off last. A worker still running is dropped with its
    /// state and stops bounded.
    fn drop(&mut self) {
        self.reaper.wait();
    }
}

#[cfg(test)]
mod tests;
