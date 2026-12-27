//! The Red section (plan CUP-4, unit R4): the connection in use, the Wi-Fi and
//! airplane switches, the networks with their signal and join, leave and
//! forget, the VPN rows with a switch each, and the Wi-Fi password dialog
//! (`password`). The domain is `cuprita-core`'s `Network` trait; its calls run
//! on the section's own worker (`worker`), which answers each batch of
//! commands with a fresh read.
//!
//! Between a change and the answer that includes it the section shows its own
//! edit (`State::pending`), so a switch does not flick back under an older
//! read. A join in flight shows its row as connecting until the answer that
//! includes it. The secret of a join lives in the dialog's field, then in the
//! command on its way to the worker.

use std::{
    sync::mpsc::{channel, Sender},
    time::{Duration, Instant},
};

use celestina_app::{Key, Notice, NoticeKind, SecretInput, UiEvent, View, ViewCx};
use celestina_app_pieces::{cancel_key, confirm, confirm_key, Confirm};
use cuprita_core::{
    error::NetworkError,
    model::{JoinFailure, Network as Row, NetworkKind, NetworkSnapshot, NetworkState, Security},
};

use crate::{
    app::Message,
    cards::hash_of,
    copy,
    fake::Mode,
    section::{Reaction, SectionMessage, SectionView},
    worker::{Start, Workers},
};

pub mod password;
mod view;
pub mod worker;

#[cfg(test)]
mod tests;

use password::{Dialog, Outcome};
pub use worker::Msg;
use worker::{Change, Command, Engine};

/// The key of the Wi-Fi switch.
pub fn wifi_key() -> Key {
    Key::named("cuprita-network-wifi")
}

/// The key of the airplane-mode switch.
pub fn airplane_key() -> Key {
    Key::named("cuprita-network-airplane")
}

/// The key of the button that leaves the connection in use.
pub fn disconnect_key() -> Key {
    Key::named("cuprita-network-disconnect")
}

/// The key of the retry button of the error state.
pub fn retry_key() -> Key {
    Key::named("cuprita-network-retry")
}

/// The key of the row of the network `id`: stable across reads, so the
/// focused row keeps the focus as the list changes under it.
pub fn row_key(id: &str) -> Key {
    Key::indexed("cuprita-network-row", hash_of(Key::named(id)))
}

/// The key of the join (or leave) button of the network `id`.
pub fn join_key(id: &str) -> Key {
    Key::indexed("cuprita-network-join", hash_of(Key::named(id)))
}

/// The key of the forget button of the network `id`.
pub fn forget_key(id: &str) -> Key {
    Key::indexed("cuprita-network-forget", hash_of(Key::named(id)))
}

/// The key of the switch of the VPN `id`.
pub fn vpn_key(id: &str) -> Key {
    Key::indexed("cuprita-network-vpn", hash_of(Key::named(id)))
}

/// How long the first read may take before the section gives up and offers
/// to try again.
pub const FIRST_READ_DEADLINE: Duration = Duration::from_secs(10);

/// An edit the worker has not answered yet.
#[derive(Debug)]
enum Edit {
    Wifi(bool),
    Airplane(bool),
    Vpn(String, bool),
}

impl Edit {
    /// Whether `other` is an edit of the same switch.
    fn same_switch(&self, other: &Edit) -> bool {
        match (self, other) {
            (Edit::Wifi(_), Edit::Wifi(_)) | (Edit::Airplane(_), Edit::Airplane(_)) => true,
            (Edit::Vpn(a, _), Edit::Vpn(b, _)) => a == b,
            _ => false,
        }
    }
}

#[derive(Debug)]
struct Pending {
    seq: u64,
    edit: Edit,
}

/// What a worker's message asks the window to say.
#[derive(Debug, PartialEq, Eq)]
pub enum Alert {
    /// A change or a join the backend refused.
    Failed(NetworkError),
    /// What the backend said outside a command.
    Said(String),
}

/// What the section shows: the last good read with its own edits laid over
/// it, or the error that replaced it.
#[derive(Debug, Default)]
pub struct State {
    snapshot: Option<NetworkSnapshot>,
    error: Option<NetworkError>,
    /// Which worker the section listens to; an answer of another is stale.
    epoch: u64,
    next_seq: u64,
    pending: Vec<Pending>,
    /// The rows a join was sent for and the answer has not come back, with
    /// the number of the join.
    joining: Vec<(String, u64)>,
    /// Since when nothing has been read (the first frame that saw it).
    waiting_since: Option<Instant>,
    /// Why the connection is not watched, if it is not.
    watch: Option<NetworkError>,
    /// The last failure said in a notice, so a burst says it once.
    last_notice: Option<NetworkError>,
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
    pub fn error(&self) -> Option<&NetworkError> {
        self.error.as_ref()
    }

    /// Back to nothing read; the error and the wait start over.
    fn wait(&mut self) {
        self.error = None;
        self.snapshot = None;
        self.pending.clear();
        self.joining.clear();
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
    fn fail(&mut self, error: NetworkError) {
        self.error = Some(error);
        self.snapshot = None;
        self.pending.clear();
        self.joining.clear();
    }

    /// Why the connection is not watched, if it is not.
    pub fn watch_error(&self) -> Option<&NetworkError> {
        self.watch.as_ref()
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
            self.fail(NetworkError::Unavailable);
            return false;
        }
        true
    }

    /// Takes a worker's message; what the window should say comes back (a
    /// failure once until a read succeeds).
    pub fn apply(&mut self, msg: Msg) -> Option<Alert> {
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
                        self.joining.retain(|(_, seq)| *seq > applied);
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
                Some(Alert::Failed(error))
            }
            Msg::Said { epoch, text } => (epoch == self.epoch).then_some(Alert::Said(text)),
            Msg::Lost { epoch } => {
                if epoch == self.epoch {
                    self.fail(NetworkError::Unavailable);
                }
                None
            }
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
        self.pending.retain(|p| !p.edit.same_switch(&edit));
        self.pending.push(Pending { seq, edit });
        seq
    }

    /// Remembers that a join of `id` is on its way.
    fn note_join(&mut self, id: &str) -> u64 {
        let seq = self.issue();
        self.joining.retain(|(row, _)| row != id);
        self.joining.push((id.to_owned(), seq));
        seq
    }

    /// Whether the Wi-Fi switch reads as on: the section's own edit, else the
    /// read.
    pub fn wifi_on(&self) -> bool {
        let own = self.pending.iter().rev().find_map(|p| match p.edit {
            Edit::Wifi(on) => Some(on),
            _ => None,
        });
        own.unwrap_or_else(|| self.snapshot.as_ref().is_some_and(|s| s.wifi_enabled))
    }

    /// Whether airplane mode reads as on.
    pub fn airplane_on(&self) -> bool {
        let own = self.pending.iter().rev().find_map(|p| match p.edit {
            Edit::Airplane(on) => Some(on),
            _ => None,
        });
        own.unwrap_or_else(|| self.snapshot.as_ref().is_some_and(|s| s.airplane))
    }

    /// Whether the radio is usable: Wi-Fi is on and airplane mode is off.
    pub fn radio_on(&self) -> bool {
        self.wifi_on() && !self.airplane_on()
    }

    /// The rows as shown: the backend's, with the section's unanswered edits
    /// and joins laid over them.
    pub fn networks(&self) -> Vec<Row> {
        let Some(snapshot) = &self.snapshot else {
            return Vec::new();
        };
        snapshot
            .networks
            .iter()
            .cloned()
            .map(|mut row| {
                let edit = self.pending.iter().rev().find_map(|p| match &p.edit {
                    Edit::Vpn(id, on) if *id == row.id => Some(*on),
                    _ => None,
                });
                if let Some(on) = edit {
                    row.state = if on {
                        NetworkState::Connected
                    } else {
                        NetworkState::Disconnected
                    };
                }
                if self.joining.iter().any(|(id, _)| *id == row.id) {
                    row.state = NetworkState::Connecting;
                }
                row
            })
            .collect()
    }

    /// The row `id` as shown.
    pub fn network(&self, id: &str) -> Option<Row> {
        self.networks().into_iter().find(|row| row.id == id)
    }

    /// The link in use: the first connected row that is not a VPN.
    pub fn connection(&self) -> Option<Row> {
        self.networks()
            .into_iter()
            .find(|row| row.kind != NetworkKind::Vpn && row.state == NetworkState::Connected)
    }

    /// The rows of the networks list: every Wi-Fi and wired row but the one
    /// in use. Without a usable radio only the wired ones.
    pub fn others(&self) -> Vec<Row> {
        let in_use = self.connection().map(|row| row.id);
        let radio = self.radio_on();
        self.networks()
            .into_iter()
            .filter(|row| row.kind != NetworkKind::Vpn)
            .filter(|row| Some(&row.id) != in_use.as_ref())
            .filter(|row| radio || row.kind != NetworkKind::Wifi)
            .collect()
    }

    /// The VPN rows.
    pub fn vpns(&self) -> Vec<Row> {
        self.networks()
            .into_iter()
            .filter(|row| row.kind == NetworkKind::Vpn)
            .collect()
    }

    /// Why the last join of the row `id` failed, as the backend read it.
    pub fn join_failure(&self, id: &str) -> Option<JoinFailure> {
        self.snapshot.as_ref()?.join_failure(id)
    }

    /// Whether a join or a change is on its way (a card's spinner).
    pub fn busy(&self) -> bool {
        !self.joining.is_empty() || !self.pending.is_empty()
    }

    /// What the top bar says after the title.
    pub fn status(&self) -> Option<String> {
        if self.error.is_some() {
            return Some(copy::NETWORK_UNAVAILABLE_STATUS.to_owned());
        }
        self.snapshot.as_ref()?;
        Some(if self.airplane_on() {
            copy::AIRPLANE_STATUS.to_owned()
        } else {
            self.connection().map_or_else(
                || copy::NO_CONNECTION.to_owned(),
                |row| copy::connected_to(&row.name),
            )
        })
    }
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

    /// Whether the worker took the command. One it did not take drops here,
    /// and a secret in it is zeroed.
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
pub const FORGET_PREFIX: &str = "cuprita-network-forget";

#[derive(Debug)]
struct Forgetting {
    id: String,
    name: String,
    secured: bool,
}

/// The Red page of the window.
pub struct Page {
    state: State,
    mode: Mode,
    workers: Workers,
    link: Option<Link>,
    dialog: Option<Dialog>,
    /// The saved network whose removal is being asked about.
    forgetting: Option<Forgetting>,
}

impl Page {
    /// A page that starts its worker the first time it is shown.
    pub fn new(mode: Mode, workers: Workers) -> Page {
        Page {
            state: State::new(),
            mode,
            workers,
            link: None,
            dialog: None,
            forgetting: None,
        }
    }

    /// A page over a worker the caller runs (the tests'): `link` is its
    /// command channel and `epoch` the worker's, as `Engine::new` was given.
    pub fn linked(link: Link, epoch: u64) -> Page {
        let mut page = Page::new(Mode::Fake, Workers::new());
        page.state.epoch = epoch;
        page.link = Some(link);
        page
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Whether the password dialog is open.
    pub fn dialog_open(&self) -> bool {
        self.dialog.is_some()
    }

    /// The open dialog's field, if any.
    pub fn password_input(&mut self) -> Option<&mut SecretInput> {
        self.dialog.as_mut().map(Dialog::input)
    }

    /// Starts the worker; the page shows its error if it cannot.
    fn start(&mut self) {
        let (commands, inbox) = channel();
        let epoch = self.state.restart();
        let connect = worker::connector(self.mode);
        let wake = commands.clone();
        let started = self.workers.serve(move |post| {
            let mut engine = Engine::new(connect, wake, epoch);
            worker::serve(&mut engine, &inbox, |msg| {
                post(Message::Section(SectionMessage::Network(msg)));
            });
        });
        match started {
            Ok(Start::Running) => {
                self.link = Some(Link::new(commands));
                self.send(Command::Refresh);
            }
            Ok(Start::Full) => self.state.fail(NetworkError::Busy),
            Ok(Start::NoLoop) => {
                eprintln!("cuprita: network worker: the loop does not run");
                self.state.fail(NetworkError::service_failed());
            }
            Err(error) => {
                eprintln!("cuprita: network worker: {error}");
                self.state.fail(NetworkError::service_failed());
            }
        }
    }

    /// Sends `command`; a worker that is gone turns the section to its error.
    fn send(&mut self, command: Command) {
        let sent = self.link.as_ref().is_some_and(|link| link.send(command));
        if !sent {
            self.link = None;
            self.state.fail(NetworkError::Unavailable);
            self.settle();
        }
    }

    fn edit(&mut self, edit: Edit, change: Change) {
        let seq = self.state.note(edit);
        self.send(Command::Change { seq, change });
    }

    fn change(&mut self, change: Change) {
        let seq = self.state.issue();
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

    /// The row a key of `of` belongs to.
    fn row_of(&self, key: Key, of: fn(&str) -> Key) -> Option<Row> {
        self.state
            .networks()
            .into_iter()
            .find(|row| of(&row.id) == key)
    }

    /// The row's main action: leave it when it is in use or coming up, else
    /// join it (asking for the password first when it needs one).
    fn primary(&mut self, row: &Row) {
        if matches!(
            row.state,
            NetworkState::Connected | NetworkState::Connecting
        ) {
            self.change(Change::Disconnect(row.id.clone()));
            return;
        }
        let wrong = self.state.join_failure(&row.id) == Some(JoinFailure::Secret);
        let asks =
            row.kind == NetworkKind::Wifi && row.security == Security::Psk && (!row.known || wrong);
        if asks {
            self.dialog = Some(Dialog::new(&row.id, &row.name, row.known));
        } else {
            let seq = self.state.note_join(&row.id);
            self.send(Command::Join {
                seq,
                id: row.id.clone(),
                rejoin: false,
                secret: None,
            });
        }
    }

    /// Connect was pressed, or Enter in the field: moves the secret to the
    /// worker and closes the dialog. Too short a secret does nothing.
    fn submit(&mut self) -> bool {
        let Some(dialog) = self.dialog.as_mut() else {
            return false;
        };
        let Some(secret) = dialog.take() else {
            return false;
        };
        let (id, rejoin) = (dialog.id.clone(), dialog.rejoin);
        self.dialog = None;
        let seq = self.state.note_join(&id);
        self.send(Command::Join {
            seq,
            id,
            rejoin,
            secret: Some(secret),
        });
        true
    }

    /// Closes the dialog and wipes what was typed.
    fn cancel(&mut self) -> bool {
        let asked = self.forgetting.take().is_some();
        match self.dialog.take() {
            Some(mut dialog) => {
                dialog.wipe();
                true
            }
            None => asked,
        }
    }

    /// A press while the removal of a saved network is asked about.
    fn answer(&mut self, key: Key) -> Outcome {
        if key == cancel_key(FORGET_PREFIX) {
            self.cancel();
            Outcome::Cancelled
        } else if key == confirm_key(FORGET_PREFIX) {
            if let Some(asked) = self.forgetting.take() {
                self.change(Change::Forget(asked.id));
            }
            Outcome::Changed
        } else {
            Outcome::No
        }
    }

    /// A click or an activation of the key `key`.
    fn pressed(&mut self, key: Key) -> Outcome {
        if self.dialog.is_some() {
            return if key == password::connect_key() || key == password::field_key() {
                // A secret too short to join is not an answer: the dialog
                // stays.
                self.submit();
                Outcome::Changed
            } else if key == password::cancel_key() {
                self.cancel();
                Outcome::Cancelled
            } else {
                Outcome::No
            };
        }
        if self.forgetting.is_some() {
            return self.answer(key);
        }
        if key == wifi_key() {
            let on = !self.state.wifi_on();
            self.edit(Edit::Wifi(on), Change::Wifi(on));
        } else if key == airplane_key() {
            let on = !self.state.airplane_on();
            self.edit(Edit::Airplane(on), Change::Airplane(on));
        } else if key == retry_key() {
            self.retry();
        } else if key == disconnect_key() {
            if let Some(row) = self.state.connection() {
                self.change(Change::Disconnect(row.id));
            }
        } else if let Some(row) = self
            .row_of(key, row_key)
            .or_else(|| self.row_of(key, join_key))
        {
            self.primary(&row);
        } else if let Some(row) = self.row_of(key, forget_key) {
            self.forgetting = Some(Forgetting {
                secured: row.security != Security::Open,
                name: row.name,
                id: row.id,
            });
        } else if let Some(row) = self.row_of(key, vpn_key) {
            let on = row.state != NetworkState::Connected;
            self.edit(Edit::Vpn(row.id.clone(), on), Change::Vpn(row.id, on));
        } else {
            return Outcome::No;
        }
        Outcome::Changed
    }

    /// The section ended in an error it cannot recover from by itself (its
    /// worker is gone or never answered): a dialog left open would sit on the
    /// error page with a secret in its field, so it closes and the field is
    /// wiped. A single failed read does not come here: the dialog and what
    /// was typed stay, and the next good read takes the error away.
    fn settle(&mut self) {
        if self.state.error().is_some() {
            self.cancel();
        }
    }

    /// A click, an activation or Escape on the page.
    pub fn handle(&mut self, ev: &UiEvent) -> Reaction {
        let outcome = match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(*key),
            UiEvent::Escape if self.cancel() => Outcome::Cancelled,
            _ => Outcome::No,
        };
        match outcome {
            Outcome::No => Reaction::No,
            Outcome::Changed | Outcome::Cancelled => Reaction::Yes,
        }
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
        let SectionMessage::Network(msg) = msg else {
            return None;
        };
        let watching = self.state.watch.clone();
        // A lost worker ends the section; one failed read does not end what
        // the person is typing.
        let lost = matches!(msg, Msg::Lost { epoch } if epoch == self.state.epoch);
        let alert = self.state.apply(msg);
        if lost {
            self.settle();
        }
        if self.state.watch != watching {
            if let Some(why) = &self.state.watch {
                eprintln!("cuprita: the network is not watched: {why:?}");
            }
        }
        alert.map(|alert| Notice {
            icon: "circle-alert",
            text: match alert {
                Alert::Failed(error) => error.message_es(),
                Alert::Said(text) => text,
            },
            kind: NoticeKind::Error,
        })
    }

    fn shown(&mut self) {
        if self.link.is_some() {
            self.send(Command::Refresh);
        } else {
            self.start();
        }
    }

    fn hidden(&mut self) {
        self.cancel();
    }

    fn tick(&mut self, now: Instant) -> bool {
        let loading = self.state.loading();
        let waiting = self.state.expire(now);
        if loading && !waiting {
            // The first read ran out of time.
            self.settle();
        }
        waiting
    }

    fn status(&self) -> Option<String> {
        self.state.status()
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        if let Some(asked) = &self.forgetting {
            let spec = Confirm {
                title: &copy::forget_title(&asked.name),
                body: asked.secured.then_some(copy::FORGET_NETWORK_BODY),
                verb: copy::FORGET,
                busy: false,
            };
            return Some(confirm(FORGET_PREFIX, spec, cx));
        }
        self.dialog.as_ref().map(|dialog| dialog.view(cx))
    }

    fn secret(&mut self, key: Key) -> Option<&mut SecretInput> {
        if key == password::field_key() {
            self.password_input()
        } else {
            None
        }
    }

    fn modal_open(&self) -> bool {
        self.dialog.is_some() || self.forgetting.is_some()
    }

    fn dismiss_modal(&mut self) -> Reaction {
        if self.cancel() {
            Reaction::Yes
        } else {
            Reaction::No
        }
    }
}
