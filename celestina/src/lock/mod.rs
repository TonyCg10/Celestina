//! The shell's side of the session lock (CEL-2-H, design
//! `docs/superpowers/specs/2026-10-17-celestina-cel-2-h-session-lock-design.md`
//! §4.1 to §4.4, §4.9, §4.10).
//!
//! The lock itself is another process (`celestina-lock`); the policy that
//! decides when to start it, what its lines mean and when a suspend may go
//! ahead is `celestina_shell::lock::LockPolicy`, a state machine with no IO.
//! This module is what runs it:
//!
//! * [`LockHandle`] lives on the loop. It owns the policy, follows
//!   `duties.lock` live, feeds the policy every [`Event`] and carries out
//!   every [`Action`] it answers with, through the [`Effects`] seam.
//! * [`Live`] is the real [`Effects`]: the workers. [`supervisor`] runs the
//!   child, [`sleep`] holds logind's delay inhibitor and reports
//!   `PrepareForSleep`, [`tick`] is the policy's one-second timer and the
//!   veil's one-shot alarm,
//!   [`notify`] posts the notices, and one `logind` worker (the caffeine
//!   worker's code, tied to the policy's generation counter) is the only
//!   thing that suspends.
//! * [`bundle`] is the sealed memory file the child gets as stdin, and
//!   [`look`] the last appearance it is drawn with.
//!
//! **Duty off, nothing runs.** With `duties.lock` off there is no worker and
//! no inhibitor. Switching it off later stops the workers but never touches a
//! lock that is running: only PAM ends it, and it outlives the shell.
//!
//! **Runs.** Every start of the workers gets a run number; their events carry
//! it, and the handle drops an event whose run is not the current one, so a
//! worker that was just switched off cannot feed the policy of its successor.
//!
//! **The veil** (CEL-D-040). The policy's `VeilOut` goes on the compositor's
//! request queue; its answer comes back through [`LockHandle::veil_answered`].
//! A request that cannot be queued is answered "no" at once, which is today's
//! behaviour. Whenever the policy has a veil wait, the timer thread is armed
//! for its end, so the wait ends without any other event.
//!
//! **No unlock.** Nothing in this module can unlock a session: there is no
//! verb, method or signal handler for it, and the only process that can end a
//! lock is the lock itself after PAM says yes.
#![forbid(unsafe_code)]

pub mod bundle;
pub mod look;
pub mod notify;
pub mod sleep;
pub mod supervisor;
pub mod tick;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::{Duration, Instant};

use celestina_settings::shell_file::{Duty, Settings};
use celestina_shell::lock::{
    Action, Event, GenerationReader, InhibitorFailure, Level, LockPolicy, LockedProof, LogReason,
    Notice, Origin, State,
};
use celestina_wayland::Sender;

use crate::command::Verb;
use crate::energy::logind::{self, LogindBus, LogindConfig, LogindHandle};
use crate::energy::{queue_request, CompositorQueue, EnergyEvent};
use crate::message::Message;
use crate::providers::niri::NiriRequest;
use crate::providers::{Reaper, Worker};
use crate::wallpaper::thumbnail::ThumbnailStore;

use self::look::LookStore;
use self::notify::{NoticeBus, Notifier};
use self::sleep::Sleep;
use self::supervisor::{Config, Supervisor, Suspender};
use self::tick::{Ticker, PERIOD};

/// What reaches the loop from the lock's side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LockMessage {
    /// From the idle chain: its second step, or input coming back. It does
    /// not belong to a run of the workers.
    Idle(Event),
    /// From the workers of one run.
    Worker { run: u64, event: Event },
}

/// What the policy's actions turn into: the seam between the rules and the
/// system. Every method returns at once; nothing blocks the loop.
pub trait Effects {
    /// The duty turned on: start the workers of `run`.
    fn start(&self, run: u64);
    /// The duty turned off: stop the workers, off the loop. A running lock is
    /// not touched.
    fn stop(&self);
    /// Start a lock child after `after`. `false` if it was not queued.
    fn spawn_child(&self, prior_failures: u8, after: Duration) -> bool;
    /// Kill the child that never asked to lock.
    fn kill_child(&self);
    /// Take the delay inhibitor. `false` if the request was not queued.
    fn hold_inhibitor(&self) -> bool;
    /// Let the delay inhibitor go.
    fn release_inhibitor(&self);
    /// Hand a suspend proof on.
    fn suspend(&self, proof: LockedProof);
    /// Post a notice.
    fn notice(&self, notice: Notice, now: Instant);
    /// Tell the idle chain whether the lock is available.
    fn availability(&self, available: bool);
    /// Run (`true`) or park the policy's one-second timer.
    fn ticking(&self, on: bool);
    /// Wait for the workers that [`Effects::stop`] is stopping, and for the
    /// notice worker. The shell's exit calls this.
    fn join(&self);
    /// Ask the compositor for its black veil. `false` if it was not queued.
    fn veil_out(&self) -> bool;
    /// Send [`Event::VeilDue`] at `at`, replacing the alarm armed before.
    fn veil_timer(&self, at: Instant);
    /// Ask the compositor to lift the veil asked for a suspend given up.
    fn veil_in(&self);
    /// Tell logind whether this session is locked (`SetLockedHint`), so an
    /// app such as Berilo can lock its vault with it. Queued, never waited
    /// for: a failure never delays or blocks the lock.
    fn locked_hint(&self, locked: bool);
}

struct Inner {
    policy: LockPolicy,
    effects: Box<dyn Effects>,
    clock: Box<dyn Fn() -> Instant>,
    /// The run number of the workers now alive (0 before the first start).
    run: u64,
    /// Whether the workers of [`Inner::run`] are alive.
    workers: bool,
    ticking: bool,
    /// The end of the veil wait the timer was last armed for.
    veil_armed: Option<Instant>,
    /// The `LockedHint` last asked of this run's workers; `None` until the
    /// first, so a hint a crashed shell left set is cleared.
    hint: Option<bool>,
}

/// The lock's side of the shell, on the loop.
pub struct LockHandle {
    inner: RefCell<Inner>,
    /// The run number to give the next start.
    next_run: Cell<u64>,
}

impl std::fmt::Debug for LockHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let inner = self.inner.borrow();
        f.debug_struct("LockHandle")
            .field("state", &inner.policy.state())
            .field("workers", &inner.workers)
            .finish()
    }
}

impl LockHandle {
    /// A handle over the real system. `availability` is told, on the loop,
    /// whenever the lock becomes available or stops being so (the idle
    /// chain's second step follows it). `thumbnails` is where the wallpaper
    /// state keeps the pictures every lock child is given (CEL-2-H-b), `look`
    /// where the loop keeps the look it is drawn with.
    /// Nothing runs until [`LockHandle::apply`] finds the duty on.
    #[must_use]
    pub fn new(
        sender: Sender<Message>,
        availability: Box<dyn Fn(bool)>,
        thumbnails: ThumbnailStore,
        look: LookStore,
        compositor: CompositorQueue,
    ) -> Self {
        Self::with_effects(
            |generation| {
                Box::new(Live::production(
                    sender,
                    availability,
                    generation,
                    thumbnails,
                    look,
                    compositor,
                ))
            },
            Box::new(Instant::now),
        )
    }

    /// A handle over `effects`, built with the policy's generation reader,
    /// and a clock; for tests and for [`LockHandle::new`].
    #[must_use]
    pub fn with_effects(
        effects: impl FnOnce(GenerationReader) -> Box<dyn Effects>,
        clock: Box<dyn Fn() -> Instant>,
    ) -> Self {
        let policy = LockPolicy::new();
        let effects = effects(policy.generation_reader());
        Self {
            inner: RefCell::new(Inner {
                policy,
                effects,
                clock,
                run: 0,
                workers: false,
                ticking: false,
                veil_armed: None,
                hint: None,
            }),
            next_run: Cell::new(1),
        }
    }

    /// Whether the idle chain's second step may be accepted.
    #[must_use]
    pub fn available(&self) -> bool {
        self.inner.borrow().policy.available()
    }

    /// Whether a lock of this shell covers the session, for the keyring's
    /// card: `Some(true)` from the spawn until the child unlocks or ends,
    /// relaunches and retries included; `Some(false)` when no child of this
    /// shell runs or the unlock happened; `None` when the policy cannot say
    /// (duty off or a binary not pinned, where a running lock is not
    /// followed).
    #[must_use]
    pub fn covers(&self) -> Option<bool> {
        covers(self.inner.borrow().policy.state())
    }

    /// Brings the workers to what `settings` ask for: the duty on has them,
    /// the duty off has none. Idempotent.
    pub fn apply(&self, settings: &Settings) {
        let on = settings.duties.lock == Duty::On;
        {
            let mut inner = self.inner.borrow_mut();
            if inner.workers == on {
                return;
            }
            if on {
                let run = self.next_run.get();
                self.next_run.set(run + 1);
                inner.run = run;
                inner.workers = true;
                inner.hint = None;
                inner.effects.start(run);
            }
        }
        self.feed(Event::Duty(on));
        if !on {
            // The workers that pinned the binaries are going: a later start
            // pins them again before the lock counts as available.
            self.feed(Event::Pinned(false));
            let mut inner = self.inner.borrow_mut();
            inner.workers = false;
            inner.ticking = false;
            inner.effects.stop();
        }
    }

    /// The shell is leaving: stops the workers and waits for them. A running
    /// lock is not touched.
    pub fn stop(&self) {
        let mut inner = self.inner.borrow_mut();
        if inner.workers {
            inner.workers = false;
            inner.ticking = false;
            inner.effects.stop();
        }
        inner.effects.join();
    }

    /// Takes in what a worker or the idle chain reported.
    pub fn message(&self, message: LockMessage) {
        match message {
            LockMessage::Idle(event) => self.feed(event),
            LockMessage::Worker { run, event } => {
                let current = {
                    let inner = self.inner.borrow();
                    inner.workers && inner.run == run
                };
                if current {
                    self.feed(event);
                } else {
                    tracing::debug!(run, ?event, "lock: an event of a stopped run was dropped");
                }
            }
        }
    }

    /// The compositor's answer to a `VeilOut` (from the request worker).
    pub fn veil_answered(&self, handled: bool) {
        self.feed(Event::VeilAnswered(handled));
    }

    /// Runs a lock verb; `false` for any other verb.
    pub fn verb(&self, verb: &Verb) -> bool {
        match verb {
            Verb::Lock => self.feed(Event::Lock),
            Verb::LockAndSuspend => self.feed(Event::LockAndSuspend(Origin::Verb)),
            _ => return false,
        }
        true
    }

    /// Feeds `first` and everything it leads to into the policy and carries
    /// out the answers.
    fn feed(&self, first: Event) {
        let mut inner = self.inner.borrow_mut();
        let mut queue = VecDeque::from([first]);
        while let Some(event) = queue.pop_front() {
            let now = (inner.clock)();
            let actions = inner.policy.handle(now, event);
            for action in actions {
                inner.perform(action, now, &mut queue);
            }
        }
        let wanted = inner.policy.wants_tick();
        if inner.workers && wanted != inner.ticking {
            inner.ticking = wanted;
            inner.effects.ticking(wanted);
        }
        // Every veil wait has its alarm: its end needs no other event. An
        // alarm left from an earlier wait only sends an early `VeilDue`,
        // which changes nothing.
        let due = inner.policy.veil_due();
        if due != inner.veil_armed {
            inner.veil_armed = due;
            if let Some(at) = due {
                inner.effects.veil_timer(at);
            }
        }
        // The hint follows `covers`: set from the spawn (the earliest the
        // session counts as locking), cleared at the unlock.
        let covered = covers(inner.policy.state());
        if inner.workers && covered.is_some() && covered != inner.hint {
            inner.hint = covered;
            inner.effects.locked_hint(covered == Some(true));
        }
    }
}

fn covers(state: State) -> Option<bool> {
    match state {
        State::Spawning { .. } | State::Requested { .. } | State::Locked => Some(true),
        State::Idle | State::Ending { .. } => Some(false),
        State::Unavailable(_) => None,
    }
}

impl Inner {
    fn perform(&mut self, action: Action, now: Instant, queue: &mut VecDeque<Event>) {
        match action {
            Action::Spawn {
                prior_failures,
                after,
            } => {
                if !self.effects.spawn_child(prior_failures, after) {
                    queue.push_back(Event::SpawnFailed);
                }
            }
            Action::KillChild => self.effects.kill_child(),
            Action::HoldInhibitor => {
                if !self.effects.hold_inhibitor() {
                    queue.push_back(Event::InhibitorFailed(InhibitorFailure::Bus));
                }
            }
            Action::ReleaseInhibitor => self.effects.release_inhibitor(),
            Action::Suspend(proof) => self.effects.suspend(proof),
            Action::Notice(notice) => self.effects.notice(notice, now),
            Action::PublishAvailability(available) => self.effects.availability(available),
            Action::Log(reason) => log(reason),
            Action::VeilOut => {
                if !self.effects.veil_out() {
                    queue.push_back(Event::VeilAnswered(false));
                }
            }
            Action::VeilIn => self.effects.veil_in(),
        }
    }
}

/// Writes the policy's reason to the journal at the level the policy chose.
fn log(reason: LogReason) {
    let text = describe(reason);
    match reason.level() {
        Level::Info => tracing::info!("lock: {text}"),
        Level::Warn => tracing::warn!("lock: {text}"),
        Level::Error => tracing::error!("lock: {text}"),
    }
}

fn describe(reason: LogReason) -> String {
    match reason {
        LogReason::DutyOn => "the duty is on; turn off the other locker's idle lock (Noctalia) \
             and bind `celestina lock suspend` yourself"
            .to_owned(),
        LogReason::RequestRefused(why) => format!("the request was refused: {why:?}"),
        LogReason::IdleRequestRefused(why) => {
            format!("the idle chain's lock step was refused: {why:?}")
        }
        LogReason::IntentSet(origin) => format!("lock and suspend requested by {origin:?}"),
        LogReason::IntentExpired => "not suspended: the lock was not confirmed in time".to_owned(),
        LogReason::IntentCancelledByInput => {
            "the idle chain withdrew its lock and suspend: input came back or caffeine was \
             switched on"
                .to_owned()
        }
        LogReason::UnknownProtocol => "the lock speaks a protocol this shell does not".to_owned(),
        LogReason::UnexpectedLine => "a status line that does not fit the state".to_owned(),
        LogReason::StrayExit => "the lock process ended with nothing to account for it".to_owned(),
        LogReason::ExitBeforeRequest => "the lock process ended before it asked to lock".to_owned(),
        LogReason::SpawnFailed => "the lock process could not be started".to_owned(),
        LogReason::SpawnWatchdog => {
            "the lock process did not ask to lock within 5 s; it was killed".to_owned()
        }
        LogReason::RetryingAfterRefusal => {
            "the compositor refused the lock; asking again".to_owned()
        }
        LogReason::CompositorRefused => "the compositor refused the lock".to_owned(),
        LogReason::Relaunching => "the lock died; starting it again".to_owned(),
        LogReason::RelaunchLimit => {
            "the lock died too many times; not starting it again (use another console)".to_owned()
        }
        LogReason::FinishedAfterLocked => {
            "the compositor ended the lock by its own policy".to_owned()
        }
        LogReason::ConnectionLost => {
            "the lock lost its Wayland connection: the session it protected is gone".to_owned()
        }
        LogReason::RequestedTimeout => {
            "the lock asked to lock but was not confirmed within 10 s".to_owned()
        }
        LogReason::EndingTimeout => {
            "the lock did not exit within 5 s of unlocking; it unlocked by protocol".to_owned()
        }
        LogReason::SleepWhileUncovered => {
            "the machine is going to sleep and the lock is unavailable: the session sleeps \
             uncovered"
                .to_owned()
        }
        LogReason::SleptBeforeLocked => {
            "the machine slept before the lock was confirmed".to_owned()
        }
        LogReason::PamFileMissing => {
            "the PAM service celestina-lock is not installed: the lock will cover the screen but \
             cannot be unlocked (see celestina/README.md)"
                .to_owned()
        }
        LogReason::InhibitorFailed(failure) => {
            format!("the sleep inhibitor was not taken: {failure:?}")
        }
    }
}

/// A suspend through the lock's own logind worker.
struct LogindSuspender(LogindHandle);

impl Suspender for LogindSuspender {
    fn suspend(&self, proof: LockedProof) -> Result<(), String> {
        self.0.suspend(proof).map_err(|err| err.to_string())
    }
}

/// How the real workers are reached and where they connect.
pub struct Wiring {
    /// How a message reaches the shell's loop; `false` once the loop is gone.
    pub send: Arc<dyn Fn(Message) -> bool + Send + Sync>,
    /// Told whenever the lock becomes (un)available.
    pub availability: Box<dyn Fn(bool)>,
    /// The policy's generation counter, for the logind worker.
    pub generation: GenerationReader,
    /// How the lock is found and started; `Err` where it cannot be (this
    /// executable's own path is unknown), and then no worker looks for it.
    pub config: Result<Config, String>,
    /// The system bus: logind.
    pub system: LogindBus,
    /// The session bus: the notices.
    pub notices: NoticeBus,
    /// The compositor's request queue: the veil.
    pub compositor: CompositorQueue,
}

/// The workers of one run.
struct Running {
    supervisor: Supervisor,
    /// The run's logind worker, for `SetLockedHint`.
    logind: LogindHandle,
    sleep: Sleep,
    ticker: Ticker,
    suspender: Worker,
}

impl Running {
    fn stop(self) {
        let Running {
            supervisor,
            logind: _,
            sleep,
            ticker,
            suspender,
        } = self;
        supervisor.stop();
        sleep.stop();
        ticker.stop();
        suspender.join_within(self::supervisor::JOIN_WAIT);
    }
}

/// The real effects: the workers.
pub struct Live {
    wiring: Wiring,
    running: RefCell<Option<Running>>,
    reaper: RefCell<Reaper>,
    notifier: Notifier,
}

impl Live {
    /// The production wiring: the system and session buses, the binaries
    /// beside this executable.
    fn production(
        sender: Sender<Message>,
        availability: Box<dyn Fn(bool)>,
        generation: GenerationReader,
        thumbnails: ThumbnailStore,
        look: LookStore,
        compositor: CompositorQueue,
    ) -> Self {
        let send: Arc<dyn Fn(Message) -> bool + Send + Sync> =
            Arc::new(move |message| sender.send(message).is_ok());
        // Beside this executable, or nowhere: a lock found through the
        // working directory would be found through the environment.
        let config = Config::production(thumbnails, look)
            .map_err(|err| format!("this executable's path is unknown: {err}"));
        Self::new(Wiring {
            send,
            availability,
            generation,
            config,
            system: LogindBus::System,
            notices: NoticeBus::Session,
            compositor,
        })
    }

    /// Effects over `wiring`.
    #[must_use]
    pub fn new(wiring: Wiring) -> Self {
        let notifier = Notifier::new(wiring.notices.clone());
        Self {
            wiring,
            running: RefCell::new(None),
            reaper: RefCell::new(Reaper::default()),
            notifier,
        }
    }

    fn publisher(&self, run: u64) -> impl Fn(Event) -> bool + Send + 'static {
        let send = Arc::clone(&self.wiring.send);
        move |event| send(Message::Lock(LockMessage::Worker { run, event }))
    }

    fn start_workers(&self, run: u64) -> Result<Running, String> {
        let config = self.wiring.config.clone()?;
        let logind_flag = Arc::new(AtomicBool::new(false));
        let events = Arc::clone(&self.wiring.send);
        let (suspend_handle, suspender) = logind::spawn(
            LogindConfig {
                bus: self.wiring.system.clone(),
                generation: Some(self.wiring.generation.clone()),
            },
            move |event| events(Message::Energy(EnergyEvent::Logind(event))),
            &logind_flag,
        )
        .map_err(|err| format!("the logind worker did not start: {err}"))?;
        let supervisor = supervisor::spawn(
            config,
            self.publisher(run),
            Box::new(LogindSuspender(suspend_handle.clone())),
            self.wiring.generation.clone(),
        )
        .map_err(|err| format!("the lock worker did not start: {err}"))?;
        let sleep = sleep::spawn(self.wiring.system.clone(), self.publisher(run))
            .map_err(|err| format!("the sleep worker did not start: {err}"))?;
        let ticker = Ticker::start(PERIOD, self.publisher(run))
            .map_err(|err| format!("the timer did not start: {err}"))?;
        Ok(Running {
            supervisor,
            logind: suspend_handle,
            sleep,
            ticker,
            suspender,
        })
    }
}

impl Effects for Live {
    fn start(&self, run: u64) {
        // The previous run's workers must be gone before another starts.
        self.reaper.borrow_mut().wait();
        match self.start_workers(run) {
            Ok(running) => *self.running.borrow_mut() = Some(running),
            Err(why) => tracing::warn!("lock: {why}"),
        }
    }

    fn stop(&self) {
        if let Some(running) = self.running.borrow_mut().take() {
            *self.reaper.borrow_mut() = Reaper::spawn("lock", move || running.stop());
        }
    }

    fn spawn_child(&self, prior_failures: u8, after: Duration) -> bool {
        self.running.borrow().as_ref().is_some_and(|running| {
            running
                .supervisor
                .handle()
                .spawn_child(prior_failures, after)
                .is_ok()
        })
    }

    fn kill_child(&self) {
        if let Some(running) = self.running.borrow().as_ref() {
            if let Err(err) = running.supervisor.handle().kill_child() {
                tracing::warn!(%err, "lock: the kill was not queued");
            }
        }
    }

    fn hold_inhibitor(&self) -> bool {
        self.running
            .borrow()
            .as_ref()
            .is_some_and(|running| running.sleep.hold().is_ok())
    }

    fn release_inhibitor(&self) {
        if let Some(running) = self.running.borrow().as_ref() {
            if let Err(err) = running.sleep.release() {
                tracing::warn!(%err, "lock: the release was not queued");
            }
        }
    }

    fn suspend(&self, proof: LockedProof) {
        let queued = self
            .running
            .borrow()
            .as_ref()
            .map(|running| running.supervisor.handle().suspend(proof));
        match queued {
            Some(Ok(())) => {}
            Some(Err(err)) => tracing::warn!(%err, "lock: the suspend was not queued"),
            None => tracing::warn!("lock: no lock worker; the suspend was dropped"),
        }
    }

    fn notice(&self, notice: Notice, now: Instant) {
        self.notifier.post(notice, now);
    }

    fn availability(&self, available: bool) {
        (self.wiring.availability)(available);
    }

    fn ticking(&self, on: bool) {
        if let Some(running) = self.running.borrow().as_ref() {
            running.ticker.set(on);
        }
    }

    fn locked_hint(&self, locked: bool) {
        let queued = self
            .running
            .borrow()
            .as_ref()
            .map(|running| running.logind.locked_hint(locked));
        if let Some(Err(err)) = queued {
            tracing::warn!(%err, locked, "lock: the locked hint was not queued");
        }
    }

    fn join(&self) {
        self.reaper.borrow_mut().wait();
        self.notifier.stop();
    }

    fn veil_out(&self) -> bool {
        match queue_request(&self.wiring.compositor, NiriRequest::VeilOut) {
            Ok(()) => true,
            Err(why) => {
                tracing::debug!("lock: the veil was not asked for: {why}");
                false
            }
        }
    }

    fn veil_in(&self) {
        // Not queued: the compositor's own cap lifts it.
        if let Err(why) = queue_request(&self.wiring.compositor, NiriRequest::VeilIn) {
            tracing::debug!("lock: the veil was not lifted: {why}");
        }
    }

    fn veil_timer(&self, at: Instant) {
        // The veil is asked for only while the lock is available, which the
        // workers' own reports make it: they, and the timer thread, run.
        // Without them no inhibitor is held, so nothing waits for the veil.
        match self.running.borrow().as_ref() {
            Some(running) => running.ticker.alarm(at),
            None => tracing::warn!("lock: no timer thread for the veil; nothing waits for it"),
        }
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        if let Some(running) = self.running.borrow_mut().take() {
            running.stop();
        }
        self.join();
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;

    /// A policy driven to `Locked` through its public events, and the proof
    /// it hands out for a `lock suspend`.
    pub(crate) fn locked() -> (LockPolicy, LockedProof) {
        use celestina_lock_proto::StatusLine;
        let mut policy = LockPolicy::new();
        let now = Instant::now();
        policy.handle(now, Event::Duty(true));
        policy.handle(now, Event::Pinned(true));
        policy.handle(now, Event::Lock);
        policy.handle(now, Event::Line(StatusLine::Requested));
        policy.handle(now, Event::Line(StatusLine::Locked));
        // A niri without the veil: the refusal lets the suspend go at once.
        let mut actions = policy.handle(now, Event::LockAndSuspend(Origin::Verb));
        actions.extend(policy.handle(now, Event::VeilAnswered(false)));
        let proof = actions
            .into_iter()
            .find_map(|action| match action {
                Action::Suspend(proof) => Some(proof),
                _ => None,
            })
            .expect("a locked policy mints a proof for a suspend");
        (policy, proof)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use celestina_lock_proto::{AttemptKind, StatusLine};
    use celestina_shell::lock::{ChildExit, Why};
    use std::rc::Rc;
    use std::sync::Mutex;

    /// Everything the effects were asked, in order.
    #[derive(Clone, Default)]
    struct Calls(Arc<Mutex<Vec<String>>>);

    impl Calls {
        fn say(&self, line: impl Into<String>) {
            self.0.lock().expect("calls").push(line.into());
        }

        /// Every call but the locked hints, which [`Calls::hints`] reads.
        fn all(&self) -> Vec<String> {
            let calls = self.0.lock().expect("calls").clone();
            calls
                .into_iter()
                .filter(|line| !line.starts_with("hint "))
                .collect()
        }

        fn hints(&self) -> Vec<bool> {
            let calls = self.0.lock().expect("calls").clone();
            calls
                .iter()
                .filter_map(|line| line.strip_prefix("hint "))
                .map(|value| value == "true")
                .collect()
        }

        fn starting(&self, prefix: &str) -> Vec<String> {
            self.all()
                .into_iter()
                .filter(|line| line.starts_with(prefix))
                .collect()
        }
    }

    struct Fake {
        calls: Calls,
        refuse_spawn: bool,
        refuse_hold: bool,
        refuse_veil: bool,
        clock: Clock,
    }

    /// A test clock: the base it counts from and the time it says now.
    #[derive(Clone)]
    struct Clock(Rc<Cell<(Instant, Instant)>>);

    impl Clock {
        fn new() -> Self {
            let now = Instant::now();
            Self(Rc::new(Cell::new((now, now))))
        }
        fn now(&self) -> Instant {
            self.0.get().1
        }
        fn set(&self, since_base: Duration) {
            let (base, _) = self.0.get();
            self.0.set((base, base + since_base));
        }
        fn millis(&self, at: Instant) -> u128 {
            at.saturating_duration_since(self.0.get().0).as_millis()
        }
    }

    impl Effects for Fake {
        fn start(&self, run: u64) {
            self.calls.say(format!("start {run}"));
        }
        fn stop(&self) {
            self.calls.say("stop");
        }
        fn spawn_child(&self, prior_failures: u8, after: Duration) -> bool {
            self.calls
                .say(format!("spawn {prior_failures} {}ms", after.as_millis()));
            !self.refuse_spawn
        }
        fn kill_child(&self) {
            self.calls.say("kill");
        }
        fn hold_inhibitor(&self) -> bool {
            self.calls.say("hold");
            !self.refuse_hold
        }
        fn release_inhibitor(&self) {
            self.calls.say("release");
        }
        fn suspend(&self, proof: LockedProof) {
            self.calls.say(format!("suspend {}", proof.generation()));
        }
        fn notice(&self, notice: Notice, _now: Instant) {
            self.calls.say(format!("notice {notice:?}"));
        }
        fn availability(&self, available: bool) {
            self.calls.say(format!("available {available}"));
        }
        fn ticking(&self, on: bool) {
            self.calls.say(format!("ticking {on}"));
        }
        fn join(&self) {
            self.calls.say("join");
        }
        fn locked_hint(&self, locked: bool) {
            self.calls.say(format!("hint {locked}"));
        }
        fn veil_out(&self) -> bool {
            self.calls.say("veil out");
            !self.refuse_veil
        }
        fn veil_timer(&self, at: Instant) {
            self.calls
                .say(format!("veil timer {}ms", self.clock.millis(at)));
        }
        fn veil_in(&self) {
            self.calls.say("veil in");
        }
    }

    /// A handle whose compositor cannot take the veil (a niri without it):
    /// every step is today's.
    fn handle_with(refuse_spawn: bool, refuse_hold: bool) -> (LockHandle, Calls) {
        let (handle, calls, _) = handle_full(refuse_spawn, refuse_hold, true);
        (handle, calls)
    }

    fn handle_full(
        refuse_spawn: bool,
        refuse_hold: bool,
        refuse_veil: bool,
    ) -> (LockHandle, Calls, Clock) {
        let calls = Calls::default();
        let clock = Clock::new();
        let fake = Fake {
            calls: calls.clone(),
            refuse_spawn,
            refuse_hold,
            refuse_veil,
            clock: clock.clone(),
        };
        let now = clock.clone();
        let handle = LockHandle::with_effects(|_| Box::new(fake), Box::new(move || now.now()));
        (handle, calls, clock)
    }

    #[test]
    fn the_veil_is_asked_with_the_lock_and_only_its_timer_lets_the_inhibitor_go() {
        let (handle, calls, clock) = handle_full(false, false, false);
        available(&handle);
        worker(&handle, 1, Event::PrepareForSleep(true));
        let all = calls.all();
        let veil = all.iter().position(|c| c == "veil out").expect("asked");
        let spawn = all
            .iter()
            .position(|c| c == "spawn 0 0ms")
            .expect("spawned");
        assert!(veil < spawn, "{all:?}");
        assert_eq!(calls.starting("veil timer"), ["veil timer 600ms"]);
        worker(&handle, 1, Event::Line(StatusLine::Requested));
        clock.set(Duration::from_millis(100));
        worker(&handle, 1, Event::Line(StatusLine::Locked));
        assert!(calls.starting("release").is_empty(), "the veil still fades");
        // Melibea handled it: the timer moves to the end of the fade.
        clock.set(Duration::from_millis(120));
        handle.veil_answered(true);
        assert_eq!(
            calls.starting("veil timer"),
            ["veil timer 600ms", "veil timer 470ms"]
        );
        // Nothing else happens; the timer alone ends the wait.
        clock.set(Duration::from_millis(470));
        worker(&handle, 1, Event::VeilDue);
        assert_eq!(calls.starting("release"), ["release"]);
    }

    #[test]
    fn a_veil_out_that_never_answers_ends_at_the_cap_on_its_timer() {
        let (handle, calls, clock) = handle_full(false, false, false);
        available(&handle);
        worker(&handle, 1, Event::PrepareForSleep(true));
        worker(&handle, 1, Event::Line(StatusLine::Requested));
        clock.set(Duration::from_millis(50));
        worker(&handle, 1, Event::Line(StatusLine::Locked));
        assert_eq!(calls.starting("veil timer"), ["veil timer 600ms"]);
        clock.set(Duration::from_millis(600));
        worker(&handle, 1, Event::VeilDue);
        assert_eq!(calls.starting("release"), ["release"]);
    }

    #[test]
    fn input_during_the_veil_cancels_the_idle_suspend_and_lifts_the_veil() {
        let (handle, calls, clock) = handle_full(false, false, false);
        available(&handle);
        locked(&handle);
        handle.message(LockMessage::Idle(Event::LockAndSuspend(Origin::Idle)));
        clock.set(Duration::from_millis(100));
        handle.message(LockMessage::Idle(Event::IdleResumed));
        assert_eq!(calls.starting("veil in"), ["veil in"]);
        clock.set(Duration::from_millis(600));
        worker(&handle, 1, Event::VeilDue);
        assert!(calls.starting("suspend").is_empty(), "{:?}", calls.all());
    }

    #[test]
    fn a_veil_out_that_cannot_be_queued_is_today() {
        let (handle, calls, clock) = handle_full(false, false, true);
        available(&handle);
        worker(&handle, 1, Event::PrepareForSleep(true));
        assert!(calls.starting("veil timer").is_empty(), "{:?}", calls.all());
        worker(&handle, 1, Event::Line(StatusLine::Requested));
        clock.set(Duration::from_millis(50));
        worker(&handle, 1, Event::Line(StatusLine::Locked));
        assert_eq!(calls.starting("release"), ["release"]);
    }

    fn handle() -> (LockHandle, Calls) {
        handle_with(false, false)
    }

    fn settings(lock: Duty) -> Settings {
        let mut settings = Settings::default();
        settings.duties.lock = lock;
        settings
    }

    fn worker(handle: &LockHandle, run: u64, event: Event) {
        handle.message(LockMessage::Worker { run, event });
    }

    /// The duty on and both binaries pinned, run 1.
    fn available(handle: &LockHandle) {
        handle.apply(&settings(Duty::On));
        worker(handle, 1, Event::Pinned(true));
    }

    fn locked(handle: &LockHandle) {
        handle.verb(&Verb::Lock);
        worker(handle, 1, Event::Line(StatusLine::Requested));
        worker(handle, 1, Event::Line(StatusLine::Locked));
    }

    #[test]
    fn locked_hint_follows_the_lock_once_per_change() {
        let (handle, calls) = handle();
        available(&handle);
        assert_eq!(
            calls.hints(),
            [false],
            "a stale hint is cleared at the start"
        );
        handle.verb(&Verb::Lock);
        assert_eq!(calls.hints(), [false, true], "set from the spawn");
        worker(&handle, 1, Event::Line(StatusLine::Requested));
        worker(&handle, 1, Event::Line(StatusLine::Locked));
        assert_eq!(calls.hints(), [false, true]);
        worker(&handle, 1, Event::Line(StatusLine::Unlocked));
        assert_eq!(calls.hints(), [false, true, false], "cleared at the unlock");
    }

    #[test]
    fn locked_hint_never_reaches_stopped_workers() {
        let (handle, calls) = handle();
        handle.apply(&settings(Duty::Off));
        handle.verb(&Verb::Lock);
        assert!(calls.hints().is_empty());
    }

    #[test]
    fn the_duty_off_starts_nothing_and_the_duty_on_starts_the_workers_once() {
        let (handle, calls) = handle();
        handle.apply(&settings(Duty::Off));
        assert!(calls.all().is_empty(), "{:?}", calls.all());
        handle.apply(&settings(Duty::On));
        handle.apply(&settings(Duty::On));
        assert_eq!(calls.starting("start"), ["start 1"]);
        handle.apply(&settings(Duty::Off));
        handle.apply(&settings(Duty::Off));
        assert_eq!(calls.starting("stop"), ["stop"]);
        handle.apply(&settings(Duty::On));
        assert_eq!(calls.starting("start"), ["start 1", "start 2"]);
    }

    #[test]
    fn idle_step_2_is_accepted_only_when_the_policy_publishes_availability() {
        let (handle, calls) = handle();
        assert!(!handle.available());
        handle.apply(&settings(Duty::On));
        assert!(!handle.available(), "the binaries are not pinned yet");
        assert!(calls.starting("available").is_empty());
        worker(&handle, 1, Event::Pinned(true));
        assert!(handle.available());
        assert_eq!(calls.starting("available"), ["available true"]);
        // A binary that fails its check withdraws it.
        worker(&handle, 1, Event::Pinned(false));
        assert_eq!(
            calls.starting("available"),
            ["available true", "available false"]
        );
        // And the duty off keeps it withdrawn.
        worker(&handle, 1, Event::Pinned(true));
        handle.apply(&settings(Duty::Off));
        assert_eq!(
            calls.starting("available").last().unwrap(),
            "available false"
        );
    }

    #[test]
    fn a_missing_pam_file_posts_the_notice_and_availability_stays() {
        let (handle, calls) = handle();
        available(&handle);
        worker(&handle, 1, Event::PamFileMissing);
        assert_eq!(calls.starting("notice"), ["notice PamMissing"]);
        assert!(handle.available());
    }

    #[test]
    fn events_of_a_stopped_run_are_dropped() {
        let (handle, calls) = handle();
        available(&handle);
        handle.apply(&settings(Duty::Off));
        handle.apply(&settings(Duty::On));
        // Run 1's last word arrives after run 2 started.
        worker(&handle, 1, Event::Pinned(true));
        assert!(!handle.available(), "run 1 cannot feed run 2");
        worker(&handle, 2, Event::Pinned(true));
        assert!(handle.available());
        drop(calls);
    }

    #[test]
    fn idle_resumed_drops_only_idle_origin_intents() {
        let (handle, calls) = handle();
        available(&handle);
        // An idle-origin request, then input: the lock is not suspended.
        handle.message(LockMessage::Idle(Event::LockAndSuspend(Origin::Idle)));
        handle.message(LockMessage::Idle(Event::IdleResumed));
        worker(&handle, 1, Event::Line(StatusLine::Requested));
        worker(&handle, 1, Event::Line(StatusLine::Locked));
        assert!(calls.starting("suspend").is_empty(), "{:?}", calls.all());
        // A verb's request is not cancelled by input.
        let (handle, calls) = self::handle();
        available(&handle);
        handle.verb(&Verb::LockAndSuspend);
        handle.message(LockMessage::Idle(Event::IdleResumed));
        worker(&handle, 1, Event::Line(StatusLine::Requested));
        worker(&handle, 1, Event::Line(StatusLine::Locked));
        assert_eq!(calls.starting("suspend").len(), 1, "{:?}", calls.all());
    }

    #[test]
    fn refusals_of_explicit_requests_post_a_notice_and_idle_refusals_do_not() {
        let (handle, calls) = handle();
        // The duty is off: a verb is refused with a notice.
        handle.verb(&Verb::LockAndSuspend);
        handle.verb(&Verb::Lock);
        assert_eq!(
            calls.starting("notice"),
            ["notice Unavailable(DutyOff)", "notice Unavailable(DutyOff)"]
        );
        // The idle chain's step is refused in the log only.
        let (handle, calls) = self::handle();
        handle.message(LockMessage::Idle(Event::LockAndSuspend(Origin::Idle)));
        assert!(calls.starting("notice").is_empty(), "{:?}", calls.all());
        assert!(calls.starting("spawn").is_empty());
    }

    #[test]
    fn a_verb_that_cannot_start_the_child_posts_one_notice_and_goes_idle() {
        let (handle, calls) = handle_with(true, false);
        available(&handle);
        handle.verb(&Verb::LockAndSuspend);
        assert_eq!(calls.starting("spawn"), ["spawn 0 0ms"]);
        assert_eq!(calls.starting("notice"), ["notice NotLocked"]);
        // Idle again: a second request spawns again.
        handle.verb(&Verb::Lock);
        assert_eq!(calls.starting("spawn").len(), 2);
    }

    #[test]
    fn one_suspend_intent_at_a_time_and_the_proof_goes_out_once() {
        let (handle, calls) = handle();
        available(&handle);
        handle.verb(&Verb::LockAndSuspend);
        handle.verb(&Verb::LockAndSuspend);
        handle.message(LockMessage::Idle(Event::LockAndSuspend(Origin::Idle)));
        assert_eq!(calls.starting("spawn").len(), 1, "one child");
        worker(&handle, 1, Event::Line(StatusLine::Requested));
        worker(&handle, 1, Event::Line(StatusLine::Locked));
        assert_eq!(calls.starting("suspend").len(), 1, "{:?}", calls.all());
    }

    #[test]
    fn the_delay_inhibitor_follows_the_policy_and_a_refused_hold_is_a_failure() {
        let (handle, calls) = handle();
        available(&handle);
        assert_eq!(calls.starting("hold"), ["hold"]);
        locked(&handle);
        assert_eq!(calls.starting("release"), ["release"]);

        let (handle, calls) = handle_with(false, true);
        available(&handle);
        // The queue refused it: the policy is told and does not ask again
        // until something changes.
        assert_eq!(calls.starting("hold"), ["hold"]);
        worker(&handle, 1, Event::Pinned(true));
        assert_eq!(calls.starting("hold"), ["hold", "hold"]);
    }

    #[test]
    fn the_timer_runs_only_while_the_policy_wants_it() {
        let (handle, calls) = handle();
        available(&handle);
        assert!(calls.starting("ticking").is_empty());
        handle.verb(&Verb::Lock);
        assert_eq!(calls.starting("ticking"), ["ticking true"]);
        worker(&handle, 1, Event::Line(StatusLine::Requested));
        worker(&handle, 1, Event::Line(StatusLine::Locked));
        worker(&handle, 1, Event::Line(StatusLine::Unlocked));
        worker(
            &handle,
            1,
            Event::Exit(ChildExit::Status(celestina_lock_proto::LockExit::Unlocked)),
        );
        assert_eq!(
            calls.starting("ticking"),
            ["ticking true", "ticking false"],
            "{:?}",
            calls.all()
        );
    }

    #[test]
    fn a_shell_restarted_under_a_running_lock_is_idle_and_asks_the_compositor() {
        // A new shell knows nothing of a lock that runs: it is `Idle`, a
        // request spawns a child (which the compositor refuses with exit 10),
        // and no proof or suspend comes of it.
        let (handle, calls) = handle();
        available(&handle);
        handle.verb(&Verb::LockAndSuspend);
        assert_eq!(calls.starting("spawn"), ["spawn 0 0ms"]);
        for _ in 0..3 {
            worker(
                &handle,
                1,
                Event::Exit(ChildExit::Status(
                    celestina_lock_proto::LockExit::FinishedBeforeLocked,
                )),
            );
        }
        assert!(calls.starting("suspend").is_empty(), "{:?}", calls.all());
        assert!(
            calls
                .starting("notice")
                .contains(&"notice CompositorRefused".to_owned()),
            "{:?}",
            calls.all()
        );
        // The retries waited half a second each.
        assert_eq!(
            calls.starting("spawn"),
            ["spawn 0 0ms", "spawn 0 500ms", "spawn 0 500ms"]
        );
    }

    #[test]
    fn the_cover_ends_when_the_child_leaves_without_unlocking() {
        use celestina_lock_proto::LockExit;
        let (handle, _calls) = handle();
        assert_eq!(handle.covers(), None, "the duty off vouches for nothing");
        available(&handle);
        assert_eq!(handle.covers(), Some(false));
        // Refused by the compositor after `requested`: the retries still
        // cover, giving up does not.
        handle.verb(&Verb::Lock);
        assert_eq!(handle.covers(), Some(true));
        worker(&handle, 1, Event::Line(StatusLine::Requested));
        assert_eq!(handle.covers(), Some(true));
        for _ in 0..2 {
            worker(
                &handle,
                1,
                Event::Exit(ChildExit::Status(LockExit::FinishedBeforeLocked)),
            );
            assert_eq!(handle.covers(), Some(true), "a retry is on its way");
        }
        worker(
            &handle,
            1,
            Event::Exit(ChildExit::Status(LockExit::FinishedBeforeLocked)),
        );
        assert_eq!(handle.covers(), Some(false), "the shell gave up");
        // Locked, then the compositor ends the lock its own way.
        locked(&handle);
        assert_eq!(handle.covers(), Some(true));
        worker(
            &handle,
            1,
            Event::Exit(ChildExit::Status(LockExit::FinishedAfterLocked)),
        );
        assert_eq!(handle.covers(), Some(false));
        // An unlock: covered no more while the child ends.
        locked(&handle);
        worker(&handle, 1, Event::Line(StatusLine::Unlocked));
        assert_eq!(handle.covers(), Some(false));
        worker(
            &handle,
            1,
            Event::Exit(ChildExit::Status(LockExit::Unlocked)),
        );
        assert_eq!(handle.covers(), Some(false));
        // The duty off with a lock up: the shell can no longer say.
        locked(&handle);
        handle.apply(&settings(Duty::Off));
        assert_eq!(handle.covers(), None);
    }

    #[test]
    fn attempt_lines_carry_the_failures_to_the_relaunch() {
        let (handle, calls) = handle();
        available(&handle);
        locked(&handle);
        worker(
            &handle,
            1,
            Event::Line(StatusLine::Attempt(AttemptKind::Refused)),
        );
        worker(
            &handle,
            1,
            Event::Line(StatusLine::Attempt(AttemptKind::Refused)),
        );
        worker(&handle, 1, Event::Exit(ChildExit::Died));
        assert_eq!(calls.starting("spawn").last().unwrap(), "spawn 2 0ms");
    }

    #[test]
    fn why_texts_exist_for_every_reason() {
        for why in [Why::DutyOff, Why::NotPinned] {
            assert!(!describe(LogReason::RequestRefused(why)).is_empty());
        }
    }
}
