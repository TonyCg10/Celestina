//! Energy and comfort (CEL-2-B): the idle chain, caffeine, the forced night
//! light and the session verbs. Every duty shipped off (parity design §4.1)
//! and is on since the cutover (CEL-2-M) unless `shell.json` says off; each
//! worker owns its own blocking IO.
//!
//! This module is the wiring. [`EnergyHandle`] holds the workers the settings
//! ask for and nothing else: a duty that is `on` has its worker, a duty that is
//! `off` has none, and [`EnergyHandle::apply`] moves from one to the other
//! whenever the shell's settings change, with no restart. Starting a worker is
//! behind the [`Spawner`] seam so the rules are tested without a Wayland
//! connection or a system bus.
//!
//! Each worker gets a shutdown flag of its own: [`crate::providers::Worker`]
//! raises the flag it was given when it is joined, and joining the idle worker
//! must not stop the shell.
//!
//! **The veil before leaving** (CEL-D-040). Power off, reboot and log out ask
//! the compositor for its black veil first and send the request once the
//! fade has run ([`celestina_shell::veil::VeilWait`]): a timer of the
//! handle's own posts [`Message::PowerDue`] at the wait's end, so no other
//! event is needed. A veil that cannot be asked for, or that the compositor
//! refuses (a niri without it), sends the request at once, as before.

pub mod idle;
pub mod logind;
pub mod nightlight;
pub mod verbs;
pub mod wire;

use std::cell::RefCell;
use std::io;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::SyncSender;
use std::sync::Arc;
use std::time::{Duration, Instant};

use celestina_settings::shell_file::{Duty, Settings};
use celestina_shell::idle::{IdleAction, IdleConfig};
use celestina_shell::lock::{Event as LockEvent, Origin};
use celestina_shell::session::PowerAction;
use celestina_shell::veil::VeilWait;
use celestina_wayland::Sender;

use crate::lock::LockMessage;
use crate::message::Message;
use crate::providers::niri::NiriRequest;
use crate::providers::{Reaper, Worker};

use self::idle::{IdleEvent, IdleHandle};
use self::logind::{Caffeine, LogindConfig, LogindEvent, LogindHandle, Outcome};
use self::nightlight::{NightLightEvent, NightLightHandle};

/// How long stopping one worker waits for it.
const JOIN_WAIT: Duration = Duration::from_secs(2);
/// How often the veil's timer looks whether it was dropped.
const TIMER_POLL: Duration = Duration::from_millis(20);

/// What the energy workers report to the loop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EnergyEvent {
    NightLight(NightLightEvent),
    Idle(IdleEvent),
    Logind(LogindEvent),
}

impl EnergyEvent {
    /// Writes the event to the journal. The shell shows nothing for these yet;
    /// a refusal or a failure is the line a person reads to learn why a key
    /// did nothing.
    pub fn log(&self) {
        match self {
            Self::NightLight(NightLightEvent::Applied) => {
                tracing::info!("night light: applied");
            }
            Self::NightLight(NightLightEvent::NotApplied(why)) => {
                tracing::warn!("night light: not applied: {why}");
            }
            Self::NightLight(NightLightEvent::Off) => tracing::info!("night light: off"),
            Self::Idle(IdleEvent::Armed) => tracing::info!("idle: armed"),
            Self::Idle(IdleEvent::Unavailable(why)) => {
                tracing::warn!("idle: unavailable: {why}");
            }
            Self::Idle(IdleEvent::Refused(why)) => tracing::warn!("idle: refused: {why}"),
            Self::Logind(LogindEvent::Caffeine(Caffeine::Held)) => {
                tracing::info!("caffeine: held");
            }
            Self::Logind(LogindEvent::Caffeine(Caffeine::Released)) => {
                tracing::info!("caffeine: released");
            }
            Self::Logind(LogindEvent::Caffeine(Caffeine::Unavailable(why))) => {
                tracing::warn!("caffeine: unavailable: {why}");
            }
            Self::Logind(LogindEvent::Power(action, Outcome::Done)) => {
                tracing::info!("session {action:?}: logind accepted it");
            }
            Self::Logind(LogindEvent::Power(action, Outcome::Refused(why))) => {
                tracing::warn!("session {action:?}: refused: {why}");
            }
            Self::Logind(LogindEvent::Power(action, Outcome::Unavailable(why))) => {
                tracing::warn!("session {action:?}: unavailable: {why}");
            }
            Self::Logind(LogindEvent::Power(action, Outcome::Failed(why))) => {
                tracing::warn!("session {action:?}: failed: {why}");
            }
        }
    }
}

/// The loop's side of the idle worker, as the wiring needs it.
pub trait IdleControl: Send {
    /// # Errors
    ///
    /// Why the worker did not take the command.
    fn set_enabled(&self, enabled: bool) -> Result<(), String>;
    /// # Errors
    ///
    /// As [`IdleControl::set_enabled`].
    fn set_caffeine(&self, caffeine: bool) -> Result<(), String>;
    /// # Errors
    ///
    /// As [`IdleControl::set_enabled`].
    fn set_config(&self, config: IdleConfig) -> Result<(), String>;
    /// # Errors
    ///
    /// As [`IdleControl::set_enabled`].
    fn set_locker_available(&self, available: bool) -> Result<(), String>;
}

impl IdleControl for IdleHandle {
    fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        IdleHandle::set_enabled(self, enabled).map_err(|e| e.to_string())
    }
    fn set_caffeine(&self, caffeine: bool) -> Result<(), String> {
        IdleHandle::set_caffeine(self, caffeine).map_err(|e| e.to_string())
    }
    fn set_config(&self, config: IdleConfig) -> Result<(), String> {
        IdleHandle::set_config(self, config).map_err(|e| e.to_string())
    }
    fn set_locker_available(&self, available: bool) -> Result<(), String> {
        IdleHandle::set_locker_available(self, available).map_err(|e| e.to_string())
    }
}

/// The loop's side of the night-light worker.
pub trait NightLightControl: Send {
    /// `Some(kelvin)` forces that warmth, `None` restores the outputs.
    ///
    /// # Errors
    ///
    /// Why the worker did not take the command.
    fn set(&self, kelvin: Option<u32>) -> Result<(), String>;
}

impl NightLightControl for NightLightHandle {
    fn set(&self, kelvin: Option<u32>) -> Result<(), String> {
        NightLightHandle::set(self, kelvin).map_err(|e| e.to_string())
    }
}

/// The loop's side of the logind worker.
pub trait LogindControl: Send {
    /// # Errors
    ///
    /// Why the worker did not take the request.
    fn caffeine(&self, held: bool) -> Result<(), String>;
    /// # Errors
    ///
    /// As [`LogindControl::caffeine`].
    fn power(&self, action: PowerAction) -> Result<(), String>;
}

impl LogindControl for LogindHandle {
    fn caffeine(&self, held: bool) -> Result<(), String> {
        LogindHandle::caffeine(self, held).map_err(|e| e.to_string())
    }
    fn power(&self, action: PowerAction) -> Result<(), String> {
        LogindHandle::power(self, action).map_err(|e| e.to_string())
    }
}

/// How workers come to exist: the seam between the rules and the system.
pub trait Spawner {
    /// # Errors
    ///
    /// The failure to start the thread.
    fn idle(&self, shutdown: &Arc<AtomicBool>) -> io::Result<(Box<dyn IdleControl>, Worker)>;
    /// # Errors
    ///
    /// The failure to start the thread.
    fn night_light(
        &self,
        shutdown: &Arc<AtomicBool>,
    ) -> io::Result<(Box<dyn NightLightControl>, Worker)>;
    /// # Errors
    ///
    /// The failure to start the thread.
    fn logind(&self, shutdown: &Arc<AtomicBool>) -> io::Result<(Box<dyn LogindControl>, Worker)>;
    /// Asks the compositor for `request` without waiting.
    ///
    /// # Errors
    ///
    /// Why it was not queued: no compositor, a full queue, a stopped worker.
    fn compositor(&self, request: NiriRequest) -> Result<(), String>;
    /// A thread that posts [`Message::PowerDue`] at `at`; dropping it
    /// cancels it.
    ///
    /// # Errors
    ///
    /// The failure to start the thread.
    fn timer(&self, at: Instant) -> io::Result<Worker>;
}

/// The compositor's request queue, when there is one.
pub type CompositorQueue = Option<SyncSender<NiriRequest>>;

/// Queues `request` on `queue` without blocking.
pub(crate) fn queue_request(queue: &CompositorQueue, request: NiriRequest) -> Result<(), String> {
    match queue {
        None => Err("no compositor connection".to_owned()),
        Some(queue) => queue
            .try_send(request)
            .map_err(|_| "the compositor's request queue is full or stopped".to_owned()),
    }
}

/// What the idle worker does for each action of the chain: the one router.
/// The lock policy lives on the loop and this runs on the idle worker's
/// thread, so its two actions are posted to the loop and never waited for;
/// nothing here may suspend a session.
fn perform_idle(queue: &CompositorQueue, tell_lock: &dyn Fn(LockEvent), action: IdleAction) {
    match action {
        IdleAction::PowerOffMonitors => {
            if let Err(why) = queue_request(queue, NiriRequest::PowerOffMonitors) {
                tracing::warn!("idle: the outputs were not powered off: {why}");
            }
        }
        IdleAction::LockAndSuspend => tell_lock(LockEvent::LockAndSuspend(Origin::Idle)),
        IdleAction::Resumed => tell_lock(LockEvent::IdleResumed),
        // The worker publishes the refusal as `IdleEvent::Refused`.
        IdleAction::Refused(_) => {}
    }
}

/// What the idle worker calls to set logind's `IdleHint`: a logind worker of
/// its own, stopped (after sending what is queued) when the idle worker ends
/// and drops this. Without a worker the hint is only logged.
fn idle_hint_sender() -> impl FnMut(bool) + Send + 'static {
    let flag = new_flag();
    let spawned = logind::spawn(LogindConfig::default(), |_| true, &flag);
    let logind = match spawned {
        Ok(pair) => Some(pair),
        Err(err) => {
            tracing::warn!("idle: the logind worker for IdleHint did not start: {err}");
            None
        }
    };
    move |idle| {
        if let Some((handle, _worker)) = logind.as_ref() {
            if let Err(err) = handle.idle_hint(idle) {
                tracing::warn!(%err, idle, "idle: the idle hint was not queued");
            }
        }
    }
}

/// Tells the loop's lock policy what the idle chain did.
fn notify_lock(sender: &Sender<Message>, event: LockEvent) {
    if sender
        .send(Message::Lock(LockMessage::Idle(event)))
        .is_err()
    {
        tracing::warn!("idle: the loop is gone; the lock was not told");
    }
}

/// The real spawner: Wayland and the system bus.
struct Live {
    sender: Sender<Message>,
    compositor: CompositorQueue,
}

impl Spawner for Live {
    fn idle(&self, shutdown: &Arc<AtomicBool>) -> io::Result<(Box<dyn IdleControl>, Worker)> {
        let sender = self.sender.clone();
        let lock = self.sender.clone();
        let queue = self.compositor.clone();
        let hint = idle_hint_sender();
        let (handle, worker) = idle::spawn(
            move |event| {
                sender
                    .send(Message::Energy(EnergyEvent::Idle(event)))
                    .is_ok()
            },
            move |action| perform_idle(&queue, &|event| notify_lock(&lock, event), action),
            hint,
            shutdown,
        )?;
        Ok((Box::new(handle), worker))
    }

    fn night_light(
        &self,
        shutdown: &Arc<AtomicBool>,
    ) -> io::Result<(Box<dyn NightLightControl>, Worker)> {
        let sender = self.sender.clone();
        let (handle, worker) = nightlight::spawn(
            move |event| {
                sender
                    .send(Message::Energy(EnergyEvent::NightLight(event)))
                    .is_ok()
            },
            shutdown,
        )?;
        Ok((Box::new(handle), worker))
    }

    fn logind(&self, shutdown: &Arc<AtomicBool>) -> io::Result<(Box<dyn LogindControl>, Worker)> {
        let sender = self.sender.clone();
        let (handle, worker) = logind::spawn(
            // No generation counter: this worker never suspends. Only the
            // worker the lock owns is tied to the policy.
            LogindConfig::default(),
            move |event| {
                sender
                    .send(Message::Energy(EnergyEvent::Logind(event)))
                    .is_ok()
            },
            shutdown,
        )?;
        Ok((Box::new(handle), worker))
    }

    fn compositor(&self, request: NiriRequest) -> Result<(), String> {
        queue_request(&self.compositor, request)
    }

    fn timer(&self, at: Instant) -> io::Result<Worker> {
        let sender = self.sender.clone();
        alarm(at, move || {
            if sender.send(Message::PowerDue).is_err() {
                tracing::debug!("session: the loop is gone; the request after the veil is dropped");
            }
        })
    }
}

/// A thread that runs `fire` once at `at`, unless it is dropped first. It
/// looks at its flag every [`TIMER_POLL`], so dropping it (a join) is quick.
fn alarm(at: Instant, fire: impl FnOnce() + Send + 'static) -> io::Result<Worker> {
    let stop = new_flag();
    let flag = Arc::clone(&stop);
    Worker::spawn("power-veil", &stop, move || {
        let dropped = || flag.load(std::sync::atomic::Ordering::Acquire);
        while Instant::now() < at {
            if dropped() {
                return;
            }
            std::thread::sleep(TIMER_POLL.min(at.saturating_duration_since(Instant::now())));
        }
        if !dropped() {
            fire();
        }
    })
}

/// A power off, reboot or log out waiting for the veil to fade.
struct Deferred {
    action: PowerAction,
    wait: VeilWait,
    /// The compositor handled the veil: the screen is black now.
    handled: bool,
    /// Posts [`Message::PowerDue`] at the wait's end.
    _timer: Worker,
}

/// A running worker.
struct Slot<C: ?Sized> {
    control: Box<C>,
    worker: Worker,
}

impl<C: ?Sized> Slot<C> {
    /// Joins the worker on this thread, which releases what it held. The exit
    /// path uses this one, so gamma is restored before the process ends.
    fn stop(self) {
        let Slot { control, worker } = self;
        // Dropping the control disconnects the queue, so the worker also ends
        // by itself; the flag is raised by the join.
        drop(control);
        worker.join_within(JOIN_WAIT);
    }
}

impl<C: ?Sized + Send + 'static> Slot<C> {
    /// Hands the slot to a [`Reaper`], which joins it within [`JOIN_WAIT`]
    /// off the loop, so the loop that turned a duty off never blocks on a
    /// worker. The returned [`Reaper`] must be waited for before the same
    /// duty starts again: a duty switched off and on while its old worker is
    /// still stopping would otherwise hold two gamma clients, or two idle
    /// notification sets, at once.
    fn reap(self, what: &'static str) -> Reaper {
        Reaper::spawn(what, move || self.stop())
    }
}

/// What has been successfully handed to the idle worker.
///
/// A command is recorded only when the worker took it: a refusal (a full
/// queue, a worker that is gone) leaves it unrecorded, so the next
/// [`EnergyHandle::apply`] sends it again.
#[derive(Default)]
struct IdleSent {
    config: bool,
    /// The availability of the lock the worker last took.
    locker: Option<bool>,
    caffeine: Option<bool>,
    enabled: bool,
}

struct IdleSlot {
    slot: Slot<dyn IdleControl>,
    sent: IdleSent,
}

impl IdleSlot {
    /// Sends what the worker has not taken yet, in the order that starts the
    /// chain clean (configuration, locker, caffeine, then enabled), and stops
    /// at the first refusal: the rest waits for the next call, so a queue that
    /// holds fewer commands than there are to send loses none.
    fn sync(&mut self, caffeine: bool, locker: bool) {
        let control = &*self.slot.control;
        let sent = &mut self.sent;
        if !sent.config {
            if !note("idle", control.set_config(IdleConfig::default())) {
                return;
            }
            sent.config = true;
        }
        if sent.locker != Some(locker) {
            if !note("idle", control.set_locker_available(locker)) {
                return;
            }
            sent.locker = Some(locker);
        }
        if sent.caffeine != Some(caffeine) {
            if !note("idle", control.set_caffeine(caffeine)) {
                return;
            }
            sent.caffeine = Some(caffeine);
        }
        if !sent.enabled && note("idle", control.set_enabled(true)) {
            sent.enabled = true;
        }
    }
}

struct NightSlot {
    slot: Slot<dyn NightLightControl>,
    /// The warmth the worker last took: `None` when it took nothing yet.
    sent: Option<Option<u32>>,
}

struct LogindSlot {
    slot: Slot<dyn LogindControl>,
    /// Whether the worker last took "hold the inhibitor".
    held: bool,
    /// Whether a session verb used this worker, so switching caffeine off must
    /// not take it away from the verbs.
    session_used: bool,
}

/// Which workers exist right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Running {
    pub idle: bool,
    pub night_light: bool,
    pub logind: bool,
}

struct Inner {
    spawner: Box<dyn Spawner>,
    /// Whether the shell's lock can lock before suspending: the lock
    /// policy's availability, `false` until it says otherwise.
    locker_available: bool,
    /// Whether caffeine was last wanted, for a locker change that arrives
    /// between two `apply` calls.
    caffeine_wanted: bool,
    idle: Option<IdleSlot>,
    night: Option<NightSlot>,
    logind: Option<LogindSlot>,
    idle_reaper: Reaper,
    night_reaper: Reaper,
    logind_reaper: Reaper,
    /// The session request waiting for the veil, if one is.
    deferred: Option<Deferred>,
    /// A logind request sent after the veil, whose failure lifts the veil.
    veiled: Option<PowerAction>,
}

/// The energy duties of the shell: the workers the settings ask for.
pub struct EnergyHandle {
    inner: RefCell<Inner>,
}

impl std::fmt::Debug for EnergyHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EnergyHandle")
            .field("running", &self.running())
            .finish()
    }
}

impl EnergyHandle {
    /// The handle over the real system: workers publish into `sender`, and the
    /// compositor's actions go through `compositor`, the niri request queue.
    /// Nothing runs until [`EnergyHandle::apply`] finds a duty on.
    #[must_use]
    pub fn new(sender: Sender<Message>, compositor: CompositorQueue) -> Self {
        Self::with_spawner(Box::new(Live { sender, compositor }))
    }

    /// The handle over `spawner`, for tests.
    #[must_use]
    pub fn with_spawner(spawner: Box<dyn Spawner>) -> Self {
        Self {
            inner: RefCell::new(Inner {
                spawner,
                locker_available: false,
                caffeine_wanted: false,
                idle: None,
                night: None,
                logind: None,
                idle_reaper: Reaper::default(),
                night_reaper: Reaper::default(),
                logind_reaper: Reaper::default(),
                deferred: None,
                veiled: None,
            }),
        }
    }

    /// Which workers exist.
    #[must_use]
    pub fn running(&self) -> Running {
        let inner = self.inner.borrow();
        Running {
            idle: inner.idle.is_some(),
            night_light: inner.night.is_some(),
            logind: inner.logind.is_some(),
        }
    }

    /// Brings the workers to what `settings` ask for: a duty that is `on` has
    /// its worker, told the person's switches; one that is `off` has none (its
    /// worker is joined by a reaper thread, never on this one).
    ///
    /// Idempotent, so it is called at start and after every settings change.
    /// What a worker refused (a full queue) is not recorded as sent, so the
    /// next call sends it again.
    pub fn apply(&self, settings: &Settings) {
        let mut inner = self.inner.borrow_mut();
        let caffeine_on = settings.duties.caffeine == Duty::On;
        let caffeine_wanted = caffeine_on && settings.energy.caffeine;
        inner.caffeine_wanted = caffeine_wanted;
        inner.apply_idle(settings.duties.idle == Duty::On, caffeine_wanted);
        inner.apply_night_light(
            settings.duties.nightlight == Duty::On,
            settings
                .energy
                .night_light
                .then_some(settings.energy.night_light_kelvin),
        );
        inner.apply_caffeine(caffeine_on, caffeine_wanted);
    }

    /// Tells the idle chain whether the shell's lock is available, so its
    /// second step is accepted exactly then (CEL-2-H §4.9). The state is kept
    /// for an idle worker that starts later; a command the worker refused is
    /// sent again by the next call or [`EnergyHandle::apply`].
    pub fn set_locker_available(&self, available: bool) {
        let mut inner = self.inner.borrow_mut();
        inner.locker_available = available;
        let (caffeine, locker) = (inner.caffeine_wanted, inner.locker_available);
        if let Some(idle) = inner.idle.as_mut() {
            idle.sync(caffeine, locker);
        }
    }

    /// Asks for a session action. Log out goes to the compositor; the rest to
    /// logind, whose worker is started for it when no duty has done so.
    /// Suspend is refused by that worker: it goes through the lock.
    ///
    /// # Errors
    ///
    /// Why the request was not queued. How it ends is reported later as an
    /// [`EnergyEvent`].
    ///
    /// Power off, reboot and log out wait for the compositor's veil first
    /// (at most [`celestina_shell::veil::VEIL_CAP`]); a second one asked
    /// meanwhile takes the first one's place and its wait.
    pub fn power(&self, action: PowerAction) -> Result<(), String> {
        self.power_at(action, Instant::now())
    }

    /// [`EnergyHandle::power`] asked at `now`.
    ///
    /// # Errors
    ///
    /// As [`EnergyHandle::power`].
    pub fn power_at(&self, action: PowerAction, now: Instant) -> Result<(), String> {
        let mut inner = self.inner.borrow_mut();
        if action == PowerAction::Suspend {
            return inner.send_power(action, false);
        }
        if let Some(deferred) = inner.deferred.as_mut() {
            deferred.action = action;
            return Ok(());
        }
        if let Err(why) = inner.spawner.compositor(NiriRequest::VeilOut) {
            tracing::debug!("session: the veil was not asked for: {why}");
            return inner.send_power(action, false);
        }
        let wait = VeilWait::asked(now);
        match inner.spawner.timer(wait.due()) {
            Ok(timer) => {
                inner.deferred = Some(Deferred {
                    action,
                    wait,
                    handled: false,
                    _timer: timer,
                });
                Ok(())
            }
            Err(err) => {
                tracing::warn!(%err, "session: no timer for the veil; not waiting for it");
                inner.send_power(action, false)
            }
        }
    }

    /// The compositor's answer to `VeilOut`, at `now`: a refusal sends the
    /// waiting request at once, a handled veil moves the timer to the end of
    /// its fade.
    pub fn veil_answered(&self, handled: bool, now: Instant) {
        let mut inner = self.inner.borrow_mut();
        let Some(deferred) = inner.deferred.as_mut() else {
            return;
        };
        deferred.handled |= handled;
        let Some(wait) = deferred.wait.answered(now, handled) else {
            inner.send_deferred();
            return;
        };
        if wait.over(now) {
            inner.send_deferred();
        } else if wait.due() != deferred.wait.due() {
            match inner.spawner.timer(wait.due()) {
                Ok(timer) => {
                    if let Some(deferred) = inner.deferred.as_mut() {
                        deferred.wait = wait;
                        // The earlier timer is dropped (joined) here.
                        deferred._timer = timer;
                    }
                }
                Err(err) => {
                    tracing::warn!(%err, "session: no timer for the veil; not waiting for it");
                    inner.send_deferred();
                }
            }
        }
    }

    /// How logind ended a power request: one sent after the veil that did
    /// not go through lifts the veil (`VeilIn`) rather than leave the screen
    /// black until the compositor's cap.
    pub fn power_outcome(&self, action: PowerAction, outcome: &Outcome) {
        let mut inner = self.inner.borrow_mut();
        if inner.veiled != Some(action) {
            return;
        }
        inner.veiled = None;
        if *outcome != Outcome::Done {
            inner.lift_veil();
        }
    }

    /// The veil's timer went off at `now`: the waiting request goes if its
    /// wait is over.
    pub fn power_due(&self, now: Instant) {
        let mut inner = self.inner.borrow_mut();
        if inner
            .deferred
            .as_ref()
            .is_some_and(|deferred| deferred.wait.over(now))
        {
            inner.send_deferred();
        }
    }

    /// Stops every worker, releasing gamma, the inhibitor and the idle
    /// notifications, and waits for them (and for any reaper still joining
    /// one): the process must not end with gamma still set. Also what dropping
    /// the handle does.
    pub fn stop(&self) {
        let mut inner = self.inner.borrow_mut();
        // The shell is leaving: a request still waiting for the veil is sent
        // now rather than lost (best effort: the workers stop right after,
        // and one that sees its flag first may drop it), and its timer stops.
        inner.send_deferred();
        if let Some(idle) = inner.idle.take() {
            let _ = idle.slot.control.set_enabled(false);
            idle.slot.stop();
        }
        if let Some(night) = inner.night.take() {
            let _ = night.slot.control.set(None);
            night.slot.stop();
        }
        if let Some(logind) = inner.logind.take() {
            let _ = logind.slot.control.caffeine(false);
            logind.slot.stop();
        }
        inner.idle_reaper.wait();
        inner.night_reaper.wait();
        inner.logind_reaper.wait();
    }
}

impl Drop for EnergyHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Logs a command the worker did not take. Returns whether it did.
fn note(what: &str, result: Result<(), String>) -> bool {
    match result {
        Ok(()) => true,
        Err(why) => {
            tracing::warn!("{what}: the worker did not take the command: {why}");
            false
        }
    }
}

impl Inner {
    /// Sends a session request: log out to the compositor, the rest to
    /// logind, whose worker is started for it when no duty has done so.
    ///
    /// `veiled`: the compositor handled the veil, so the screen is black and
    /// niri's own log-out prompt would sit unseen under it; the session
    /// menu's danger card has asked already, so niri does not ask again.
    fn send_power(&mut self, action: PowerAction, veiled: bool) -> Result<(), String> {
        if action == PowerAction::LogOut {
            return self.spawner.compositor(NiriRequest::Quit {
                skip_confirmation: veiled,
            });
        }
        if self.logind.is_none() {
            self.start_logind()?;
        }
        let Some(logind) = self.logind.as_mut() else {
            return Err("logind is not running".to_owned());
        };
        logind.session_used = true;
        logind.slot.control.power(action)
    }

    /// Sends the request that waited for the veil, and says how it went.
    fn send_deferred(&mut self) {
        let Some(deferred) = self.deferred.take() else {
            return;
        };
        let action = deferred.action;
        match self.send_power(action, deferred.handled) {
            Ok(()) => {
                tracing::info!("session {action:?}: requested after the veil");
                // Log out has no logind outcome: the compositor quits.
                if action != PowerAction::LogOut {
                    self.veiled = Some(action);
                }
            }
            Err(why) => {
                tracing::warn!("session {action:?}: not requested: {why}");
                self.lift_veil();
            }
        }
    }

    /// Asks the compositor to lift the veil asked for a request that did not
    /// go through; not queued, the compositor's own cap lifts it.
    fn lift_veil(&mut self) {
        if let Err(why) = self.spawner.compositor(NiriRequest::VeilIn) {
            tracing::debug!("session: the veil was not lifted: {why}");
        }
    }

    fn apply_idle(&mut self, on: bool, caffeine: bool) {
        match (on, self.idle.is_some()) {
            (true, false) => {
                // The previous idle worker, if its duty was just turned off,
                // must be gone before another connects.
                self.idle_reaper.wait();
                match self.spawner.idle(&new_flag()) {
                    Ok((control, worker)) => {
                        let mut idle = IdleSlot {
                            slot: Slot { control, worker },
                            sent: IdleSent::default(),
                        };
                        idle.sync(caffeine, self.locker_available);
                        self.idle = Some(idle);
                        tracing::info!("idle duty on");
                    }
                    Err(err) => tracing::warn!("idle: the worker did not start: {err}"),
                }
            }
            (true, true) => {
                if let Some(idle) = self.idle.as_mut() {
                    idle.sync(caffeine, self.locker_available);
                }
            }
            (false, true) => {
                if let Some(idle) = self.idle.take() {
                    note("idle", idle.slot.control.set_enabled(false));
                    self.idle_reaper = idle.slot.reap("idle");
                    tracing::info!("idle duty off");
                }
            }
            (false, false) => {}
        }
    }

    fn apply_night_light(&mut self, on: bool, kelvin: Option<u32>) {
        match (on, self.night.is_some()) {
            (true, false) => {
                // Two gamma clients on one output would fight over the ramps.
                self.night_reaper.wait();
                match self.spawner.night_light(&new_flag()) {
                    Ok((control, worker)) => {
                        let mut night = NightSlot {
                            slot: Slot { control, worker },
                            sent: None,
                        };
                        night.sync(kelvin);
                        self.night = Some(night);
                        tracing::info!("night-light duty on");
                    }
                    Err(err) => tracing::warn!("night light: the worker did not start: {err}"),
                }
            }
            (true, true) => {
                if let Some(night) = self.night.as_mut() {
                    night.sync(kelvin);
                }
            }
            (false, true) => {
                if let Some(night) = self.night.take() {
                    note("night light", night.slot.control.set(None));
                    self.night_reaper = night.slot.reap("night-light");
                    tracing::info!("night-light duty off");
                }
            }
            (false, false) => {}
        }
    }

    fn apply_caffeine(&mut self, duty_on: bool, held: bool) {
        if duty_on {
            if self.logind.is_none() && held {
                if let Err(why) = self.start_logind() {
                    tracing::warn!("caffeine: {why}");
                    return;
                }
            }
            if let Some(logind) = self.logind.as_mut() {
                if logind.held != held && note("caffeine", logind.slot.control.caffeine(held)) {
                    logind.held = held;
                }
            }
        } else if let Some(mut logind) = self.logind.take() {
            if logind.held && note("caffeine", logind.slot.control.caffeine(false)) {
                logind.held = false;
            }
            if logind.session_used {
                // A session verb started it; the verbs keep it. A release it
                // refused stays recorded as held, so the next call retries.
                self.logind = Some(logind);
            } else {
                // Stopping the worker drops the inhibitor with it.
                self.logind_reaper = logind.slot.reap("logind");
            }
        }
    }

    fn start_logind(&mut self) -> Result<(), String> {
        self.logind_reaper.wait();
        let (control, worker) = self
            .spawner
            .logind(&new_flag())
            .map_err(|err| format!("the logind worker did not start: {err}"))?;
        self.logind = Some(LogindSlot {
            slot: Slot { control, worker },
            held: false,
            session_used: false,
        });
        Ok(())
    }
}

impl NightSlot {
    /// Sends `kelvin` unless the worker already took exactly that.
    fn sync(&mut self, kelvin: Option<u32>) {
        if self.sent != Some(kelvin) && note("night light", self.slot.control.set(kelvin)) {
            self.sent = Some(kelvin);
        }
    }
}

/// A shutdown flag for one worker.
fn new_flag() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::test_support::{quiet_duties, quiet_settings};
    use celestina_settings::shell_file::{Duties, Energy};
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::sync_channel;
    use std::sync::Mutex;

    pub(crate) type Log = Arc<Mutex<Vec<String>>>;

    pub(crate) fn said(log: &Log) -> Vec<String> {
        log.lock().expect("log").clone()
    }

    /// A worker that waits for its flag, then for `release`, and records that
    /// it stopped.
    fn fake_worker(
        name: &'static str,
        shutdown: &Arc<AtomicBool>,
        log: &Log,
        release: &Arc<AtomicBool>,
    ) -> Worker {
        let flag = Arc::clone(shutdown);
        let log = Arc::clone(log);
        let release = Arc::clone(release);
        Worker::spawn(name, shutdown, move || {
            while !flag.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(2));
            }
            while !release.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(2));
            }
            log.lock().expect("log").push(format!("{name} stopped"));
        })
        .expect("a thread")
    }

    /// Command lines (as logged, with the worker's name) the fake refuses once.
    pub(crate) type Busy = Arc<Mutex<Vec<String>>>;

    struct FakeControl {
        name: &'static str,
        log: Log,
        busy: Busy,
    }

    impl FakeControl {
        fn say(&self, line: String) -> Result<(), String> {
            let line = format!("{} {line}", self.name);
            let mut busy = self.busy.lock().expect("busy");
            if let Some(at) = busy.iter().position(|b| *b == line) {
                busy.remove(at);
                self.log.lock().expect("log").push(format!("{line} (busy)"));
                return Err("the command queue is full".to_owned());
            }
            self.log.lock().expect("log").push(line);
            Ok(())
        }
    }

    impl IdleControl for FakeControl {
        fn set_enabled(&self, enabled: bool) -> Result<(), String> {
            self.say(format!("enabled {enabled}"))
        }
        fn set_caffeine(&self, caffeine: bool) -> Result<(), String> {
            self.say(format!("caffeine {caffeine}"))
        }
        fn set_config(&self, config: IdleConfig) -> Result<(), String> {
            assert_eq!(config, IdleConfig::default());
            self.say("config default".to_owned())
        }
        fn set_locker_available(&self, available: bool) -> Result<(), String> {
            self.say(format!("locker {available}"))
        }
    }

    impl NightLightControl for FakeControl {
        fn set(&self, kelvin: Option<u32>) -> Result<(), String> {
            self.say(format!("set {kelvin:?}"))
        }
    }

    impl LogindControl for FakeControl {
        fn caffeine(&self, held: bool) -> Result<(), String> {
            self.say(format!("caffeine {held}"))
        }
        fn power(&self, action: PowerAction) -> Result<(), String> {
            self.say(format!("power {action:?}"))
        }
    }

    pub(crate) struct Fake {
        log: Log,
        compositor: CompositorQueue,
        busy: Busy,
        release: Arc<AtomicBool>,
        /// What the timers are logged against.
        base: Instant,
    }

    impl Fake {
        pub(crate) fn handle() -> (EnergyHandle, Log) {
            let (handle, log, _, _) = Fake::handle_with_controls();
            (handle, log)
        }

        /// The handle with the lines to refuse once, and the gate that holds
        /// every fake worker after its flag is raised while it is `false`.
        fn handle_with_controls() -> (EnergyHandle, Log, Busy, Arc<AtomicBool>) {
            let log = Log::default();
            let busy = Busy::default();
            let release = Arc::new(AtomicBool::new(true));
            let spawner = Fake {
                log: Arc::clone(&log),
                compositor: None,
                busy: Arc::clone(&busy),
                release: Arc::clone(&release),
                base: Instant::now(),
            };
            (
                EnergyHandle::with_spawner(Box::new(spawner)),
                log,
                busy,
                release,
            )
        }

        fn pair(&self, name: &'static str, shutdown: &Arc<AtomicBool>) -> (FakeControl, Worker) {
            self.log
                .lock()
                .expect("log")
                .push(format!("{name} spawned"));
            (
                FakeControl {
                    name,
                    log: Arc::clone(&self.log),
                    busy: Arc::clone(&self.busy),
                },
                fake_worker(name, shutdown, &self.log, &self.release),
            )
        }
    }

    impl Spawner for Fake {
        fn idle(&self, shutdown: &Arc<AtomicBool>) -> io::Result<(Box<dyn IdleControl>, Worker)> {
            let (control, worker) = self.pair("idle", shutdown);
            Ok((Box::new(control), worker))
        }
        fn night_light(
            &self,
            shutdown: &Arc<AtomicBool>,
        ) -> io::Result<(Box<dyn NightLightControl>, Worker)> {
            let (control, worker) = self.pair("night", shutdown);
            Ok((Box::new(control), worker))
        }
        fn logind(
            &self,
            shutdown: &Arc<AtomicBool>,
        ) -> io::Result<(Box<dyn LogindControl>, Worker)> {
            let (control, worker) = self.pair("logind", shutdown);
            Ok((Box::new(control), worker))
        }
        fn compositor(&self, request: NiriRequest) -> Result<(), String> {
            queue_request(&self.compositor, request)
        }
        fn timer(&self, at: Instant) -> io::Result<Worker> {
            self.log.lock().expect("log").push(format!(
                "timer +{}ms",
                at.saturating_duration_since(self.base).as_millis()
            ));
            Worker::spawn("fake-timer", &new_flag(), || {})
        }
    }

    /// A handle whose compositor queue is `queue`, and the instant its timers
    /// count from.
    fn with_compositor(queue: CompositorQueue) -> (EnergyHandle, Log, Instant) {
        let log = Log::default();
        let base = Instant::now();
        let handle = EnergyHandle::with_spawner(Box::new(Fake {
            log: Arc::clone(&log),
            compositor: queue,
            busy: Busy::default(),
            release: Arc::new(AtomicBool::new(true)),
            base,
        }));
        (handle, log, base)
    }

    fn ms(millis: u64) -> Duration {
        Duration::from_millis(millis)
    }

    #[test]
    fn the_veil_alarm_fires_by_itself_once_and_not_after_a_drop() {
        let (sent, fired) = std::sync::mpsc::channel();
        let at = Instant::now() + ms(40);
        let worker = alarm(at, move || sent.send(Instant::now()).expect("sent")).expect("a thread");
        let when = fired
            .recv_timeout(Duration::from_secs(2))
            .expect("it fired");
        assert!(when >= at);
        drop(worker);
        let (sent, fired) = std::sync::mpsc::channel::<()>();
        let worker = alarm(Instant::now() + ms(200), move || {
            let _ = sent.send(());
        })
        .expect("a thread");
        let started = Instant::now();
        drop(worker);
        assert!(started.elapsed() < ms(150), "the drop is quick");
        assert!(
            fired.recv_timeout(ms(300)).is_err(),
            "a dropped alarm stays silent"
        );
    }

    #[test]
    fn power_off_waits_350ms_after_veil() {
        let (queue, taken) = sync_channel(4);
        let (handle, log, t) = with_compositor(Some(queue));
        handle.power_at(PowerAction::PowerOff, t).expect("asked");
        assert_eq!(taken.try_recv(), Ok(NiriRequest::VeilOut));
        assert_eq!(said(&log), ["timer +600ms"], "nothing sent yet");
        handle.veil_answered(true, t + ms(10));
        assert_eq!(said(&log), ["timer +600ms", "timer +360ms"]);
        handle.power_due(t + ms(359));
        assert!(!said(&log).contains(&"logind power PowerOff".to_owned()));
        // The timer, and nothing else, sends it.
        handle.power_due(t + ms(360));
        assert_eq!(said(&log)[2..], ["logind spawned", "logind power PowerOff"]);
        // Once only.
        handle.power_due(t + ms(900));
        assert_eq!(said(&log).len(), 4);
    }

    #[test]
    fn a_veil_that_never_answers_sends_the_power_request_at_the_cap() {
        let (queue, taken) = sync_channel(4);
        let (handle, log, t) = with_compositor(Some(queue));
        handle.power_at(PowerAction::Reboot, t).expect("asked");
        assert_eq!(taken.try_recv(), Ok(NiriRequest::VeilOut));
        handle.power_due(t + ms(600));
        assert_eq!(
            said(&log),
            ["timer +600ms", "logind spawned", "logind power Reboot"]
        );
    }

    #[test]
    fn stock_niri_does_not_wait() {
        // The veil refused (a niri without it): the request goes at once.
        let (queue, taken) = sync_channel(4);
        let (handle, log, t) = with_compositor(Some(queue));
        handle.power_at(PowerAction::PowerOff, t).expect("asked");
        assert_eq!(taken.try_recv(), Ok(NiriRequest::VeilOut));
        handle.veil_answered(false, t + ms(3));
        assert_eq!(
            said(&log),
            ["timer +600ms", "logind spawned", "logind power PowerOff"]
        );
        // No compositor queue at all: no veil, no timer, at once.
        let (bare, log, t) = with_compositor(None);
        bare.power_at(PowerAction::Reboot, t).expect("asked");
        assert_eq!(said(&log), ["logind spawned", "logind power Reboot"]);
    }

    #[test]
    fn log_out_quits_after_the_veil() {
        let (queue, taken) = sync_channel(4);
        let (handle, log, t) = with_compositor(Some(queue));
        handle.power_at(PowerAction::LogOut, t).expect("asked");
        assert_eq!(taken.try_recv(), Ok(NiriRequest::VeilOut));
        assert!(taken.try_recv().is_err(), "not yet");
        handle.veil_answered(true, t + ms(5));
        handle.power_due(t + ms(355));
        // Under Melibea's veil niri's own prompt would sit unseen: the
        // menu's danger card already asked, so the quit is not asked again.
        assert_eq!(
            taken.try_recv(),
            Ok(NiriRequest::Quit {
                skip_confirmation: true
            })
        );
        assert_eq!(said(&log), ["timer +600ms", "timer +355ms"]);
    }

    #[test]
    fn log_out_keeps_niris_prompt_unless_the_veil_was_handled() {
        // A veil that never answered: niri asks, as today.
        let (queue, taken) = sync_channel(4);
        let (handle, _log, t) = with_compositor(Some(queue));
        handle.power_at(PowerAction::LogOut, t).expect("asked");
        handle.power_due(t + ms(600));
        assert_eq!(taken.try_recv(), Ok(NiriRequest::VeilOut));
        assert_eq!(
            taken.try_recv(),
            Ok(NiriRequest::Quit {
                skip_confirmation: false
            })
        );
        // Refused (a niri without the veil): as today.
        let (queue, taken) = sync_channel(4);
        let (handle, _log, t) = with_compositor(Some(queue));
        handle.power_at(PowerAction::LogOut, t).expect("asked");
        handle.veil_answered(false, t + ms(3));
        assert_eq!(taken.try_recv(), Ok(NiriRequest::VeilOut));
        assert_eq!(
            taken.try_recv(),
            Ok(NiriRequest::Quit {
                skip_confirmation: false
            })
        );
    }

    #[test]
    fn a_shell_that_stops_while_the_veil_fades_still_sends_the_request() {
        let (queue, taken) = sync_channel(4);
        let (handle, log, t) = with_compositor(Some(queue));
        handle.power_at(PowerAction::PowerOff, t).expect("asked");
        assert_eq!(taken.try_recv(), Ok(NiriRequest::VeilOut));
        handle.stop();
        assert!(
            said(&log).contains(&"logind power PowerOff".to_owned()),
            "{:?}",
            said(&log)
        );
        let (queue, taken) = sync_channel(4);
        let (handle, _log, t) = with_compositor(Some(queue));
        handle.power_at(PowerAction::LogOut, t).expect("asked");
        handle.stop();
        assert_eq!(taken.try_recv(), Ok(NiriRequest::VeilOut));
        assert_eq!(
            taken.try_recv(),
            Ok(NiriRequest::Quit {
                skip_confirmation: false
            })
        );
    }

    #[test]
    fn a_power_request_refused_after_the_veil_lifts_it() {
        // logind denies it (polkit): the veil asked for it is lifted.
        let (queue, taken) = sync_channel(4);
        let (handle, _log, t) = with_compositor(Some(queue));
        handle.power_at(PowerAction::PowerOff, t).expect("asked");
        handle.power_due(t + ms(600));
        assert_eq!(taken.try_recv(), Ok(NiriRequest::VeilOut));
        handle.power_outcome(PowerAction::PowerOff, &Outcome::Failed("denied".to_owned()));
        assert_eq!(taken.try_recv(), Ok(NiriRequest::VeilIn));
        // Once only, and nothing for a request that went through.
        handle.power_outcome(PowerAction::PowerOff, &Outcome::Failed("again".to_owned()));
        assert!(taken.try_recv().is_err());
        let (queue, taken) = sync_channel(4);
        let (handle, _log, t) = with_compositor(Some(queue));
        handle.power_at(PowerAction::Reboot, t).expect("asked");
        handle.power_due(t + ms(600));
        handle.power_outcome(PowerAction::Reboot, &Outcome::Done);
        assert_eq!(taken.try_recv(), Ok(NiriRequest::VeilOut));
        assert!(taken.try_recv().is_err(), "a reboot under way keeps it");
        // A request sent at once (no veil) lifts nothing.
        let (handle, _log, t) = with_compositor(None);
        handle.power_at(PowerAction::Reboot, t).expect("asked");
        handle.power_outcome(PowerAction::Reboot, &Outcome::Failed("denied".to_owned()));
    }

    #[test]
    fn a_second_request_while_the_veil_fades_replaces_the_first() {
        let (queue, taken) = sync_channel(4);
        let (handle, log, t) = with_compositor(Some(queue));
        handle.power_at(PowerAction::Reboot, t).expect("asked");
        handle
            .power_at(PowerAction::PowerOff, t + ms(50))
            .expect("asked");
        assert_eq!(taken.try_recv(), Ok(NiriRequest::VeilOut));
        assert!(taken.try_recv().is_err(), "the veil is asked once");
        handle.power_due(t + ms(600));
        assert_eq!(
            said(&log),
            ["timer +600ms", "logind spawned", "logind power PowerOff"]
        );
    }

    fn settings(duties: Duties, energy: Energy) -> Settings {
        Settings {
            duties,
            energy,
            ..Settings::default()
        }
    }

    const ON: Duty = Duty::On;
    const OFF: Duty = Duty::Off;

    #[test]
    fn the_defaults_start_the_idle_and_night_light_workers_and_hold_nothing() {
        // Since the cutover (CEL-2-M) the idle, night-light and caffeine
        // duties are on by default; the energy switches stay off, so nothing
        // is held and logind is not started.
        let (handle, log) = Fake::handle();
        handle.apply(&Settings::default());
        assert_eq!(
            handle.running(),
            Running {
                idle: true,
                night_light: true,
                logind: false
            }
        );
        let lines = said(&log);
        assert!(lines.contains(&"idle enabled true".to_owned()), "{lines:?}");
        assert!(lines.contains(&"night set None".to_owned()), "{lines:?}");
        assert!(!lines.iter().any(|l| l.starts_with("logind ")), "{lines:?}");
    }

    #[test]
    fn quiet_settings_start_nothing() {
        let (handle, log) = Fake::handle();
        handle.apply(&quiet_settings());
        assert_eq!(handle.running(), Running::default());
        // Switches without their duty do nothing either.
        handle.apply(&settings(
            quiet_duties(),
            Energy {
                caffeine: true,
                night_light: true,
                ..Energy::default()
            },
        ));
        assert_eq!(handle.running(), Running::default());
        assert!(said(&log).is_empty(), "{:?}", said(&log));
    }

    #[test]
    fn a_duty_on_starts_exactly_its_worker() {
        for (duties, expected) in [
            (
                Duties {
                    idle: ON,
                    ..quiet_duties()
                },
                Running {
                    idle: true,
                    ..Running::default()
                },
            ),
            (
                Duties {
                    nightlight: ON,
                    ..quiet_duties()
                },
                Running {
                    night_light: true,
                    ..Running::default()
                },
            ),
        ] {
            let (handle, _log) = Fake::handle();
            handle.apply(&settings(duties, Energy::default()));
            assert_eq!(handle.running(), expected);
        }
    }

    #[test]
    fn the_caffeine_duty_starts_logind_only_to_hold() {
        let (handle, log) = Fake::handle();
        let duties = Duties {
            caffeine: ON,
            ..quiet_duties()
        };
        // Duty on, switch off: nothing is held, so nothing is started.
        handle.apply(&settings(duties, Energy::default()));
        assert_eq!(handle.running(), Running::default());
        handle.apply(&settings(
            duties,
            Energy {
                caffeine: true,
                ..Energy::default()
            },
        ));
        assert_eq!(
            handle.running(),
            Running {
                logind: true,
                ..Running::default()
            }
        );
        assert_eq!(said(&log), ["logind spawned", "logind caffeine true"]);
    }

    #[test]
    fn the_idle_chain_follows_the_locks_availability_and_a_new_worker_starts_with_it() {
        let (handle, log) = Fake::handle();
        let duties = Duties {
            idle: ON,
            ..quiet_duties()
        };
        let lockers = |log: &Log| lines_of(log, "idle locker");
        // No lock yet: the chain starts without a locker, as before.
        handle.apply(&settings(duties, Energy::default()));
        assert_eq!(lockers(&log), ["idle locker false"]);
        // The lock becomes available: the running worker hears it once.
        handle.set_locker_available(true);
        handle.set_locker_available(true);
        assert_eq!(lockers(&log), ["idle locker false", "idle locker true"]);
        // And it is withdrawn.
        handle.set_locker_available(false);
        assert_eq!(
            lockers(&log),
            ["idle locker false", "idle locker true", "idle locker false"]
        );
        // An availability that arrives before the idle worker exists is kept
        // for it.
        let (handle, log) = Fake::handle();
        handle.set_locker_available(true);
        assert!(lockers(&log).is_empty(), "no worker, nothing to tell");
        handle.apply(&settings(duties, Energy::default()));
        assert_eq!(lockers(&log), ["idle locker true"]);
    }

    #[test]
    fn the_idle_chain_follows_caffeine_and_starts_clean() {
        let (handle, log) = Fake::handle();
        let duties = Duties {
            idle: ON,
            caffeine: ON,
            ..quiet_duties()
        };
        let caffeine = Energy {
            caffeine: true,
            ..Energy::default()
        };
        handle.apply(&settings(duties, caffeine));
        assert_eq!(
            said(&log)
                .iter()
                .filter(|l| l.starts_with("idle "))
                .cloned()
                .collect::<Vec<_>>(),
            [
                "idle spawned",
                "idle config default",
                "idle locker false",
                "idle caffeine true",
                "idle enabled true"
            ]
        );
        log.lock().expect("log").clear();
        handle.apply(&settings(duties, Energy::default()));
        assert!(said(&log).contains(&"idle caffeine false".to_owned()));
        assert!(said(&log).contains(&"logind caffeine false".to_owned()));
        // The same settings again say nothing.
        log.lock().expect("log").clear();
        handle.apply(&settings(duties, Energy::default()));
        assert!(said(&log).is_empty());
        // Caffeine is only honoured while its duty is on.
        handle.apply(&settings(
            Duties {
                idle: ON,
                ..quiet_duties()
            },
            caffeine,
        ));
        assert!(!said(&log).contains(&"idle caffeine true".to_owned()));
    }

    #[test]
    fn the_night_light_follows_the_switch_and_the_kelvin() {
        let (handle, log) = Fake::handle();
        let duties = Duties {
            nightlight: ON,
            ..quiet_duties()
        };
        handle.apply(&settings(duties, Energy::default()));
        handle.apply(&settings(
            duties,
            Energy {
                night_light: true,
                ..Energy::default()
            },
        ));
        handle.apply(&settings(
            duties,
            Energy {
                night_light: true,
                night_light_kelvin: 3300,
                ..Energy::default()
            },
        ));
        handle.apply(&settings(duties, Energy::default()));
        assert_eq!(
            said(&log),
            [
                "night spawned",
                "night set None",
                "night set Some(2700)",
                "night set Some(3300)",
                "night set None"
            ]
        );
    }

    #[test]
    fn duties_follow_the_settings_on_and_off_and_the_reaper_joins() {
        let (handle, log) = Fake::handle();
        let all = Duties {
            idle: ON,
            caffeine: ON,
            nightlight: ON,
            ..quiet_duties()
        };
        let energy = Energy {
            caffeine: true,
            night_light: true,
            ..Energy::default()
        };
        handle.apply(&settings(all, energy));
        assert_eq!(
            handle.running(),
            Running {
                idle: true,
                night_light: true,
                logind: true
            }
        );
        log.lock().expect("log").clear();
        handle.apply(&settings(Duties { idle: OFF, ..all }, energy));
        assert_eq!(
            handle.running(),
            Running {
                idle: false,
                night_light: true,
                logind: true
            }
        );
        // The idle worker is joined by a reaper, not by `apply`; dropping the
        // handle waits for it (the exit path), so its line is there then.
        assert!(said(&log).contains(&"idle enabled false".to_owned()));
        handle.apply(&settings(quiet_duties(), energy));
        assert_eq!(handle.running(), Running::default());
        handle.stop();
        let lines = said(&log);
        assert!(lines.contains(&"idle stopped".to_owned()), "{lines:?}");
        assert!(lines.contains(&"night set None".to_owned()), "{lines:?}");
        assert!(lines.contains(&"night stopped".to_owned()));
        assert!(lines.contains(&"logind caffeine false".to_owned()));
        assert!(lines.contains(&"logind stopped".to_owned()));
        // And on again.
        handle.apply(&settings(all, energy));
        assert!(handle.running().idle && handle.running().night_light);
    }

    #[test]
    fn session_verbs_reach_logind_without_any_duty_and_keep_it() {
        let (handle, log) = Fake::handle();
        handle.apply(&quiet_settings());
        assert_eq!(handle.running(), Running::default());
        handle.power(PowerAction::Reboot).expect("queued");
        handle.power(PowerAction::Suspend).expect("queued");
        assert_eq!(
            said(&log),
            [
                "logind spawned",
                "logind power Reboot",
                "logind power Suspend"
            ]
        );
        assert!(handle.running().logind);
        // Switching a caffeine duty on and off does not take it from the verbs.
        let duties = Duties {
            caffeine: ON,
            ..quiet_duties()
        };
        let held = Energy {
            caffeine: true,
            ..Energy::default()
        };
        handle.apply(&settings(duties, held));
        handle.apply(&quiet_settings());
        assert!(handle.running().logind);
        assert!(said(&log).contains(&"logind caffeine false".to_owned()));
    }

    #[test]
    fn log_out_goes_to_the_compositor_not_to_logind() {
        let (queue, taken) = sync_channel(4);
        let log = Log::default();
        let handle = EnergyHandle::with_spawner(Box::new(Fake {
            log: Arc::clone(&log),
            compositor: Some(queue),
            busy: Busy::default(),
            release: Arc::new(AtomicBool::new(true)),
            base: Instant::now(),
        }));
        handle.power(PowerAction::LogOut).expect("queued");
        assert_eq!(taken.try_recv(), Ok(NiriRequest::VeilOut));
        handle.veil_answered(false, Instant::now());
        assert_eq!(
            taken.try_recv(),
            Ok(NiriRequest::Quit {
                skip_confirmation: false
            })
        );
        assert!(!said(&log).iter().any(|line| line.starts_with("logind")));
        // Without a compositor the refusal is stated.
        let (bare, _log) = Fake::handle();
        assert!(bare.power(PowerAction::LogOut).is_err());
    }

    #[test]
    fn dropping_the_handle_joins_every_worker() {
        let (handle, log) = Fake::handle();
        handle.apply(&settings(
            Duties {
                idle: ON,
                nightlight: ON,
                caffeine: ON,
                ..quiet_duties()
            },
            Energy {
                caffeine: true,
                ..Energy::default()
            },
        ));
        drop(handle);
        let lines = said(&log);
        for stopped in ["idle stopped", "night stopped", "logind stopped"] {
            assert!(lines.contains(&stopped.to_owned()), "{lines:?}");
        }
    }

    #[test]
    fn idle_actions_become_compositor_requests_and_refusals_nothing() {
        let (queue, taken) = sync_channel(4);
        let queue = Some(queue);
        let told = std::cell::RefCell::new(Vec::new());
        let lock = |event: LockEvent| told.borrow_mut().push(event);
        perform_idle(&queue, &lock, IdleAction::PowerOffMonitors);
        assert_eq!(taken.try_recv(), Ok(NiriRequest::PowerOffMonitors));
        assert!(told.borrow().is_empty());
        perform_idle(
            &queue,
            &lock,
            IdleAction::Refused(celestina_shell::idle::Refusal::NoLocker),
        );
        // The lock actions reach the loop's policy and never the compositor.
        perform_idle(&queue, &lock, IdleAction::LockAndSuspend);
        perform_idle(&queue, &lock, IdleAction::Resumed);
        assert!(taken.try_recv().is_err());
        assert_eq!(
            *told.borrow(),
            [
                LockEvent::LockAndSuspend(Origin::Idle),
                LockEvent::IdleResumed
            ]
        );
        // No compositor: logged, never a panic.
        perform_idle(&None, &lock, IdleAction::PowerOffMonitors);
    }

    /// The chain, the router and the lock policy together, as the idle
    /// worker and the loop join them: what each chain call decides goes
    /// through [`perform_idle`] and the policy answers.
    struct IdleToLock {
        chain: celestina_shell::idle::IdleChain,
        policy: celestina_shell::lock::LockPolicy,
        now: std::time::Instant,
    }

    impl IdleToLock {
        /// The idle duty on with a locker, and the lock available and idle.
        fn ready() -> Self {
            let mut joined = Self {
                chain: celestina_shell::idle::IdleChain::new(IdleConfig::default()),
                policy: celestina_shell::lock::LockPolicy::new(),
                now: std::time::Instant::now(),
            };
            joined.lock(LockEvent::Duty(true));
            joined.lock(LockEvent::Pinned(true));
            assert!(joined.policy.available());
            assert!(joined.chain.set_locker_available(true).is_empty());
            assert!(joined.chain.set_enabled(true).is_empty());
            joined
        }

        /// How many suspends the policy asked for in answer to `event`. The
        /// compositor has no veil (today): a `VeilOut` is refused at once.
        fn lock(&mut self, event: LockEvent) -> usize {
            use celestina_shell::lock::Action;
            let mut actions = self.policy.handle(self.now, event);
            if actions.contains(&Action::VeilOut) {
                actions.extend(self.policy.handle(self.now, LockEvent::VeilAnswered(false)));
            }
            actions
                .iter()
                .filter(|action| matches!(action, Action::Suspend(_)))
                .count()
        }

        /// Routes what the chain decided and returns the suspends asked for.
        fn route(&mut self, actions: Vec<IdleAction>) -> usize {
            let (queue, _taken) = sync_channel(4);
            let told = RefCell::new(Vec::new());
            for action in actions {
                perform_idle(
                    &Some(queue.clone()),
                    &|event| told.borrow_mut().push(event),
                    action,
                );
            }
            let mut suspends = 0;
            for event in told.into_inner() {
                suspends += self.lock(event);
            }
            suspends
        }

        /// The lock child confirms the lock; returns the suspends asked for.
        fn confirm(&mut self) -> usize {
            use celestina_lock_proto::StatusLine;
            self.lock(LockEvent::Line(StatusLine::Requested))
                + self.lock(LockEvent::Line(StatusLine::Locked))
        }
    }

    /// ADR 0025: caffeine switched on with no input withdraws the suspend
    /// the idle chain has in flight, and only that one.
    #[test]
    fn caffeine_switched_on_withdraws_the_idle_suspend_and_never_a_persons_own() {
        use celestina_shell::idle::Step;
        use celestina_shell::lock::State;

        // The chain's second step set the intent; caffeine goes on before
        // the lock confirms: the session is locked and nothing suspends.
        let mut joined = IdleToLock::ready();
        let step = joined.chain.idled(Step::LockAndSuspend);
        assert_eq!(joined.route(step), 0);
        assert_eq!(
            joined.policy.intent().map(|intent| intent.origin),
            Some(Origin::Idle)
        );
        let withdrawn = joined.chain.set_caffeine(true);
        assert_eq!(withdrawn, [IdleAction::Resumed]);
        assert_eq!(joined.route(withdrawn), 0);
        assert!(joined.policy.intent().is_none());
        assert_eq!(joined.confirm(), 0, "an idle suspend under caffeine");
        assert_eq!(joined.policy.state(), State::Locked);

        // Without caffeine the same confirmation suspends: the rig can tell.
        let mut joined = IdleToLock::ready();
        let step = joined.chain.idled(Step::LockAndSuspend);
        assert_eq!(joined.route(step), 0);
        assert_eq!(joined.confirm(), 1);

        // A person's own `lock suspend` in the same window survives it.
        let mut joined = IdleToLock::ready();
        let step = joined.chain.idled(Step::LockAndSuspend);
        assert_eq!(joined.route(step), 0);
        assert_eq!(joined.lock(LockEvent::LockAndSuspend(Origin::Verb)), 0);
        let withdrawn = joined.chain.set_caffeine(true);
        assert_eq!(joined.route(withdrawn), 0);
        assert_eq!(
            joined.policy.intent().map(|intent| intent.origin),
            Some(Origin::Verb)
        );
        assert_eq!(joined.confirm(), 1, "the person's own request");
    }

    fn lines_of(log: &Log, prefix: &str) -> Vec<String> {
        said(log)
            .into_iter()
            .filter(|l| l.starts_with(prefix))
            .collect()
    }

    #[test]
    fn a_refused_night_light_command_is_retried_by_the_next_apply() {
        let (handle, log, busy, _) = Fake::handle_with_controls();
        let duties = Duties {
            nightlight: ON,
            ..quiet_duties()
        };
        let warm = Energy {
            night_light: true,
            ..Energy::default()
        };
        busy.lock()
            .expect("busy")
            .push("night set Some(2700)".to_owned());
        handle.apply(&settings(duties, warm));
        // The refusal is not remembered as sent: the same settings send again.
        handle.apply(&settings(duties, warm));
        // And once taken, the same settings say nothing more.
        handle.apply(&settings(duties, warm));
        assert_eq!(
            lines_of(&log, "night "),
            [
                "night spawned",
                "night set Some(2700) (busy)",
                "night set Some(2700)"
            ]
        );
    }

    #[test]
    fn a_refused_caffeine_command_is_retried_by_the_next_apply() {
        let (handle, log, busy, _) = Fake::handle_with_controls();
        let duties = Duties {
            idle: ON,
            caffeine: ON,
            ..quiet_duties()
        };
        let held = Energy {
            caffeine: true,
            ..Energy::default()
        };
        {
            let mut busy = busy.lock().expect("busy");
            busy.push("logind caffeine true".to_owned());
            busy.push("idle caffeine true".to_owned());
        }
        handle.apply(&settings(duties, held));
        handle.apply(&settings(duties, held));
        handle.apply(&settings(duties, held));
        assert_eq!(
            lines_of(&log, "logind "),
            [
                "logind spawned",
                "logind caffeine true (busy)",
                "logind caffeine true"
            ]
        );
        let idle = lines_of(&log, "idle ");
        assert_eq!(
            idle.iter().filter(|l| **l == "idle caffeine true").count(),
            1
        );
        assert_eq!(idle.last().map(String::as_str), Some("idle enabled true"));
    }

    #[test]
    fn a_full_idle_start_up_queue_sends_the_rest_in_order_on_later_applies() {
        let (handle, log, busy, _) = Fake::handle_with_controls();
        let duties = Duties {
            idle: ON,
            ..quiet_duties()
        };
        // The queue takes the first command and refuses the second, as a
        // 1-slot queue would; nothing after it may jump ahead of it.
        busy.lock()
            .expect("busy")
            .push("idle locker false".to_owned());
        handle.apply(&settings(duties, Energy::default()));
        assert_eq!(
            lines_of(&log, "idle "),
            [
                "idle spawned",
                "idle config default",
                "idle locker false (busy)"
            ]
        );
        handle.apply(&settings(duties, Energy::default()));
        assert_eq!(
            lines_of(&log, "idle "),
            [
                "idle spawned",
                "idle config default",
                "idle locker false (busy)",
                "idle locker false",
                "idle caffeine false",
                "idle enabled true"
            ]
        );
    }

    #[test]
    fn a_refused_release_of_the_inhibitor_is_retried_while_the_verbs_keep_it() {
        let (handle, log, busy, _) = Fake::handle_with_controls();
        let duties = Duties {
            caffeine: ON,
            ..quiet_duties()
        };
        let held = Energy {
            caffeine: true,
            ..Energy::default()
        };
        handle.power(PowerAction::Suspend).expect("queued");
        handle.apply(&settings(duties, held));
        busy.lock()
            .expect("busy")
            .push("logind caffeine false".to_owned());
        handle.apply(&settings(quiet_duties(), held));
        handle.apply(&settings(quiet_duties(), held));
        let lines = lines_of(&log, "logind caffeine");
        assert_eq!(
            lines,
            [
                "logind caffeine true",
                "logind caffeine false (busy)",
                "logind caffeine false"
            ]
        );
        assert!(handle.running().logind);
    }

    #[test]
    fn turning_a_duty_off_does_not_wait_for_the_worker_and_on_waits_for_it() {
        let (handle, log, _, release) = Fake::handle_with_controls();
        let duties = Duties {
            nightlight: ON,
            ..quiet_duties()
        };
        release.store(false, Ordering::Release);
        handle.apply(&settings(duties, Energy::default()));
        // The worker is held after its flag: `apply` still returns, joined by
        // the reaper, and the old worker has not finished.
        handle.apply(&settings(quiet_duties(), Energy::default()));
        assert_eq!(handle.running(), Running::default());
        assert!(!said(&log).contains(&"night stopped".to_owned()));
        // Let it finish shortly while the duty comes back on: the new worker
        // is only spawned after the old one is gone.
        let opener = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            release.store(true, Ordering::Release);
        });
        handle.apply(&settings(duties, Energy::default()));
        opener.join().expect("opener");
        let lines = lines_of(&log, "night ");
        let stopped = lines
            .iter()
            .position(|l| l == "night stopped")
            .expect("stopped");
        let respawned = lines
            .iter()
            .rposition(|l| l == "night spawned")
            .expect("spawned again");
        assert!(stopped < respawned, "{lines:?}");
        assert!(handle.running().night_light);
    }
}
