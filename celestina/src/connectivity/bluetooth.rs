//! The Bluetooth provider: BlueZ read through Cuprita's client
//! (`cuprita_core::bluez::BluezBluetooth`) behind `Box<dyn Bluetooth>`,
//! adapted into the shell's bounded [`BtSection`] (CEL-2-F, decisions D2-D6,
//! D10).
//!
//! Driven by the lane loop in `super` ([`super::Provider`]). The steps
//! [`validate`] lets through reach the client: `snapshot`, `set_powered`,
//! `connect` and `disconnect` (a paired device), `forget` (a paired device),
//! `pair` (a device that is not paired) and `set_discovering`.
//!
//! **Pairing** lasts as long as the person takes to answer it, and
//! `Bluetooth::pair` blocks for all of it. It therefore runs on a thread of
//! its own (`celestina-bt-pair`) over a client of its own, opened for that
//! one call: the client's methods take `&mut self`, so the lane's client
//! cannot be lent while the lane goes on reading with it. One pairing runs
//! at a time. Its end comes back through a channel: a failure is handed to
//! the lane as an observed failure of its pending row, and a success is not
//! reported at all, because the next read shows the device paired. While the
//! thread runs the row's pending window does not end
//! ([`super::Provider::working`]). The thread is not joined: a lane that
//! closes, reconnects or stops leaves it to end when `pair` returns (the
//! client bounds every call), and a result nobody waits for is dropped.
//! `Step::CancelPair` withdraws the running pairing through the injected
//! [`PairCanceller`], which speaks on a connection of its own; a cancel with
//! no pairing of that device running does nothing. The questions a pairing
//! asks (a passkey to confirm, a PIN) are the agent's, in [`super::pairing`].
//!
//! **Searching** is asked for by the Bluetooth sheet (`Step::Scan`). The
//! lane starts discovery and arms [`SCAN_LIMIT`]; when it is due the lane
//! stops discovery ([`super::Provider::expire`]). A scan asked for while one
//! runs arms the limit again. BlueZ ends a search with the connection that
//! started it, so a client that closes takes its limit with it.
//!
//! **Airplane mode** (ADR 0029, decision 9) reaches this lane as an
//! [`AirplaneHalf`] the handle queues when the network lane's airplane flag
//! changes (`super::airplane_relay`), never as a request of the page. When
//! the mode takes hold the adapter is read afresh and, only if it is on,
//! turned off and remembered; when the mode is turned off an adapter that is
//! remembered and still off is turned on again. Either becomes an ordinary
//! `SetBluetoothPowered` step, checked and pending like the switch's own, or
//! nothing at all. The mode's power-off is remembered when it is performed,
//! so a step the check refused remembers nothing. What is remembered ends
//! with the mode however it ends, and when the adapter is seen on after it
//! was seen off: somebody turned it on, and from then on it is theirs.
//!
//! The halves and the person's own requests share one queue, and its order
//! is the only order the lane knows. A power-on the person asked for in the
//! instant between the mode taking hold and its half arriving is therefore
//! followed by the mode's power-off: the lane cannot tell that request from
//! one made before the mode. The person turns the adapter on again, and from
//! then on it is theirs.
//!
//! The client reports no adapter as `Unavailable`, so a section exists only
//! when an adapter does. It classifies a device by kind, not by its icon
//! name, so every input device reads [`BtIcon::Pointer`].
//!
//! [`validate`]: celestina_shell::connectivity::validate

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use celestina_shell::connectivity::{
    Action, BtAddress, BtIcon, BtRow, BtSection, Expected, Failure, Inventory, Resolution, Section,
    Service, Step,
};
use cuprita_core::bluetooth::Bluetooth;
use cuprita_core::error::BluetoothError;
use cuprita_core::model::{BluetoothDevice, BluetoothSnapshot, DeviceKind};

use super::{ConnectivityEvent, Provider, WatchGuard};

/// Opens a client: production connects to the system bus.
pub type BluetoothOpener = Box<dyn FnMut() -> Result<Box<dyn Bluetooth>, BluetoothError> + Send>;
/// Starts a change watcher that raises the flag it is given on every
/// coalesced burst; `None` when it could not start.
pub type BluetoothWatcher = Box<dyn FnMut(Arc<AtomicBool>) -> Option<WatchGuard> + Send>;

/// Withdraws the pairing under way with the device at this address;
/// production is `cuprita_core::bluez::cancel_pairing`, which speaks on a
/// connection of its own.
pub type PairCanceller = Box<dyn Fn(&str) -> Result<(), BluetoothError> + Send>;

/// How long a search for devices runs before the lane stops it.
pub const SCAN_LIMIT: Duration = Duration::from_secs(60);
/// The name of the thread a pairing blocks.
const PAIR_THREAD: &str = "celestina-bt-pair";

/// What the Bluetooth lane's queue carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// A request of the page or a piece.
    Action(Action),
    /// The adapter's half of airplane mode.
    Airplane(AirplaneHalf),
}

/// What airplane mode asks of the adapter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AirplaneHalf {
    /// The mode took hold: turn the adapter off if it is on, and remember
    /// that the mode did. An adapter that is off is not the mode's, whatever
    /// was remembered before: a new mode starts from what it finds.
    Hold,
    /// The mode was asked for again while it holds (the adapter was turned
    /// on meanwhile, or the first half was lost): as `Hold`, but an adapter
    /// that is off keeps what this mode remembers of it.
    HoldAgain,
    /// The mode was turned off: turn the adapter on again if the mode turned
    /// it off and it is still off.
    Release,
    /// The mode ended some other way (Wi-Fi was turned on): the adapter
    /// stays as it is, and nothing is remembered.
    Forget,
}

/// Airplane mode turned the adapter off.
#[derive(Clone, Copy, Debug)]
struct Held {
    /// A read has shown the adapter off since. Until one has, a read that
    /// still shows it on is the adapter being slow, not somebody turning it
    /// back on.
    seen_off: bool,
}

/// The pairing under way on its own thread.
struct PairRun {
    address: BtAddress,
    /// What `pair` returned, sent once when it did.
    result: Receiver<Result<(), BluetoothError>>,
}

/// The Bluetooth lane's provider.
pub struct BluetoothProvider {
    opener: BluetoothOpener,
    watcher: BluetoothWatcher,
    canceller: PairCanceller,
    backend: Option<Box<dyn Bluetooth>>,
    /// Set while airplane mode holds off an adapter that was on. It outlives
    /// a reconnect: the mode is the shell's, not the client's.
    airplane: Option<Held>,
    /// The one pairing that runs. It outlives a reconnect too: its thread
    /// has a client of its own.
    pairing: Option<PairRun>,
    /// Failures of pairings that ended, until the lane takes them.
    observed: Vec<(Expected, Failure)>,
    /// When the search this client started reaches [`SCAN_LIMIT`].
    scan_until: Option<Instant>,
    /// The lane's re-read flag, kept from [`Provider::watch`]: the pairing
    /// thread raises it when it ends.
    dirty: Option<Arc<AtomicBool>>,
}

impl std::fmt::Debug for BluetoothProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BluetoothProvider")
            .field("open", &self.backend.is_some())
            .finish_non_exhaustive()
    }
}

impl BluetoothProvider {
    /// A provider over `opener`, `watcher` and `canceller`; tests pass
    /// fakes.
    #[must_use]
    pub fn new(
        opener: BluetoothOpener,
        watcher: BluetoothWatcher,
        canceller: PairCanceller,
    ) -> Self {
        Self {
            opener,
            watcher,
            canceller,
            backend: None,
            airplane: None,
            pairing: None,
            observed: Vec::new(),
            scan_until: None,
            dirty: None,
        }
    }

    /// The provider over the system bus: `BluezBluetooth::connect_system` and
    /// `cuprita_core::bluez::watch`.
    #[must_use]
    pub fn system() -> Self {
        Self::new(
            Box::new(|| {
                cuprita_core::bluez::BluezBluetooth::connect_system()
                    .map(|client| Box::new(client) as Box<dyn Bluetooth>)
            }),
            Box::new(|dirty: Arc<AtomicBool>| {
                match cuprita_core::bluez::watch(move || dirty.store(true, Ordering::Release)) {
                    Ok(handle) => Some(Box::new(handle) as WatchGuard),
                    Err(err) => {
                        tracing::warn!(
                            kind = error_kind(&err),
                            "bluetooth: no change watcher; re-reading periodically"
                        );
                        None
                    }
                }
            }),
            Box::new(cuprita_core::bluez::cancel_pairing),
        )
    }

    fn backend(&mut self) -> Result<&mut Box<dyn Bluetooth>, Failure> {
        self.backend.as_mut().ok_or(Failure::Unreachable)
    }

    /// The adapter's `Powered` as it is now, not as the lane last read it;
    /// `None` when there is no adapter to read.
    fn powered_now(&mut self) -> Option<bool> {
        let snapshot = self.backend.as_mut()?.snapshot().ok()?;
        Some(snapshot.powered)
    }

    /// Takes the result of a pairing thread that ended. A failure is kept
    /// for the lane; a success is confirmed by the next read alone.
    fn collect_pairing(&mut self) {
        let Some(run) = &self.pairing else {
            return;
        };
        let failure = match run.result.try_recv() {
            Err(TryRecvError::Empty) => return,
            Ok(Ok(())) => None,
            Ok(Err(err)) => {
                tracing::info!(kind = error_kind(&err), "bluetooth: pairing failed");
                Some(failure_of(&err))
            }
            Err(TryRecvError::Disconnected) => {
                tracing::warn!("bluetooth: the pairing thread ended without a result");
                Some(Failure::Other)
            }
        };
        if let (Some(run), Some(failure)) = (self.pairing.take(), failure) {
            self.observed
                .push((Expected::BtPaired(run.address), failure));
        }
    }

    /// Starts the pairing of `address` on a thread of its own, over a client
    /// of its own. Asked again for the device already being paired it does
    /// nothing; any other device waits for that pairing to end.
    fn start_pairing(&mut self, address: &BtAddress) -> Result<(), Failure> {
        self.collect_pairing();
        match &self.pairing {
            Some(run) if run.address == *address => return Ok(()),
            Some(_) => return Err(Failure::Busy),
            None => {}
        }
        // The lane's own client is the one that will read the outcome.
        self.backend()?;
        let mut client = (self.opener)().map_err(|err| {
            tracing::info!(
                kind = error_kind(&err),
                "bluetooth: no client for the pairing"
            );
            failure_of(&err)
        })?;
        let (outcome, result) = mpsc::channel();
        let dirty = self.dirty.clone();
        let device = address.as_str().to_owned();
        let spawned = std::thread::Builder::new()
            .name(PAIR_THREAD.to_owned())
            .spawn(move || {
                let paired = client.pair(&device);
                drop(client);
                // Nobody waits any more when the lane has stopped.
                let _ = outcome.send(paired);
                if let Some(dirty) = dirty {
                    dirty.store(true, Ordering::Release);
                }
            });
        if let Err(err) = spawned {
            tracing::error!(%err, "bluetooth: the pairing thread did not start");
            return Err(Failure::Other);
        }
        self.pairing = Some(PairRun {
            address: address.clone(),
            result,
        });
        Ok(())
    }

    /// Withdraws the pairing of `address` when it is the one running.
    fn cancel_pairing(&mut self, address: &BtAddress) -> Result<(), BluetoothError> {
        self.collect_pairing();
        match &self.pairing {
            Some(run) if run.address == *address => (self.canceller)(address.as_str()),
            _ => Ok(()),
        }
    }

    /// Starts a search and arms its limit; a search already running is
    /// started again, which BlueZ takes as done, and its limit armed anew.
    fn start_scan(&mut self) -> Result<(), Failure> {
        let started = self.backend()?.set_discovering(true);
        if started.is_ok() {
            self.scan_until = Some(Instant::now() + SCAN_LIMIT);
        }
        started.map_err(|err| {
            tracing::info!(kind = error_kind(&err), "bluetooth: request failed");
            failure_of(&err)
        })
    }

    /// The step one half of airplane mode asks for, if any.
    fn airplane_step(&mut self, half: AirplaneHalf) -> Option<Action> {
        match half {
            AirplaneHalf::Hold | AirplaneHalf::HoldAgain => match self.powered_now() {
                // The mode's power-off. It is remembered when it is
                // performed, not here: a step that is refused remembers
                // nothing.
                Some(true) => Some(Action::SetBluetoothPowered(false)),
                // A new mode that finds the adapter off has nothing to put
                // back, whatever an older mode left remembered (its `Forget`
                // can be lost to a full queue).
                Some(false) if half == AirplaneHalf::Hold => {
                    self.airplane = None;
                    None
                }
                // Off under the same mode, or no adapter: as it is.
                Some(false) | None => None,
            },
            AirplaneHalf::Release => {
                // Only an adapter the mode turned off, and only while it is
                // still off: one that left has nothing to turn on.
                self.airplane.take()?;
                (self.powered_now() == Some(false)).then_some(Action::SetBluetoothPowered(true))
            }
            AirplaneHalf::Forget => {
                self.airplane = None;
                None
            }
        }
    }

    /// Ends what airplane mode remembers once the adapter is seen on after
    /// it was seen off: somebody turned it on.
    fn note_powered(&mut self, powered: bool) {
        let Some(held) = &mut self.airplane else {
            return;
        };
        if !powered {
            held.seen_off = true;
        } else if held.seen_off {
            self.airplane = None;
        }
    }
}

/// Cuprita's device kind as the shell's icon class.
fn icon_of(kind: DeviceKind) -> BtIcon {
    match kind {
        DeviceKind::Audio => BtIcon::Audio,
        DeviceKind::Input => BtIcon::Pointer,
        DeviceKind::Phone => BtIcon::Phone,
        DeviceKind::Computer => BtIcon::Computer,
        DeviceKind::Other => BtIcon::Other,
    }
}

/// One of Cuprita's devices as a shell row; `None` for an address outside the
/// grammar (the device is then not shown and cannot be named by a request).
fn row_of(device: &BluetoothDevice) -> Option<BtRow> {
    BtRow::new(
        &device.address,
        &device.name,
        icon_of(device.kind),
        device.paired,
        device.connected,
        device.trusted,
        device.battery,
    )
}

fn convert(snapshot: &BluetoothSnapshot) -> BtSection {
    BtSection::new(
        snapshot.powered,
        snapshot.discovering,
        snapshot.devices.iter().filter_map(row_of),
    )
}

/// A client error by kind; the detail is never shown or logged.
pub(super) fn failure_of(err: &BluetoothError) -> Failure {
    match err {
        BluetoothError::Unavailable => Failure::Unreachable,
        BluetoothError::Denied => Failure::Denied,
        BluetoothError::NotFound(_) => Failure::NotFound,
        BluetoothError::Busy => Failure::Busy,
        BluetoothError::Failed(_) => Failure::Other,
    }
}

/// A stable journal token for `err`, without its payload.
pub(super) fn error_kind(err: &BluetoothError) -> &'static str {
    match err {
        BluetoothError::Unavailable => "unavailable",
        BluetoothError::Denied => "denied",
        BluetoothError::NotFound(_) => "not-found",
        BluetoothError::Busy => "busy",
        BluetoothError::Failed(_) => "failed",
    }
}

impl Provider for BluetoothProvider {
    type State = BtSection;
    const WHAT: &'static str = "bluetooth";
    const SECTION: Section = Section::Bluetooth;
    type Request = Request;
    type Payload = bool;

    fn split(&mut self, request: Request) -> (Action, bool) {
        match request {
            Request::Action(action) => (action, false),
            // A half that asks for nothing is a re-read: it has no row, no
            // pending entry and no call. The payload marks the mode's own
            // power-off, so that only that one is remembered.
            Request::Airplane(half) => match self.airplane_step(half) {
                Some(action) => {
                    let holds = action == Action::SetBluetoothPowered(false);
                    (action, holds)
                }
                None => (Action::Refresh(Section::Bluetooth), false),
            },
        }
    }

    fn open(&mut self) -> Result<(), Failure> {
        let backend = (self.opener)().map_err(|err| {
            tracing::debug!(kind = error_kind(&err), "bluetooth: cannot open the client");
            failure_of(&err)
        })?;
        self.backend = Some(backend);
        Ok(())
    }

    fn close(&mut self) {
        self.backend = None;
        // BlueZ ends a search with the connection that started it.
        self.scan_until = None;
    }

    fn watch(&mut self, dirty: Arc<AtomicBool>) -> Option<WatchGuard> {
        self.dirty = Some(Arc::clone(&dirty));
        (self.watcher)(dirty)
    }

    fn read(&mut self) -> Result<BtSection, Failure> {
        let snapshot = self.backend()?.snapshot().map_err(|err| {
            tracing::debug!(kind = error_kind(&err), "bluetooth: snapshot failed");
            failure_of(&err)
        })?;
        self.note_powered(snapshot.powered);
        Ok(convert(&snapshot))
    }

    fn inventory(state: Option<&BtSection>) -> Inventory<'_> {
        Inventory {
            bluetooth: state,
            ..Inventory::default()
        }
    }

    fn perform(
        &mut self,
        step: &Step,
        holds: bool,
        _state: Option<&BtSection>,
    ) -> Result<(), Failure> {
        let result = match step {
            Step::SetBluetoothPowered(on) => {
                if holds && !*on {
                    self.airplane = Some(Held { seen_off: false });
                }
                self.backend()?.set_powered(*on)
            }
            Step::ConnectDevice(address) => self.backend()?.connect(address.as_str()),
            Step::DisconnectDevice(address) => self.backend()?.disconnect(address.as_str()),
            Step::ForgetDevice(address) => self.backend()?.forget(address.as_str()),
            Step::Pair(address) => return self.start_pairing(address),
            Step::CancelPair(address) => self.cancel_pairing(address),
            Step::Scan(Section::Bluetooth) => return self.start_scan(),
            other => {
                tracing::warn!(
                    step = super::step_kind(other),
                    "bluetooth: a step for another lane was dropped"
                );
                return Err(Failure::Other);
            }
        };
        result.map_err(|err| {
            tracing::info!(kind = error_kind(&err), "bluetooth: request failed");
            failure_of(&err)
        })
    }

    fn take_observed(&mut self) -> Vec<(Expected, Failure)> {
        self.collect_pairing();
        std::mem::take(&mut self.observed)
    }

    fn working(&self) -> Option<Expected> {
        self.pairing
            .as_ref()
            .map(|run| Expected::BtPaired(run.address.clone()))
    }

    fn deadline(&self) -> Option<Instant> {
        self.scan_until
    }

    fn expire(&mut self, now: Instant) {
        if self.scan_until.is_none_or(|due| due > now) {
            return;
        }
        self.scan_until = None;
        let Some(backend) = self.backend.as_mut() else {
            return;
        };
        if let Err(err) = backend.set_discovering(false) {
            // An adapter turned off meanwhile has no search left to stop.
            tracing::debug!(
                kind = error_kind(&err),
                "bluetooth: the search was not stopped"
            );
        }
    }

    fn settled(&mut self, resolution: &Resolution) {
        // An adapter the mode could not turn off was not turned off by the
        // mode: there is nothing to put back. Once it was seen off the mode
        // did turn it off, and a later power-off that fails (the person's
        // own, or one that only timed out) changes nothing of that.
        if let Resolution::Failed(Expected::BtPowered(false), _) = resolution {
            if self.airplane.is_some_and(|held| !held.seen_off) {
                self.airplane = None;
            }
        }
    }

    fn event(state: Service<BtSection>) -> ConnectivityEvent {
        ConnectivityEvent::Bluetooth(state)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use cuprita_core::fake::FakeBluetooth;
    use std::collections::VecDeque;
    use std::sync::mpsc::{self, Receiver, Sender};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    /// The longest a gated `pair` blocks when its test forgets it.
    const GATE_WAIT: Duration = Duration::from_secs(10);
    const HEADPHONES: &str = "AA:BB:CC:00:00:01";
    const PHONE: &str = "AA:BB:CC:00:00:02";

    /// Every call the provider made into the client.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(crate) enum BtCall {
        Snapshot,
        SetPowered(bool),
        SetDiscovering(bool),
        Pair(String),
        Connect(String),
        Disconnect(String),
        Forget(String),
        /// The canceller, not the client: `cancel_pairing` in production.
        CancelPairing(String),
    }

    /// What a test controls about the recording client.
    #[derive(Default)]
    pub(crate) struct BtScript {
        pub(crate) calls: Vec<BtCall>,
        /// Errors the next commands (not snapshots) return, in order.
        pub(crate) fail_next: VecDeque<BluetoothError>,
        /// While set, every call answers `Unavailable`.
        pub(crate) gone: bool,
        /// Taken by the next `pair`, which then blocks until the test sends
        /// on it or drops its sender: a pairing that waits for the person.
        pub(crate) pair_gate: Option<Receiver<()>>,
    }

    pub(crate) type Script = Arc<Mutex<BtScript>>;

    /// `FakeBluetooth` behind a recorder, shared across reconnects.
    pub(crate) struct Recording {
        fake: Arc<Mutex<FakeBluetooth>>,
        script: Script,
    }

    impl Recording {
        fn note(&self, call: BtCall) -> Result<(), BluetoothError> {
            let mut script = self.script.lock().expect("script");
            script.calls.push(call.clone());
            if script.gone {
                return Err(BluetoothError::Unavailable);
            }
            if call != BtCall::Snapshot {
                if let Some(err) = script.fail_next.pop_front() {
                    return Err(err);
                }
            }
            Ok(())
        }

        fn fake(&self) -> std::sync::MutexGuard<'_, FakeBluetooth> {
            self.fake.lock().expect("fake")
        }
    }

    impl Bluetooth for Recording {
        fn snapshot(&mut self) -> Result<BluetoothSnapshot, BluetoothError> {
            self.note(BtCall::Snapshot)?;
            self.fake().snapshot()
        }
        fn set_powered(&mut self, on: bool) -> Result<(), BluetoothError> {
            self.note(BtCall::SetPowered(on))?;
            self.fake().set_powered(on)
        }
        fn set_discovering(&mut self, on: bool) -> Result<(), BluetoothError> {
            self.note(BtCall::SetDiscovering(on))?;
            self.fake().set_discovering(on)
        }
        fn pair(&mut self, address: &str) -> Result<(), BluetoothError> {
            self.note(BtCall::Pair(address.to_owned()))?;
            let gate = self.script.lock().expect("script").pair_gate.take();
            if let Some(gate) = gate {
                let _ = gate.recv_timeout(GATE_WAIT);
            }
            self.fake().pair(address)
        }
        fn connect(&mut self, address: &str) -> Result<(), BluetoothError> {
            self.note(BtCall::Connect(address.to_owned()))?;
            self.fake().connect(address)
        }
        fn disconnect(&mut self, address: &str) -> Result<(), BluetoothError> {
            self.note(BtCall::Disconnect(address.to_owned()))?;
            self.fake().disconnect(address)
        }
        fn forget(&mut self, address: &str) -> Result<(), BluetoothError> {
            self.note(BtCall::Forget(address.to_owned()))?;
            self.fake().forget(address)
        }
    }

    /// A provider over a recording `FakeBluetooth::scripted()`.
    pub(crate) fn recording(script: &Script) -> BluetoothProvider {
        recording_over(script, Arc::new(Mutex::new(FakeBluetooth::scripted())))
    }

    /// [`recording`] over a fake the test keeps a hand on.
    pub(crate) fn recording_over(
        script: &Script,
        fake: Arc<Mutex<FakeBluetooth>>,
    ) -> BluetoothProvider {
        let opener_script = Arc::clone(script);
        let opener: BluetoothOpener = Box::new(move || {
            if opener_script.lock().expect("script").gone {
                return Err(BluetoothError::Unavailable);
            }
            Ok(Box::new(Recording {
                fake: Arc::clone(&fake),
                script: Arc::clone(&opener_script),
            }) as Box<dyn Bluetooth>)
        });
        let watcher: BluetoothWatcher = Box::new(|_dirty| Some(Box::new(()) as WatchGuard));
        let cancel_script = Arc::clone(script);
        let canceller: PairCanceller = Box::new(move |address| {
            let mut script = cancel_script.lock().expect("script");
            script.calls.push(BtCall::CancelPairing(address.to_owned()));
            Ok(())
        });
        BluetoothProvider::new(opener, watcher, canceller)
    }

    fn opened(script: &Script) -> BluetoothProvider {
        let mut provider = recording(script);
        provider.open().expect("opens");
        provider
    }

    fn address(raw: &str) -> BtAddress {
        BtAddress::parse(raw).expect("address")
    }

    #[test]
    fn the_scripted_snapshot_becomes_a_section() {
        let script = Script::default();
        let mut provider = opened(&script);

        let section = provider.read().expect("reads");

        assert!(section.powered());
        assert!(!section.discovering());
        let headphones = section
            .row(&address("AA:BB:CC:00:00:01"))
            .expect("headphones");
        assert_eq!(headphones.icon(), BtIcon::Audio);
        assert!(headphones.paired());
        assert_eq!(headphones.battery(), Some(80));
        assert!(section.row(&address("AA:BB:CC:00:00:02")).is_some());
    }

    #[test]
    fn a_device_with_a_hostile_address_is_dropped() {
        let device = |address: &str| BluetoothDevice {
            address: address.to_owned(),
            name: "x\u{0}y".to_owned(),
            kind: DeviceKind::Input,
            paired: true,
            connected: false,
            trusted: false,
            battery: Some(200),
        };
        assert!(row_of(&device("not an address")).is_none());
        assert!(row_of(&device("")).is_none());
        let row = row_of(&device("aa:bb:cc:dd:ee:ff")).expect("kept");
        assert_eq!(row.address().as_str(), "AA:BB:CC:DD:EE:FF");
        assert_eq!(row.battery(), Some(100));
        assert_eq!(row.icon(), BtIcon::Pointer);
        assert!(!row.alias().contains('\u{0}'));
    }

    /// What a half asks for; the step is not performed.
    fn half(provider: &mut BluetoothProvider, half: AirplaneHalf) -> Action {
        provider.split(Request::Airplane(half)).0
    }

    /// A half taken to its end as the lane does: split, then performed.
    fn run(provider: &mut BluetoothProvider, half: AirplaneHalf) -> Action {
        let (action, payload) = provider.split(Request::Airplane(half));
        if let Action::SetBluetoothPowered(on) = action {
            provider
                .perform(&Step::SetBluetoothPowered(on), payload, None)
                .expect("performed");
            provider.read().expect("reads");
        }
        action
    }

    /// The person's own switch.
    fn switch(provider: &mut BluetoothProvider, on: bool) {
        provider
            .perform(&Step::SetBluetoothPowered(on), false, None)
            .expect("switched");
        provider.read().expect("reads");
    }

    #[test]
    fn a_new_mode_over_an_adapter_that_is_off_forgets_an_older_one() {
        // A mode turned the adapter off and ended with its `Forget` lost.
        let script = Script::default();
        let mut provider = opened(&script);
        assert_eq!(run(&mut provider, AirplaneHalf::Hold), OFF);
        // The next mode finds the adapter off: nothing to put back.
        assert_eq!(run(&mut provider, AirplaneHalf::Hold), NOTHING);
        assert_eq!(run(&mut provider, AirplaneHalf::Release), NOTHING);

        // The same mode asked for again keeps what it remembers.
        let script = Script::default();
        let mut provider = opened(&script);
        assert_eq!(run(&mut provider, AirplaneHalf::Hold), OFF);
        assert_eq!(run(&mut provider, AirplaneHalf::HoldAgain), NOTHING);
        assert_eq!(run(&mut provider, AirplaneHalf::Release), ON);

        // Asked for again over an adapter somebody turned on: off again, and
        // put back when the mode ends.
        let script = Script::default();
        let mut provider = opened(&script);
        assert_eq!(run(&mut provider, AirplaneHalf::Hold), OFF);
        switch(&mut provider, true);
        assert_eq!(run(&mut provider, AirplaneHalf::HoldAgain), OFF);
        assert_eq!(run(&mut provider, AirplaneHalf::Release), ON);
    }

    #[test]
    fn a_half_that_was_not_performed_remembers_nothing() {
        let script = Script::default();
        let mut provider = opened(&script);
        // The step the half asked for was refused: it never ran.
        assert_eq!(half(&mut provider, AirplaneHalf::Hold), OFF);
        // The person turns the adapter off; the mode ends.
        switch(&mut provider, false);
        assert_eq!(run(&mut provider, AirplaneHalf::Release), NOTHING);
    }

    #[test]
    fn a_power_off_that_failed_ends_only_a_memory_that_never_saw_it_off() {
        // The mode's own power-off was refused: nothing was turned off.
        let script = Script::default();
        let mut provider = opened(&script);
        let (_, payload) = provider.split(Request::Airplane(AirplaneHalf::Hold));
        script
            .lock()
            .expect("script")
            .fail_next
            .push_back(BluetoothError::Denied);
        assert_eq!(
            provider.perform(&Step::SetBluetoothPowered(false), payload, None),
            Err(Failure::Denied)
        );
        provider.settled(&Resolution::Failed(
            Expected::BtPowered(false),
            Failure::Denied,
        ));
        switch(&mut provider, false);
        assert_eq!(run(&mut provider, AirplaneHalf::Release), NOTHING);

        // The mode turned it off and it was seen off; a later power-off that
        // fails (the person's own, or a timeout) changes nothing of that.
        let script = Script::default();
        let mut provider = opened(&script);
        assert_eq!(run(&mut provider, AirplaneHalf::Hold), OFF);
        provider.settled(&Resolution::Failed(
            Expected::BtPowered(false),
            Failure::Timeout,
        ));
        assert_eq!(run(&mut provider, AirplaneHalf::Release), ON);
    }

    const NOTHING: Action = Action::Refresh(Section::Bluetooth);
    const OFF: Action = Action::SetBluetoothPowered(false);
    const ON: Action = Action::SetBluetoothPowered(true);

    #[test]
    fn airplane_turns_off_an_adapter_that_is_on_and_puts_it_back() {
        let script = Script::default();
        let mut provider = opened(&script);
        assert_eq!(run(&mut provider, AirplaneHalf::Hold), OFF);
        assert_eq!(run(&mut provider, AirplaneHalf::Release), ON);
        // Put back once: nothing is remembered after.
        switch(&mut provider, false);
        assert_eq!(run(&mut provider, AirplaneHalf::Release), NOTHING);
    }

    #[test]
    fn airplane_leaves_alone_an_adapter_that_was_off_or_is_not_there() {
        let script = Script::default();
        let mut provider = opened(&script);
        provider
            .perform(&Step::SetBluetoothPowered(false), false, None)
            .expect("off");
        // Off before the mode: not the mode's, also when the lane has not
        // read since (the step reads the adapter itself).
        assert_eq!(half(&mut provider, AirplaneHalf::Hold), NOTHING);
        assert_eq!(half(&mut provider, AirplaneHalf::Release), NOTHING);
        // No adapter, or no client at all.
        script.lock().expect("script").gone = true;
        assert_eq!(half(&mut provider, AirplaneHalf::Hold), NOTHING);
        provider.close();
        assert_eq!(half(&mut provider, AirplaneHalf::Hold), NOTHING);
        assert_eq!(half(&mut provider, AirplaneHalf::Release), NOTHING);
    }

    #[test]
    fn what_airplane_remembers_of_the_adapter_ends_with_the_mode_or_a_hand() {
        // The mode ended some other way.
        let script = Script::default();
        let mut provider = opened(&script);
        assert_eq!(run(&mut provider, AirplaneHalf::Hold), OFF);
        assert_eq!(run(&mut provider, AirplaneHalf::Forget), NOTHING);
        assert_eq!(run(&mut provider, AirplaneHalf::Release), NOTHING);

        // Somebody turned the adapter on, then off again: it is theirs.
        let script = Script::default();
        let mut provider = opened(&script);
        assert_eq!(run(&mut provider, AirplaneHalf::Hold), OFF);
        switch(&mut provider, true);
        switch(&mut provider, false);
        assert_eq!(run(&mut provider, AirplaneHalf::Release), NOTHING);

        // A read that still shows it on before it is seen off is the adapter
        // being slow, not a hand.
        let script = Script::default();
        let mut provider = opened(&script);
        let (_, holds) = provider.split(Request::Airplane(AirplaneHalf::Hold));
        script
            .lock()
            .expect("script")
            .fail_next
            .push_back(BluetoothError::Busy);
        let _ = provider.perform(&Step::SetBluetoothPowered(false), holds, None);
        provider.read().expect("reads");
        switch(&mut provider, false);
        assert_eq!(run(&mut provider, AirplaneHalf::Release), ON);
    }

    /// Makes the next `pair` block until the sender is used or dropped.
    pub(crate) fn gate_pairing(script: &Script) -> Sender<()> {
        let (release, gate) = mpsc::channel();
        script.lock().expect("script").pair_gate = Some(gate);
        release
    }

    fn calls(script: &Script) -> Vec<BtCall> {
        script.lock().expect("script").calls.clone()
    }

    fn pair(provider: &mut BluetoothProvider, device: &str) -> Result<(), Failure> {
        provider.perform(&Step::Pair(address(device)), false, None)
    }

    /// Waits for the pairing thread to end; what the provider observed of it.
    fn pairing_ends(provider: &mut BluetoothProvider) -> Vec<(Expected, Failure)> {
        let deadline = Instant::now() + GATE_WAIT;
        let mut observed = Vec::new();
        loop {
            observed.extend(provider.take_observed());
            if provider.working().is_none() {
                return observed;
            }
            assert!(Instant::now() < deadline, "the pairing never ended");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn paired(provider: &mut BluetoothProvider, device: &str) -> bool {
        let section = provider.read().expect("reads");
        section.row(&address(device)).expect("the row").paired()
    }

    #[test]
    fn a_pairing_runs_on_a_thread_of_its_own() {
        let script = Script::default();
        let mut provider = opened(&script);
        let release = gate_pairing(&script);

        // The step returns while `pair` still blocks.
        pair(&mut provider, PHONE).expect("started");
        assert_eq!(provider.working(), Some(Expected::BtPaired(address(PHONE))));
        // The lane's own client keeps reading meanwhile.
        assert!(!paired(&mut provider, PHONE));
        assert!(provider.take_observed().is_empty());

        drop(release);
        // A pairing that worked is confirmed by what is read, not reported.
        assert_eq!(pairing_ends(&mut provider), Vec::new());
        assert!(paired(&mut provider, PHONE));
        assert!(calls(&script).contains(&BtCall::Pair(PHONE.to_owned())));
    }

    #[test]
    fn a_pairing_that_fails_is_observed_by_kind() {
        let script = Script::default();
        let mut provider = opened(&script);
        script
            .lock()
            .expect("script")
            .fail_next
            .push_back(BluetoothError::Denied);

        pair(&mut provider, PHONE).expect("started");

        assert_eq!(
            pairing_ends(&mut provider),
            vec![(Expected::BtPaired(address(PHONE)), Failure::Denied)]
        );
        assert!(!paired(&mut provider, PHONE));
    }

    #[test]
    fn one_pairing_runs_at_a_time() {
        let script = Script::default();
        let mut provider = opened(&script);
        let release = gate_pairing(&script);
        pair(&mut provider, PHONE).expect("started");

        // Asked again for the same device: the one pairing goes on.
        pair(&mut provider, PHONE).expect("the same pairing");
        // Another device waits its turn.
        assert_eq!(pair(&mut provider, HEADPHONES), Err(Failure::Busy));

        drop(release);
        pairing_ends(&mut provider);
        let pairs = |script: &Script| {
            calls(script)
                .iter()
                .filter(|call| matches!(call, BtCall::Pair(_)))
                .count()
        };
        assert_eq!(pairs(&script), 1);
        // The turn is free once the first ended.
        pair(&mut provider, HEADPHONES).expect("started");
        pairing_ends(&mut provider);
        assert_eq!(pairs(&script), 2);
    }

    #[test]
    fn a_pairing_with_no_client_of_its_own_fails_at_once() {
        let script = Script::default();
        let mut provider = recording(&script);
        // The lane's client is not open.
        assert_eq!(pair(&mut provider, PHONE), Err(Failure::Unreachable));
        provider.open().expect("opens");
        // The lane's client is open, a second one cannot be.
        script.lock().expect("script").gone = true;
        assert_eq!(pair(&mut provider, PHONE), Err(Failure::Unreachable));
        assert_eq!(provider.working(), None);
        assert!(!calls(&script)
            .iter()
            .any(|call| matches!(call, BtCall::Pair(_))));
    }

    #[test]
    fn cancel_pair_reaches_cancel_pairing() {
        let script = Script::default();
        let mut provider = opened(&script);
        let release = gate_pairing(&script);
        pair(&mut provider, PHONE).expect("started");

        provider
            .perform(&Step::CancelPair(address(PHONE)), false, None)
            .expect("cancelled");

        assert!(calls(&script).contains(&BtCall::CancelPairing(PHONE.to_owned())));
        drop(release);
        pairing_ends(&mut provider);
    }

    #[test]
    fn a_cancel_with_no_pairing_of_that_device_running_does_nothing() {
        let script = Script::default();
        let mut provider = opened(&script);
        let cancelled = |script: &Script| {
            calls(script)
                .iter()
                .any(|call| matches!(call, BtCall::CancelPairing(_)))
        };

        provider
            .perform(&Step::CancelPair(address(PHONE)), false, None)
            .expect("nothing to cancel");
        assert!(!cancelled(&script));

        // A pairing runs, of another device.
        let release = gate_pairing(&script);
        pair(&mut provider, PHONE).expect("started");
        provider
            .perform(&Step::CancelPair(address(HEADPHONES)), false, None)
            .expect("nothing to cancel");
        assert!(!cancelled(&script));

        // A pairing that ended is not running.
        drop(release);
        pairing_ends(&mut provider);
        provider
            .perform(&Step::CancelPair(address(PHONE)), false, None)
            .expect("nothing to cancel");
        assert!(!cancelled(&script));
    }

    #[test]
    fn forget_reaches_the_client() {
        let script = Script::default();
        let mut provider = opened(&script);

        provider
            .perform(&Step::ForgetDevice(address(HEADPHONES)), false, None)
            .expect("forgotten");

        let section = provider.read().expect("reads");
        assert!(section.row(&address(HEADPHONES)).is_none());
        assert!(calls(&script).contains(&BtCall::Forget(HEADPHONES.to_owned())));
    }

    fn scan(provider: &mut BluetoothProvider) {
        provider
            .perform(&Step::Scan(Section::Bluetooth), false, None)
            .expect("searching");
    }

    #[test]
    fn a_scan_stops_after_its_limit() {
        let script = Script::default();
        let mut provider = opened(&script);
        assert_eq!(provider.deadline(), None);

        let before = Instant::now();
        scan(&mut provider);
        let after = Instant::now();

        assert!(provider.read().expect("reads").discovering());
        let due = provider.deadline().expect("a limit is armed");
        assert_eq!(SCAN_LIMIT, Duration::from_secs(60));
        assert!(before + SCAN_LIMIT <= due && due <= after + SCAN_LIMIT);

        // Not yet.
        provider.expire(due - Duration::from_millis(1));
        assert!(provider.read().expect("reads").discovering());
        assert_eq!(provider.deadline(), Some(due));

        // The limit: the lane stops the search, once.
        provider.expire(due);
        assert!(!provider.read().expect("reads").discovering());
        assert_eq!(provider.deadline(), None);
        provider.expire(due + SCAN_LIMIT);
        let searches: Vec<BtCall> = calls(&script)
            .into_iter()
            .filter(|call| matches!(call, BtCall::SetDiscovering(_)))
            .collect();
        assert_eq!(
            searches,
            vec![BtCall::SetDiscovering(true), BtCall::SetDiscovering(false)]
        );
    }

    #[test]
    fn a_second_scan_arms_the_limit_again() {
        let script = Script::default();
        let mut provider = opened(&script);
        scan(&mut provider);
        let first = provider.deadline().expect("armed");
        std::thread::sleep(Duration::from_millis(5));

        scan(&mut provider);

        assert!(provider.deadline().expect("armed") > first);
        // The first limit no longer stops anything.
        provider.expire(first);
        assert!(provider.read().expect("reads").discovering());
    }

    #[test]
    fn a_scan_that_did_not_start_arms_nothing_and_a_closed_client_ends_its_limit() {
        let script = Script::default();
        let mut provider = opened(&script);
        script
            .lock()
            .expect("script")
            .fail_next
            .push_back(BluetoothError::Busy);
        assert_eq!(
            provider.perform(&Step::Scan(Section::Bluetooth), false, None),
            Err(Failure::Busy)
        );
        assert_eq!(provider.deadline(), None);

        // BlueZ ends a search with the connection that started it.
        scan(&mut provider);
        provider.close();
        assert_eq!(provider.deadline(), None);
    }

    #[test]
    fn each_step_reaches_its_own_call_and_another_lanes_reaches_none() {
        let script = Script::default();
        let mut provider = opened(&script);
        let section = provider.read().expect("reads");
        let headphones = address("AA:BB:CC:00:00:01");

        provider
            .perform(
                &Step::ConnectDevice(headphones.clone()),
                false,
                Some(&section),
            )
            .expect("connects");
        provider
            .perform(&Step::DisconnectDevice(headphones), false, Some(&section))
            .expect("disconnects");
        provider
            .perform(&Step::SetBluetoothPowered(false), false, Some(&section))
            .expect("powers off");
        assert_eq!(
            provider.perform(&Step::SetWifiEnabled(true), false, Some(&section)),
            Err(Failure::Other)
        );

        let calls = script.lock().expect("script").calls.clone();
        assert_eq!(
            calls,
            vec![
                BtCall::Snapshot,
                BtCall::Connect("AA:BB:CC:00:00:01".to_owned()),
                BtCall::Disconnect("AA:BB:CC:00:00:01".to_owned()),
                BtCall::SetPowered(false),
            ]
        );
    }

    #[test]
    fn client_errors_map_by_kind() {
        assert_eq!(
            failure_of(&BluetoothError::Unavailable),
            Failure::Unreachable
        );
        assert_eq!(failure_of(&BluetoothError::Denied), Failure::Denied);
        assert_eq!(
            failure_of(&BluetoothError::NotFound(String::new())),
            Failure::NotFound
        );
        assert_eq!(failure_of(&BluetoothError::Busy), Failure::Busy);
        assert_eq!(
            failure_of(&BluetoothError::pairing_cancelled()),
            Failure::Other
        );
    }
}
