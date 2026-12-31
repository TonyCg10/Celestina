//! Connectivity and power: the network, Bluetooth and power workers and the
//! state they publish (CEL-2-F).
//!
//! The network and Bluetooth services are each one **lane**: a [`Worker`]
//! thread that owns its client, reads the service, publishes the shell's
//! bounded section of `celestina_shell::connectivity` and performs the
//! requests the pages send. Both lanes run one loop ([`Provider`] is what
//! differs):
//!
//! - **Reading.** The first read happens when the lane starts; after it, a
//!   change watcher (the service's signals, coalesced by the client) marks the
//!   state dirty and the lane re-reads, with a safety re-read every
//!   [`Timing::reread`] (30 s) and every [`Timing::pending_reread`] (2 s)
//!   while a request waits for its confirmation or the provider follows one
//!   to its outcome. A section is published only when it differs from the
//!   last one published.
//! - **One watcher per lane.** The watcher is started once, after the first
//!   good read, and lives as long as the lane: it subscribes by the
//!   service's bus name, so it outlasts the service's restarts. It is never
//!   started while the service is absent, because a watcher's connection and
//!   threads are freed only by the service's next signal, and an absent
//!   service sends none (a watcher per retry would leak one connection and
//!   three threads each time). A watcher that could not start is tried again
//!   after the next outage.
//! - **Absence (D10).** A client that cannot open or a read that fails
//!   publishes [`Service::Unavailable`] once, closes the client (not the
//!   watcher), and retries after a backoff of 5 s doubling to 60 s; the first
//!   good read resets it.
//! - **Requests (D3, D5).** [`ConnectivityHandle::send`] queues an [`Action`]
//!   on its lane's bounded queue ([`QUEUE`]) and refuses the rest, never
//!   waiting. The lane checks it with [`validate`] against the *last
//!   confirmed* section; a refusal is published as
//!   [`ConnectivityEvent::Refused`] and never reaches the client. An accepted
//!   request is published [`ConnectivityEvent::Pending`] and is confirmed or
//!   failed by a later observation, by the client's error, or by the pending
//!   window's end ([`ConnectivityEvent::Resolved`]). No optimistic state.
//! - **A secret travels beside its step (ADR 0029).** No action carries a
//!   password or a hidden network's name. [`ConnectivityHandle::send_secret`]
//!   queues a [`SecretJoin`] on the network lane, whose queue item is
//!   [`network::Request`]; the lane checks the action that permits it
//!   (`SecretJoin::permission`) exactly as it checks any other, and only then
//!   hands the payload to the provider for the one client call. A refused
//!   step, a full queue and a stopped lane all drop the value unread, and the
//!   secret wipes itself as it is dropped. The queue is the only channel a
//!   secret crosses: no event, error or journal line holds one.
//! - **Airplane mode (ADR 0029, decision 9)** is the shell's own state in two
//!   halves, each remembered by its own lane. The network lane takes
//!   `Action::SetAirplane`: it turns Wi-Fi off, remembers what it was and
//!   says `airplane` in its section while that holds ([`network`]). The
//!   Bluetooth lane follows that flag (`airplane_relay`): it turns off an
//!   adapter that is on only once the mode took hold, and turns it on again
//!   only when the mode is turned off ([`bluetooth`]). The loop's state adds
//!   nothing but the flag of both ([`state`]). Nothing is persisted.
//! - **Pairing (ADR 0029, decision 10).** BlueZ's `Pair` lasts as long as
//!   the person takes, so the Bluetooth lane runs it on a thread of its own
//!   and keeps reading ([`bluetooth`]); the row stays pending for as long as
//!   that thread works ([`Provider::working`]), past the usual window. What a
//!   pairing asks the person (a passkey to confirm, a PIN) arrives through
//!   the pairing agent ([`pairing`]) as [`ConnectivityEvent::Pairing`] and is
//!   answered with [`ConnectivityHandle::answer_pairing`], which names the
//!   device whose question it answers. The agent is
//!   started only by [`ConnectivityHandle::start_pairing`], never by the
//!   handle's own start.
//! - **Waking.** A lane sleeps on its queue until its next clock (a read, a
//!   retry, a pending window's end, the provider's own deadline such as a
//!   device search reaching its limit), at most [`Timing::poll`] (1 s), so at
//!   rest it wakes once a second, not ten times. A request wakes it at once,
//!   and so does [`ConnectivityHandle::stop`], which drops the queue.
//! - **Shutdown.** Every wait carries a timeout ([`Timing::poll`]), so a lane
//!   looks at its flag at a bounded interval; [`ConnectivityHandle::stop`]
//!   raises it and joins every worker within one shared [`JOIN_WAIT`]. A client call itself
//!   cannot be interrupted (NetworkManager's client waits up to 120 s for a
//!   polkit prompt); a lane stuck in one is reported and left behind.
//!
//! The power worker (UPower and power-profiles-daemon) lives in `power` with
//! its own polling loop (it has no change watcher, so it does not fit
//! [`Provider`]); the handle starts it beside the lanes with the handle's own
//! shutdown flag, routes the power actions to its queue, wraps its news as
//! [`ConnectivityEvent::Power`] and joins it in [`ConnectivityHandle::stop`].
//!
//! [`forward`] is the one way a page's or a piece's request reaches a worker:
//! the loop's [`state::ConnectivityState`] checks it first and only an
//! accepted request is queued.

pub mod power;

pub mod asks;
pub mod bluetooth;
pub mod editor;
pub mod network;
pub mod obex;
pub mod pairing;
pub mod received;
pub mod secret_join;
pub mod state;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use celestina_shell::connectivity::{
    validate, Action, BtAddress, BtSection, Editor, Expected, Failure, Inventory, NetSection,
    PendingSet, Refusal, Resolution, Section, Service, Step,
};

use crate::providers::worker::Worker;
use power::{PowerCommand, PowerEvent, PowerProvider};
use state::ConnectivityState;

/// A fixed token for the kind of `step`, for the journal: a step holds a
/// row id or a device address (service data), so it is never logged itself.
pub(super) const fn step_kind(step: &Step) -> &'static str {
    match step {
        Step::Refresh(_) => "refresh",
        Step::SetWifiEnabled(_) => "set-wifi-enabled",
        Step::Join(_) => "join",
        Step::JoinSecret(_) => "join-secret",
        Step::JoinHidden => "join-hidden",
        Step::Leave(_) => "leave",
        Step::Forget(_) => "forget",
        Step::SetVpn(..) => "set-vpn",
        Step::SetAirplane(_) => "set-airplane",
        Step::Scan(_) => "scan",
        Step::SetBluetoothPowered(_) => "set-bluetooth-powered",
        Step::ConnectDevice(_) => "connect-device",
        Step::DisconnectDevice(_) => "disconnect-device",
        Step::Pair(_) => "pair",
        Step::CancelPair(_) => "cancel-pair",
        Step::ForgetDevice(_) => "forget-device",
        Step::SetProfile(_) => "set-profile",
        Step::OpenEditor(_) => "open-editor",
    }
}

pub use bluetooth::BluetoothProvider;
pub use network::NetworkProvider;
pub use obex::TransferState;
pub use pairing::{AgentStarter, AskAgent, PairingAnswer, PairingAsk, PushAsk};
pub use secret_join::{HiddenName, JoinTarget, SecretJoin};

/// The requests that may wait for one lane. Every page action is a single,
/// deliberate gesture; past this a binding is repeating itself, and refusing
/// is more honest than performing a stale request late (D6).
pub const QUEUE: usize = 4;
/// The longest [`ConnectivityHandle::stop`] waits for all the workers
/// together.
pub const JOIN_WAIT: Duration = Duration::from_secs(2);
/// The least each worker's join is given once the shared deadline has
/// passed, so a worker that already ended is still seen as stopped.
const JOIN_FLOOR: Duration = Duration::from_millis(10);

/// Keeps a client's change watcher alive; dropping it stops the watcher.
pub type WatchGuard = Box<dyn Send>;

/// Where a lane's events go. Returns `false` once nobody listens, and the
/// lane then stops.
pub type Publish = Arc<dyn Fn(ConnectivityEvent) -> bool + Send + Sync>;

/// Why a file did not arrive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferEnd {
    /// The person cancelled it.
    Person,
    /// The sender stopped, or its link broke: obexd tells them apart to
    /// nobody.
    Sender,
    /// obexd went away.
    Broken,
    /// It arrived and could not be put in the downloads folder.
    NotSaved,
}

/// What the connectivity workers hand to the event loop.
#[derive(Clone, Debug, PartialEq)]
pub enum ConnectivityEvent {
    /// NetworkManager's state, whenever it changed.
    Network(Service<NetSection>),
    /// BlueZ's state, whenever it changed; `Unavailable` also when there is
    /// no adapter.
    Bluetooth(Service<BtSection>),
    /// The power worker's news: the battery, the profiles, a request's end.
    Power(PowerEvent),
    /// A request passed [`validate`]; its row is pending until a
    /// [`ConnectivityEvent::Resolved`] for the same subject.
    Pending(Expected),
    /// A pending request was confirmed by an observation, or failed by kind
    /// (the client's error, an observed failure, or the window's end).
    Resolved(Resolution),
    /// A request was refused by [`validate`] against the last confirmed
    /// state, before any call; it was dropped.
    Refused(Action, Refusal),
    /// A pairing asks the person something, or withdrew what it asked; it is
    /// answered with [`ConnectivityHandle::answer_pairing`].
    Pairing(PairingAsk),
    /// The pairing agent could not be started (another agent holds BlueZ's
    /// default): no pairing can be answered from the shell. Published once.
    PairingUnavailable,
    /// A file the person accepted is arriving: published when it starts and
    /// at each progress.
    Transfer(TransferState),
    /// A file arrived and was moved to `path` in the downloads folder; `name`
    /// is the name it got there.
    TransferDone {
        name: String,
        size: u64,
        path: std::path::PathBuf,
    },
    /// A file did not arrive and nothing of it is left. `name` and `alias`
    /// are as the transfer showed them.
    TransferFailed {
        name: String,
        alias: String,
        end: TransferEnd,
    },
    /// The obex agent could not be registered (another program receives
    /// files, or obexd is absent): no file can be received. Published once
    /// per failure streak.
    ObexUnavailable,
}

/// Which worker serves an action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destination {
    /// The network lane.
    Network,
    /// The Bluetooth lane.
    Bluetooth,
    /// The power worker (UPower and power-profiles-daemon).
    Power,
    /// No worker: the editing UI is launched by the app (`launcher::spawn`).
    Editor,
}

/// The worker `action` belongs to.
#[must_use]
pub fn destination(action: &Action) -> Destination {
    match action {
        Action::Refresh(Section::Network)
        | Action::Scan(Section::Network)
        | Action::SetWifiEnabled(_)
        | Action::Join(_)
        | Action::JoinSecret(_)
        | Action::JoinHidden
        | Action::Forget(_)
        | Action::SetVpn(..)
        | Action::SetAirplane(_)
        | Action::Leave(_) => Destination::Network,
        Action::Refresh(Section::Bluetooth)
        | Action::Scan(Section::Bluetooth)
        | Action::SetBluetoothPowered(_)
        | Action::ConnectDevice(_)
        | Action::DisconnectDevice(_)
        | Action::Pair(_)
        | Action::CancelPair(_)
        | Action::ForgetDevice(_) => Destination::Bluetooth,
        Action::Refresh(Section::Battery | Section::Profiles)
        | Action::Scan(Section::Battery | Section::Profiles)
        | Action::SetProfile(_)
        | Action::CycleProfile => Destination::Power,
        Action::OpenEditor(_) => Destination::Editor,
    }
}

/// Why a request was not queued.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RequestError {
    /// [`QUEUE`] requests are waiting on the worker already.
    #[error("the {0:?} queue is full")]
    Full(Destination),
    /// The worker has stopped.
    #[error("the {0:?} worker has stopped")]
    Stopped(Destination),
    /// The worker was never started (or could not start).
    #[error("no {0:?} worker is running")]
    NotStarted(Destination),
    /// The worker did not take it: its queue is full or it has stopped (the
    /// power worker's queue does not say which).
    #[error("the {0:?} worker did not take the request")]
    Refused(Destination),
    /// The action is not a worker's: opening an editor is the app's.
    #[error("opening an editor is not a worker request")]
    NotForWorkers,
    /// The action is only the permission to send a payload
    /// (`Action::JoinSecret`, `Action::JoinHidden`): alone it joins nothing.
    /// Such a join goes through [`ConnectivityHandle::send_secret`].
    #[error("the action needs the payload that travels beside it")]
    NeedsPayload,
}

/// How often a lane looks, re-reads and retries. [`Timing::default`] is
/// production; tests shorten it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    /// The longest a lane sleeps on its queue before looking at its flag and
    /// its clocks; it wakes earlier when one of its clocks is due.
    pub poll: Duration,
    /// The safety re-read when the watcher says nothing.
    pub reread: Duration,
    /// The re-read while a request is pending.
    pub pending_reread: Duration,
    /// The first retry after the service went missing.
    pub backoff_first: Duration,
    /// The longest retry interval.
    pub backoff_max: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            poll: Duration::from_secs(1),
            reread: Duration::from_secs(30),
            pending_reread: Duration::from_secs(2),
            backoff_first: Duration::from_secs(5),
            backoff_max: Duration::from_secs(60),
        }
    }
}

/// What a lane needs of its service; implemented by [`NetworkProvider`] and
/// [`BluetoothProvider`].
pub trait Provider: Send + 'static {
    /// The section this lane publishes.
    type State: Clone + PartialEq + Send;
    /// The lane's name, for its thread and the journal.
    const WHAT: &'static str;
    /// The section the lane serves.
    const SECTION: Section;
    /// What the lane's queue carries: an action, or an action and what
    /// travels beside it.
    type Request: Send + 'static;
    /// What of a request no step has room for (a secret join's payload);
    /// `()` for a lane whose requests are plain actions.
    type Payload;

    /// Splits a queued request into the action [`validate`] checks and the
    /// payload [`Provider::perform`] is given once the action passed. The
    /// payload of a refused action is dropped unread.
    fn split(&mut self, request: Self::Request) -> (Action, Self::Payload);

    /// Opens the client.
    ///
    /// # Errors
    ///
    /// The failure by kind; the lane publishes `Unavailable` and retries.
    fn open(&mut self) -> Result<(), Failure>;
    /// Drops the client. The watcher is the lane's and is not touched.
    fn close(&mut self);
    /// Starts the service's change watcher, which raises `dirty` on every
    /// coalesced burst; `None` when it could not start. The lane calls it
    /// at most once per outage, and only after a good read.
    fn watch(&mut self, dirty: Arc<AtomicBool>) -> Option<WatchGuard>;
    /// Reads the service and converts it into the shell's bounded section.
    ///
    /// # Errors
    ///
    /// The failure by kind; the lane degrades to `Unavailable`.
    fn read(&mut self) -> Result<Self::State, Failure>;
    /// `state` as the inventory [`validate`] checks against.
    fn inventory(state: Option<&Self::State>) -> Inventory<'_>;
    /// Performs one checked step with the payload that travelled beside it;
    /// `state` is the inventory it was checked against. The payload is taken
    /// by value and ends with this call.
    ///
    /// # Errors
    ///
    /// The client's failure by kind; the request's pending entry fails.
    fn perform(
        &mut self,
        step: &Step,
        payload: Self::Payload,
        state: Option<&Self::State>,
    ) -> Result<(), Failure>;
    /// Failures the last reads observed for pending requests (a join that
    /// NetworkManager gave up on).
    fn take_observed(&mut self) -> Vec<(Expected, Failure)>;
    /// A request has been resolved. A confirmation may leave the provider
    /// following the request to its outcome (a join confirmed while
    /// NetworkManager activates it can still fail); a failure ends it.
    fn settled(&mut self, resolution: &Resolution);
    /// Whether the provider follows a confirmed request to its outcome; the
    /// lane keeps its fast re-read while so.
    fn following(&self) -> bool {
        false
    }
    /// A request the provider is still performing off the lane's thread (a
    /// pairing, which lasts as long as the person takes to answer it). Its
    /// pending window does not end while so: the provider reports the end
    /// itself, through [`Provider::take_observed`] or by what is read next.
    fn working(&self) -> Option<Expected> {
        None
    }
    /// The next moment the provider has something of its own to end (a
    /// search for devices that reached its limit); the lane wakes for it and
    /// calls [`Provider::expire`].
    fn deadline(&self) -> Option<Instant> {
        None
    }
    /// Ends what is due at `now`. After it, [`Provider::deadline`] is later
    /// than `now` or `None`.
    fn expire(&mut self, _now: Instant) {}
    /// The event that carries this lane's state.
    fn event(state: Service<Self::State>) -> ConnectivityEvent;
}

/// Where and how often the power worker reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PowerSetup {
    /// The bus UPower and power-profiles-daemon are read on.
    pub bus: power::Bus,
    /// The worker's intervals.
    pub timing: power::Timing,
}

/// The providers a [`ConnectivityHandle`] starts; a worker left `None` is not
/// started.
#[derive(Debug, Default)]
pub struct Providers {
    /// The network lane's provider.
    pub network: Option<NetworkProvider>,
    /// The Bluetooth lane's provider.
    pub bluetooth: Option<BluetoothProvider>,
    /// The power worker's bus and intervals.
    pub power: Option<PowerSetup>,
}

impl Providers {
    /// The providers over the system bus.
    #[must_use]
    pub fn system() -> Self {
        Self {
            network: Some(NetworkProvider::system()),
            bluetooth: Some(BluetoothProvider::system()),
            power: Some(PowerSetup {
                bus: power::Bus::System,
                timing: power::Timing::default(),
            }),
        }
    }
}

/// One started lane: its queue and its thread. The queue is dropped before
/// the thread is joined, so a lane waiting on it ends by itself as well.
struct LaneHandle<T> {
    requests: SyncSender<T>,
    worker: Worker,
}

impl<T> LaneHandle<T> {
    /// Queues `item` without waiting. An item the queue does not take is
    /// dropped here: the error names only where it was going.
    fn queue(lane: Option<&Self>, item: T, to: Destination) -> Result<(), RequestError> {
        let Some(lane) = lane else {
            return Err(RequestError::NotStarted(to));
        };
        lane.requests.try_send(item).map_err(|err| match err {
            TrySendError::Full(_) => RequestError::Full(to),
            TrySendError::Disconnected(_) => RequestError::Stopped(to),
        })
    }
}

/// The started power worker: its queue and its thread.
struct PowerHandle {
    requests: PowerProvider,
    worker: Worker,
}

/// The way into the connectivity workers: queues requests, never waits for
/// them, and joins the workers at [`ConnectivityHandle::stop`]. Every worker
/// shares the handle's own shutdown flag (not the shell's: stopping
/// connectivity tells nothing to the rest of the process).
pub struct ConnectivityHandle {
    network: Option<LaneHandle<network::Request>>,
    bluetooth: Option<LaneHandle<bluetooth::Request>>,
    power: Option<PowerHandle>,
    /// The pairing agent, once [`ConnectivityHandle::start_pairing`] started
    /// it.
    pairing: OnceLock<pairing::Pairing>,
    /// The obex agent, once [`ConnectivityHandle::start_obex`] started it.
    obex: OnceLock<obex::Obex>,
    /// The devices the Bluetooth lane last published, for the agent.
    devices: pairing::Devices,
    publish: Publish,
    shutdown: Arc<AtomicBool>,
}

impl std::fmt::Debug for ConnectivityHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectivityHandle")
            .field("network", &self.network.is_some())
            .field("bluetooth", &self.bluetooth.is_some())
            .field("power", &self.power.is_some())
            .field("pairing", &self.pairing.get().is_some())
            .field("obex", &self.obex.get().is_some())
            .finish_non_exhaustive()
    }
}

impl ConnectivityHandle {
    /// Starts every worker over the system bus, publishing through
    /// `publish`. A worker whose thread cannot start is logged and its
    /// sections published `Unavailable`; the others run. The pairing agent is
    /// not started here: [`ConnectivityHandle::start_pairing`] does that.
    #[must_use]
    pub fn start(publish: impl Fn(ConnectivityEvent) -> bool + Send + Sync + 'static) -> Self {
        Self::start_with(Providers::system(), Arc::new(publish), Timing::default())
    }

    /// Starts the workers of `providers`, the lanes with `timing`; tests
    /// pass fakes and a private bus.
    #[must_use]
    pub fn start_with(providers: Providers, publish: Publish, timing: Timing) -> Self {
        let shutdown = Arc::new(AtomicBool::new(false));
        // The Bluetooth lane publishes through the relay that keeps its
        // devices for the pairing agent.
        let devices = pairing::Devices::default();
        let bluetooth_publish = devices.relay(Arc::clone(&publish));
        let bluetooth = providers
            .bluetooth
            .and_then(|provider| spawn_lane(provider, &bluetooth_publish, timing, &shutdown));
        // The network lane publishes through the relay that carries airplane
        // mode to the Bluetooth lane; with no Bluetooth lane there is no
        // other half.
        let network_publish = match &bluetooth {
            Some(lane) => airplane_relay(Arc::clone(&publish), lane.requests.clone()),
            None => Arc::clone(&publish),
        };
        Self {
            network: providers
                .network
                .and_then(|provider| spawn_lane(provider, &network_publish, timing, &shutdown)),
            bluetooth,
            power: providers
                .power
                .and_then(|setup| spawn_power(setup, &publish, &shutdown)),
            pairing: OnceLock::new(),
            obex: OnceLock::new(),
            devices,
            publish,
            shutdown,
        }
    }

    /// Starts the pairing agent through `starter`
    /// ([`pairing::system_starter`] in production), once: BlueZ's requests
    /// arrive as [`ConnectivityEvent::Pairing`] from then on. A starter that
    /// fails publishes [`ConnectivityEvent::PairingUnavailable`] and leaves
    /// the workers as they are. With no Bluetooth lane there is no device to
    /// ask about, so nothing is registered and pairing is unavailable. A
    /// second call is dropped.
    ///
    /// Registering takes BlueZ's default agent from whatever held it, which
    /// is why no start of the handle does it by itself.
    pub fn start_pairing(&self, starter: AgentStarter) {
        if self.pairing.get().is_some() {
            tracing::warn!("connectivity: the pairing agent was already started");
            return;
        }
        if self.bluetooth.is_none() {
            tracing::warn!("connectivity: no Bluetooth lane; pairing is unavailable");
            (self.publish)(ConnectivityEvent::PairingUnavailable);
            return;
        }
        let started = pairing::Pairing::start(
            starter,
            self.devices.clone(),
            Arc::clone(&self.publish),
            &self.shutdown,
        );
        // Only this thread starts it, and the check above saw none.
        let _ = self.pairing.set(started);
    }

    /// Answers the pairing request of `device` that waits: the device of the
    /// step the person answered. Never waits itself. An answer with no agent
    /// running, no request waiting or another device's request waiting is
    /// dropped.
    pub fn answer_pairing(&self, device: &BtAddress, request: u64, answer: PairingAnswer) {
        match self.pairing.get() {
            Some(pairing) => pairing.answer(device, request, answer),
            None => tracing::debug!("connectivity: a pairing answer with no agent was dropped"),
        }
    }

    /// Starts the obex agent through `seams` ([`obex::system_seams`] in
    /// production) over `layout` ([`obex::Layout::system`]), once, alongside
    /// the pairing agent: incoming files arrive as
    /// [`ConnectivityEvent::Pairing`] with a [`PairingAsk::Push`], answered
    /// with [`ConnectivityHandle::answer_push`]. A registration that fails
    /// publishes [`ConnectivityEvent::ObexUnavailable`] and leaves the
    /// workers as they are. With no Bluetooth lane there is no device to name
    /// a sender by, so nothing is registered. A second call is dropped.
    pub fn start_obex(&self, seams: obex::Seams, layout: obex::Layout) {
        if self.obex.get().is_some() {
            tracing::warn!("connectivity: the obex agent was already started");
            return;
        }
        if self.bluetooth.is_none() {
            tracing::warn!("connectivity: no Bluetooth lane; incoming files are unavailable");
            (self.publish)(ConnectivityEvent::ObexUnavailable);
            return;
        }
        let started = obex::Obex::start(seams, layout, Arc::clone(&self.publish), &self.shutdown);
        // Only this thread starts it, and the check above saw none.
        let _ = self.obex.set(started);
    }

    /// Answers the incoming file numbered `push` of `device`: `accept` takes
    /// it, anything else refuses it. Never waits itself. An answer with no
    /// agent running, no push waiting or another push waiting is dropped.
    pub fn answer_push(&self, device: &BtAddress, push: u64, accept: bool) {
        match self.obex.get() {
            Some(obex) => obex.answer(device, push, accept),
            None => tracing::debug!("connectivity: a push answer with no agent was dropped"),
        }
    }

    /// Cancels the file that is arriving, if one is. The end comes as
    /// [`ConnectivityEvent::TransferFailed`] with [`TransferEnd::Person`]. Never
    /// waits.
    pub fn cancel_transfer(&self) {
        match self.obex.get() {
            Some(obex) => obex.cancel(),
            None => tracing::debug!("connectivity: a transfer cancel with no agent was dropped"),
        }
    }

    /// Queues `action` on its worker. Never waits: a full queue, a stopped or
    /// missing worker, or an action no worker serves is refused, logged and
    /// returned, so the caller can show it (a full queue reads
    /// `Failure::Busy`). An action that is only the permission to send a
    /// payload is refused too: [`ConnectivityHandle::send_secret`] is its way.
    ///
    /// # Errors
    ///
    /// [`RequestError`] naming why the action was not queued.
    pub fn send(&self, action: Action) -> Result<(), RequestError> {
        let to = destination(&action);
        let result = match to {
            Destination::Network
                if matches!(action, Action::JoinSecret(_) | Action::JoinHidden) =>
            {
                Err(RequestError::NeedsPayload)
            }
            Destination::Network => {
                LaneHandle::queue(self.network.as_ref(), network::Request::Action(action), to)
            }
            Destination::Bluetooth => LaneHandle::queue(
                self.bluetooth.as_ref(),
                bluetooth::Request::Action(action),
                to,
            ),
            Destination::Power => self.send_power(&action),
            Destination::Editor => {
                tracing::warn!("connectivity: an editor request reached the workers");
                return Err(RequestError::NotForWorkers);
            }
        };
        if let Err(err) = &result {
            tracing::warn!(%err, "connectivity: request not queued");
        }
        result
    }

    /// Queues a join and what travels with it (a password, a hidden
    /// network's name) on the network lane. Never waits.
    ///
    /// The lane checks the action that permits the join
    /// (`SecretJoin::permission`: `JoinSecret` for a row with a secret, `Join`
    /// for a row with none, `JoinHidden` for a hidden network) against its
    /// last confirmed inventory, as it checks every action. Only a permitted
    /// join reaches the client, once. A refused one is published as
    /// [`ConnectivityEvent::Refused`] with that action and dropped unread, and
    /// so is a join this call could not queue: the error names the lane and
    /// holds nothing of the value.
    ///
    /// # Errors
    ///
    /// [`RequestError`] naming why the join was not queued.
    pub fn send_secret(&self, join: SecretJoin) -> Result<(), RequestError> {
        let result = LaneHandle::queue(
            self.network.as_ref(),
            network::Request::Secret(join),
            Destination::Network,
        );
        if let Err(err) = &result {
            tracing::warn!(%err, "connectivity: request not queued");
        }
        result
    }

    fn send_power(&self, action: &Action) -> Result<(), RequestError> {
        let power = self
            .power
            .as_ref()
            .ok_or(RequestError::NotStarted(Destination::Power))?;
        // `destination` sent only the power actions here.
        let command = PowerCommand::from_action(action).ok_or(RequestError::NotForWorkers)?;
        power
            .requests
            .request(command)
            .map_err(|_| RequestError::Refused(Destination::Power))
    }

    /// Stops every worker and joins them within one shared [`JOIN_WAIT`]:
    /// the flag is raised for all of them first, so they stop together, and
    /// each join gets what is left of the one deadline (workers stuck in a
    /// client call cost the exit [`JOIN_WAIT`] in all, not each). Returns
    /// whether all of them stopped in time.
    pub fn stop(self) -> bool {
        let Self {
            network,
            bluetooth,
            power,
            pairing,
            obex,
            devices: _,
            publish: _,
            shutdown,
        } = self;
        shutdown.store(true, Ordering::Release);
        let mut workers = Vec::with_capacity(5);
        // Dropping a queue drops what still waits in it; a secret join that
        // was never read wipes its secret there.
        if let Some(LaneHandle { requests, worker }) = network {
            drop(requests);
            workers.push(worker);
        }
        if let Some(LaneHandle { requests, worker }) = bluetooth {
            drop(requests);
            workers.push(worker);
        }
        if let Some(PowerHandle { requests, worker }) = power {
            drop(requests);
            workers.push(worker);
        }
        // The agent's thread unregisters the agent as it ends.
        workers.extend(pairing.into_inner().and_then(pairing::Pairing::into_worker));
        workers.extend(obex.into_inner().and_then(obex::Obex::into_worker));
        let deadline = Instant::now() + JOIN_WAIT;
        let mut stopped = true;
        for worker in workers {
            let left = deadline.saturating_duration_since(Instant::now());
            stopped &= worker.join_within(left.max(JOIN_FLOOR));
        }
        stopped
    }
}

/// Journals the first answer of each power service (battery, then profiles),
/// so the journal says whether the worker reached them. Later changes are
/// silent: the journal is not a stream of percentages.
fn announce_power(event: &PowerEvent, announced: &mut [bool; 2]) {
    if let Some((name, word)) = first_power_answer(event, announced) {
        tracing::info!("power: {name} {word}");
    }
}

/// The service name and its first answer, `None` for a later answer or a
/// request's end.
fn first_power_answer(
    event: &PowerEvent,
    announced: &mut [bool; 2],
) -> Option<(&'static str, &'static str)> {
    let (slot, name, word) = match event {
        PowerEvent::Battery(service) => (0, "battery", service_word(service)),
        PowerEvent::Profiles(service) => (1, "profiles", service_word(service)),
        PowerEvent::Resolved(_) | PowerEvent::Refused(_) => return None,
    };
    if announced[slot] {
        return None;
    }
    announced[slot] = true;
    Some((name, word))
}

fn service_word<T>(service: &Service<T>) -> &'static str {
    match service.ready() {
        Some(_) => "ready",
        None => "unavailable",
    }
}

fn spawn_power(
    setup: PowerSetup,
    publish: &Publish,
    shutdown: &Arc<AtomicBool>,
) -> Option<PowerHandle> {
    let sink = Arc::clone(publish);
    let mut announced = [false; 2];
    let started = power::spawn_with(setup.bus, setup.timing, shutdown, move |event| {
        announce_power(&event, &mut announced);
        sink(ConnectivityEvent::Power(event))
    });
    match started {
        Ok((requests, worker)) => Some(PowerHandle { requests, worker }),
        Err(err) => {
            tracing::error!(%err, "the power worker did not start");
            publish(ConnectivityEvent::Power(PowerEvent::Battery(
                Service::Unavailable,
            )));
            publish(ConnectivityEvent::Power(PowerEvent::Profiles(
                Service::Unavailable,
            )));
            None
        }
    }
}

/// What became of a request [`forward`] was given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Forwarded {
    /// Checked by the state and queued on its worker; its row is pending.
    Sent,
    /// The state's own check refused it; nothing was queued and the row
    /// shows the refusal.
    Refused(Refusal),
    /// Checked, but its worker did not take it; the row shows the failure.
    Undelivered(RequestError),
    /// An editing UI to start: the caller's (`editor::open`), never a
    /// worker's.
    Editor(Editor),
}

/// The failure a row shows for a request its worker did not take.
#[must_use]
pub fn undelivered(err: RequestError) -> Failure {
    match err {
        RequestError::Full(_) | RequestError::Refused(_) => Failure::Busy,
        RequestError::Stopped(_) | RequestError::NotStarted(_) => Failure::Unreachable,
        RequestError::NotForWorkers | RequestError::NeedsPayload => Failure::Other,
    }
}

/// The one way a page's row or a piece's gesture reaches a worker:
/// [`ConnectivityState::begin`] checks `action` against the loop's last
/// confirmed state and marks its row; only an accepted action is queued on
/// `handle`, and one the worker does not take fails its row. An editor is
/// handed back to the caller unchecked (it targets no row).
///
/// Airplane mode is one request here, `Action::SetAirplane` to the network
/// lane; the Bluetooth half follows by itself once that lane says the mode
/// took hold ([`airplane_relay`]).
pub fn forward(
    state: &mut ConnectivityState,
    handle: Option<&ConnectivityHandle>,
    action: Action,
) -> Forwarded {
    if let Action::OpenEditor(editor) = action {
        return Forwarded::Editor(editor);
    }
    if let Err(refusal) = state.begin(&action) {
        tracing::info!(refusal = refusal.key(), "connectivity: request refused");
        return Forwarded::Refused(refusal);
    }
    let Some(handle) = handle else {
        let err = RequestError::NotStarted(destination(&action));
        state.fail(&action, undelivered(err));
        return Forwarded::Undelivered(err);
    };
    if let Err(err) = handle.send(action.clone()) {
        state.fail(&action, undelivered(err));
        return Forwarded::Undelivered(err);
    }
    Forwarded::Sent
}

/// [`forward`] for a join with a payload: the state checks the action that
/// permits it and marks its row; only a permitted join is queued, and one the
/// lane does not take fails its row. A join that is not queued is dropped
/// here, unread.
pub fn forward_secret(
    state: &mut ConnectivityState,
    handle: Option<&ConnectivityHandle>,
    join: SecretJoin,
) -> Forwarded {
    let action = join.permission();
    if let Err(refusal) = state.begin(&action) {
        tracing::info!(refusal = refusal.key(), "connectivity: request refused");
        return Forwarded::Refused(refusal);
    }
    let sent = match handle {
        Some(handle) => handle.send_secret(join),
        None => Err(RequestError::NotStarted(Destination::Network)),
    };
    match sent {
        Ok(()) => Forwarded::Sent,
        Err(err) => {
            state.fail(&action, undelivered(err));
            Forwarded::Undelivered(err)
        }
    }
}

/// The network lane's publisher: `publish`, and the Bluetooth half of
/// airplane mode (ADR 0029, decision 9).
///
/// The network lane's section says `airplane` only while the shell turned
/// Wi-Fi off and Wi-Fi is still off. The relay watches that flag in what the
/// lane publishes and queues the adapter's half on the Bluetooth lane:
///
/// - the flag turns on (the mode took hold): [`bluetooth::AirplaneHalf::Hold`].
///   A mode whose Wi-Fi half failed, was denied or timed out never turns the
///   flag on, so the adapter is never touched for it;
/// - the mode is asked for while the flag is already on:
///   [`bluetooth::AirplaneHalf::HoldAgain`];
/// - the flag turns off while a request to turn the mode off is under way
///   (the lane published it pending): [`bluetooth::AirplaneHalf::Release`];
/// - the flag turns off with no such request (Wi-Fi was turned on by its
///   switch or from outside): [`bluetooth::AirplaneHalf::Forget`].
///
/// It runs on the network lane's thread, before the event goes on, and needs
/// nothing of the loop: a caller that only starts the handle and applies the
/// events gets both halves. A half the Bluetooth queue does not take is
/// journalled and lost; the adapter then stays as it is.
///
/// The relay holds a sender of the Bluetooth queue, so that queue closes
/// when the network lane ends, not when the handle drops its own sender; a
/// Bluetooth lane whose network lane is stuck ends by the shutdown flag.
fn airplane_relay(publish: Publish, bluetooth: SyncSender<bluetooth::Request>) -> Publish {
    use bluetooth::AirplaneHalf;
    // The flag of the last network section, and whether turning the mode off
    // was asked for and has not ended.
    let flag = AtomicBool::new(false);
    let off_asked = AtomicBool::new(false);
    Arc::new(move |event| {
        let half = match &event {
            ConnectivityEvent::Pending(Expected::Airplane(on)) => {
                off_asked.store(!on, Ordering::Release);
                // Asked for while the lane's half already holds: the flag
                // will not change, so the adapter's half is asked for here
                // (an adapter turned on by hand meanwhile, or a first half
                // the queue did not take).
                (*on && flag.load(Ordering::Acquire)).then_some(AirplaneHalf::HoldAgain)
            }
            ConnectivityEvent::Resolved(
                Resolution::Confirmed(Expected::Airplane(_))
                | Resolution::Failed(Expected::Airplane(_), _),
            ) => {
                off_asked.store(false, Ordering::Release);
                None
            }
            // An absent service says nothing about the mode: the lane keeps
            // it across an outage.
            ConnectivityEvent::Network(Service::Ready(section)) => {
                let now = section.airplane();
                match (flag.swap(now, Ordering::AcqRel), now) {
                    (false, true) => Some(AirplaneHalf::Hold),
                    (true, false) if off_asked.load(Ordering::Acquire) => {
                        Some(AirplaneHalf::Release)
                    }
                    (true, false) => Some(AirplaneHalf::Forget),
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some(half) = half {
            if bluetooth
                .try_send(bluetooth::Request::Airplane(half))
                .is_err()
            {
                tracing::warn!(
                    ?half,
                    "connectivity: the adapter's half of airplane mode was not queued"
                );
            }
        }
        publish(event)
    })
}

fn spawn_lane<P: Provider>(
    provider: P,
    publish: &Publish,
    timing: Timing,
    shutdown: &Arc<AtomicBool>,
) -> Option<LaneHandle<P::Request>> {
    let (requests, queue) = mpsc::sync_channel(QUEUE);
    let lane = Lane::new(provider, Arc::clone(publish), timing);
    let flag = Arc::clone(shutdown);
    match Worker::spawn(P::WHAT, shutdown, move || lane.run(&queue, &flag)) {
        Ok(worker) => Some(LaneHandle { requests, worker }),
        Err(err) => {
            tracing::error!(%err, "the {} worker did not start", P::WHAT);
            publish(P::event(Service::Unavailable));
            None
        }
    }
}

/// One lane's loop state.
struct Lane<P: Provider> {
    provider: P,
    publish: Publish,
    timing: Timing,
    /// Raised by the change watcher (and after a request): re-read now.
    dirty: Arc<AtomicBool>,
    /// The change watcher: one for the lane's whole life (see the module).
    watch: Option<WatchGuard>,
    /// Whether a watcher was tried since the last outage.
    watch_tried: bool,
    open: bool,
    /// The last confirmed section; `None` while the service is unavailable.
    state: Option<P::State>,
    /// The last state published, to publish only changes.
    published: Option<Service<P::State>>,
    pending: PendingSet,
    retry_at: Instant,
    backoff: Duration,
    next_read: Instant,
    /// Whether anyone still listens.
    alive: bool,
}

impl<P: Provider> Lane<P> {
    fn new(provider: P, publish: Publish, timing: Timing) -> Self {
        let now = Instant::now();
        Self {
            provider,
            publish,
            timing,
            dirty: Arc::new(AtomicBool::new(false)),
            watch: None,
            watch_tried: false,
            open: false,
            state: None,
            published: None,
            pending: PendingSet::new(),
            retry_at: now,
            backoff: timing.backoff_first,
            next_read: now,
            alive: true,
        }
    }

    fn run(mut self, queue: &Receiver<P::Request>, shutdown: &AtomicBool) {
        while self.alive && !shutdown.load(Ordering::Acquire) {
            let now = Instant::now();
            if !self.open {
                if now >= self.retry_at {
                    self.try_open();
                }
            } else if self.dirty.swap(false, Ordering::AcqRel) || now >= self.next_read {
                self.read();
            }
            // The clock after the work above: a slow open or read must not
            // leave a deadline that is already past.
            let now = Instant::now();
            self.expire(now);
            if self.pending.next_deadline().is_some_and(|due| due <= now) {
                self.resolve(now);
            }
            if !self.alive || shutdown.load(Ordering::Acquire) {
                break;
            }
            match queue.recv_timeout(self.wait(Instant::now())) {
                Ok(request) => self.handle(request, Instant::now()),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        self.watch = None;
        self.provider.close();
    }

    /// How long the lane may sleep at `now`: until its next clock (a read
    /// while open, a retry while not, a pending window's end, the provider's
    /// own deadline), at most [`Timing::poll`]; not at all while open with a
    /// re-read asked for.
    fn wait(&self, now: Instant) -> Duration {
        if self.open && self.dirty.load(Ordering::Acquire) {
            return Duration::ZERO;
        }
        let due = if self.open {
            self.next_read
        } else {
            self.retry_at
        };
        let due = [self.pending.next_deadline(), self.provider.deadline()]
            .into_iter()
            .flatten()
            .fold(due, Instant::min);
        due.saturating_duration_since(now).min(self.timing.poll)
    }

    /// Ends what the provider has due at `now`, and asks for the read that
    /// shows it.
    fn expire(&mut self, now: Instant) {
        if self.provider.deadline().is_some_and(|due| due <= now) {
            self.provider.expire(now);
            self.dirty.store(true, Ordering::Release);
        }
    }

    /// Starts the lane's one watcher after a good read, unless one runs or
    /// was already tried since the last outage.
    fn ensure_watch(&mut self) {
        if self.watch.is_some() || self.watch_tried {
            return;
        }
        self.watch_tried = true;
        self.watch = self.provider.watch(Arc::clone(&self.dirty));
        if self.watch.is_some() {
            // A change between that read and the subscription is not lost.
            self.dirty.store(true, Ordering::Release);
        }
    }

    fn say(&mut self, event: ConnectivityEvent) {
        if self.alive && !(self.publish)(event) {
            self.alive = false;
        }
    }

    fn publish_state(&mut self, state: Service<P::State>) {
        if self.published.as_ref() != Some(&state) {
            self.published = Some(state.clone());
            self.say(P::event(state));
        }
    }

    /// Opens the provider and reads it. Every clock it sets counts from when
    /// the call returned, so an open slower than the backoff does not make
    /// the next retry due at once.
    fn try_open(&mut self) {
        let result = self.provider.open();
        match result {
            Ok(()) => {
                self.open = true;
                self.read();
            }
            Err(failure) => self.degrade(Instant::now(), failure),
        }
    }

    /// Reads the provider. The next read is scheduled from when the read
    /// returned: a snapshot slower than [`Timing::pending_reread`] would
    /// otherwise leave the next read already due, and the lane would re-read
    /// back to back with no sleep.
    fn read(&mut self) {
        let result = self.provider.read();
        let now = Instant::now();
        match result {
            Ok(state) => {
                if self.state.is_none() {
                    tracing::info!("{}: ready", P::WHAT);
                }
                self.state = Some(state.clone());
                self.publish_state(Service::Ready(state));
                self.backoff = self.timing.backoff_first;
                self.ensure_watch();
                self.resolve(now);
                let next = if self.pending.is_empty() && !self.provider.following() {
                    self.timing.reread
                } else {
                    self.timing.pending_reread
                };
                self.next_read = now + next;
            }
            Err(failure) => self.degrade(now, failure),
        }
    }

    fn degrade(&mut self, now: Instant, failure: Failure) {
        if self.open {
            self.provider.close();
            self.open = false;
        }
        self.state = None;
        if self.watch.is_none() {
            // A watcher that could not start is tried again once the
            // service is back.
            self.watch_tried = false;
        }
        if self.published != Some(Service::Unavailable) {
            tracing::info!(
                ?failure,
                retry_ms = self.backoff.as_millis(),
                "{}: unavailable",
                P::WHAT
            );
        }
        self.publish_state(Service::Unavailable);
        self.retry_at = now + self.backoff;
        self.backoff = (self.backoff * 2).min(self.timing.backoff_max);
    }

    /// Confirms or times out pending requests against the last state, then
    /// fails those the provider saw fail. A request the provider is still
    /// performing ([`Provider::working`]) does not time out.
    fn resolve(&mut self, now: Instant) {
        // A request the provider still works on has not run out of time: its
        // window starts again, and the provider reports its end.
        if let Some(working) = self.provider.working() {
            if self.pending.is_pending(&working) {
                self.pending.start(working, now);
            }
        }
        let mut resolved = {
            let inventory = P::inventory(self.state.as_ref());
            self.pending.observe(&inventory, now)
        };
        for (expected, failure) in self.provider.take_observed() {
            // A join confirmed when NetworkManager took it has no pending
            // entry left when it fails afterwards: its failure is published
            // all the same, and the loop's state shows it on the row.
            let resolution = self
                .pending
                .fail(&expected, failure)
                .unwrap_or(Resolution::Failed(expected, failure));
            resolved.push(resolution);
        }
        for resolution in resolved {
            self.provider.settled(&resolution);
            self.say(ConnectivityEvent::Resolved(resolution));
        }
    }

    fn handle(&mut self, request: P::Request, now: Instant) {
        let (action, payload) = self.provider.split(request);
        let checked = {
            let inventory = P::inventory(self.state.as_ref());
            validate(&action, &inventory)
        };
        let checked = match checked {
            Ok(checked) => checked,
            Err(refusal) => {
                // What travelled beside a refused action ends here, unread
                // and before anything is published.
                drop(payload);
                tracing::info!(refusal = refusal.key(), "{}: request refused", P::WHAT);
                self.say(ConnectivityEvent::Refused(action, refusal));
                return;
            }
        };
        if let Step::Refresh(_) = checked.step() {
            if self.open {
                self.dirty.store(true, Ordering::Release);
            } else {
                // Asked for by the person: retry now, from the first backoff.
                self.retry_at = now;
                self.backoff = self.timing.backoff_first;
            }
            return;
        }
        let expected = checked.expected();
        if let Some(expected) = &expected {
            self.pending.start(expected.clone(), now);
            self.say(ConnectivityEvent::Pending(expected.clone()));
        }
        let performed = self
            .provider
            .perform(checked.step(), payload, self.state.as_ref());
        if let Err(failure) = performed {
            if let Some(expected) = &expected {
                if let Some(resolution) = self.pending.fail(expected, failure) {
                    self.provider.settled(&resolution);
                    self.say(ConnectivityEvent::Resolved(resolution));
                }
            }
        }
        // The observation after a request is its truth.
        self.dirty.store(true, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bluetooth::tests::{BtCall, BtScript};
    use celestina_shell::connectivity::RowId;
    use cuprita_core::bluetooth::Bluetooth as _;
    use cuprita_core::error::{BluetoothError, NetworkError};
    use network::tests::{NetCall, NetScript};
    use std::sync::Mutex;

    const WAIT: Duration = Duration::from_secs(5);

    fn fast() -> Timing {
        Timing {
            poll: Duration::from_millis(10),
            reread: Duration::from_secs(30),
            pending_reread: Duration::from_millis(50),
            backoff_first: Duration::from_millis(20),
            backoff_max: Duration::from_millis(80),
        }
    }

    fn id(raw: &str) -> RowId {
        RowId::new(raw).expect("id")
    }

    fn address(raw: &str) -> BtAddress {
        BtAddress::parse(raw).expect("address")
    }

    /// Both lanes over recording fakes, their events in a channel.
    struct Rig {
        handle: ConnectivityHandle,
        events: Receiver<ConnectivityEvent>,
        net: network::tests::Script,
        bt: bluetooth::tests::Script,
        /// The Bluetooth service itself, for what happens outside the shell.
        bt_fake: Arc<Mutex<cuprita_core::fake::FakeBluetooth>>,
    }

    impl Rig {
        fn start(net_gone: bool) -> Self {
            let net = Arc::new(Mutex::new(NetScript {
                gone: net_gone,
                ..NetScript::default()
            }));
            let bt = Arc::new(Mutex::new(BtScript::default()));
            let bt_fake = Arc::new(Mutex::new(cuprita_core::fake::FakeBluetooth::scripted()));
            let (network, _) = network::tests::recording(&net);
            let providers = Providers {
                network: Some(network),
                bluetooth: Some(bluetooth::tests::recording_over(&bt, Arc::clone(&bt_fake))),
                power: None,
            };
            let (sender, events) = mpsc::channel();
            let handle = ConnectivityHandle::start_with(
                providers,
                Arc::new(move |event| sender.send(event).is_ok()),
                fast(),
            );
            Self {
                handle,
                events,
                net,
                bt,
                bt_fake,
            }
        }

        /// Waits for the first event `wanted` keeps, discarding the others.
        fn expect(&self, what: &str, wanted: impl Fn(&ConnectivityEvent) -> bool) {
            let deadline = Instant::now() + WAIT;
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                match self.events.recv_timeout(left) {
                    Ok(event) if wanted(&event) => return,
                    Ok(_) => {}
                    Err(_) => panic!("no {what} within {WAIT:?}"),
                }
            }
        }

        /// Waits until both lanes published a first state, in either order.
        fn ready(&self) {
            let deadline = Instant::now() + WAIT;
            let (mut network, mut bluetooth) = (false, false);
            while !(network && bluetooth) {
                let left = deadline.saturating_duration_since(Instant::now());
                match self.events.recv_timeout(left) {
                    Ok(ConnectivityEvent::Network(Service::Ready(_))) => network = true,
                    Ok(ConnectivityEvent::Bluetooth(Service::Ready(_))) => bluetooth = true,
                    Ok(_) => {}
                    Err(_) => panic!("no first states within {WAIT:?}"),
                }
            }
        }

        fn net_calls(&self) -> Vec<NetCall> {
            self.net.lock().expect("script").calls.clone()
        }

        fn bt_calls(&self) -> Vec<BtCall> {
            self.bt.lock().expect("script").calls.clone()
        }
    }

    #[test]
    fn a_saved_join_is_pending_then_confirmed_by_observation_with_no_secret() {
        let rig = Rig::start(false);
        rig.ready();

        rig.handle
            .send(Action::Join(id("home-wifi")))
            .expect("queued");

        let expected = Expected::NetActive {
            id: id("home-wifi"),
            active: true,
        };
        rig.expect("pending", |e| {
            *e == ConnectivityEvent::Pending(expected.clone())
        });
        rig.expect("confirmation", |e| {
            *e == ConnectivityEvent::Resolved(Resolution::Confirmed(expected.clone()))
        });
        assert!(rig.net_calls().contains(&NetCall::Connect {
            id: "home-wifi".to_owned(),
            secret: false,
        }));
        assert!(rig.handle.stop());
    }

    #[test]
    fn refused_requests_never_reach_a_client() {
        let rig = Rig::start(false);
        rig.ready();
        let refusals = [
            (Action::Join(id("nowhere")), Refusal::UnknownId),
            (Action::Join(id("office-vpn")), Refusal::KindNotAllowed),
            (Action::Leave(id("office-vpn")), Refusal::KindNotAllowed),
            (Action::Forget(id("open-cafe")), Refusal::NotKnown),
            (Action::Leave(id("home-wifi")), Refusal::NotActive),
            (
                Action::ConnectDevice(address("AA:BB:CC:00:00:02")),
                Refusal::NotPaired,
            ),
            (
                Action::ConnectDevice(address("AA:BB:CC:00:00:99")),
                Refusal::UnknownId,
            ),
        ];
        let net_before = rig.net_calls().len();
        let bt_before = rig.bt_calls().len();

        for (action, refusal) in refusals {
            rig.handle.send(action.clone()).expect("queued");
            rig.expect("refusal", |e| {
                *e == ConnectivityEvent::Refused(action.clone(), refusal)
            });
        }

        assert!(rig.net_calls()[net_before..]
            .iter()
            .all(|call| *call == NetCall::Snapshot));
        assert!(rig.bt_calls()[bt_before..]
            .iter()
            .all(|call| *call == BtCall::Snapshot));
        assert!(rig.handle.stop());
    }

    #[test]
    fn the_new_actions_have_a_lane() {
        let device = address("AA:BB:CC:00:00:01");
        for action in [
            Action::JoinSecret(id("a")),
            Action::JoinHidden,
            Action::Forget(id("a")),
            Action::SetVpn(id("a"), true),
            Action::SetAirplane(true),
            Action::Scan(Section::Network),
        ] {
            assert_eq!(destination(&action), Destination::Network, "{action:?}");
        }
        for action in [
            Action::Pair(device.clone()),
            Action::CancelPair(device.clone()),
            Action::ForgetDevice(device),
            Action::Scan(Section::Bluetooth),
        ] {
            assert_eq!(destination(&action), Destination::Bluetooth, "{action:?}");
        }
    }

    #[test]
    fn every_action_reaches_only_the_calls_the_contract_allows() {
        let rig = Rig::start(false);
        rig.ready();
        let headphones = address("AA:BB:CC:00:00:01");
        let actions = [
            Action::SetWifiEnabled(false),
            Action::SetWifiEnabled(true),
            Action::Join(id("home-wifi")),
            Action::Leave(id("home-wifi")),
            Action::Join(id("wired")),
            Action::Leave(id("wired")),
            Action::Join(id("office-vpn")),
            Action::Join(id("open-cafe")),
            Action::ConnectDevice(headphones.clone()),
            Action::DisconnectDevice(headphones),
            Action::ConnectDevice(address("AA:BB:CC:00:00:02")),
            Action::SetBluetoothPowered(false),
            Action::SetBluetoothPowered(true),
        ];
        for action in actions {
            // One at a time, so the queue never fills and each is checked
            // against the state the previous one left.
            rig.handle.send(action).expect("queued");
            rig.expect("an outcome", |e| {
                matches!(
                    e,
                    ConnectivityEvent::Resolved(Resolution::Confirmed(_))
                        | ConnectivityEvent::Refused(..)
                )
            });
        }
        rig.handle
            .send(Action::Refresh(Section::Network))
            .expect("queued");
        rig.handle
            .send(Action::Refresh(Section::Bluetooth))
            .expect("queued");

        let net_calls = rig.net_calls();
        assert!(net_calls.contains(&NetCall::SetWifiEnabled(false)));
        for call in net_calls {
            match call {
                NetCall::Snapshot | NetCall::SetWifiEnabled(_) | NetCall::Disconnect(_) => {}
                NetCall::Connect { secret, .. } => assert!(!secret, "a secret was passed"),
                other => panic!("forbidden network call {other:?}"),
            }
        }
        let bt_calls = rig.bt_calls();
        assert!(bt_calls.contains(&BtCall::SetPowered(false)));
        for call in bt_calls {
            match call {
                BtCall::Snapshot
                | BtCall::SetPowered(_)
                | BtCall::Connect(_)
                | BtCall::Disconnect(_) => {}
                other => panic!("forbidden Bluetooth call {other:?}"),
            }
        }
        assert!(rig.handle.stop());
    }

    #[test]
    fn client_errors_fail_the_pending_row_by_kind() {
        let rig = Rig::start(false);
        rig.ready();
        let cases = [
            (NetworkError::Denied, Failure::Denied),
            (NetworkError::Busy, Failure::Busy),
            (NetworkError::NotFound(String::new()), Failure::NotFound),
            (NetworkError::password_required(), Failure::NeedsSecret),
            (NetworkError::service_failed(), Failure::Other),
            (NetworkError::Unavailable, Failure::Unreachable),
        ];
        let expected = Expected::NetActive {
            id: id("home-wifi"),
            active: true,
        };
        for (error, failure) in cases {
            rig.net.lock().expect("script").fail_next.push_back(error);
            rig.handle
                .send(Action::Join(id("home-wifi")))
                .expect("queued");
            rig.expect("the failure", |e| {
                *e == ConnectivityEvent::Resolved(Resolution::Failed(expected.clone(), failure))
            });
        }

        let device = address("AA:BB:CC:00:00:01");
        rig.bt
            .lock()
            .expect("script")
            .fail_next
            .push_back(BluetoothError::Denied);
        rig.handle
            .send(Action::ConnectDevice(device.clone()))
            .expect("queued");
        rig.expect("the Bluetooth failure", |e| {
            *e == ConnectivityEvent::Resolved(Resolution::Failed(
                Expected::BtConnected {
                    address: device.clone(),
                    connected: true,
                },
                Failure::Denied,
            ))
        });
        assert!(rig.handle.stop());
    }

    #[test]
    fn a_vanished_service_degrades_once_and_recovers() {
        let rig = Rig::start(false);
        rig.ready();

        rig.net.lock().expect("script").gone = true;
        rig.handle
            .send(Action::Refresh(Section::Network))
            .expect("queued");
        rig.expect("unavailable", |e| {
            *e == ConnectivityEvent::Network(Service::Unavailable)
        });
        // Several retries fail while it is gone; none publishes again.
        std::thread::sleep(Duration::from_millis(200));
        while let Ok(event) = rig.events.try_recv() {
            assert!(
                !matches!(event, ConnectivityEvent::Network(_)),
                "republished {event:?}"
            );
        }
        // While unavailable, a request is refused for lack of an inventory.
        rig.handle
            .send(Action::SetWifiEnabled(false))
            .expect("queued");
        rig.expect("refusal", |e| {
            *e == ConnectivityEvent::Refused(
                Action::SetWifiEnabled(false),
                Refusal::NoInventory(Section::Network),
            )
        });

        rig.net.lock().expect("script").gone = false;
        rig.expect("recovery", |e| {
            matches!(e, ConnectivityEvent::Network(Service::Ready(_)))
        });
        assert!(rig.handle.stop());
    }

    #[test]
    fn an_absent_service_at_start_is_unavailable_until_it_appears() {
        let rig = Rig::start(true);
        rig.expect("unavailable", |e| {
            *e == ConnectivityEvent::Network(Service::Unavailable)
        });
        rig.net.lock().expect("script").gone = false;
        rig.expect("ready", |e| {
            matches!(e, ConnectivityEvent::Network(Service::Ready(_)))
        });
        assert!(rig.handle.stop());
    }

    fn snapshots(script: &network::tests::Script) -> usize {
        script
            .lock()
            .expect("script")
            .calls
            .iter()
            .filter(|call| **call == NetCall::Snapshot)
            .count()
    }

    #[test]
    fn failed_retries_start_no_watcher_and_a_lane_keeps_one_for_life() {
        let net = Arc::new(Mutex::new(NetScript {
            unreadable: true,
            ..NetScript::default()
        }));
        let (network, watchers) = network::tests::recording(&net);
        let (sender, events) = mpsc::channel();
        let handle = ConnectivityHandle::start_with(
            Providers {
                network: Some(network),
                bluetooth: None,
                power: None,
            },
            Arc::new(move |event| sender.send(event).is_ok()),
            fast(),
        );
        let wait_for = |what: &str, wanted: &dyn Fn(&ConnectivityEvent) -> bool| {
            let deadline = Instant::now() + WAIT;
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                match events.recv_timeout(left) {
                    Ok(event) if wanted(&event) => return,
                    Ok(_) => {}
                    Err(_) => panic!("no {what} within {WAIT:?}"),
                }
            }
        };
        let retries = |at_least: usize| {
            let deadline = Instant::now() + WAIT;
            while snapshots(&net) < at_least {
                assert!(Instant::now() < deadline, "the lane stopped retrying");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let started = || *watchers.lock().expect("counter");

        // The client opens, its reads fail: retry after retry, no watcher.
        wait_for("unavailable", &|e| {
            *e == ConnectivityEvent::Network(Service::Unavailable)
        });
        retries(5);
        assert_eq!(started(), 0, "a watcher per failed retry leaks");

        // The service answers: one watcher.
        net.lock().expect("script").unreadable = false;
        wait_for("ready", &|e| {
            matches!(e, ConnectivityEvent::Network(Service::Ready(_)))
        });
        assert_eq!(started(), 1);

        // An outage and a recovery keep that one.
        net.lock().expect("script").unreadable = true;
        let before = snapshots(&net);
        handle
            .send(Action::Refresh(Section::Network))
            .expect("queued");
        wait_for("unavailable again", &|e| {
            *e == ConnectivityEvent::Network(Service::Unavailable)
        });
        retries(before + 4);
        net.lock().expect("script").unreadable = false;
        wait_for("ready again", &|e| {
            matches!(e, ConnectivityEvent::Network(Service::Ready(_)))
        });
        assert_eq!(started(), 1, "one watcher for the lane's life");
        assert!(handle.stop());
    }

    #[test]
    fn a_join_that_fails_after_connecting_fails_its_row() {
        let rig = Rig::start(false);
        let mut state = state_of(&rig);
        rig.net.lock().expect("script").force_state = Some((
            "home-wifi".to_owned(),
            cuprita_core::model::NetworkState::Connecting,
        ));
        let expected = Expected::NetActive {
            id: id("home-wifi"),
            active: true,
        };
        assert_eq!(
            forward(&mut state, Some(&rig.handle), Action::Join(id("home-wifi"))),
            Forwarded::Sent
        );
        let take = |state: &mut ConnectivityState,
                    what: &str,
                    wanted: &dyn Fn(&ConnectivityEvent) -> bool| {
            let deadline = Instant::now() + WAIT;
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                match rig.events.recv_timeout(left) {
                    Ok(event) => {
                        state.apply(&event);
                        if wanted(&event) {
                            return;
                        }
                    }
                    Err(_) => panic!("no {what} within {WAIT:?}"),
                }
            }
        };
        // NetworkManager takes the activation: the join is confirmed.
        take(&mut state, "the confirmation", &|e| {
            *e == ConnectivityEvent::Resolved(Resolution::Confirmed(expected.clone()))
        });
        assert_eq!(state.net_status(&id("home-wifi")), state::RowStatus::Idle);

        // Then it gives up on it: no secret. The row says so.
        rig.net.lock().expect("script").force_state = Some((
            "home-wifi".to_owned(),
            cuprita_core::model::NetworkState::Failed,
        ));
        take(&mut state, "the failure", &|e| {
            *e == ConnectivityEvent::Resolved(Resolution::Failed(
                expected.clone(),
                Failure::NeedsSecret,
            ))
        });
        assert_eq!(
            state.net_status(&id("home-wifi")),
            state::RowStatus::Failed(Failure::NeedsSecret)
        );
        assert!(rig.handle.stop());
    }

    const PHONE: &str = "AA:BB:CC:00:00:02";

    /// Waits until `met` holds; the lanes work on their own threads.
    fn wait_until(what: &str, met: impl Fn() -> bool) {
        let deadline = Instant::now() + WAIT;
        while !met() {
            assert!(Instant::now() < deadline, "no {what} within {WAIT:?}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn pair_runs_off_the_lane_and_confirms_by_observation() {
        let rig = Rig::start(false);
        rig.ready();
        let phone = address(PHONE);
        let paired = Expected::BtPaired(phone.clone());
        let release = bluetooth::tests::gate_pairing(&rig.bt);

        rig.handle
            .send(Action::Pair(phone.clone()))
            .expect("queued");
        rig.expect("pending", |e| {
            *e == ConnectivityEvent::Pending(paired.clone())
        });
        wait_until("the pairing call", || {
            rig.bt_calls().contains(&BtCall::Pair(PHONE.to_owned()))
        });

        // `pair` blocks, and the lane still answers: a change made outside
        // the shell shows after a refresh, with the device still unpaired.
        rig.bt_fake.lock().expect("fake").state.discovering = true;
        rig.handle
            .send(Action::Refresh(Section::Bluetooth))
            .expect("queued");
        rig.expect("the re-read", |e| {
            assert!(
                !matches!(e, ConnectivityEvent::Resolved(_)),
                "resolved while the pairing blocks: {e:?}"
            );
            matches!(e, ConnectivityEvent::Bluetooth(Service::Ready(section))
                if section.discovering()
                    && section.row(&phone).is_some_and(|row| !row.paired()))
        });

        drop(release);
        rig.expect("confirmation", |e| {
            *e == ConnectivityEvent::Resolved(Resolution::Confirmed(paired.clone()))
        });
        assert!(rig.handle.stop());
    }

    #[test]
    fn a_pairing_that_fails_fails_its_row_by_kind() {
        let rig = Rig::start(false);
        rig.ready();
        let paired = Expected::BtPaired(address(PHONE));
        rig.bt
            .lock()
            .expect("script")
            .fail_next
            .push_back(BluetoothError::Denied);

        rig.handle
            .send(Action::Pair(address(PHONE)))
            .expect("queued");

        rig.expect("the failure", |e| {
            *e == ConnectivityEvent::Resolved(Resolution::Failed(paired.clone(), Failure::Denied))
        });
        assert!(rig.handle.stop());
    }

    #[test]
    fn a_pairing_outlasts_the_pending_window() {
        use celestina_shell::connectivity::PENDING_WINDOW;
        let bt = Arc::new(Mutex::new(BtScript::default()));
        let fake = Arc::new(Mutex::new(cuprita_core::fake::FakeBluetooth::scripted()));
        let (sender, events) = mpsc::channel();
        let mut lane = Lane::new(
            bluetooth::tests::recording_over(&bt, Arc::clone(&fake)),
            Arc::new(move |event| sender.send(event).is_ok()),
            Timing::default(),
        );
        lane.try_open();
        assert!(lane.open);
        let paired = Expected::BtPaired(address(PHONE));
        let release = bluetooth::tests::gate_pairing(&bt);
        let asked = Instant::now();
        lane.handle(
            bluetooth::Request::Action(Action::Pair(address(PHONE))),
            asked,
        );

        // The person takes three windows to answer; the row waits for them.
        for windows in 1..=3 {
            lane.resolve(asked + PENDING_WINDOW * windows);
        }
        assert!(lane.pending.is_pending(&paired));
        let resolved = |events: &Receiver<ConnectivityEvent>| -> Vec<Resolution> {
            events
                .try_iter()
                .filter_map(|event| match event {
                    ConnectivityEvent::Resolved(resolution) => Some(resolution),
                    _ => None,
                })
                .collect()
        };
        assert_eq!(resolved(&events), Vec::new());

        // The pairing ends; the next read confirms it.
        drop(release);
        wait_until("the pairing's end", || {
            let fake = fake.lock().expect("fake");
            fake.state
                .devices
                .iter()
                .any(|d| d.address == PHONE && d.paired)
        });
        lane.read();
        assert_eq!(resolved(&events), vec![Resolution::Confirmed(paired)]);

        // With no pairing running the window ends as for any request.
        let connected = Expected::BtConnected {
            address: address(PHONE),
            connected: true,
        };
        lane.pending.start(connected.clone(), asked);
        lane.resolve(asked + PENDING_WINDOW);
        assert_eq!(
            resolved(&events),
            vec![Resolution::Failed(connected, Failure::Timeout)]
        );
    }

    #[test]
    fn stopping_does_not_wait_for_a_pairing() {
        let rig = Rig::start(false);
        rig.ready();
        let release = bluetooth::tests::gate_pairing(&rig.bt);
        rig.handle
            .send(Action::Pair(address(PHONE)))
            .expect("queued");
        wait_until("the pairing call", || {
            rig.bt_calls().contains(&BtCall::Pair(PHONE.to_owned()))
        });

        let started = Instant::now();
        assert!(rig.handle.stop());
        assert!(started.elapsed() < JOIN_WAIT);
        drop(release);
    }

    #[test]
    fn forget_confirms_when_the_row_is_gone() {
        let rig = Rig::start(false);
        rig.ready();
        let headphones = address("AA:BB:CC:00:00:01");
        let forgotten = Expected::BtForgotten(headphones.clone());

        rig.handle
            .send(Action::ForgetDevice(headphones.clone()))
            .expect("queued");

        rig.expect("pending", |e| {
            *e == ConnectivityEvent::Pending(forgotten.clone())
        });
        rig.expect("confirmation", |e| {
            *e == ConnectivityEvent::Resolved(Resolution::Confirmed(forgotten.clone()))
        });
        assert!(rig
            .bt_calls()
            .contains(&BtCall::Forget("AA:BB:CC:00:00:01".to_owned())));
        // A device that is not paired has nothing to forget.
        rig.handle
            .send(Action::ForgetDevice(address(PHONE)))
            .expect("queued");
        rig.expect("refusal", |e| {
            *e == ConnectivityEvent::Refused(
                Action::ForgetDevice(address(PHONE)),
                Refusal::NotPaired,
            )
        });
        assert!(rig.handle.stop());
    }

    #[test]
    fn starting_the_handle_starts_no_pairing_agent() {
        let rig = Rig::start(false);
        rig.ready();
        // No agent runs until it is asked for: an answer has nowhere to go.
        rig.handle
            .answer_pairing(&address(PHONE), 1, PairingAnswer::Yes);
        assert!(rig.handle.pairing.get().is_none());
        assert!(rig.handle.stop());
    }

    #[test]
    fn a_pairing_question_reaches_the_loop_and_its_answer_the_agent() {
        let rig = Rig::start(false);
        rig.ready();
        let (starter, ends) = pairing::tests::fake_starter();
        rig.handle.start_pairing(starter);
        let agent = ends.recv_timeout(WAIT).expect("the agent starts");
        let phone = address(PHONE);

        agent
            .requests
            .send((
                1,
                cuprita_core::agent::AgentRequest::Confirm {
                    device: PHONE.to_owned(),
                    passkey: 123_456,
                },
            ))
            .expect("the agent listens");
        rig.expect("the question", |e| {
            *e == ConnectivityEvent::Pairing(PairingAsk::Confirm {
                device: phone.clone(),
                passkey: 123_456,
                request: 1,
            })
        });
        rig.handle.answer_pairing(&phone, 1, PairingAnswer::Yes);
        assert_eq!(
            agent.answers.recv_timeout(WAIT).ok(),
            Some((1, cuprita_core::agent::AgentAnswer::Confirmed))
        );

        // A second start is dropped: the one agent stays.
        let (again, never) = pairing::tests::fake_starter();
        rig.handle.start_pairing(again);
        assert!(never.recv_timeout(Duration::from_millis(100)).is_err());

        // Stopping joins the agent's thread, which unregisters the agent.
        let started = Instant::now();
        assert!(rig.handle.stop());
        assert!(started.elapsed() < JOIN_WAIT);
        assert!(agent.dropped.load(Ordering::Acquire));
    }

    #[test]
    fn a_refused_registration_degrades_pairing_only() {
        let rig = Rig::start(false);
        rig.ready();

        rig.handle.start_pairing(pairing::tests::refused_starter());

        rig.expect("the notice", |e| {
            *e == ConnectivityEvent::PairingUnavailable
        });
        // Both lanes go on as before.
        let headphones = address("AA:BB:CC:00:00:01");
        rig.handle
            .send(Action::ConnectDevice(headphones.clone()))
            .expect("queued");
        rig.handle
            .send(Action::SetWifiEnabled(false))
            .expect("queued");
        let (mut connected, mut wifi_off, mut notices) = (false, false, 0);
        let deadline = Instant::now() + WAIT;
        while !(connected && wifi_off) {
            let left = deadline.saturating_duration_since(Instant::now());
            match rig.events.recv_timeout(left).expect("the lanes answer") {
                ConnectivityEvent::Resolved(Resolution::Confirmed(Expected::BtConnected {
                    connected: true,
                    ..
                })) => connected = true,
                ConnectivityEvent::Resolved(Resolution::Confirmed(Expected::WifiEnabled(
                    false,
                ))) => wifi_off = true,
                ConnectivityEvent::PairingUnavailable => notices += 1,
                _ => {}
            }
        }
        // Said once; an answer is dropped.
        assert_eq!(notices, 0);
        rig.handle
            .answer_pairing(&headphones, 1, PairingAnswer::Cancel);
        assert!(rig.handle.stop());
    }

    #[test]
    fn pairing_without_a_bluetooth_lane_is_unavailable_and_registers_nothing() {
        let (sender, events) = mpsc::channel();
        let handle = ConnectivityHandle::start_with(
            Providers::default(),
            Arc::new(move |event| sender.send(event).is_ok()),
            fast(),
        );
        let (starter, ends) = pairing::tests::fake_starter();

        handle.start_pairing(starter);

        assert_eq!(
            events.recv_timeout(WAIT).ok(),
            Some(ConnectivityEvent::PairingUnavailable)
        );
        assert!(ends.try_recv().is_err());
        assert!(handle.stop());
    }

    #[test]
    fn a_lane_wakes_for_its_providers_deadline_and_ends_what_is_due() {
        let bt = Arc::new(Mutex::new(BtScript::default()));
        let mut lane = Lane::new(
            bluetooth::tests::recording(&bt),
            Arc::new(|_| true),
            Timing::default(),
        );
        lane.try_open();
        let stops = |bt: &bluetooth::tests::Script| {
            let script = bt.lock().expect("script");
            script
                .calls
                .iter()
                .filter(|call| **call == BtCall::SetDiscovering(false))
                .count()
        };
        lane.handle(
            bluetooth::Request::Action(Action::Scan(Section::Bluetooth)),
            Instant::now(),
        );
        let due = lane.provider.deadline().expect("the search has a limit");
        lane.dirty.store(false, Ordering::Release);
        lane.next_read = due + Timing::default().reread;

        // It sleeps until the limit, not past it.
        let ms = Duration::from_millis;
        assert_eq!(lane.wait(due - ms(200)), ms(200));
        lane.expire(due - ms(1));
        assert_eq!(stops(&bt), 0);

        // At the limit the search is stopped and the lane reads the result.
        lane.expire(due);
        assert_eq!(stops(&bt), 1);
        assert!(lane.dirty.load(Ordering::Acquire));
        assert_eq!(lane.provider.deadline(), None);
    }

    #[test]
    fn a_lane_sleeps_until_its_next_clock_and_at_most_a_second() {
        let net = Arc::new(Mutex::new(NetScript::default()));
        let (network, _) = network::tests::recording(&net);
        let timing = Timing::default();
        assert_eq!(timing.poll, Duration::from_secs(1));
        let mut lane = Lane::new(network, Arc::new(|_| true), timing);
        let now = Instant::now();
        let ms = Duration::from_millis;

        // Closed: until the retry.
        lane.retry_at = now;
        assert_eq!(lane.wait(now), Duration::ZERO);
        lane.retry_at = now + ms(300);
        assert_eq!(lane.wait(now), ms(300));
        lane.retry_at = now + timing.backoff_max;
        assert_eq!(lane.wait(now), timing.poll);

        // Open at rest: a second, not the next re-read 30 s away.
        lane.open = true;
        lane.next_read = now + timing.reread;
        assert_eq!(lane.wait(now), timing.poll);
        lane.next_read = now + ms(40);
        assert_eq!(lane.wait(now), ms(40));

        // A pending window that ends sooner wakes it then.
        lane.next_read = now + timing.reread;
        let since = now
            .checked_sub(celestina_shell::connectivity::PENDING_WINDOW - ms(200))
            .expect("a clock this old");
        lane.pending.start(Expected::WifiEnabled(false), since);
        assert_eq!(lane.wait(now), ms(200));
    }

    #[test]
    fn a_lane_with_a_reread_asked_for_does_not_sleep() {
        let net = Arc::new(Mutex::new(NetScript::default()));
        let (network, _) = network::tests::recording(&net);
        let mut lane = Lane::new(network, Arc::new(|_| true), Timing::default());
        let now = Instant::now();
        lane.next_read = now + Duration::from_secs(30);
        lane.dirty.store(true, Ordering::Release);
        // Closed, a raised flag waits for the retry, as before.
        lane.retry_at = now + Duration::from_millis(300);
        assert_eq!(lane.wait(now), Duration::from_millis(300));
        lane.open = true;
        assert_eq!(lane.wait(now), Duration::ZERO);
        lane.dirty.store(false, Ordering::Release);
        assert_eq!(lane.wait(now), Timing::default().poll);
    }

    #[test]
    fn a_slow_read_or_open_schedules_from_when_it_returned() {
        // Review C #1: a read slower than the pending re-read used to leave
        // the next read already due, and the lane re-read with no sleep.
        let delay = Duration::from_millis(120);
        let net = Arc::new(Mutex::new(NetScript {
            delay,
            ..NetScript::default()
        }));
        let (network, _) = network::tests::recording(&net);
        let timing = fast();
        assert!(delay > timing.pending_reread && delay > timing.backoff_first);
        let mut lane = Lane::new(network, Arc::new(|_| true), timing);

        // An open that fails slowly: the retry counts from its end.
        net.lock().expect("script").gone = true;
        let before = Instant::now();
        lane.try_open();
        assert!(!lane.open);
        assert!(lane.retry_at >= before + delay + timing.backoff_first);
        assert!(lane.wait(Instant::now()) > Duration::ZERO);

        // A slow read with a request pending: the 50 ms re-read counts from
        // the read's end, so the lane sleeps before the next one.
        net.lock().expect("script").gone = false;
        lane.try_open();
        assert!(lane.open);
        lane.pending
            .start(Expected::WifiEnabled(false), Instant::now());
        lane.dirty.store(false, Ordering::Release);
        let before = Instant::now();
        lane.read();
        assert!(lane.next_read >= before + delay + timing.pending_reread);
        lane.dirty.store(false, Ordering::Release);
        assert!(lane.wait(Instant::now()) > Duration::ZERO);
    }

    #[test]
    fn stopping_stuck_workers_costs_one_shared_bound() {
        let net = Arc::new(Mutex::new(NetScript::default()));
        let bt = Arc::new(Mutex::new(BtScript::default()));
        let (network, _) = network::tests::recording(&net);
        let (entered, inside) = mpsc::channel();
        // Every publish blocks well past the bound: both lanes are stuck.
        let publish: Publish = Arc::new(move |_event| {
            let _ = entered.send(());
            std::thread::sleep(JOIN_WAIT * 3);
            true
        });
        let handle = ConnectivityHandle::start_with(
            Providers {
                network: Some(network),
                bluetooth: Some(bluetooth::tests::recording(&bt)),
                power: None,
            },
            publish,
            fast(),
        );
        for _ in 0..2 {
            inside.recv_timeout(WAIT).expect("both lanes publish");
        }

        let started = Instant::now();
        assert!(!handle.stop(), "stuck workers are reported");
        let took = started.elapsed();
        assert!(
            took < JOIN_WAIT + Duration::from_millis(500),
            "two stuck lanes took {took:?}"
        );
    }

    #[test]
    fn a_full_queue_is_refused_without_waiting() {
        let net = Arc::new(Mutex::new(NetScript::default()));
        let (network, _) = network::tests::recording(&net);
        let (entered, inside) = mpsc::channel();
        let (release, gate) = mpsc::channel::<()>();
        let gate = Mutex::new(Some(gate));
        // The first publish blocks the lane, so nothing drains its queue.
        let publish: Publish = Arc::new(move |_event| {
            let held = gate.lock().expect("gate").take();
            if let Some(gate) = held {
                let _ = entered.send(());
                let _ = gate.recv_timeout(WAIT);
            }
            true
        });
        let handle = ConnectivityHandle::start_with(
            Providers {
                network: Some(network),
                bluetooth: None,
                power: None,
            },
            publish,
            fast(),
        );
        inside.recv_timeout(WAIT).expect("the lane publishes");

        for _ in 0..QUEUE {
            handle
                .send(Action::Refresh(Section::Network))
                .expect("room in the queue");
        }
        let started = Instant::now();
        assert_eq!(
            handle.send(Action::Refresh(Section::Network)),
            Err(RequestError::Full(Destination::Network))
        );
        assert!(started.elapsed() < Duration::from_millis(100));

        release.send(()).expect("release");
        assert!(handle.stop());
    }

    #[test]
    fn a_secret_join_is_pending_then_confirmed_like_any_join() {
        let rig = Rig::start(false);
        rig.ready();
        rig.net.lock().expect("script").expect_password = Some(network::tests::PASSWORD.to_owned());

        rig.handle
            .send_secret(network::tests::secret_row("home-wifi"))
            .expect("queued");

        let expected = Expected::NetActive {
            id: id("home-wifi"),
            active: true,
        };
        rig.expect("pending", |e| {
            *e == ConnectivityEvent::Pending(expected.clone())
        });
        rig.expect("confirmation", |e| {
            *e == ConnectivityEvent::Resolved(Resolution::Confirmed(expected.clone()))
        });
        let commands: Vec<NetCall> = rig
            .net_calls()
            .into_iter()
            .filter(|call| *call != NetCall::Snapshot)
            .collect();
        assert_eq!(commands, [NetCall::Rejoin("home-wifi".to_owned())]);
        assert_eq!(
            rig.net.lock().expect("script").password_matches,
            [true],
            "the exact password, once"
        );
        assert!(rig.handle.stop());
    }

    #[test]
    fn a_permission_alone_joins_nothing() {
        let rig = Rig::start(false);
        rig.ready();
        let before = rig.net_calls().len();
        assert_eq!(
            rig.handle.send(Action::JoinSecret(id("home-wifi"))),
            Err(RequestError::NeedsPayload)
        );
        assert_eq!(
            rig.handle.send(Action::JoinHidden),
            Err(RequestError::NeedsPayload)
        );
        assert_eq!(undelivered(RequestError::NeedsPayload), Failure::Other);
        // Through `forward` the row shows the failure instead of waiting.
        let mut state = state::sample::ready();
        assert_eq!(
            forward(
                &mut state,
                Some(&rig.handle),
                Action::JoinSecret(id("home"))
            ),
            Forwarded::Undelivered(RequestError::NeedsPayload)
        );
        assert_eq!(
            state.net_status(&id("home")),
            state::RowStatus::Failed(Failure::Other)
        );
        assert!(rig.net_calls()[before..]
            .iter()
            .all(|call| *call == NetCall::Snapshot));
        assert!(rig.handle.stop());
    }

    #[test]
    fn a_secret_join_that_is_not_queued_is_dropped_and_says_only_where() {
        // No lane at all.
        let nothing =
            ConnectivityHandle::start_with(Providers::default(), Arc::new(|_| true), fast());
        assert_eq!(
            nothing.send_secret(network::tests::secret_row("home-wifi")),
            Err(RequestError::NotStarted(Destination::Network))
        );
        assert!(nothing.stop());

        // A full queue: the lane is held in its first publish.
        let net = Arc::new(Mutex::new(NetScript::default()));
        let (network, _) = network::tests::recording(&net);
        let (entered, inside) = mpsc::channel();
        let (release, gate) = mpsc::channel::<()>();
        let gate = Mutex::new(Some(gate));
        let publish: Publish = Arc::new(move |_event| {
            let held = gate.lock().expect("gate").take();
            if let Some(gate) = held {
                let _ = entered.send(());
                let _ = gate.recv_timeout(WAIT);
            }
            true
        });
        let handle = ConnectivityHandle::start_with(
            Providers {
                network: Some(network),
                bluetooth: None,
                power: None,
            },
            publish,
            fast(),
        );
        inside.recv_timeout(WAIT).expect("the lane publishes");
        for _ in 0..QUEUE {
            handle
                .send(Action::Refresh(Section::Network))
                .expect("room in the queue");
        }
        assert_eq!(
            handle.send_secret(network::tests::secret_row("home-wifi")),
            Err(RequestError::Full(Destination::Network))
        );
        release.send(()).expect("release");
        assert!(handle.stop());
        let script = net.lock().expect("script");
        assert!(script.password_matches.is_empty());
        assert!(script.calls.iter().all(|call| *call == NetCall::Snapshot));
    }

    #[test]
    fn a_secret_join_the_state_refuses_never_reaches_the_lane() {
        let rig = Rig::start(false);
        let mut state = state_of(&rig);
        let before = rig.net_calls().len();

        // An open row takes no password.
        assert_eq!(
            forward_secret(
                &mut state,
                Some(&rig.handle),
                network::tests::secret_row("open-cafe")
            ),
            Forwarded::Refused(Refusal::KindNotAllowed)
        );
        assert_eq!(
            state.net_status(&id("open-cafe")),
            state::RowStatus::Failed(Failure::Refused(Refusal::KindNotAllowed))
        );
        // No handle: the row fails instead of waiting.
        assert_eq!(
            forward_secret(&mut state, None, network::tests::secret_row("home-wifi")),
            Forwarded::Undelivered(RequestError::NotStarted(Destination::Network))
        );
        assert_eq!(
            state.net_status(&id("home-wifi")),
            state::RowStatus::Failed(Failure::Unreachable)
        );

        // A permitted one is pending at once and reaches the client.
        rig.net.lock().expect("script").expect_password = Some(network::tests::PASSWORD.to_owned());
        assert_eq!(
            forward_secret(
                &mut state,
                Some(&rig.handle),
                network::tests::secret_row("home-wifi")
            ),
            Forwarded::Sent
        );
        assert_eq!(
            state.net_status(&id("home-wifi")),
            state::RowStatus::Pending
        );
        rig.expect("the confirmed join", |e| {
            assert!(!matches!(e, ConnectivityEvent::Refused(..)), "{e:?}");
            matches!(
                e,
                ConnectivityEvent::Resolved(Resolution::Confirmed(Expected::NetActive { .. }))
            )
        });
        let commands: Vec<NetCall> = rig.net_calls()[before..]
            .iter()
            .filter(|call| **call != NetCall::Snapshot)
            .cloned()
            .collect();
        assert_eq!(commands, [NetCall::Rejoin("home-wifi".to_owned())]);
        assert_eq!(rig.net.lock().expect("script").password_matches, [true]);
        assert!(rig.handle.stop());
    }

    /// Feeds the rig's events to `state` until `done` holds.
    fn pump(
        rig: &Rig,
        state: &mut ConnectivityState,
        what: &str,
        done: impl Fn(&ConnectivityState) -> bool,
    ) {
        let deadline = Instant::now() + WAIT;
        while !done(state) {
            let left = deadline.saturating_duration_since(Instant::now());
            match rig.events.recv_timeout(left) {
                Ok(event) => {
                    state.apply(&event);
                }
                Err(_) => panic!("no {what} within {WAIT:?}"),
            }
        }
    }

    /// Airplane mode with both halves done: the flag is on and the adapter
    /// reads off (the flag alone is on from the moment the adapter is on its
    /// way off).
    fn airplane(state: &ConnectivityState) -> bool {
        state.network().ready().is_some_and(|net| net.airplane())
            && !state.bluetooth().ready().is_some_and(|bt| bt.powered())
    }

    #[test]
    fn airplane_mode_turns_both_radios_off_and_puts_them_back() {
        let rig = Rig::start(false);
        let mut state = state_of(&rig);
        assert!(!airplane(&state));

        assert_eq!(
            forward(&mut state, Some(&rig.handle), Action::SetAirplane(true)),
            Forwarded::Sent
        );
        assert_eq!(state.airplane_status(), state::RowStatus::Pending);
        pump(&rig, &mut state, "airplane on", |state| {
            airplane(state) && state.airplane_status() == state::RowStatus::Idle
        });
        assert!(rig.net_calls().contains(&NetCall::SetWifiEnabled(false)));
        assert!(rig.bt_calls().contains(&BtCall::SetPowered(false)));
        assert!(!rig.net_calls().contains(&NetCall::SetAirplane(true)));

        assert_eq!(
            forward(&mut state, Some(&rig.handle), Action::SetAirplane(false)),
            Forwarded::Sent
        );
        pump(&rig, &mut state, "airplane off", |state| {
            !airplane(state)
                && state
                    .network()
                    .ready()
                    .is_some_and(|net| net.wifi_enabled())
                && state.bluetooth().ready().is_some_and(|bt| bt.powered())
        });
        assert!(rig.net_calls().contains(&NetCall::SetWifiEnabled(true)));
        assert!(rig.bt_calls().contains(&BtCall::SetPowered(true)));
        assert!(rig.handle.stop());
    }

    /// Every `Powered` the Bluetooth client was asked for, in order.
    fn powered_asked(rig: &Rig) -> Vec<bool> {
        rig.bt_calls()
            .into_iter()
            .filter_map(|call| match call {
                BtCall::SetPowered(on) => Some(on),
                _ => None,
            })
            .collect()
    }

    /// Runs one more request through the Bluetooth lane to its end (the lane
    /// refuses a device it does not know), so that whatever was queued on
    /// that lane before it has been performed.
    fn settle_bluetooth(rig: &Rig, state: &mut ConnectivityState) {
        let nobody = Action::ConnectDevice(address("AA:BB:CC:00:00:99"));
        rig.handle.send(nobody.clone()).expect("queued");
        let deadline = Instant::now() + WAIT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let event = rig
                .events
                .recv_timeout(left)
                .expect("the Bluetooth lane's turn");
            state.apply(&event);
            if matches!(&event, ConnectivityEvent::Refused(action, _) if *action == nobody) {
                return;
            }
        }
    }

    fn ask(rig: &Rig, state: &mut ConnectivityState, action: Action) {
        assert_eq!(forward(state, Some(&rig.handle), action), Forwarded::Sent);
    }

    fn wifi(state: &ConnectivityState) -> bool {
        state
            .network()
            .ready()
            .is_some_and(|net| net.wifi_enabled())
    }

    fn adapter(state: &ConnectivityState) -> bool {
        state.bluetooth().ready().is_some_and(|bt| bt.powered())
    }

    #[test]
    fn a_wifi_half_that_is_denied_leaves_bluetooth_alone() {
        let rig = Rig::start(false);
        let mut state = state_of(&rig);
        rig.net
            .lock()
            .expect("script")
            .fail_next
            .push_back(NetworkError::Denied);

        ask(&rig, &mut state, Action::SetAirplane(true));
        pump(&rig, &mut state, "the failure", |state| {
            state.airplane_status() == state::RowStatus::Failed(Failure::Denied)
        });
        settle_bluetooth(&rig, &mut state);

        assert_eq!(powered_asked(&rig), [] as [bool; 0]);
        assert!(adapter(&state) && wifi(&state) && !airplane(&state));
        assert_eq!(state.powered_status(), state::RowStatus::Idle);
        assert!(rig.handle.stop());
    }

    #[test]
    fn airplane_mode_with_no_network_service_leaves_bluetooth_alone() {
        let rig = Rig::start(true);
        let mut state = ConnectivityState::default();
        pump(&rig, &mut state, "the adapter", adapter);
        assert_eq!(state.network(), Service::Unavailable);

        ask(&rig, &mut state, Action::SetAirplane(true));
        pump(&rig, &mut state, "the failure", |state| {
            matches!(state.airplane_status(), state::RowStatus::Failed(_))
        });
        settle_bluetooth(&rig, &mut state);

        assert_eq!(powered_asked(&rig), [] as [bool; 0]);
        assert!(adapter(&state));
        assert!(rig.handle.stop());
    }

    #[test]
    fn a_mode_that_wifi_ended_forgets_what_bluetooth_was() {
        let rig = Rig::start(false);
        let mut state = state_of(&rig);
        // The mode over an adapter that is on: it is turned off.
        ask(&rig, &mut state, Action::SetAirplane(true));
        pump(&rig, &mut state, "airplane on", airplane);
        assert_eq!(powered_asked(&rig), [false]);

        // Wi-Fi is turned on by its own switch: the mode is over, and the
        // adapter stays as the mode left it.
        ask(&rig, &mut state, Action::SetWifiEnabled(true));
        pump(&rig, &mut state, "wifi on", |state| {
            wifi(state) && !airplane(state)
        });
        settle_bluetooth(&rig, &mut state);
        assert!(!adapter(&state));

        // The mode again, over an adapter that is off, and off again: the
        // adapter was off, so it stays off.
        ask(&rig, &mut state, Action::SetAirplane(true));
        pump(&rig, &mut state, "airplane on", airplane);
        ask(&rig, &mut state, Action::SetAirplane(false));
        pump(&rig, &mut state, "airplane off", |state| {
            wifi(state) && !airplane(state)
        });
        settle_bluetooth(&rig, &mut state);

        assert_eq!(powered_asked(&rig), [false], "nothing turned it on");
        assert!(!adapter(&state));
        assert!(rig.handle.stop());
    }

    #[test]
    fn an_adapter_switched_by_hand_during_the_mode_is_the_persons() {
        let rig = Rig::start(false);
        let mut state = state_of(&rig);
        ask(&rig, &mut state, Action::SetAirplane(true));
        pump(&rig, &mut state, "airplane on", airplane);

        // On by hand: the flag does not lie, and the mode's memory of the
        // adapter is over.
        ask(&rig, &mut state, Action::SetBluetoothPowered(true));
        pump(&rig, &mut state, "the adapter", adapter);
        assert!(!airplane(&state));
        // Off by hand, then the mode is turned off: Wi-Fi comes back, the
        // adapter is not this mode's to turn on.
        ask(&rig, &mut state, Action::SetBluetoothPowered(false));
        pump(&rig, &mut state, "the adapter off", |state| {
            !adapter(state) && state.powered_status() == state::RowStatus::Idle
        });
        assert!(airplane(&state), "both radios are off and the shell set it");
        ask(&rig, &mut state, Action::SetAirplane(false));
        pump(&rig, &mut state, "airplane off", |state| {
            wifi(state) && !airplane(state)
        });
        settle_bluetooth(&rig, &mut state);

        assert_eq!(powered_asked(&rig), [false, true, false]);
        assert!(!adapter(&state));
        assert!(rig.handle.stop());
    }

    #[test]
    fn airplane_asked_again_takes_off_an_adapter_turned_on_by_hand() {
        let rig = Rig::start(false);
        let mut state = state_of(&rig);
        ask(&rig, &mut state, Action::SetAirplane(true));
        pump(&rig, &mut state, "airplane on", airplane);
        ask(&rig, &mut state, Action::SetBluetoothPowered(true));
        pump(&rig, &mut state, "the adapter", adapter);
        assert!(!airplane(&state), "the switch reads off");

        // The switch is pressed: the lane's half already holds, and the
        // adapter's half is asked for again.
        ask(&rig, &mut state, Action::SetAirplane(true));
        pump(&rig, &mut state, "airplane on again", airplane);
        assert_eq!(powered_asked(&rig), [false, true, false]);

        // And the mode puts back what it turned off.
        ask(&rig, &mut state, Action::SetAirplane(false));
        pump(&rig, &mut state, "airplane off", |state| {
            wifi(state) && !airplane(state) && adapter(state)
        });
        assert_eq!(powered_asked(&rig), [false, true, false, true]);
        assert!(rig.handle.stop());
    }

    #[test]
    fn an_adapter_that_was_off_stays_off_after_the_mode() {
        let rig = Rig::start(false);
        let mut state = state_of(&rig);
        ask(&rig, &mut state, Action::SetBluetoothPowered(false));
        pump(&rig, &mut state, "the adapter off", |state| {
            !adapter(state) && state.powered_status() == state::RowStatus::Idle
        });

        ask(&rig, &mut state, Action::SetAirplane(true));
        pump(&rig, &mut state, "airplane on", airplane);
        ask(&rig, &mut state, Action::SetAirplane(false));
        pump(&rig, &mut state, "airplane off", |state| {
            wifi(state) && !airplane(state)
        });
        settle_bluetooth(&rig, &mut state);

        assert_eq!(powered_asked(&rig), [false]);
        assert!(!adapter(&state));
        assert!(rig.handle.stop());
    }

    #[test]
    fn airplane_remembers_the_adapter_as_it_is_now_not_as_last_read() {
        let rig = Rig::start(false);
        let mut state = state_of(&rig);
        // The adapter is turned off outside the shell, and no read has seen
        // it yet (the fake raises no change signal).
        rig.bt_fake
            .lock()
            .expect("fake")
            .set_powered(false)
            .expect("off");

        ask(&rig, &mut state, Action::SetAirplane(true));
        pump(&rig, &mut state, "airplane on", airplane);
        ask(&rig, &mut state, Action::SetAirplane(false));
        pump(&rig, &mut state, "airplane off", |state| {
            wifi(state) && !airplane(state)
        });
        settle_bluetooth(&rig, &mut state);

        assert_eq!(powered_asked(&rig), [] as [bool; 0]);
        assert!(!adapter(&state));
        assert!(rig.handle.stop());
    }

    #[test]
    fn airplane_mode_with_no_adapter_is_the_wifi_half_alone() {
        let rig = Rig::start(false);
        let mut state = state_of(&rig);
        // The adapter is gone before the mode is asked for.
        rig.bt.lock().expect("script").gone = true;
        rig.handle
            .send(Action::Refresh(Section::Bluetooth))
            .expect("queued");
        pump(&rig, &mut state, "no adapter", |state| {
            state.bluetooth() == Service::Unavailable
        });
        let bt_before = rig.bt_calls();

        assert_eq!(
            forward(&mut state, Some(&rig.handle), Action::SetAirplane(true)),
            Forwarded::Sent
        );
        pump(&rig, &mut state, "airplane on", airplane);
        assert_eq!(state.powered_status(), state::RowStatus::Idle);
        assert_eq!(
            forward(&mut state, Some(&rig.handle), Action::SetAirplane(false)),
            Forwarded::Sent
        );
        pump(&rig, &mut state, "airplane off", |state| !airplane(state));

        assert!(rig.bt_calls()[bt_before.len()..]
            .iter()
            .all(|call| *call == BtCall::Snapshot));
        assert_eq!(state.powered_status(), state::RowStatus::Idle);
        assert!(rig.handle.stop());
    }

    #[test]
    fn actions_without_a_running_worker_are_refused() {
        let handle =
            ConnectivityHandle::start_with(Providers::default(), Arc::new(|_| true), fast());
        assert_eq!(
            handle.send(Action::OpenEditor(Editor::Network)),
            Err(RequestError::NotForWorkers)
        );
        assert_eq!(
            handle.send(Action::CycleProfile),
            Err(RequestError::NotStarted(Destination::Power))
        );
        assert_eq!(
            handle.send(Action::Refresh(Section::Battery)),
            Err(RequestError::NotStarted(Destination::Power))
        );
        assert_eq!(
            handle.send(Action::SetWifiEnabled(true)),
            Err(RequestError::NotStarted(Destination::Network))
        );
        assert!(handle.stop());
    }

    #[test]
    fn stopping_joins_every_lane_within_its_bound() {
        let rig = Rig::start(false);
        rig.ready();
        let started = Instant::now();
        assert!(rig.handle.stop());
        assert!(started.elapsed() < JOIN_WAIT);
    }

    #[test]
    fn a_lane_stops_when_nobody_listens() {
        let net = Arc::new(Mutex::new(NetScript::default()));
        let (network, _) = network::tests::recording(&net);
        let handle = ConnectivityHandle::start_with(
            Providers {
                network: Some(network),
                bluetooth: None,
                power: None,
            },
            Arc::new(|_| false),
            fast(),
        );
        let deadline = Instant::now() + WAIT;
        while handle.send(Action::Refresh(Section::Network))
            != Err(RequestError::Stopped(Destination::Network))
        {
            assert!(Instant::now() < deadline, "the lane kept running");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(handle.stop());
    }

    /// A state fed with the rig's first network and Bluetooth news, as the
    /// loop's would be.
    fn state_of(rig: &Rig) -> ConnectivityState {
        let mut state = ConnectivityState::default();
        let deadline = Instant::now() + WAIT;
        while state.network().ready().is_none() || state.bluetooth().ready().is_none() {
            let left = deadline.saturating_duration_since(Instant::now());
            let event = rig.events.recv_timeout(left).expect("first states");
            state.apply(&event);
        }
        state
    }

    #[test]
    fn a_request_the_state_refuses_never_reaches_a_worker() {
        let rig = Rig::start(false);
        let mut state = state_of(&rig);
        let (net_before, bt_before) = (rig.net_calls().len(), rig.bt_calls().len());
        let refused = [
            (Action::Join(id("nowhere")), Refusal::UnknownId),
            (Action::Join(id("office-vpn")), Refusal::KindNotAllowed),
            (Action::Forget(id("open-cafe")), Refusal::NotKnown),
            (Action::Leave(id("home-wifi")), Refusal::NotActive),
            (
                Action::ConnectDevice(address("AA:BB:CC:00:00:02")),
                Refusal::NotPaired,
            ),
            (
                Action::DisconnectDevice(address("AA:BB:CC:00:00:99")),
                Refusal::UnknownId,
            ),
            // Nothing is known of the power services yet.
            (
                Action::CycleProfile,
                Refusal::NoInventory(Section::Profiles),
            ),
        ];
        for (action, refusal) in refused {
            assert_eq!(
                forward(&mut state, Some(&rig.handle), action.clone()),
                Forwarded::Refused(refusal),
                "{action:?}"
            );
        }
        // An empty state refuses before any inventory exists.
        assert_eq!(
            forward(
                &mut ConnectivityState::default(),
                Some(&rig.handle),
                Action::SetWifiEnabled(false)
            ),
            Forwarded::Refused(Refusal::NoInventory(Section::Network))
        );
        // A request that is accepted goes through, after all of them.
        assert_eq!(
            forward(&mut state, Some(&rig.handle), Action::Join(id("home-wifi"))),
            Forwarded::Sent
        );
        assert_eq!(
            state.net_status(&id("home-wifi")),
            state::RowStatus::Pending
        );
        // The lanes saw none of the refused ones: no refusal of theirs up to
        // the accepted row's confirmation, and their clients only read, then
        // joined that one row.
        rig.expect("the confirmed join", |e| {
            assert!(!matches!(e, ConnectivityEvent::Refused(..)), "{e:?}");
            matches!(
                e,
                ConnectivityEvent::Resolved(Resolution::Confirmed(Expected::NetActive { .. }))
            )
        });
        let net: Vec<NetCall> = rig.net_calls()[net_before..]
            .iter()
            .filter(|call| **call != NetCall::Snapshot)
            .cloned()
            .collect();
        assert_eq!(
            net,
            [NetCall::Connect {
                id: "home-wifi".to_owned(),
                secret: false,
            }]
        );
        assert!(rig.bt_calls()[bt_before..]
            .iter()
            .all(|call| *call == BtCall::Snapshot));
        assert!(rig.handle.stop());
    }

    #[test]
    fn an_editor_is_the_callers_and_an_untaken_request_fails_its_row() {
        let mut state = state::sample::ready();
        let nothing =
            ConnectivityHandle::start_with(Providers::default(), Arc::new(|_| true), fast());
        assert_eq!(
            forward(
                &mut state,
                Some(&nothing),
                Action::OpenEditor(Editor::Network)
            ),
            Forwarded::Editor(Editor::Network)
        );
        assert_eq!(
            forward(&mut state, Some(&nothing), Action::SetWifiEnabled(false)),
            Forwarded::Undelivered(RequestError::NotStarted(Destination::Network))
        );
        assert_eq!(
            state.wifi_status(),
            state::RowStatus::Failed(Failure::Unreachable)
        );
        // No handle at all (the loop has not started it): the same.
        assert_eq!(
            forward(&mut state, None, Action::CycleProfile),
            Forwarded::Undelivered(RequestError::NotStarted(Destination::Power))
        );
        assert_eq!(
            undelivered(RequestError::Full(Destination::Power)),
            Failure::Busy
        );
        assert_eq!(
            undelivered(RequestError::Refused(Destination::Power)),
            Failure::Busy
        );
        assert!(nothing.stop());
    }

    fn fake_bus(name: &str) -> Option<celestina_fake_system::FakeSystem> {
        match celestina_fake_system::FakeSystem::start(name, celestina_fake_system::Services::all())
        {
            Ok(system) => Some(system),
            Err(celestina_fake_system::FakeError::DaemonMissing) => {
                eprintln!("dbus-daemon is not installed: the test is skipped");
                None
            }
            Err(error) => panic!("{error}"),
        }
    }

    fn fast_power(system: &celestina_fake_system::FakeSystem) -> PowerSetup {
        PowerSetup {
            bus: power::Bus::Address(system.address().to_owned()),
            timing: power::Timing {
                poll: Duration::from_millis(40),
                retry_start: Duration::from_millis(40),
                retry_max: Duration::from_millis(160),
            },
        }
    }

    #[test]
    fn power_requests_reach_the_power_worker_and_its_news_comes_wrapped() {
        let Some(system) = fake_bus("conn-power") else {
            return;
        };
        let (sender, events) = mpsc::channel();
        let handle = ConnectivityHandle::start_with(
            Providers {
                power: Some(fast_power(&system)),
                ..Providers::default()
            },
            Arc::new(move |event| sender.send(event).is_ok()),
            fast(),
        );
        let wait_for = |what: &str, wanted: &dyn Fn(&ConnectivityEvent) -> bool| {
            let deadline = Instant::now() + WAIT;
            loop {
                let left = deadline.saturating_duration_since(Instant::now());
                match events.recv_timeout(left) {
                    Ok(event) if wanted(&event) => return event,
                    Ok(_) => {}
                    Err(_) => panic!("no {what} within {WAIT:?}"),
                }
            }
        };
        wait_for("profiles", &|e| {
            matches!(
                e,
                ConnectivityEvent::Power(PowerEvent::Profiles(Service::Ready(_)))
            )
        });
        let performance =
            celestina_shell::connectivity::ProfileName::new("performance").expect("profile");
        handle
            .send(Action::SetProfile(performance.clone()))
            .expect("queued");
        wait_for("the confirmation", &|e| {
            *e == ConnectivityEvent::Power(PowerEvent::Resolved(Resolution::Confirmed(
                Expected::Profile(performance.clone()),
            )))
        });
        assert_eq!(system.calls().all(), ["ppd:Set ActiveProfile=performance"]);
        let started = Instant::now();
        assert!(handle.stop());
        assert!(started.elapsed() < JOIN_WAIT);
    }

    #[test]
    fn stopping_joins_all_three_workers_within_the_bound() {
        let Some(system) = fake_bus("conn-stop") else {
            return;
        };
        let net = Arc::new(Mutex::new(NetScript::default()));
        let bt = Arc::new(Mutex::new(BtScript::default()));
        let (network, _) = network::tests::recording(&net);
        let (sender, events) = mpsc::channel();
        let handle = ConnectivityHandle::start_with(
            Providers {
                network: Some(network),
                bluetooth: Some(bluetooth::tests::recording(&bt)),
                power: Some(fast_power(&system)),
            },
            Arc::new(move |event| sender.send(event).is_ok()),
            fast(),
        );
        let (mut seen_net, mut seen_bt, mut seen_power) = (false, false, false);
        let deadline = Instant::now() + WAIT;
        while !(seen_net && seen_bt && seen_power) {
            let left = deadline.saturating_duration_since(Instant::now());
            match events.recv_timeout(left).expect("every worker publishes") {
                ConnectivityEvent::Network(_) => seen_net = true,
                ConnectivityEvent::Bluetooth(_) => seen_bt = true,
                ConnectivityEvent::Power(_) => seen_power = true,
                _ => {}
            }
        }
        assert_eq!(
            format!("{handle:?}"),
            "ConnectivityHandle { network: true, bluetooth: true, power: true, pairing: false, obex: false, .. }"
        );
        let started = Instant::now();
        assert!(handle.stop(), "every worker stopped in time");
        assert!(started.elapsed() < JOIN_WAIT);
        // Every worker is gone and has let go of its publisher: once what
        // they sent is read, the channel is closed.
        let _ = events.try_iter().count();
        assert_eq!(events.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    }

    #[test]
    fn every_action_has_one_destination() {
        assert_eq!(
            destination(&Action::Refresh(Section::Battery)),
            Destination::Power
        );
        assert_eq!(
            destination(&Action::Refresh(Section::Profiles)),
            Destination::Power
        );
        assert_eq!(
            destination(&Action::OpenEditor(Editor::Network)),
            Destination::Editor
        );
        assert_eq!(
            destination(&Action::DisconnectDevice(address("AA:BB:CC:00:00:01"))),
            Destination::Bluetooth
        );
        assert_eq!(destination(&Action::Leave(id("x"))), Destination::Network);
    }

    #[test]
    fn the_journal_names_the_first_answer_of_each_power_service_only() {
        let mut announced = [false; 2];
        let battery = PowerEvent::Battery(Service::Unavailable);
        let profiles = PowerEvent::Profiles(Service::Unavailable);
        assert_eq!(
            first_power_answer(&battery, &mut announced),
            Some(("battery", "unavailable"))
        );
        assert_eq!(first_power_answer(&battery, &mut announced), None);
        assert_eq!(
            first_power_answer(&profiles, &mut announced),
            Some(("profiles", "unavailable"))
        );
        assert_eq!(first_power_answer(&profiles, &mut announced), None);
    }
}
