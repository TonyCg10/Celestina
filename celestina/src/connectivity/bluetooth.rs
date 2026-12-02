//! The Bluetooth provider: BlueZ read through Cuprita's client
//! (`cuprita_core::bluez::BluezBluetooth`) behind `Box<dyn Bluetooth>`,
//! adapted into the shell's bounded [`BtSection`] (CEL-2-F, decisions D2-D6,
//! D10).
//!
//! Driven by the lane loop in `super` ([`super::Provider`]). Of the client's
//! commands only four are ever called: `snapshot`, `set_powered`, `connect`
//! and `disconnect`, the last two only for a device the last inventory shows
//! paired ([`validate`] refuses the rest). `set_discovering`, `pair` and
//! `forget` have no step that reaches them, and no pairing agent is
//! registered.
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
use std::sync::Arc;

use celestina_shell::connectivity::{
    Action, BtIcon, BtRow, BtSection, Expected, Failure, Inventory, Resolution, Section, Service,
    Step,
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

/// The Bluetooth lane's provider.
pub struct BluetoothProvider {
    opener: BluetoothOpener,
    watcher: BluetoothWatcher,
    backend: Option<Box<dyn Bluetooth>>,
    /// Set while airplane mode holds off an adapter that was on. It outlives
    /// a reconnect: the mode is the shell's, not the client's.
    airplane: Option<Held>,
}

impl std::fmt::Debug for BluetoothProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BluetoothProvider")
            .field("open", &self.backend.is_some())
            .finish_non_exhaustive()
    }
}

impl BluetoothProvider {
    /// A provider over `opener` and `watcher`; tests pass fakes.
    #[must_use]
    pub fn new(opener: BluetoothOpener, watcher: BluetoothWatcher) -> Self {
        Self {
            opener,
            watcher,
            backend: None,
            airplane: None,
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
    }

    fn watch(&mut self, dirty: Arc<AtomicBool>) -> Option<WatchGuard> {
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
        Vec::new()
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
    use celestina_shell::connectivity::BtAddress;
    use cuprita_core::fake::FakeBluetooth;
    use std::collections::VecDeque;
    use std::sync::Mutex;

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
    }

    /// What a test controls about the recording client.
    #[derive(Default)]
    pub(crate) struct BtScript {
        pub(crate) calls: Vec<BtCall>,
        /// Errors the next commands (not snapshots) return, in order.
        pub(crate) fail_next: VecDeque<BluetoothError>,
        /// While set, every call answers `Unavailable`.
        pub(crate) gone: bool,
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
        BluetoothProvider::new(opener, watcher)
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

    #[test]
    fn only_power_connect_and_disconnect_reach_the_client() {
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
