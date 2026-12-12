//! The Bluetooth section (plan CUP-4, unit R3): the adapter switch, the
//! search, the devices with their connect and disconnect buttons and their
//! menu, and the pairing agent's dialog. The domain is `cuprita-core`'s
//! `Bluetooth` trait and its agent state machine; the calls run on the
//! section's own worker (`worker`), which answers each batch of commands
//! with a fresh read.
//!
//! The pairing agent asks through the window's modal (`pairing`): one request
//! at a time, answered once, and a PIN lives in a wiping field from the first
//! key to the answer. Nothing here prints a request, a device's code or a
//! PIN.

use std::{
    sync::{
        mpsc::{channel, Sender},
        Arc, Mutex, PoisonError,
    },
    thread,
    time::{Duration, Instant},
};

use celestina_app::{
    Key, MenuItem, MenuItemKind, Notice, NoticeKind, SecretInput, UiEvent, View, ViewCx,
};
use cuprita_core::{
    agent::{AgentAnswer, AgentRequest},
    error::BluetoothError,
    model::{BluetoothDevice, BluetoothSnapshot},
};

use crate::{
    app::Message,
    copy,
    fake::Mode,
    section::{Reaction, SectionMessage, SectionView},
    worker::{Start, Workers},
};

pub mod pairing;
mod view;
pub mod worker;

#[cfg(test)]
mod tests;

use pairing::{Pairing, Press};
pub use worker::Msg;
use worker::{Canceller, Change, Command, Engine, Port, Request, Wiring};

/// The key of the adapter's switch.
pub fn power_key() -> Key {
    Key::named("cuprita-bt-power")
}

/// The key of the button that starts and stops the search.
pub fn search_key() -> Key {
    Key::named("cuprita-bt-search")
}

/// The key of the retry button of the error state.
pub fn retry_key() -> Key {
    Key::named("cuprita-bt-retry")
}

/// The key of the card that holds the device rows: what Menu and Shift+F10
/// look for the focus inside of.
pub fn devices_key() -> Key {
    Key::indexed("cuprita-bt-card", 1)
}

/// A device's number in keys: FNV-1a of its address, so a key names the
/// same device however the list is ordered.
fn device_id(address: &str) -> u64 {
    address
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        })
}

/// The key of a device's row.
pub fn row_key(address: &str) -> Key {
    Key::indexed("cuprita-bt-device", device_id(address))
}

/// The key of a device's pair, connect or disconnect button.
pub fn action_key(address: &str) -> Key {
    Key::indexed("cuprita-bt-action", device_id(address))
}

/// The key of a device's button that opens its menu.
pub fn more_key(address: &str) -> Key {
    Key::indexed("cuprita-bt-more", device_id(address))
}

/// How long the first read may take before the section gives up and offers
/// to try again.
pub const FIRST_READ_DEADLINE: Duration = Duration::from_secs(10);

/// What the section shows: the last good read with its own edits laid over
/// it, or the error that replaced it.
#[derive(Debug, Default)]
pub struct State {
    snapshot: Option<BluetoothSnapshot>,
    error: Option<BluetoothError>,
    /// Which worker the section listens to; an answer of another is stale.
    epoch: u64,
    next_seq: u64,
    pending: Vec<Pending>,
    /// The device being paired from here, by address.
    pairing: Option<String>,
    /// Since when nothing has been read (the first frame that saw it).
    waiting_since: Option<Instant>,
    /// Why the connection is not fully served, if it is not.
    watch: Option<BluetoothError>,
    /// The last failure said in a notice, so a burst says it once.
    last_notice: Option<BluetoothError>,
}

/// An edit the worker has not answered yet.
#[derive(Debug)]
struct Pending {
    seq: u64,
    edit: Edit,
}

#[derive(Debug)]
enum Edit {
    Powered(bool),
    Discovering(bool),
    /// A command on the device at this address.
    Device(String),
}

impl State {
    pub fn new() -> State {
        State::default()
    }

    /// Nothing has been read yet.
    pub fn loading(&self) -> bool {
        self.snapshot.is_none() && self.error.is_none()
    }

    /// The failure that replaces the section, if any.
    pub fn error(&self) -> Option<&BluetoothError> {
        self.error.as_ref()
    }

    /// Why the connection is not fully served, if it is not.
    pub fn watch_error(&self) -> Option<&BluetoothError> {
        self.watch.as_ref()
    }

    /// Back to nothing read; the error and the wait start over.
    fn wait(&mut self) {
        self.error = None;
        self.snapshot = None;
        self.pending.clear();
        self.pairing = None;
        self.waiting_since = None;
        self.watch = None;
    }

    /// A worker starts: its answers are the only ones that count from now.
    fn restart(&mut self) -> u64 {
        self.epoch += 1;
        self.wait();
        self.last_notice = None;
        self.epoch
    }

    /// The section cannot reach its worker or the backend.
    fn fail(&mut self, error: BluetoothError) {
        self.error = Some(error);
        self.snapshot = None;
        self.pending.clear();
        self.pairing = None;
    }

    /// A frame at `now`: gives up when the first read takes longer than
    /// [`FIRST_READ_DEADLINE`]. True while it is still waiting.
    pub fn expire(&mut self, now: Instant) -> bool {
        if !self.loading() {
            self.waiting_since = None;
            return false;
        }
        let since = *self.waiting_since.get_or_insert(now);
        if now.saturating_duration_since(since) >= FIRST_READ_DEADLINE {
            self.fail(BluetoothError::Unavailable);
            return false;
        }
        true
    }

    /// Takes a worker's message; the failure of a change, which the section
    /// says in a notice, comes back (once per failure until a read
    /// succeeds). The messages that are not a read are the page's.
    pub fn apply(&mut self, msg: Msg) -> Option<BluetoothError> {
        match msg {
            Msg::Loaded {
                epoch,
                applied,
                result,
                watch,
            } => {
                if epoch != self.epoch {
                    return None;
                }
                self.watch = watch;
                match result {
                    Ok(snapshot) => {
                        self.pending.retain(|p| p.seq > applied);
                        self.snapshot = Some(snapshot);
                        self.error = None;
                        self.last_notice = None;
                    }
                    Err(error) => self.fail(error),
                }
                None
            }
            Msg::Failed { epoch, error } => {
                if epoch != self.epoch || self.last_notice.as_ref() == Some(&error) {
                    return None;
                }
                self.last_notice = Some(error.clone());
                Some(error)
            }
            Msg::Lost { epoch } => {
                if epoch == self.epoch {
                    self.fail(BluetoothError::Unavailable);
                }
                None
            }
            Msg::PairEnded { .. }
            | Msg::Forgotten { .. }
            | Msg::Agent { .. }
            | Msg::CancelDone { .. } => None,
        }
    }

    /// The number of the next change the section sends.
    fn issue(&mut self) -> u64 {
        self.next_seq += 1;
        self.next_seq
    }

    /// Remembers an edit until an answer includes it.
    fn note(&mut self, edit: Edit) -> u64 {
        let seq = self.issue();
        // A newer switch of the same kind replaces the older one.
        self.pending.retain(|p| {
            !matches!(
                (&p.edit, &edit),
                (Edit::Powered(_), Edit::Powered(_)) | (Edit::Discovering(_), Edit::Discovering(_))
            )
        });
        self.pending.push(Pending { seq, edit });
        seq
    }

    /// Whether the adapter is on, as shown.
    pub fn powered(&self) -> bool {
        let edited = self.pending.iter().rev().find_map(|p| match p.edit {
            Edit::Powered(on) => Some(on),
            _ => None,
        });
        edited.unwrap_or_else(|| self.snapshot.as_ref().is_some_and(|s| s.powered))
    }

    /// Whether a search is running, as shown. An adapter that is off
    /// searches for nothing.
    pub fn discovering(&self) -> bool {
        let edited = self.pending.iter().rev().find_map(|p| match p.edit {
            Edit::Discovering(on) => Some(on),
            _ => None,
        });
        self.powered()
            && edited.unwrap_or_else(|| self.snapshot.as_ref().is_some_and(|s| s.discovering))
    }

    /// The devices as the backend lists them (an adapter that is off lists
    /// none).
    pub fn devices(&self) -> Vec<BluetoothDevice> {
        if !self.powered() {
            return Vec::new();
        }
        self.snapshot
            .as_ref()
            .map_or_else(Vec::new, |s| s.devices.clone())
    }

    /// The device at `address`, as listed.
    pub fn device(&self, address: &str) -> Option<BluetoothDevice> {
        self.devices().into_iter().find(|d| d.address == address)
    }

    /// A command on the device at `address` has not been answered yet.
    pub fn busy(&self, address: &str) -> bool {
        self.pairing.as_deref() == Some(address)
            || self
                .pending
                .iter()
                .any(|p| matches!(&p.edit, Edit::Device(a) if a == address))
    }

    /// The device being paired from here, if any.
    pub fn pairing(&self) -> Option<&str> {
        self.pairing.as_deref()
    }

    /// What the top bar says after the title.
    pub fn status(&self) -> Option<String> {
        if self.error.is_some() {
            return Some(copy::BLUETOOTH_UNAVAILABLE_STATUS.to_owned());
        }
        self.snapshot.as_ref()?;
        if !self.powered() {
            return Some(copy::BLUETOOTH_OFF_STATUS.to_owned());
        }
        let connected = self.devices().iter().filter(|d| d.connected).count();
        Some(if connected == 0 {
            copy::BLUETOOTH_ON_STATUS.to_owned()
        } else {
            copy::connected_status(connected)
        })
    }
}

/// A choice the open menu offers.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Pick {
    Pair(String),
    Connect(String),
    Disconnect(String),
    Forget(String),
}

#[derive(Debug)]
struct OpenMenu {
    anchor: Key,
    picks: Vec<Pick>,
}

/// The way to the section's worker. Dropping it stops the worker.
#[derive(Debug)]
pub struct Link {
    commands: Sender<Command>,
}

impl Link {
    pub fn new(commands: Sender<Command>) -> Link {
        Link { commands }
    }

    fn send(&self, command: Command) -> bool {
        self.commands.send(command).is_ok()
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        // A worker that is gone has nobody to stop.
        let _ = self.commands.send(Command::Stop);
    }
}

/// The Bluetooth page of the window.
pub struct Page {
    state: State,
    mode: Mode,
    workers: Workers,
    link: Option<Link>,
    menu: Option<OpenMenu>,
    pairing: Pairing,
    /// Where the answers to the agent go.
    port: Port,
    cancel: Canceller,
    /// The node with the keyboard focus inside the device card, as the last
    /// frame saw it: what Menu and Shift+F10 act on.
    focus: Option<Key>,
    /// The addresses paired when a passkey was shown: told apart from the
    /// device that is paired meanwhile.
    paired_at_ask: Vec<String>,
}

impl Page {
    /// A page that starts its worker the first time it is shown.
    pub fn new(mode: Mode, workers: Workers) -> Page {
        Page {
            state: State::new(),
            mode,
            workers,
            link: None,
            menu: None,
            pairing: Pairing::new(),
            port: Port::new(),
            cancel: worker::canceller(mode),
            focus: None,
            paired_at_ask: Vec::new(),
        }
    }

    /// A page over a worker the caller runs (the tests'): `link` is its
    /// command channel, `epoch` the worker's as `Engine::new` was given it
    /// and `port` the one the engine's wiring holds.
    pub fn linked(link: Link, epoch: u64, port: Port, cancel: Canceller) -> Page {
        let mut page = Page::new(Mode::Fake, Workers::new());
        page.state.epoch = epoch;
        page.link = Some(link);
        page.port = port;
        page.cancel = cancel;
        page
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// The pairing dialog's model.
    pub fn pairing(&self) -> &Pairing {
        &self.pairing
    }

    /// Starts the worker; the page shows its error if it cannot.
    fn start(&mut self) {
        let (commands, inbox) = channel();
        let epoch = self.state.restart();
        // The dialog of the old worker's agent is over.
        self.pairing_over();
        let connect = worker::connector(self.mode);
        let parts = worker::rebuilder(self.mode);
        let wake = commands.clone();
        let port = self.port.clone();
        let started = self.workers.serve_checked(move |delivery| {
            // Shared with the agent's forwarder, which posts from its own
            // thread.
            let delivery = Arc::new(Mutex::new(delivery));
            let post = move |msg: Msg| {
                let deliver = delivery.lock().unwrap_or_else(PoisonError::into_inner);
                deliver(Message::Section(SectionMessage::Bluetooth(msg)))
            };
            let post = Arc::new(post);
            let (requests, asked) = channel();
            let wiring = Wiring {
                wake,
                requests,
                port: port.clone(),
            };
            let mut engine = Engine::new(connect, wiring, epoch).rebuilding_with(parts);
            let forwarded = {
                let post = Arc::clone(&post);
                thread::Builder::new()
                    .name("cuprita-bt-agent".to_owned())
                    .spawn(move || {
                        worker::forward(
                            &asked,
                            |request| {
                                post(Msg::Agent {
                                    epoch,
                                    request: Request(request),
                                })
                            },
                            &port,
                        );
                    })
            };
            if forwarded.is_err() {
                eprintln!("cuprita-rust: bluetooth agent thread: could not start");
                post(Msg::Lost { epoch });
                return;
            }
            worker::serve(&mut engine, &inbox, |msg| {
                post(msg);
            });
        });
        match started {
            Ok(Start::Running) => {
                self.link = Some(Link::new(commands));
                self.send(Command::Refresh);
            }
            Ok(Start::Full) => self.state.fail(BluetoothError::Busy),
            Ok(Start::NoLoop) => {
                eprintln!("cuprita-rust: bluetooth worker: the loop does not run");
                self.state.fail(BluetoothError::service_failed());
            }
            Err(error) => {
                eprintln!("cuprita-rust: bluetooth worker: {error}");
                self.state.fail(BluetoothError::service_failed());
            }
        }
    }

    /// Sends `command`; a worker that is gone turns the section to its error.
    fn send(&mut self, command: Command) {
        let sent = self.link.as_ref().is_some_and(|link| link.send(command));
        if !sent {
            self.link = None;
            self.state.fail(BluetoothError::Unavailable);
        }
    }

    fn change(&mut self, edit: Option<Edit>, change: Change) {
        let seq = match edit {
            Some(edit) => self.state.note(edit),
            None => self.state.issue(),
        };
        self.send(Command::Change { seq, change });
    }

    /// The error state's button: connect again and read.
    fn retry(&mut self) {
        self.state.wait();
        // The old connection, and its agent, go with the retry.
        self.pairing_over();
        if self
            .link
            .as_ref()
            .is_some_and(|link| link.send(Command::Reconnect))
        {
            return;
        }
        self.start();
    }

    fn toggle_power(&mut self) {
        let on = !self.state.powered();
        self.change(Some(Edit::Powered(on)), Change::Powered(on));
    }

    fn toggle_search(&mut self) {
        if !self.state.powered() {
            return;
        }
        let on = !self.state.discovering();
        self.change(Some(Edit::Discovering(on)), Change::Discovering(on));
    }

    fn pair(&mut self, address: &str) {
        // One pairing at a time: a second is the person pressing twice.
        if self.state.pairing.is_some() || self.state.device(address).is_none() {
            return;
        }
        self.state.pairing = Some(address.to_owned());
        self.change(
            Some(Edit::Device(address.to_owned())),
            Change::Pair(address.to_owned()),
        );
    }

    fn connect(&mut self, address: &str) {
        self.change(
            Some(Edit::Device(address.to_owned())),
            Change::Connect(address.to_owned()),
        );
    }

    fn disconnect(&mut self, address: &str) {
        self.change(
            Some(Edit::Device(address.to_owned())),
            Change::Disconnect(address.to_owned()),
        );
    }

    fn forget(&mut self, address: &str) {
        let name = self
            .state
            .device(address)
            .map_or_else(String::new, |d| d.name);
        self.change(
            Some(Edit::Device(address.to_owned())),
            Change::Forget {
                address: address.to_owned(),
                name,
            },
        );
    }

    /// The button on a device's row: pair, connect or disconnect.
    fn primary(&mut self, address: &str) {
        let Some(device) = self.state.device(address) else {
            return;
        };
        if self.state.busy(address) {
            return;
        }
        if !device.paired {
            self.pair(address);
        } else if device.connected {
            self.disconnect(address);
        } else {
            self.connect(address);
        }
    }

    /// The menu of the device at `address`, under `anchor`.
    fn open_device_menu(&mut self, address: &str, anchor: Key) -> Reaction {
        let Some(device) = self.state.device(address) else {
            return Reaction::Yes;
        };
        let item = |label: &str, kind| MenuItem {
            label: label.to_owned(),
            kind,
            enabled: true,
        };
        let address = address.to_owned();
        let (items, picks) = if device.paired {
            let (label, pick) = if device.connected {
                (copy::DISCONNECT, Pick::Disconnect(address.clone()))
            } else {
                (copy::CONNECT, Pick::Connect(address.clone()))
            };
            (
                vec![
                    item(label, MenuItemKind::Action),
                    item(copy::FORGET, MenuItemKind::Destructive),
                ],
                vec![pick, Pick::Forget(address)],
            )
        } else {
            (
                vec![item(copy::PAIR, MenuItemKind::Action)],
                vec![Pick::Pair(address)],
            )
        };
        self.menu = Some(OpenMenu { anchor, picks });
        Reaction::Menu(anchor, items)
    }

    /// The device a key of the card belongs to.
    fn device_of(&self, key: Key) -> Option<BluetoothDevice> {
        self.state.devices().into_iter().find(|d| {
            [
                row_key(&d.address),
                action_key(&d.address),
                more_key(&d.address),
            ]
            .contains(&key)
        })
    }

    /// Menu or Shift+F10: the menu of the device that has the focus.
    pub fn context_menu(&mut self) -> Reaction {
        if self.pairing.is_open() {
            return Reaction::No;
        }
        let Some(device) = self.focus.and_then(|key| self.device_of(key)) else {
            return Reaction::No;
        };
        // The menu hangs from its button; an unpaired row has none.
        let anchor = if device.paired {
            more_key(&device.address)
        } else {
            row_key(&device.address)
        };
        self.open_device_menu(&device.address, anchor)
    }

    // The pairing dialog.

    /// The agent asked something. A new Pin or Confirm replaces the dialog on
    /// screen: BlueZ's agent waits on the newest, and an answer typed for the
    /// old dialog would reach it, so the old one closes. A shown passkey
    /// waits on nothing (core says it without claiming the agent), so it
    /// never closes a dialog that still waits for an answer; it is ignored
    /// then, and shown otherwise.
    fn agent_asks(&mut self, request: AgentRequest) {
        let blocks_now = matches!(
            self.pairing.pending(),
            Some(AgentRequest::Pin { .. } | AgentRequest::Confirm { .. })
        );
        match request {
            AgentRequest::Pin { .. } | AgentRequest::Confirm { .. } => {
                if self.pairing.is_open() {
                    self.pairing_over();
                }
            }
            AgentRequest::DisplayPasskey { .. } => {
                if blocks_now {
                    return;
                }
                if self.pairing.is_open() {
                    self.pairing_over();
                }
                self.paired_at_ask = self.paired_addresses();
            }
            AgentRequest::Cancel => {}
        }
        if self.pairing.request(request).is_err() {
            eprintln!("cuprita-rust: bluetooth: a pairing request could not be taken");
        }
    }

    fn paired_addresses(&self) -> Vec<String> {
        self.state
            .devices()
            .into_iter()
            .filter(|d| d.paired)
            .map(|d| d.address)
            .collect()
    }

    /// The dialog has nothing to talk to once the section shows an error: it
    /// closes, and its PIN with it. A request that arrives during the first
    /// read stays: BlueZ waits on it.
    fn close_dialog_without_session(&mut self) {
        if self.pairing.is_open() && self.state.error().is_some() {
            self.pairing_over();
        }
    }

    /// The dialog is over with nothing to answer: the pairing ended, or the
    /// worker changed.
    fn pairing_over(&mut self) {
        // `Cancel` withdraws what is on screen and wipes the PIN.
        let _ = self.pairing.request(AgentRequest::Cancel);
    }

    /// Answers the request on screen. A shown passkey waits on nothing, so
    /// leaving it abandons the pairing itself; the rest go to the agent,
    /// once.
    fn answer(&mut self, answer: Option<(AgentRequest, AgentAnswer)>) -> Reaction {
        let Some((request, answer)) = answer else {
            return Reaction::No;
        };
        match request {
            AgentRequest::DisplayPasskey { device, .. } => self.abandon(&device),
            _ => {
                if !self.port.answer(answer) {
                    eprintln!("cuprita-rust: bluetooth: no agent heard the answer");
                }
            }
        }
        Reaction::Yes
    }

    /// Abandons the pairing with the device called `name`: the one pairing
    /// from here, else the unpaired device of that name.
    fn abandon(&mut self, name: &str) {
        let address = self.state.pairing.clone().or_else(|| {
            self.state
                .devices()
                .into_iter()
                .find(|d| !d.paired && d.name == name)
                .map(|d| d.address)
        });
        let Some(address) = address else {
            eprintln!("cuprita-rust: bluetooth: no device to stop pairing with");
            return;
        };
        let cancel = self.cancel;
        let epoch = self.state.epoch;
        let started = self.workers.spawn(
            move || (epoch, cancel(&address)),
            |(epoch, result)| {
                Message::Section(SectionMessage::Bluetooth(Msg::CancelDone { epoch, result }))
            },
        );
        if !matches!(started, Ok(Start::Running)) {
            eprintln!("cuprita-rust: bluetooth: the pairing could not be abandoned");
        }
    }

    /// The person left the dialog (Escape, or a way out): cancelled.
    pub fn dismiss_dialog(&mut self) -> Reaction {
        let answer = self.pairing.answer(AgentAnswer::Cancelled);
        self.answer(answer)
    }

    /// A click, an activation or a key on the page or its dialog.
    pub fn handle(&mut self, ev: &UiEvent) -> Reaction {
        match ev {
            UiEvent::Escape if self.pairing.is_open() => self.dismiss_dialog(),
            // Enter or Space on a focused row does what its button does; a
            // click on the row's blank part does nothing, so a stray click
            // never disconnects a device.
            UiEvent::Activate(key) if !self.pairing.is_open() => {
                match self.device_of(*key).filter(|d| row_key(&d.address) == *key) {
                    Some(device) => {
                        self.primary(&device.address);
                        Reaction::Yes
                    }
                    None => self.pressed(*key),
                }
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(*key),
            _ => Reaction::No,
        }
    }

    fn pressed(&mut self, key: Key) -> Reaction {
        if self.pairing.is_open() {
            return self.dialog_pressed(key);
        }
        if key == power_key() {
            self.toggle_power();
            return Reaction::Yes;
        }
        if key == search_key() {
            self.toggle_search();
            return Reaction::Yes;
        }
        if key == retry_key() {
            self.retry();
            return Reaction::Yes;
        }
        for device in self.state.devices() {
            if key == action_key(&device.address) {
                self.primary(&device.address);
                return Reaction::Yes;
            }
            if key == more_key(&device.address) {
                return self.open_device_menu(&device.address, key);
            }
        }
        Reaction::No
    }

    fn dialog_pressed(&mut self, key: Key) -> Reaction {
        if key == pairing::pin_key() {
            // Enter in the field.
            let answer = if self.pairing.pin_ready() {
                self.pairing.submit_pin()
            } else {
                None
            };
            return self.answer(answer);
        }
        let answer = match pairing::press_of(key) {
            Some(Press::Confirm) => self.pairing.answer(AgentAnswer::Confirmed),
            Some(Press::Reject) => self.pairing.answer(AgentAnswer::Rejected),
            // The button is disabled until there is something to send.
            Some(Press::Accept) if !self.pairing.pin_ready() => return Reaction::No,
            Some(Press::Accept) => self.pairing.submit_pin(),
            Some(Press::Cancel) => self.pairing.answer(AgentAnswer::Cancelled),
            None => return Reaction::No,
        };
        self.answer(answer)
    }

    /// Item `index` of the menu on `anchor` was chosen.
    pub fn picked(&mut self, anchor: Key, index: usize) {
        let Some(menu) = self.menu.take_if(|menu| menu.anchor == anchor) else {
            return;
        };
        let pick = menu.picks.get(index).cloned();
        // A device with a command in flight takes no second one, as its
        // button does.
        if let Some(Pick::Pair(a) | Pick::Connect(a) | Pick::Disconnect(a) | Pick::Forget(a)) =
            &pick
        {
            if self.state.busy(a) {
                return;
            }
        }
        match pick {
            Some(Pick::Pair(address)) => self.pair(&address),
            Some(Pick::Connect(address)) => self.connect(&address),
            Some(Pick::Disconnect(address)) => self.disconnect(&address),
            Some(Pick::Forget(address)) => self.forget(&address),
            None => {}
        }
    }

    /// A shown passkey is over once its device is paired: a device that
    /// started the pairing has no command of ours that ends. The device is
    /// the one pairing from here, else one of that name that was not paired
    /// when the passkey was shown (two devices may share an alias).
    fn close_shown_passkey_if_paired(&mut self) {
        let shown = match self.pairing.pending() {
            Some(AgentRequest::DisplayPasskey { device, .. }) => device.clone(),
            _ => return,
        };
        let done =
            match self.state.pairing.clone() {
                Some(address) => self.state.device(&address).is_some_and(|d| d.paired),
                None => self.state.devices().iter().any(|d| {
                    d.paired && d.name == shown && !self.paired_at_ask.contains(&d.address)
                }),
            };
        if done {
            self.pairing_over();
        }
    }

    /// A failure as a notice. A pairing the person cancelled is not one.
    fn failure(error: &BluetoothError) -> Option<Notice> {
        if *error == BluetoothError::pairing_cancelled() {
            return None;
        }
        Some(Notice {
            icon: "circle-alert",
            text: error.message_es(),
            kind: NoticeKind::Error,
        })
    }
}

impl SectionView for Page {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        view::page(&self.state, cx)
    }

    fn event(&mut self, ev: UiEvent) -> Reaction {
        self.handle(&ev)
    }

    fn message(&mut self, msg: SectionMessage) -> Option<Notice> {
        let SectionMessage::Bluetooth(msg) = msg else {
            return None;
        };
        let watching = self.state.watch.clone();
        let notice = match msg {
            Msg::Agent { epoch, request } => {
                if epoch == self.state.epoch {
                    self.agent_asks(request.0);
                }
                None
            }
            Msg::PairEnded { epoch, address } => {
                if epoch == self.state.epoch && self.state.pairing.as_deref() == Some(&address) {
                    self.state.pairing = None;
                    self.pairing_over();
                }
                None
            }
            Msg::Forgotten { epoch, name } => (epoch == self.state.epoch).then(|| Notice {
                icon: "info",
                text: copy::forgotten(&name),
                kind: NoticeKind::Info,
            }),
            Msg::CancelDone { epoch, result } => match result {
                Err(error) if epoch == self.state.epoch => Page::failure(&error),
                _ => None,
            },
            other => {
                let failed = self.state.apply(other);
                self.close_dialog_without_session();
                self.close_shown_passkey_if_paired();
                failed.and_then(|error| Page::failure(&error))
            }
        };
        if self.state.watch != watching {
            if let Some(why) = &self.state.watch {
                eprintln!("cuprita-rust: bluetooth is not fully served: {why:?}");
            }
        }
        notice
    }

    fn shown(&mut self) {
        if self.link.is_some() {
            self.send(Command::Refresh);
        } else {
            self.start();
        }
    }

    /// Leaving the section ends the search: nothing scans for a page nobody
    /// looks at.
    fn hidden(&mut self) {
        self.focus = None;
        if self.link.is_some() && self.state.discovering() {
            self.change(Some(Edit::Discovering(false)), Change::Discovering(false));
        }
    }

    fn menu_picked(&mut self, anchor: Key, index: usize) {
        self.picked(anchor, index);
    }

    fn tick(&mut self, now: Instant) -> bool {
        let waiting = self.state.expire(now);
        self.close_dialog_without_session();
        waiting
    }

    fn status(&self) -> Option<String> {
        self.state.status()
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        self.pairing.view(cx)
    }

    fn modal_open(&self) -> bool {
        self.pairing.is_open()
    }

    fn dismiss_modal(&mut self) -> Reaction {
        self.dismiss_dialog()
    }

    fn secret(&mut self, key: Key) -> Option<&mut SecretInput> {
        (key == pairing::pin_key() && self.pairing.is_open()).then(|| self.pairing.secret())
    }

    fn focus_scope(&self) -> Option<Key> {
        Some(devices_key())
    }

    fn focused(&mut self, key: Option<Key>) {
        self.focus = key;
    }

    fn context_menu(&mut self) -> Reaction {
        Page::context_menu(self)
    }
}
