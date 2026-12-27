//! The Bluetooth section (plan CUP-4, unit R3): the adapter switch, the
//! search, the devices with their connect and disconnect buttons and their
//! menu. The domain is `cuprita-core`'s `Bluetooth` trait; the calls run on
//! the section's own worker (`worker`), which answers each batch of commands
//! with a fresh read. This window registers no pairing agent: a pairing
//! started here reaches the shell's agent, and its code shows in the shell's
//! sheet while the device's row says it is pairing.

use std::{
    sync::mpsc::{channel, Sender},
    time::{Duration, Instant},
};

use celestina_app::{Key, MenuItem, MenuItemKind, Notice, NoticeKind, UiEvent, View, ViewCx};
use celestina_app_pieces::{cancel_key, confirm, confirm_key, Confirm};
use cuprita_core::{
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

mod view;
pub mod worker;

#[cfg(test)]
mod tests;

pub use worker::Msg;
use worker::{Change, Command, Engine, Wiring};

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
            Msg::PairEnded { .. } | Msg::Forgotten { .. } => None,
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

/// The prefix of the keys of the dialog that asks before forgetting.
pub const FORGET_PREFIX: &str = "cuprita-bt-forget";

/// The Bluetooth page of the window.
pub struct Page {
    state: State,
    mode: Mode,
    workers: Workers,
    link: Option<Link>,
    menu: Option<OpenMenu>,
    /// The address and name of the device whose removal is being asked about.
    forgetting: Option<(String, String)>,
    /// The node with the keyboard focus inside the device card, as the last
    /// frame saw it: what Menu and Shift+F10 act on.
    focus: Option<Key>,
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
            forgetting: None,
            focus: None,
        }
    }

    /// A page over a worker the caller runs (the tests'): `link` is its
    /// command channel and `epoch` the worker's as `Engine::new` was given
    /// it.
    pub fn linked(link: Link, epoch: u64) -> Page {
        let mut page = Page::new(Mode::Fake, Workers::new());
        page.state.epoch = epoch;
        page.link = Some(link);
        page
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Starts the worker; the page shows its error if it cannot.
    fn start(&mut self) {
        let (commands, inbox) = channel();
        let epoch = self.state.restart();
        let connect = worker::connector(self.mode);
        let parts = worker::rebuilder(self.mode);
        let wake = commands.clone();
        let started = self.workers.serve(move |post| {
            let mut engine = Engine::new(connect, Wiring { wake }, epoch).rebuilding_with(parts);
            worker::serve(&mut engine, &inbox, |msg| {
                post(Message::Section(SectionMessage::Bluetooth(msg)));
            });
        });
        match started {
            Ok(Start::Running) => {
                self.link = Some(Link::new(commands));
                self.send(Command::Refresh);
            }
            Ok(Start::Full) => self.state.fail(BluetoothError::Busy),
            Ok(Start::NoLoop) => {
                eprintln!("cuprita: bluetooth worker: the loop does not run");
                self.state.fail(BluetoothError::service_failed());
            }
            Err(error) => {
                eprintln!("cuprita: bluetooth worker: {error}");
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

    /// Asks before forgetting: nothing is sent until the dialog's verb.
    fn ask_to_forget(&mut self, address: &str) {
        self.forgetting = self
            .state
            .device(address)
            .map(|d| (address.to_owned(), d.name));
    }

    fn forget(&mut self, address: String, name: String) {
        self.change(
            Some(Edit::Device(address.clone())),
            Change::Forget { address, name },
        );
    }

    /// A press while the removal of a device is asked about.
    fn answer(&mut self, key: Key) -> Reaction {
        if key == cancel_key(FORGET_PREFIX) {
            self.forgetting = None;
        } else if key == confirm_key(FORGET_PREFIX) {
            if let Some((address, name)) = self.forgetting.take() {
                if !self.state.busy(&address) {
                    self.forget(address, name);
                }
            }
        } else {
            return Reaction::No;
        }
        Reaction::Yes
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
            ..MenuItem::default()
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

    /// A click or an activation on the page.
    pub fn handle(&mut self, ev: &UiEvent) -> Reaction {
        match ev {
            // Enter or Space on a focused row does what its button does; a
            // click on the row's blank part does nothing, so a stray click
            // never disconnects a device.
            UiEvent::Activate(key) => {
                match self.device_of(*key).filter(|d| row_key(&d.address) == *key) {
                    Some(device) => {
                        self.primary(&device.address);
                        Reaction::Yes
                    }
                    None => self.pressed(*key),
                }
            }
            UiEvent::Click(key) => self.pressed(*key),
            _ => Reaction::No,
        }
    }

    fn pressed(&mut self, key: Key) -> Reaction {
        if self.forgetting.is_some() {
            return self.answer(key);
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
            Some(Pick::Forget(address)) => self.ask_to_forget(&address),
            None => {}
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
            Msg::PairEnded { epoch, address } => {
                if epoch == self.state.epoch && self.state.pairing.as_deref() == Some(&address) {
                    self.state.pairing = None;
                }
                None
            }
            Msg::Forgotten { epoch, name } => (epoch == self.state.epoch).then(|| Notice {
                icon: "info",
                text: copy::forgotten(&name),
                kind: NoticeKind::Info,
            }),
            other => self
                .state
                .apply(other)
                .and_then(|error| Page::failure(&error)),
        };
        if self.state.watch != watching {
            if let Some(why) = &self.state.watch {
                eprintln!("cuprita: bluetooth is not fully served: {why:?}");
            }
        }
        // An error page has nothing left to ask about.
        if self.state.error.is_some() {
            self.forgetting = None;
        }
        notice
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        let (_, name) = self.forgetting.as_ref()?;
        let spec = Confirm {
            title: &copy::forget_title(name),
            body: Some(copy::FORGET_DEVICE_BODY),
            verb: copy::FORGET,
            busy: false,
        };
        Some(confirm(FORGET_PREFIX, spec, cx))
    }

    fn modal_open(&self) -> bool {
        self.forgetting.is_some()
    }

    fn dismiss_modal(&mut self) -> Reaction {
        if self.forgetting.take().is_some() {
            Reaction::Yes
        } else {
            Reaction::No
        }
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
        self.forgetting = None;
        if self.link.is_some() && self.state.discovering() {
            self.change(Some(Edit::Discovering(false)), Change::Discovering(false));
        }
    }

    fn menu_picked(&mut self, anchor: Key, index: usize) {
        self.picked(anchor, index);
    }

    fn tick(&mut self, now: Instant) -> bool {
        self.state.expire(now)
    }

    fn status(&self) -> Option<String> {
        self.state.status()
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
