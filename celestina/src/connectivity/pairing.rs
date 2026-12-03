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
//! - **Which device asks.** The agent names the device by BlueZ's `Alias`
//!   (the name the Bluetooth section shows), and by its address only when
//!   BlueZ gave no alias. It hands over no object path. [`Devices`] keeps the
//!   rows of the last Bluetooth section and turns that name into the row's
//!   validated address: the row being paired from the shell when it carries
//!   the name, else the only row that does. A name several rows share with
//!   none of them being paired, and a name no row carries, name nobody. Such
//!   a request waits [`Patience::hold`] for the section to list its device (a
//!   device that starts a pairing itself is listed a moment after it asks),
//!   then is answered `Cancelled`; it is published nowhere.
//! - **Answers.** [`Pairing::answer`] answers the request that waits, by its
//!   kind: yes or no to a passkey comparison, a PIN to a PIN request. Any
//!   other pair, and a PIN outside 1..=16 ASCII letters and digits, answers
//!   `Cancelled`, so an unexpected answer never pairs a device. An answer
//!   names the device whose step it answers: with nothing waiting, or with
//!   another device's request waiting, it is dropped and that request goes
//!   on waiting. So the answer to a step BlueZ withdrew never answers the
//!   request that came after it. A passkey to type on the device waits for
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

use celestina_shell::connectivity::{
    clean_text, BtAddress, BtSection, Expected, Resolution, Service, MAX_PENDING,
};
use cuprita_core::agent::{AgentAnswer, AgentRequest};
use cuprita_core::error::BluetoothError;

use super::bluetooth::error_kind;
use super::{ConnectivityEvent, Publish};
use crate::providers::worker::Worker;

/// The name of the agent's thread.
const WHAT: &str = "celestina-bt-agent";
/// The longest PIN BlueZ takes, in bytes.
const MAX_PIN_BYTES: usize = 16;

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
    },
    /// The person types `passkey` on the device. No answer is waited for.
    Passkey {
        /// The device that asks.
        device: BtAddress,
        /// The six-digit passkey, as a number.
        passkey: u32,
    },
    /// The device asks for a PIN the person types in the shell.
    Pin(BtAddress),
    /// BlueZ withdrew what it asked: the step on show closes, unanswered.
    Withdrawn,
}

impl PairingAsk {
    /// The device that asks; `None` for a withdrawal.
    #[must_use]
    pub fn device(&self) -> Option<&BtAddress> {
        match self {
            Self::Confirm { device, .. } | Self::Passkey { device, .. } | Self::Pin(device) => {
                Some(device)
            }
            Self::Withdrawn => None,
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
    dyn FnMut(Sender<AgentRequest>, Receiver<AgentAnswer>) -> Result<Box<dyn Send>, BluetoothError>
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

/// One row of the last Bluetooth section, as the agent needs it.
#[derive(Debug)]
struct Known {
    alias: String,
    address: BtAddress,
    paired: bool,
}

#[derive(Debug, Default)]
struct Directory {
    rows: Vec<Known>,
    /// The devices a pairing asked from the shell is pending for.
    pairing: Vec<BtAddress>,
}

/// The devices of the last Bluetooth section, by the name BlueZ's agent
/// gives them. Fed by what the Bluetooth lane publishes ([`Devices::relay`]).
#[derive(Clone, Debug, Default)]
pub struct Devices(Arc<Mutex<Directory>>);

impl Devices {
    fn lock(&self) -> MutexGuard<'_, Directory> {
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
        match event {
            ConnectivityEvent::Bluetooth(section) => self.note_section(section),
            ConnectivityEvent::Pending(Expected::BtPaired(address)) => {
                let mut directory = self.lock();
                directory.pairing.retain(|held| held != address);
                if directory.pairing.len() == MAX_PENDING {
                    directory.pairing.remove(0);
                }
                directory.pairing.push(address.clone());
            }
            ConnectivityEvent::Resolved(
                Resolution::Confirmed(Expected::BtPaired(address))
                | Resolution::Failed(Expected::BtPaired(address), _),
            ) => self.lock().pairing.retain(|held| held != address),
            _ => {}
        }
    }

    fn note_section(&self, section: &Service<BtSection>) {
        let mut directory = self.lock();
        directory.rows = section
            .ready()
            .map(|section| {
                section
                    .rows()
                    .iter()
                    .map(|row| Known {
                        alias: row.alias().to_owned(),
                        address: row.address().clone(),
                        paired: row.paired(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        // A pairing whose end was never published (its pending entry was
        // replaced) ends here: its device is paired, or gone.
        let Directory { rows, pairing } = &mut *directory;
        pairing.retain(|address| {
            rows.iter()
                .any(|row| row.address == *address && !row.paired)
        });
    }

    /// The address of the device the agent calls `name`; `None` when no row
    /// or more than one could be meant.
    #[must_use]
    pub fn resolve(&self, name: &str) -> Option<BtAddress> {
        let cleaned = clean_text(name);
        let directory = self.lock();
        let named: Vec<&Known> = directory
            .rows
            .iter()
            .filter(|row| !cleaned.is_empty() && row.alias == cleaned)
            .collect();
        match named.as_slice() {
            // No row is called so: the agent says the address when BlueZ
            // gave no alias, and only a listed address is a device.
            [] => {
                let address = BtAddress::parse(name.trim())?;
                directory
                    .rows
                    .iter()
                    .find(|row| row.address == address)
                    .map(|row| row.address.clone())
            }
            [only] => Some(only.address.clone()),
            several => {
                let mut pairing = several
                    .iter()
                    .filter(|row| directory.pairing.contains(&row.address));
                match (pairing.next(), pairing.next()) {
                    (Some(one), None) => Some(one.address.clone()),
                    _ => None,
                }
            }
        }
    }
}

/// The kind of the request that waits for the person.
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
    answers: Option<Sender<AgentAnswer>>,
    /// The request the agent waits on, once its step was published: its
    /// kind and the device that asked.
    waiting: Option<(Waiting, BtAddress)>,
    /// Whether a step is on show that BlueZ can still withdraw.
    shown: bool,
    /// Wakes the thread, for it to look at its shutdown flag.
    wake: Option<Sender<AgentRequest>>,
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

    /// Answers the pairing request of `device` that waits. Dropped when no
    /// request waits, and when the one that does is another device's: that
    /// request goes on waiting for its own answer.
    pub fn answer(&self, device: &BtAddress, answer: PairingAnswer) {
        let mut slot = lock(&self.slot);
        let Some((waiting, _)) = slot.waiting.take_if(|(_, asked)| asked == device) else {
            tracing::debug!("bluetooth: a pairing answer no waiting request asked for was dropped");
            return;
        };
        slot.shown = false;
        if let Some(answers) = &slot.answers {
            // An agent that ended reads no answer.
            let _ = answers.send(reply_to(waiting, answer));
        }
    }

    /// Wakes the thread for it to see the raised shutdown flag, and hands
    /// its worker over to be joined.
    pub(super) fn into_worker(self) -> Option<Worker> {
        if let Some(wake) = lock(&self.slot).wake.take() {
            // Any request wakes it; with the flag raised it is not served.
            let _ = wake.send(AgentRequest::Cancel);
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
    /// A request whose device no row names yet, and when it stops waiting.
    held: Option<(AgentRequest, Instant)>,
}

impl Agent {
    fn run(
        mut self,
        mut starter: AgentStarter,
        requests: Sender<AgentRequest>,
        incoming: &Receiver<AgentRequest>,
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
                Ok(request) => listened = self.take(request, Instant::now()),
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
    fn ask_of(&self, request: &AgentRequest) -> Option<(PairingAsk, Option<Waiting>)> {
        match request {
            AgentRequest::Pin { device } => {
                let device = self.devices.resolve(device)?;
                Some((PairingAsk::Pin(device), Some(Waiting::Pin)))
            }
            AgentRequest::Confirm { device, passkey } => {
                let device = self.devices.resolve(device)?;
                let passkey = *passkey;
                Some((
                    PairingAsk::Confirm { device, passkey },
                    Some(Waiting::Confirm),
                ))
            }
            AgentRequest::DisplayPasskey { device, passkey } => {
                let device = self.devices.resolve(device)?;
                let passkey = *passkey;
                Some((PairingAsk::Passkey { device, passkey }, None))
            }
            AgentRequest::Cancel => None,
        }
    }

    /// Serves one request of the agent; `false` once nobody listens.
    fn take(&mut self, request: AgentRequest, now: Instant) -> bool {
        if request == AgentRequest::Cancel {
            // Withdrawn: whatever waited is forgotten, unanswered.
            self.held = None;
            let shown = {
                let mut slot = lock(&self.slot);
                slot.waiting = None;
                std::mem::take(&mut slot.shown)
            };
            return !shown || (self.publish)(ConnectivityEvent::Pairing(PairingAsk::Withdrawn));
        }
        match self.ask_of(&request) {
            Some((ask, waiting)) => self.show(ask, waiting),
            // The agent waits for an answer to these two: the request is
            // held until its device is listed, or its patience ends.
            None if matches!(
                request,
                AgentRequest::Pin { .. } | AgentRequest::Confirm { .. }
            ) =>
            {
                self.held = Some((request, now + self.patience.hold));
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
        let Some((request, until)) = self.held.take() else {
            return true;
        };
        if let Some((ask, waiting)) = self.ask_of(&request) {
            return self.show(ask, waiting);
        }
        if now < until {
            self.held = Some((request, until));
            return true;
        }
        tracing::info!("bluetooth: a pairing request for a device no row names was cancelled");
        self.send(AgentAnswer::Cancelled);
        true
    }

    /// Publishes a step, the slot set first so that an answer finds it;
    /// `false` when nobody listens, and the request is then cancelled.
    fn show(&mut self, ask: PairingAsk, waiting: Option<Waiting>) -> bool {
        {
            let mut slot = lock(&self.slot);
            slot.waiting = waiting.zip(ask.device().cloned());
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
            slot.waiting.take().is_some()
        };
        if waited {
            self.send(AgentAnswer::Cancelled);
        }
    }

    fn send(&self, answer: AgentAnswer) {
        if let Some(answers) = &lock(&self.slot).answers {
            // The agent's own end is gone when it was unregistered.
            let _ = answers.send(answer);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use celestina_shell::connectivity::{BtIcon, BtRow};

    const WAIT: Duration = Duration::from_secs(5);
    /// Long enough for a thread to have acted, were it going to.
    const QUIET: Duration = Duration::from_millis(150);
    const HEADPHONES: &str = "AA:BB:CC:00:00:01";
    const PHONE: &str = "AA:BB:CC:00:00:02";
    const TWIN: &str = "AA:BB:CC:00:00:03";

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
        pub(crate) requests: Sender<AgentRequest>,
        pub(crate) answers: Receiver<AgentAnswer>,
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
            self.agent
                .requests
                .send(request)
                .expect("the agent listens");
        }

        fn published(&self) -> ConnectivityEvent {
            self.events.recv_timeout(WAIT).expect("an event")
        }

        fn answered(&self) -> AgentAnswer {
            self.agent.answers.recv_timeout(WAIT).expect("an answer")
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
        rig.ask(confirm("Phone", 123_456));
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Confirm {
                device: address(PHONE),
                passkey: 123_456,
            })
        );
        rig.pairing.answer(&address(PHONE), PairingAnswer::Yes);
        assert_eq!(rig.answered(), AgentAnswer::Confirmed);

        rig.ask(pin("Phone"));
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Pin(address(PHONE)))
        );
        rig.pairing
            .answer(&address(PHONE), PairingAnswer::Pin("0000".to_owned()));
        assert_eq!(rig.answered(), AgentAnswer::Pin("0000".to_owned()));

        // A passkey to type on the device waits for no answer.
        rig.ask(AgentRequest::DisplayPasskey {
            device: "Phone".to_owned(),
            passkey: 42,
        });
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Passkey {
                device: address(PHONE),
                passkey: 42,
            })
        );
        rig.pairing.answer(&address(PHONE), PairingAnswer::Yes);
        rig.quiet();
        rig.stop();
    }

    #[test]
    fn a_device_no_row_names_is_cancelled_and_published_nowhere() {
        let rig = Rig::start(listed());
        let asked = Instant::now();

        rig.ask(confirm("Stranger", 123_456));

        assert_eq!(rig.answered(), AgentAnswer::Cancelled);
        // It waited for the section to list the device first.
        assert!(asked.elapsed() >= short().hold);
        // An answer that comes late finds nothing waiting.
        rig.pairing.answer(&address(PHONE), PairingAnswer::Yes);
        // A passkey shown for nobody waits for nothing and is dropped.
        rig.ask(AgentRequest::DisplayPasskey {
            device: "Stranger".to_owned(),
            passkey: 1,
        });
        rig.quiet();
        rig.stop();
    }

    #[test]
    fn a_device_listed_a_moment_after_it_asks_is_shown() {
        let rig = Rig::start(listed());
        rig.ask(confirm("Tablet", 7));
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
            })
        );
        rig.pairing.answer(&address(TWIN), PairingAnswer::No);
        assert_eq!(rig.answered(), AgentAnswer::Rejected);
        rig.stop();
    }

    #[test]
    fn a_withdrawn_request_closes_its_step() {
        let rig = Rig::start(listed());
        rig.ask(confirm("Phone", 123_456));
        assert!(matches!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Confirm { .. })
        ));

        // BlueZ gave up on it: the step closes and no answer is sent, then
        // or later.
        rig.ask(AgentRequest::Cancel);
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Withdrawn)
        );
        rig.pairing.answer(&address(PHONE), PairingAnswer::Yes);
        rig.quiet();

        // With no step on show a withdrawal closes nothing.
        rig.ask(AgentRequest::Cancel);
        rig.quiet();

        // A request still waiting for its device is withdrawn unanswered.
        rig.ask(confirm("Stranger", 1));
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
        rig.ask(confirm("Phone", 111_111));
        rig.published();
        rig.ask(AgentRequest::Cancel);
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Withdrawn)
        );
        rig.ask(confirm("Headphones", 222_222));
        assert_eq!(
            rig.published(),
            ConnectivityEvent::Pairing(PairingAsk::Confirm {
                device: address(HEADPHONES),
                passkey: 222_222,
            })
        );

        // The yes meant for the phone confirms nothing.
        rig.pairing.answer(&address(PHONE), PairingAnswer::Yes);
        rig.quiet();

        // The headphones' request still waits for its own answer.
        rig.pairing.answer(&address(HEADPHONES), PairingAnswer::Yes);
        assert_eq!(rig.answered(), AgentAnswer::Confirmed);
        rig.stop();
    }

    #[test]
    fn a_step_that_was_answered_is_not_withdrawn_again() {
        let rig = Rig::start(listed());
        rig.ask(confirm("Phone", 5));
        rig.published();
        rig.pairing.answer(&address(PHONE), PairingAnswer::No);
        assert_eq!(rig.answered(), AgentAnswer::Rejected);

        rig.ask(AgentRequest::Cancel);
        rig.quiet();
        rig.stop();
    }

    #[test]
    fn an_answer_with_nothing_waiting_is_dropped() {
        let rig = Rig::start(listed());
        rig.pairing.answer(&address(PHONE), PairingAnswer::Yes);
        rig.quiet();

        // It did not answer the request that came after it.
        rig.ask(confirm("Phone", 9));
        rig.published();
        rig.quiet();
        rig.pairing.answer(&address(PHONE), PairingAnswer::Cancel);
        assert_eq!(rig.answered(), AgentAnswer::Cancelled);
        // One answer per request.
        rig.pairing.answer(&address(PHONE), PairingAnswer::Yes);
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
        pairing.answer(&address(PHONE), PairingAnswer::Yes);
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
    fn a_name_means_the_only_row_that_carries_it() {
        let devices = listed();
        assert_eq!(devices.resolve("Phone"), Some(address(PHONE)));
        // As the section cleaned it.
        assert_eq!(devices.resolve("  Phone\u{0} "), Some(address(PHONE)));
        assert_eq!(devices.resolve("Stranger"), None);
        assert_eq!(devices.resolve(""), None);

        // Two rows with one name: nobody, until one of them is being paired
        // from the shell.
        devices.note(&section([
            row(PHONE, "Buds", false),
            row(TWIN, "Buds", false),
            row(HEADPHONES, "Headphones", true),
        ]));
        assert_eq!(devices.resolve("Buds"), None);
        devices.note(&ConnectivityEvent::Pending(Expected::BtPaired(address(
            TWIN,
        ))));
        assert_eq!(devices.resolve("Buds"), Some(address(TWIN)));
        // The pairing ended: the name is nobody's again.
        devices.note(&ConnectivityEvent::Resolved(Resolution::Failed(
            Expected::BtPaired(address(TWIN)),
            celestina_shell::connectivity::Failure::Other,
        )));
        assert_eq!(devices.resolve("Buds"), None);

        // A pairing whose end was never published ends when its device is
        // read paired.
        devices.note(&ConnectivityEvent::Pending(Expected::BtPaired(address(
            TWIN,
        ))));
        devices.note(&section([
            row(PHONE, "Buds", false),
            row(TWIN, "Buds", true),
        ]));
        assert_eq!(devices.resolve("Buds"), None);

        // A service that went away lists nobody.
        devices.note(&ConnectivityEvent::Bluetooth(Service::Unavailable));
        assert_eq!(devices.resolve("Buds"), None);
    }

    #[test]
    fn an_address_means_its_row_only_when_no_row_is_named_so() {
        // BlueZ gave no alias: the agent says the address.
        let devices = listed();
        assert_eq!(devices.resolve(PHONE), Some(address(PHONE)));
        assert_eq!(devices.resolve("aa:bb:cc:00:00:02"), Some(address(PHONE)));
        // An address the section does not list is nobody.
        assert_eq!(devices.resolve(TWIN), None);

        // A device that calls itself by another device's address is itself.
        devices.note(&section([
            row(HEADPHONES, "Headphones", true),
            row(TWIN, HEADPHONES, false),
        ]));
        assert_eq!(devices.resolve(HEADPHONES), Some(address(TWIN)));
    }

    #[test]
    fn the_relay_notes_and_passes_every_event_on() {
        let devices = Devices::default();
        let (sender, events) = mpsc::channel();
        let relay = devices.relay(Arc::new(move |event| sender.send(event).is_ok()));

        let event = section([row(PHONE, "Phone", false)]);
        assert!(relay(event.clone()));

        assert_eq!(events.try_recv().ok(), Some(event));
        assert_eq!(devices.resolve("Phone"), Some(address(PHONE)));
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
                *seen.lock().expect("lock") = Some(devices.resolve("Phone"));
                true
            })
        });

        assert!(relay(section([row(PHONE, "Phone", false)])));

        assert_eq!(*seen.lock().expect("lock"), Some(None));
        assert_eq!(devices.resolve("Phone"), Some(address(PHONE)));
    }

    #[test]
    fn the_agent_stops_when_nobody_listens() {
        let (starter, ends) = fake_starter();
        let shutdown = Arc::new(AtomicBool::new(false));
        let _pairing =
            Pairing::start_with(starter, listed(), Arc::new(|_| false), &shutdown, short());
        let agent = ends.recv_timeout(WAIT).expect("the agent starts");

        agent.requests.send(confirm("Phone", 1)).expect("listens");

        // Nobody could be shown the question: it is cancelled, and the agent
        // is unregistered.
        assert_eq!(
            agent.answers.recv_timeout(WAIT).ok(),
            Some(AgentAnswer::Cancelled)
        );
        let deadline = Instant::now() + WAIT;
        while !agent.dropped.load(Ordering::Acquire) {
            assert!(Instant::now() < deadline, "the agent stayed registered");
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}
