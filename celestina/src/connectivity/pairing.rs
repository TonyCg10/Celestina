//! The pairing agent's side of the shell: BlueZ's questions become pairing
//! steps, and the person's answers go back (ADR 0029, decision 10).
//!
//! BlueZ asks an agent what a pairing needs: a passkey to compare, a passkey
//! to type on the device, a PIN. Cuprita's client serves the `Agent1` object
//! (`cuprita_core::bluez::serve_agent`) and hands each question over as an
//! `AgentRequest`. [`Pairing`] runs one thread (`celestina-bt-agent`) that
//! starts that agent through an [`AgentStarter`], turns each request into a
//! [`PairingAsk`] published as [`ConnectivityEvent::Pairing`], and sends the
//! Island's [`PairingAnswer`] back as the agent's answer. One request waits
//! at a time, as the agent itself enforces.
//!
//! - **Starting is explicit.** [`ConnectivityHandle::start_pairing`] starts
//!   it; the handle's own start never does. Registering takes BlueZ's
//!   default agent for the whole session, so the caller decides when.
//! - **A refused registration degrades pairing only.** When the starter
//!   fails (another agent holds the default), the kind is journalled once,
//!   [`ConnectivityEvent::PairingUnavailable`] is published once and the
//!   thread ends. The lanes are not touched.
//! - **Which device asks.** The agent gives the device's address. [`Devices`]
//!   keeps the ones the last Bluetooth section lists. A request of a device
//!   not listed waits [`Patience::hold`] for the section to list it (a
//!   device that starts a pairing itself is listed a moment after it asks),
//!   then is answered `Cancelled`; it is published nowhere.
//! - **Answers.** [`Pairing::answer`] answers the request that waits, by its
//!   kind: yes or no to a passkey comparison, to an authorization or to a
//!   service, a PIN to a PIN request. Any
//!   other pair, and a PIN outside 1..=16 ASCII letters and digits, answers
//!   `Cancelled`, so an unexpected answer never pairs a device. An answer
//!   names the device and the request whose step it answers: with nothing
//!   waiting, or with another request waiting, it is dropped and that one
//!   goes on waiting. So the answer to a step BlueZ withdrew never answers
//!   the request that came after it, even of the same device. A passkey to type on the device waits for
//!   no answer: its step is left through `Action::CancelPair`.
//! - **Withdrawal.** When BlueZ withdraws its request (`AgentRequest::Cancel`)
//!   the waiting request is forgotten with no answer sent and
//!   [`PairingAsk::Withdrawn`] closes the step, if one is on show.
//!
//! The journal carries fixed tokens only: no device name, address or bus
//! text. A PIN is in no `Debug` output ([`PairingAnswer`] hides it).
//!
//! [`ConnectivityHandle::start_pairing`]: super::ConnectivityHandle::start_pairing

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use celestina_shell::bluetooth_files::{FileKind, ServiceName};
use celestina_shell::connectivity::BtAddress;
use cuprita_core::agent::{AgentAnswer, AgentRequest};
use cuprita_core::error::BluetoothError;

use super::bluetooth::error_kind;
use super::{ConnectivityEvent, Publish};
use crate::providers::worker::Worker;

/// The name of the agent's thread.
const WHAT: &str = "celestina-bt-agent";
/// The longest PIN BlueZ takes, in bytes.
const MAX_PIN_BYTES: usize = 16;

/// Which agent waits on an ask: BlueZ's and obexd's each wait on one at a
/// time, and neither's answer or withdrawal touches the other's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskAgent {
    /// BlueZ's agent.
    Pairing,
    /// obexd's agent.
    Files,
}

/// What a pairing asks the person, for the Bluetooth sheet to show as a
/// step.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PairingAsk {
    /// Both sides show `passkey`; the person says whether they match.
    Confirm {
        /// The device that asks.
        device: BtAddress,
        /// The six-digit passkey, as a number.
        passkey: u32,
        /// Which request this is; its answer names it, so it applies to no
        /// other.
        request: u64,
    },
    /// The person types `passkey` on the device. No answer is waited for.
    Passkey {
        /// The device that asks.
        device: BtAddress,
        /// The six-digit passkey, as a number.
        passkey: u32,
    },
    /// The device asks for a PIN the person types in the shell.
    Pin { device: BtAddress, request: u64 },
    /// An unpaired device asks to pair with no code; answered yes or no.
    Authorize { device: BtAddress, request: u64 },
    /// An unpaired device asks to use a service; answered yes or no.
    Service {
        /// The device that asks.
        device: BtAddress,
        /// What the service is, by its profile.
        service: ServiceName,
        /// The service's UUID, bounded to 36 ASCII characters.
        uuid: String,
        /// Which request this is.
        request: u64,
    },
    /// A device sends a file ([`super::obex`]); answered with
    /// [`ConnectivityHandle::answer_push`](super::ConnectivityHandle::answer_push),
    /// not with [`PairingAnswer`].
    Push(PushAsk),
    /// The agent's service withdrew what it asked: its step closes,
    /// unanswered.
    Withdrawn(AskAgent),
}

/// An incoming file the person is asked to accept. Every text is cleaned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PushAsk {
    /// Which push this is; its answer names it, so it applies to no other.
    pub push: u64,
    /// The sender, listed or not; an address of zeros when obexd gave none (the key of this
    /// ask's answer only; it names no device).
    pub device: BtAddress,
    /// The sender's alias as BlueZ gave it, cleaned; empty when it cleans to
    /// nothing.
    pub alias: String,
    /// The name the file is written under
    /// ([`celestina_shell::bluetooth_files::sanitise_name`]), whole: what the
    /// person says yes to is what lands on the disk.
    pub name: String,
    /// The announced size in bytes.
    pub size: Option<u64>,
    pub kind: FileKind,
}

impl PairingAsk {
    /// The device that asks; `None` for a withdrawal.
    #[must_use]
    pub fn device(&self) -> Option<&BtAddress> {
        match self {
            Self::Confirm { device, .. }
            | Self::Passkey { device, .. }
            | Self::Service { device, .. }
            | Self::Pin { device, .. }
            | Self::Authorize { device, .. } => Some(device),
            Self::Push(push) => Some(&push.device),
            Self::Withdrawn(_) => None,
        }
    }

    /// The number of the BlueZ request that waits on it; `None` for one that
    /// waits for no [`PairingAnswer`].
    #[must_use]
    pub fn request(&self) -> Option<u64> {
        match self {
            Self::Confirm { request, .. }
            | Self::Service { request, .. }
            | Self::Pin { request, .. }
            | Self::Authorize { request, .. } => Some(*request),
            Self::Passkey { .. } | Self::Push(_) | Self::Withdrawn(_) => None,
        }
    }

    /// The agent that waits on it, or withdrew it.
    #[must_use]
    pub fn agent(&self) -> AskAgent {
        match self {
            Self::Push(_) => AskAgent::Files,
            Self::Withdrawn(agent) => *agent,
            _ => AskAgent::Pairing,
        }
    }
}

/// The person's answer to the pairing request that waits.
#[derive(PartialEq, Eq)]
pub enum PairingAnswer {
    /// The passkeys match.
    Yes,
    /// The passkeys do not match.
    No,
    /// The PIN typed: 1..=16 bytes of ASCII letters and digits.
    Pin(String),
    /// The step was left.
    Cancel,
}

impl std::fmt::Debug for PairingAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Yes => "Yes",
            Self::No => "No",
            // A PIN is a code: it is never printed.
            Self::Pin(_) => "Pin(..)",
            Self::Cancel => "Cancel",
        })
    }
}

/// Starts the agent: it sends each of BlueZ's requests through the sender
/// and reads the answers from the receiver. What it returns keeps the agent
/// registered; dropping it unregisters. Blocking, so it is called on the
/// agent's thread.
pub type AgentStarter = Box<
    dyn FnMut(
            Sender<(u64, AgentRequest)>,
            Receiver<(u64, AgentAnswer)>,
        ) -> Result<Box<dyn Send>, BluetoothError>
        + Send,
>;

/// The starter over the system bus: Cuprita's `serve_agent`, which exports
/// the agent and asks to be BlueZ's default one.
#[must_use]
pub fn system_starter() -> AgentStarter {
    Box::new(|requests, answers| {
        cuprita_core::bluez::serve_agent(requests, answers)
            .map(|agent| Box::new(agent) as Box<dyn Send>)
    })
}

/// How long the agent's thread waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Patience {
    /// The longest a request for a device no row names yet waits for the
    /// Bluetooth section to list it.
    pub hold: Duration,
    /// How often such a request looks at the section again.
    pub step: Duration,
    /// The longest the thread sleeps before looking at its shutdown flag.
    pub idle: Duration,
}

impl Default for Patience {
    fn default() -> Self {
        Self {
            hold: Duration::from_secs(3),
            step: Duration::from_millis(50),
            idle: Duration::from_secs(1),
        }
    }
}

/// The devices of the last Bluetooth section. Fed by what the Bluetooth lane
/// publishes ([`Devices::relay`]).
#[derive(Clone, Debug, Default)]
pub struct Devices(Arc<Mutex<Vec<BtAddress>>>);

impl Devices {
    fn lock(&self) -> MutexGuard<'_, Vec<BtAddress>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The Bluetooth lane's publisher: `publish`, then noting what the
    /// event says of the devices.
    #[must_use]
    pub fn relay(&self, publish: Publish) -> Publish {
        let devices = self.clone();
        Arc::new(move |event| {
            // The app first: the agent names a device only once it is noted,
            // so its question never reaches the app before the section that
            // lists the device.
            let noted = event.clone();
            let published = publish(event);
            devices.note(&noted);
            published
        })
    }

    /// Takes one event of the Bluetooth lane.
    pub fn note(&self, event: &ConnectivityEvent) {
        if let ConnectivityEvent::Bluetooth(section) = event {
            *self.lock() = section
                .ready()
                .map(|section| {
                    let rows = section.rows().iter();
                    rows.map(|row| row.address().clone()).collect()
                })
                .unwrap_or_default();
        }
    }

    /// `address` when the section lists its device.
    #[must_use]
    pub fn listed(&self, address: &str) -> Option<BtAddress> {
        let address = BtAddress::parse(address.trim())?;
        self.lock().contains(&address).then_some(address)
    }
}

/// The kind of the request that waits for the person. `Confirm` is every
/// question answered yes or no: a passkey, an authorization, a service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Waiting {
    Confirm,
    Pin,
}

/// What the agent's thread and [`Pairing::answer`] share.
#[derive(Default)]
struct Slot {
    /// The way back to the agent; `None` before it started and after it
    /// ended.
    answers: Option<Sender<(u64, AgentAnswer)>>,
    /// The request the agent waits on, once its step was published: its
    /// kind, the device that asked and its number.
    waiting: Option<(Waiting, BtAddress, u64)>,
    /// Whether a step is on show that BlueZ can still withdraw.
    shown: bool,
    /// Wakes the thread, for it to look at its shutdown flag.
    wake: Option<Sender<(u64, AgentRequest)>>,
}

type Shared = Arc<Mutex<Slot>>;

fn lock(slot: &Shared) -> MutexGuard<'_, Slot> {
    slot.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether `pin` is one BlueZ takes: 1..=16 ASCII letters and digits. The
/// one rule for a PIN: the PIN step sends only such a PIN, and the agent
/// cancels a request answered with any other.
#[must_use]
pub fn pin_is_sound(pin: &str) -> bool {
    (1..=MAX_PIN_BYTES).contains(&pin.len()) && pin.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// The agent's answer to the request of kind `waiting`. Only a matching
/// answer goes through; anything else cancels, so an unexpected answer never
/// pairs a device.
fn reply_to(waiting: Waiting, answer: PairingAnswer) -> AgentAnswer {
    match (waiting, answer) {
        (Waiting::Confirm, PairingAnswer::Yes) => AgentAnswer::Confirmed,
        (Waiting::Confirm, PairingAnswer::No) => AgentAnswer::Rejected,
        (Waiting::Pin, PairingAnswer::Pin(pin)) if pin_is_sound(&pin) => AgentAnswer::Pin(pin),
        _ => AgentAnswer::Cancelled,
    }
}

/// The running pairing agent.
pub struct Pairing {
    slot: Shared,
    worker: Option<Worker>,
}

impl std::fmt::Debug for Pairing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pairing")
            .field("running", &self.worker.is_some())
            .finish_non_exhaustive()
    }
}

impl Pairing {
    /// Starts the agent's thread, which calls `starter` and then serves its
    /// requests until `shutdown` is raised or nobody listens to `publish`. A
    /// thread that cannot start, like a starter that fails, publishes
    /// [`ConnectivityEvent::PairingUnavailable`].
    #[must_use]
    pub fn start(
        starter: AgentStarter,
        devices: Devices,
        publish: Publish,
        shutdown: &Arc<AtomicBool>,
    ) -> Self {
        Self::start_with(starter, devices, publish, shutdown, Patience::default())
    }

    /// [`Pairing::start`] with its waits chosen; tests shorten them.
    #[must_use]
    pub fn start_with(
        starter: AgentStarter,
        devices: Devices,
        publish: Publish,
        shutdown: &Arc<AtomicBool>,
        patience: Patience,
    ) -> Self {
        let (requests, incoming) = mpsc::channel();
        let slot = Shared::default();
        lock(&slot).wake = Some(requests.clone());
        let agent = Agent {
            devices,
            publish: Arc::clone(&publish),
            slot: Arc::clone(&slot),
            shutdown: Arc::clone(shutdown),
            patience,
            held: None,
        };
        let spawned = Worker::spawn(WHAT, shutdown, move || {
            agent.run(starter, requests, &incoming);
        });
        let worker = match spawned {
            Ok(worker) => Some(worker),
            Err(err) => {
                tracing::error!(%err, "the {WHAT} worker did not start");
                lock(&slot).wake = None;
                publish(ConnectivityEvent::PairingUnavailable);
                None
            }
        };
        Self { slot, worker }
    }

    /// Answers the pairing request numbered `request` of `device`. Dropped
    /// when no request waits, and when the one that does is another: that
    /// request goes on waiting for its own answer.
    pub fn answer(&self, device: &BtAddress, request: u64, answer: PairingAnswer) {
        let mut slot = lock(&self.slot);
        let named = slot
            .waiting
            .take_if(|(_, asked, number)| asked == device && *number == request);
        let Some((waiting, _, _)) = named else {
            tracing::debug!("bluetooth: a pairing answer no waiting request asked for was dropped");
            return;
        };
        slot.shown = false;
        if let Some(answers) = &slot.answers {
            // An agent that ended reads no answer.
            let _ = answers.send((request, reply_to(waiting, answer)));
        }
    }

    /// Wakes the thread for it to see the raised shutdown flag, and hands
    /// its worker over to be joined.
    pub(super) fn into_worker(self) -> Option<Worker> {
        if let Some(wake) = lock(&self.slot).wake.take() {
            // Any request wakes it; with the flag raised it is not served.
            let _ = wake.send((0, AgentRequest::Cancel));
        }
        self.worker
    }
}

/// The agent thread's state.
struct Agent {
    devices: Devices,
    publish: Publish,
    slot: Shared,
    shutdown: Arc<AtomicBool>,
    patience: Patience,
    /// A request whose device no row names yet, its number, and when it
    /// stops waiting.
    held: Option<(u64, AgentRequest, Instant)>,
}

impl Agent {
    fn run(
        mut self,
        mut starter: AgentStarter,
        requests: Sender<(u64, AgentRequest)>,
        incoming: &Receiver<(u64, AgentRequest)>,
    ) {
        let (answers, outgoing) = mpsc::channel();
        let agent = match starter(requests, outgoing) {
            Ok(agent) => agent,
            Err(err) => {
                tracing::warn!(
                    kind = error_kind(&err),
                    "bluetooth: no pairing agent; pairing is unavailable"
                );
                lock(&self.slot).wake = None;
                (self.publish)(ConnectivityEvent::PairingUnavailable);
                return;
            }
        };
        tracing::info!("bluetooth: the pairing agent is registered");
        lock(&self.slot).answers = Some(answers);
        let mut listened = true;
        while listened && !self.shutdown.load(Ordering::Acquire) {
            let wait = if self.held.is_some() {
                self.patience.step
            } else {
                self.patience.idle
            };
            match incoming.recv_timeout(wait) {
                // Woken to stop: what arrived is not served.
                Ok(_) if self.shutdown.load(Ordering::Acquire) => break,
                Ok((number, request)) => listened = self.take(number, request, Instant::now()),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            listened = listened && self.retry_held(Instant::now());
        }
        // A question nobody will answer is not left waiting on BlueZ's side.
        self.held = None;
        self.cancel_waiting();
        // Nothing answers after this; the agent's own answer thread ends
        // with the sender, and dropping the agent unregisters it.
        *lock(&self.slot) = Slot::default();
        drop(agent);
    }

    /// The step `request` asks for and the kind of answer it waits for;
    /// `None` when no row is the device it names (or for a withdrawal).
    fn ask_of(&self, number: u64, request: &AgentRequest) -> Option<(PairingAsk, Option<Waiting>)> {
        match request {
            AgentRequest::Pin { device } => {
                let device = self.devices.listed(device)?;
                let request = number;
                Some((PairingAsk::Pin { device, request }, Some(Waiting::Pin)))
            }
            AgentRequest::Confirm { device, passkey } => {
                let device = self.devices.listed(device)?;
                let passkey = *passkey;
                Some((
                    PairingAsk::Confirm {
                        device,
                        passkey,
                        request: number,
                    },
                    Some(Waiting::Confirm),
                ))
            }
            AgentRequest::DisplayPasskey { device, passkey } => {
                let device = self.devices.listed(device)?;
                let passkey = *passkey;
                Some((PairingAsk::Passkey { device, passkey }, None))
            }
            AgentRequest::Authorize { device } => {
                let device = self.devices.listed(device)?;
                let request = number;
                Some((
                    PairingAsk::Authorize { device, request },
                    Some(Waiting::Confirm),
                ))
            }
            AgentRequest::Service { device, uuid } => {
                let device = self.devices.listed(device)?;
                let service = ServiceName::from_uuid(uuid);
                let uuid = uuid.clone();
                Some((
                    PairingAsk::Service {
                        device,
                        service,
                        uuid,
                        request: number,
                    },
                    Some(Waiting::Confirm),
                ))
            }
            AgentRequest::Cancel => None,
        }
    }

    /// Serves one request of the agent; `false` once nobody listens.
    fn take(&mut self, number: u64, request: AgentRequest, now: Instant) -> bool {
        if request == AgentRequest::Cancel {
            // Withdrawn: whatever waited is forgotten, unanswered.
            self.held = None;
            let shown = {
                let mut slot = lock(&self.slot);
                slot.waiting = None;
                std::mem::take(&mut slot.shown)
            };
            return !shown
                || (self.publish)(ConnectivityEvent::Pairing(PairingAsk::Withdrawn(
                    AskAgent::Pairing,
                )));
        }
        match self.ask_of(number, &request) {
            Some((ask, waiting)) => self.show(ask, waiting),
            // The agent waits for an answer to these: the request is
            // held until its device is listed, or its patience ends.
            None if matches!(
                request,
                AgentRequest::Pin { .. }
                    | AgentRequest::Confirm { .. }
                    | AgentRequest::Authorize { .. }
                    | AgentRequest::Service { .. }
            ) =>
            {
                self.held = Some((number, request, now + self.patience.hold));
                true
            }
            None => {
                tracing::debug!("bluetooth: a passkey for a device no row names was dropped");
                true
            }
        }
    }

    /// Looks again for the device of the held request; `false` once nobody
    /// listens.
    fn retry_held(&mut self, now: Instant) -> bool {
        let Some((number, request, until)) = self.held.take() else {
            return true;
        };
        if let Some((ask, waiting)) = self.ask_of(number, &request) {
            return self.show(ask, waiting);
        }
        if now < until {
            self.held = Some((number, request, until));
            return true;
        }
        tracing::info!("bluetooth: a pairing request for a device no row names was cancelled");
        self.send(number, AgentAnswer::Cancelled);
        true
    }

    /// Publishes a step, the slot set first so that an answer finds it;
    /// `false` when nobody listens, and the request is then cancelled.
    fn show(&mut self, ask: PairingAsk, waiting: Option<Waiting>) -> bool {
        {
            let mut slot = lock(&self.slot);
            match waiting {
                Some(kind) => {
                    let named = ask.device().cloned().zip(ask.request());
                    slot.waiting = named.map(|(device, number)| (kind, device, number));
                }
                // A passkey waits for no answer, and another device's
                // question still waits for its own.
                None => {
                    slot.waiting
                        .take_if(|(_, asked, _)| Some(&*asked) == ask.device());
                }
            }
            slot.shown = true;
        }
        let listened = (self.publish)(ConnectivityEvent::Pairing(ask));
        if !listened {
            self.cancel_waiting();
        }
        listened
    }

    /// Cancels the request that waits for the person, if one does.
    fn cancel_waiting(&self) {
        let waited = {
            let mut slot = lock(&self.slot);
            slot.shown = false;
            slot.waiting.take()
        };
        if let Some((_, _, number)) = waited {
            self.send(number, AgentAnswer::Cancelled);
        }
    }

    fn send(&self, number: u64, answer: AgentAnswer) {
        if let Some(answers) = &lock(&self.slot).answers {
            // The agent's own end is gone when it was unregistered.
            let _ = answers.send((number, answer));
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use celestina_shell::connectivity::{BtIcon, BtRow, BtSection, Service};

    const WAIT: Duration = Duration::from_secs(5);
    /// Long enough for a thread to have acted, were it going to.
    const QUIET: Duration = Duration::from_millis(150);
    const HEADPHONES: &str = "AA:BB:CC:00:00:01";
    const PHONE: &str = "AA:BB:CC:00:00:02";
    const TWIN: &str = "AA:BB:CC:00:00:03";
    /// The number of the request the rig sends.
    const REQUEST: u64 = 7;

    fn address(raw: &str) -> BtAddress {
        BtAddress::parse(raw).expect("address")
    }

    fn row(address: &str, alias: &str, paired: bool) -> BtRow {
        BtRow::new(address, alias, BtIcon::Other, paired, false, paired, None).expect("row")
    }

    fn section(rows: impl IntoIterator<Item = BtRow>) -> ConnectivityEvent {
        ConnectivityEvent::Bluetooth(Service::Ready(BtSection::new(true, false, rows)))
    }

    /// Paired headphones and a phone that is not, as the scripted fake.
    fn listed() -> Devices {
        let devices = Devices::default();
        devices.note(&section([
            row(HEADPHONES, "Headphones", true),
            row(PHONE, "Phone", false),
        ]));
        devices
    }

    fn short() -> Patience {
        Patience {
            hold: Duration::from_millis(300),
            step: Duration::from_millis(5),
            idle: Duration::from_millis(20),
        }
    }

    /// The far end of a started agent: what BlueZ's side holds.
    pub(crate) struct FakeAgent {
        pub(crate) requests: Sender<(u64, AgentRequest)>,
        pub(crate) answers: Receiver<(u64, AgentAnswer)>,
        /// Raised when what the starter returned is dropped (unregistered).
        pub(crate) dropped: Arc<AtomicBool>,
    }

    struct Registered(Arc<AtomicBool>);

    impl Drop for Registered {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }

    /// A starter that registers, and where its far end arrives.
    pub(crate) fn fake_starter() -> (AgentStarter, Receiver<FakeAgent>) {
        let (started, ends) = mpsc::channel();
        let starter: AgentStarter = Box::new(move |requests, answers| {
            let dropped = Arc::new(AtomicBool::new(false));
            let _ = started.send(FakeAgent {
                requests,
                answers,
                dropped: Arc::clone(&dropped),
            });
            Ok(Box::new(Registered(dropped)) as Box<dyn Send>)
        });
        (starter, ends)
    }

    /// A starter BlueZ refuses: another agent holds the default.
    pub(crate) fn refused_starter() -> AgentStarter {
        Box::new(|_requests, _answers| Err(BluetoothError::Busy))
    }

    struct Rig {
        pairing: Pairing,
        agent: FakeAgent,
        events: Receiver<ConnectivityEvent>,
        devices: Devices,
        shutdown: Arc<AtomicBool>,
    }

    impl Rig {
        fn start(devices: Devices) -> Self {
            let (starter, ends) = fake_starter();
            let (sender, events) = mpsc::channel();
            let shutdown = Arc::new(AtomicBool::new(false));
            let pairing = Pairing::start_with(
                starter,
                devices.clone(),
                Arc::new(move |event| sender.send(event).is_ok()),
                &shutdown,
                short(),
            );
            let agent = ends.recv_timeout(WAIT).expect("the agent starts");
            Self {
                pairing,
                agent,
                events,
                devices,
                shutdown,
            }
        }

        fn ask(&self, request: AgentRequest) {
            self.ask_numbered(REQUEST, request);
        }

        fn ask_numbered(&self, number: u64, request: AgentRequest) {
            self.agent
                .requests
                .send((number, request))
                .expect("the agent listens");
        }

        /// The person's answer to the request the rig sends.
        fn answer(&self, device: &str, answer: PairingAnswer) {
            self.pairing.answer(&address(device), REQUEST, answer);
        }

        fn published(&self) -> ConnectivityEvent {
            self.events.recv_timeout(WAIT).expect("an event")
        }

        fn answered(&self) -> AgentAnswer {
            let (number, answer) = self.agent.answers.recv_timeout(WAIT).expect("an answer");
            assert_eq!(number, REQUEST);
            answer
        }

        /// Nothing more was published or answered.
        fn quiet(&self) {
            assert_eq!(self.events.recv_timeout(QUIET).ok(), None);
            assert_eq!(self.agent.answers.try_recv().ok(), None);
        }

        fn stop(self) {
            self.shutdown.store(true, Ordering::Release);
            let worker = self.pairing.into_worker().expect("a worker");
            assert!(worker.join_within(WAIT));
            assert!(self.agent.dropped.load(Ordering::Acquire));
        }
    }

    fn confirm(device: &str, passkey: u32) -> AgentRequest {
        AgentRequest::Confirm {
            device: device.to_owned(),
            passkey,
        }
    }

    fn pin(device: &str) -> AgentRequest {
        AgentRequest::Pin {
            device: device.to_owned(),
        }
    }

    #[test]
    fn each_request_becomes_its_ask_and_its_answer_goes_back() {
        let rig = Rig::start(listed());

        // The agent names the device as the section does.
        rig.ask(confirm(PHONE, 123_456));
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Confirm {
                device: address(PHONE),
                passkey: 123_456,
                request: REQUEST,
            })
        );
        rig.answer(PHONE, PairingAnswer::Yes);
        assert_eq!(rig.answered(), AgentAnswer::Confirmed);

        rig.ask(pin(PHONE));
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Pin {
                device: address(PHONE),
                request: REQUEST,
            })
        );
        rig.answer(PHONE, PairingAnswer::Pin("0000".to_owned()));
        assert_eq!(rig.answered(), AgentAnswer::Pin("0000".to_owned()));

        // A passkey to type on the device waits for no answer.
        rig.ask(AgentRequest::DisplayPasskey {
            device: PHONE.to_owned(),
            passkey: 42,
        });
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Passkey {
                device: address(PHONE),
                passkey: 42,
            })
        );
        rig.answer(PHONE, PairingAnswer::Yes);
        rig.quiet();
        rig.stop();
    }

    #[test]
    fn authorize_becomes_an_ask() {
        let rig = Rig::start(listed());
        rig.ask(AgentRequest::Authorize {
            device: PHONE.to_owned(),
        });
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Authorize {
                device: address(PHONE),
                request: REQUEST,
            })
        );
        rig.answer(PHONE, PairingAnswer::Yes);
        assert_eq!(rig.answered(), AgentAnswer::Confirmed);

        rig.ask(AgentRequest::Authorize {
            device: PHONE.to_owned(),
        });
        rig.published();
        rig.answer(PHONE, PairingAnswer::No);
        assert_eq!(rig.answered(), AgentAnswer::Rejected);

        // Anything but yes or no never authorizes.
        rig.ask(AgentRequest::Authorize {
            device: PHONE.to_owned(),
        });
        rig.published();
        rig.answer(PHONE, PairingAnswer::Pin("1234".to_owned()));
        assert_eq!(rig.answered(), AgentAnswer::Cancelled);
        rig.quiet();
        rig.stop();
    }

    #[test]
    fn service_becomes_an_ask_with_its_name() {
        let rig = Rig::start(listed());
        let uuid = "0000110d-0000-1000-8000-00805f9b34fb";
        rig.ask(AgentRequest::Service {
            device: PHONE.to_owned(),
            uuid: uuid.to_owned(),
        });
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Service {
                device: address(PHONE),
                service: ServiceName::Audio,
                uuid: uuid.to_owned(),
                request: REQUEST,
            })
        );
        rig.answer(PHONE, PairingAnswer::No);
        assert_eq!(rig.answered(), AgentAnswer::Rejected);
        rig.quiet();
        rig.stop();
    }

    #[test]
    fn an_authorization_for_a_device_no_row_names_is_cancelled() {
        let rig = Rig::start(listed());
        rig.ask(AgentRequest::Authorize {
            device: TWIN.to_owned(),
        });
        assert_eq!(rig.answered(), AgentAnswer::Cancelled);
        rig.quiet();
        rig.stop();
    }

    #[test]
    fn a_device_no_row_names_is_cancelled_and_published_nowhere() {
        let rig = Rig::start(listed());
        let asked = Instant::now();

        rig.ask(confirm(TWIN, 123_456));

        assert_eq!(rig.answered(), AgentAnswer::Cancelled);
        // It waited for the section to list the device first.
        assert!(asked.elapsed() >= short().hold);
        // An answer that comes late finds nothing waiting.
        rig.answer(PHONE, PairingAnswer::Yes);
        // A passkey shown for nobody waits for nothing and is dropped.
        rig.ask(AgentRequest::DisplayPasskey {
            device: TWIN.to_owned(),
            passkey: 1,
        });
        rig.quiet();
        rig.stop();
    }

    #[test]
    fn a_passkey_of_another_device_leaves_the_question_answerable() {
        let rig = Rig::start(listed());
        rig.ask(pin(PHONE));
        rig.published();
        rig.ask(AgentRequest::DisplayPasskey {
            device: HEADPHONES.to_owned(),
            passkey: 1,
        });
        rig.published();
        rig.answer(PHONE, PairingAnswer::Cancel);
        assert_eq!(rig.answered(), AgentAnswer::Cancelled);
        rig.stop();
    }

    #[test]
    fn a_device_listed_a_moment_after_it_asks_is_shown() {
        let rig = Rig::start(listed());
        rig.ask(confirm(TWIN, 7));
        std::thread::sleep(short().step * 4);

        // The Bluetooth lane reads the device that just appeared.
        rig.devices.note(&section([
            row(HEADPHONES, "Headphones", true),
            row(TWIN, "Tablet", false),
        ]));

        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Confirm {
                device: address(TWIN),
                passkey: 7,
                request: REQUEST,
            })
        );
        rig.answer(TWIN, PairingAnswer::No);
        assert_eq!(rig.answered(), AgentAnswer::Rejected);
        rig.stop();
    }

    #[test]
    fn a_withdrawn_request_closes_its_step() {
        let rig = Rig::start(listed());
        rig.ask(confirm(PHONE, 123_456));
        assert!(matches!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Confirm { .. })
        ));

        // BlueZ gave up on it: the step closes and no answer is sent, then
        // or later.
        rig.ask(AgentRequest::Cancel);
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Withdrawn(AskAgent::Pairing))
        );
        rig.answer(PHONE, PairingAnswer::Yes);
        rig.quiet();

        // With no step on show a withdrawal closes nothing.
        rig.ask(AgentRequest::Cancel);
        rig.quiet();

        // A request still waiting for its device is withdrawn unanswered.
        rig.ask(confirm(TWIN, 1));
        rig.ask(AgentRequest::Cancel);
        std::thread::sleep(short().hold);
        rig.quiet();
        rig.stop();
    }

    #[test]
    fn an_answer_for_another_device_than_the_one_that_waits_is_dropped() {
        let rig = Rig::start(listed());
        // The phone's request is shown and withdrawn, and the headphones'
        // arrives before the Island closed the phone's step.
        rig.ask(confirm(PHONE, 111_111));
        rig.published();
        rig.ask(AgentRequest::Cancel);
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Withdrawn(AskAgent::Pairing))
        );
        rig.ask(confirm(HEADPHONES, 222_222));
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Confirm {
                device: address(HEADPHONES),
                passkey: 222_222,
                request: REQUEST,
            })
        );

        // The yes meant for the phone confirms nothing.
        rig.answer(PHONE, PairingAnswer::Yes);
        rig.quiet();

        // The headphones' request still waits for its own answer.
        rig.answer(HEADPHONES, PairingAnswer::Yes);
        assert_eq!(rig.answered(), AgentAnswer::Confirmed);
        rig.stop();
    }

    #[test]
    fn an_answer_to_a_withdrawn_request_never_accepts_the_next() {
        let rig = Rig::start(listed());
        rig.ask(confirm(PHONE, 111_111));
        rig.published();
        // BlueZ withdraws it and the same device asks again, before the
        // person's yes to the first arrives.
        rig.ask(AgentRequest::Cancel);
        rig.ask_numbered(REQUEST + 1, confirm(PHONE, 222_222));
        rig.published();
        rig.published();
        rig.answer(PHONE, PairingAnswer::Yes);
        rig.quiet();

        rig.pairing
            .answer(&address(PHONE), REQUEST + 1, PairingAnswer::No);
        assert_eq!(
            rig.agent.answers.recv_timeout(WAIT).ok(),
            Some((REQUEST + 1, AgentAnswer::Rejected))
        );
        rig.stop();
    }

    #[test]
    fn a_step_that_was_answered_is_not_withdrawn_again() {
        let rig = Rig::start(listed());
        rig.ask(confirm(PHONE, 5));
        rig.published();
        rig.answer(PHONE, PairingAnswer::No);
        assert_eq!(rig.answered(), AgentAnswer::Rejected);

        rig.ask(AgentRequest::Cancel);
        rig.quiet();
        rig.stop();
    }

    #[test]
    fn an_answer_with_nothing_waiting_is_dropped() {
        let rig = Rig::start(listed());
        rig.answer(PHONE, PairingAnswer::Yes);
        rig.quiet();

        // It did not answer the request that came after it.
        rig.ask(confirm(PHONE, 9));
        rig.published();
        rig.quiet();
        rig.answer(PHONE, PairingAnswer::Cancel);
        assert_eq!(rig.answered(), AgentAnswer::Cancelled);
        // One answer per request.
        rig.answer(PHONE, PairingAnswer::Yes);
        rig.quiet();
        rig.stop();
    }

    #[test]
    fn a_refused_registration_degrades_pairing_only() {
        let (sender, events) = mpsc::channel();
        let shutdown = Arc::new(AtomicBool::new(false));
        let pairing = Pairing::start_with(
            refused_starter(),
            listed(),
            Arc::new(move |event| sender.send(event).is_ok()),
            &shutdown,
            short(),
        );

        assert_eq!(
            events.recv_timeout(WAIT).ok(),
            Some(ConnectivityEvent::PairingUnavailable)
        );
        // Said once, and an answer has nowhere to go.
        pairing.answer(&address(PHONE), REQUEST, PairingAnswer::Yes);
        assert_eq!(events.recv_timeout(QUIET).ok(), None);
        // The thread ended by itself and raised nobody's shutdown flag.
        assert!(!shutdown.load(Ordering::Acquire));
        let worker = pairing.into_worker().expect("a worker");
        assert!(worker.join_within(WAIT));
    }

    #[test]
    fn only_a_matching_answer_goes_through() {
        let pin = |text: &str| PairingAnswer::Pin(text.to_owned());
        let cases = [
            (Waiting::Confirm, PairingAnswer::Yes, AgentAnswer::Confirmed),
            (Waiting::Confirm, PairingAnswer::No, AgentAnswer::Rejected),
            (
                Waiting::Confirm,
                PairingAnswer::Cancel,
                AgentAnswer::Cancelled,
            ),
            (Waiting::Confirm, pin("123456"), AgentAnswer::Cancelled),
            (Waiting::Pin, pin("0"), AgentAnswer::Pin("0".to_owned())),
            (
                Waiting::Pin,
                pin("Abc1234567890xyZ"),
                AgentAnswer::Pin("Abc1234567890xyZ".to_owned()),
            ),
            (Waiting::Pin, pin(""), AgentAnswer::Cancelled),
            (
                Waiting::Pin,
                pin("12345678901234567"),
                AgentAnswer::Cancelled,
            ),
            (Waiting::Pin, pin("12 34"), AgentAnswer::Cancelled),
            (Waiting::Pin, pin("12-34"), AgentAnswer::Cancelled),
            (Waiting::Pin, pin("１２３４"), AgentAnswer::Cancelled),
            (Waiting::Pin, pin("12\u{0}4"), AgentAnswer::Cancelled),
            (Waiting::Pin, PairingAnswer::Yes, AgentAnswer::Cancelled),
            (Waiting::Pin, PairingAnswer::No, AgentAnswer::Cancelled),
            (Waiting::Pin, PairingAnswer::Cancel, AgentAnswer::Cancelled),
        ];
        for (waiting, answer, reply) in cases {
            let shown = format!("{waiting:?} {answer:?}");
            assert_eq!(reply_to(waiting, answer), reply, "{shown}");
        }
    }

    #[test]
    fn a_pin_is_in_no_debug_output() {
        let shown = format!("{:?}", PairingAnswer::Pin("4711".to_owned()));
        assert!(!shown.contains("4711"), "{shown}");
        assert_eq!(format!("{:?}", PairingAnswer::Yes), "Yes");
    }

    #[test]
    fn a_listed_address_is_the_device_whatever_the_names_say() {
        let devices = Devices::default();
        // One name for two devices, and one named by another's address.
        devices.note(&section([
            row(PHONE, "Buds", false),
            row(TWIN, "Buds", false),
        ]));
        assert_eq!(devices.listed(PHONE), Some(address(PHONE)));
        assert_eq!(devices.listed("aa:bb:cc:00:00:03"), Some(address(TWIN)));
        assert_eq!(devices.listed(HEADPHONES), None);
        assert_eq!(devices.listed("Buds"), None);
        devices.note(&section([row(TWIN, HEADPHONES, false)]));
        assert_eq!(devices.listed(HEADPHONES), None);
        // A service that went away lists nobody.
        devices.note(&ConnectivityEvent::Bluetooth(Service::Unavailable));
        assert_eq!(devices.listed(TWIN), None);
    }

    #[test]
    fn the_relay_notes_and_passes_every_event_on() {
        let devices = Devices::default();
        let (sender, events) = mpsc::channel();
        let relay = devices.relay(Arc::new(move |event| sender.send(event).is_ok()));

        let event = section([row(PHONE, "Phone", false)]);
        assert!(relay(event.clone()));

        assert_eq!(events.try_recv().ok(), Some(event));
        assert_eq!(devices.listed(PHONE), Some(address(PHONE)));
        drop(events);
        assert!(!relay(ConnectivityEvent::PairingUnavailable));
    }

    #[test]
    fn the_relay_publishes_a_section_before_the_agent_can_name_its_devices() {
        let devices = Devices::default();
        let seen = Arc::new(Mutex::new(None));
        let relay = devices.relay({
            let devices = devices.clone();
            let seen = Arc::clone(&seen);
            Arc::new(move |_| {
                // The app gets the section while the agent still knows none
                // of its devices, so a question about one reaches the app
                // after the section that lists it.
                *seen.lock().expect("lock") = Some(devices.listed(PHONE));
                true
            })
        });

        assert!(relay(section([row(PHONE, "Phone", false)])));

        assert_eq!(*seen.lock().expect("lock"), Some(None));
        assert_eq!(devices.listed(PHONE), Some(address(PHONE)));
    }

    #[test]
    fn the_agent_stops_when_nobody_listens() {
        let (starter, ends) = fake_starter();
        let shutdown = Arc::new(AtomicBool::new(false));
        let _pairing =
            Pairing::start_with(starter, listed(), Arc::new(|_| false), &shutdown, short());
        let agent = ends.recv_timeout(WAIT).expect("the agent starts");

        agent
            .requests
            .send((REQUEST, confirm(PHONE, 1)))
            .expect("listens");

        // Nobody could be shown the question: it is cancelled, and the agent
        // is unregistered.
        assert_eq!(
            agent.answers.recv_timeout(WAIT).ok(),
            Some((REQUEST, AgentAnswer::Cancelled))
        );
        let deadline = Instant::now() + WAIT;
        while !agent.dropped.load(Ordering::Acquire) {
            assert!(Instant::now() < deadline, "the agent stayed registered");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}
