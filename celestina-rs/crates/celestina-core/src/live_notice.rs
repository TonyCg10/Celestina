//! Live notification client (`x-celestina-live`): how an application shows the
//! progress of its work (copy, download) on the shell's Island.

use std::collections::{BTreeMap, HashMap};
use std::pin::Pin;
use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use zbus::blocking::Connection;
use zbus::export::futures_core::Stream;
use zbus::zvariant::Value;
use zbus::{Message, MessageStream};

use crate::live_hint;

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const INTERFACE: &str = "org.freedesktop.Notifications";

/// The least time between two updates of one tag.
const PACE: Duration = Duration::from_millis(250);
/// How long dropping a [`LiveNotice`] waits for its notices to close.
const CLOSE_LIMIT: Duration = Duration::from_millis(500);
/// How long one bus call may take.
const CALL_LIMIT: Duration = Duration::from_secs(1);
/// The pause before the first reconnect after a lost call; it doubles.
const RETRY: Duration = Duration::from_secs(2);
/// How many times the pause doubles at most.
const RETRY_DOUBLINGS: u32 = 5;
/// Commands taken before the due updates go out, so a flood cannot hold them.
const BATCH: usize = 256;

/// What a live notice says now. Each [`LiveNotice::show`] replaces it whole.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Face {
    pub summary: String,
    pub body: String,
    /// 0–100; `None` is work of unknown length.
    pub percent: Option<u8>,
    /// `(key, label)` pairs; see [`live_hint`] for the shared keys.
    pub actions: Vec<(String, String)>,
}

/// What a button of a notice calls: the notice's tag and the action's key.
pub type OnAction = Box<dyn Fn(u64, &str) + Send>;

/// The live notices of one process. Without a bus, or with a server that does
/// not list [`live_hint::CAPABILITY`], it sends nothing. Dropping it closes
/// its notices, waiting at most 500 ms.
pub struct LiveNotice {
    commands: Sender<Command>,
    worker: Option<JoinHandle<()>>,
}

impl LiveNotice {
    /// One thread per process. `on_action(tag, key)` is called on that thread.
    #[must_use]
    pub fn spawn(app_name: &str, desktop_entry: &str, on_action: OnAction) -> Self {
        let (commands, inbox) = mpsc::channel();
        let identity = Identity {
            app_name: app_name.to_owned(),
            desktop_entry: desktop_entry.to_owned(),
        };
        let wake = commands.clone();
        let worker = thread::Builder::new()
            .name("live-notice".to_owned())
            .spawn(move || run(&identity, &inbox, wake, on_action.as_ref()))
            .map_err(|error| eprintln!("live notices unavailable: {error}"))
            .ok();
        Self { commands, worker }
    }

    /// Shows or updates the notice of `tag`. Never blocks.
    pub fn show(&self, tag: u64, face: Face) {
        // A send fails only when the thread is gone, and then nothing shows.
        let _ = self.commands.send(Command::Show(tag, face));
    }

    /// Closes the notice of `tag`. Never blocks.
    pub fn end(&self, tag: u64) {
        let _ = self.commands.send(Command::End(tag));
    }
}

impl Drop for LiveNotice {
    fn drop(&mut self) {
        let Some(worker) = self.worker.take() else {
            return;
        };
        // Dropped from `on_action`: the thread cannot wait for itself.
        let own = worker.thread().id() == thread::current().id();
        let (done, closed) = mpsc::sync_channel(1);
        if self.commands.send(Command::Shutdown(done)).is_ok() && !own {
            let _ = closed.recv_timeout(CLOSE_LIMIT);
        }
    }
}

enum Command {
    Show(u64, Face),
    End(u64),
    /// The bus has something to read.
    Wake,
    Shutdown(SyncSender<()>),
}

struct BusWaker(Sender<Command>);

impl Wake for BusWaker {
    fn wake(self: Arc<Self>) {
        let _ = self.0.send(Command::Wake);
    }
}

struct Identity {
    app_name: String,
    desktop_entry: String,
}

struct Entry {
    face: Face,
    /// The server's id; 0 until it answers.
    id: u32,
    pending: bool,
    sent_at: Option<Instant>,
}

#[derive(Debug, Eq, PartialEq)]
struct Update {
    tag: u64,
    replaces_id: u32,
    face: Face,
}

/// What is alive and what of it the server still has to hear, apart from the
/// bus.
#[derive(Default)]
struct State {
    capable: bool,
    live: BTreeMap<u64, Entry>,
    /// When to reconnect, after a call whose outcome is unknown.
    retry_at: Option<Instant>,
    /// Lost calls since the last round without one.
    failures: u32,
}

impl State {
    fn show(&mut self, tag: u64, face: Face) {
        match self.live.get_mut(&tag) {
            Some(entry) => {
                entry.face = face;
                entry.pending = true;
            }
            None => {
                let entry = Entry {
                    face,
                    id: 0,
                    pending: true,
                    sent_at: None,
                };
                self.live.insert(tag, entry);
            }
        }
    }

    /// Forgets `tag`; the id to close, if the server already gave one.
    fn end(&mut self, tag: u64) -> Option<u32> {
        self.live
            .remove(&tag)
            .map(|entry| entry.id)
            .filter(|id| *id != 0)
    }

    /// A first post or the capability question got no answer: the server may
    /// hold a notice whose id is unknown. Nothing is sent until a new
    /// connection, which retires whatever the old one left there.
    fn failed(&mut self, now: Instant) {
        let pause = RETRY * (1 << self.failures.min(RETRY_DOUBLINGS));
        self.failures = self.failures.saturating_add(1);
        self.retry_at = Some(now + pause);
    }

    /// Whether to reconnect now; not while there is nothing to say.
    fn retry_due(&self, now: Instant) -> bool {
        !self.live.is_empty() && self.retry_at.is_some_and(|at| at <= now)
    }

    /// A server arrived or left: its ids are gone and all is to be said again.
    fn server_changed(&mut self, capable: bool) {
        self.capable = capable;
        self.retry_at = None;
        for entry in self.live.values_mut() {
            entry.id = 0;
            entry.pending = true;
            entry.sent_at = None;
        }
    }

    /// The updates to send now, marked as sent.
    fn due(&mut self, now: Instant) -> Vec<Update> {
        if !self.capable || self.retry_at.is_some() {
            return Vec::new();
        }
        let mut updates = Vec::new();
        for (&tag, entry) in &mut self.live {
            let paced = entry
                .sent_at
                .is_some_and(|at| now.saturating_duration_since(at) < PACE);
            if entry.pending && !paced {
                entry.pending = false;
                entry.sent_at = Some(now);
                updates.push(Update {
                    tag,
                    replaces_id: entry.id,
                    face: entry.face.clone(),
                });
            }
        }
        updates
    }

    /// How long until [`State::due`] has something; `None` if nothing waits.
    fn next_due(&self, now: Instant) -> Option<Duration> {
        if let Some(at) = self.retry_at {
            return (!self.live.is_empty()).then(|| at.saturating_duration_since(now));
        }
        if !self.capable {
            return None;
        }
        self.live
            .values()
            .filter(|entry| entry.pending)
            .map(|entry| {
                entry.sent_at.map_or(Duration::ZERO, |at| {
                    PACE.saturating_sub(now.saturating_duration_since(at))
                })
            })
            .min()
    }

    /// Records the server's answer; the id to close if `tag` ended meanwhile.
    fn sent(&mut self, tag: u64, id: u32) -> Option<u32> {
        match self.live.get_mut(&tag) {
            Some(entry) => {
                entry.id = id;
                None
            }
            None => Some(id),
        }
    }

    fn tag_of(&self, id: u32) -> Option<u64> {
        self.live
            .iter()
            .find(|(_, entry)| entry.id == id && id != 0)
            .map(|(&tag, _)| tag)
    }

    fn ids(&self) -> Vec<u32> {
        self.live
            .values()
            .map(|entry| entry.id)
            .filter(|id| *id != 0)
            .collect()
    }
}

/// Says the first bus failure and keeps quiet about the rest.
#[derive(Clone, Copy, Default)]
struct Log {
    said: bool,
}

impl Log {
    fn failure(&mut self, error: &dyn std::fmt::Display) {
        if !self.said {
            self.said = true;
            eprintln!("live notices: {error}");
        }
    }
}

struct Bus {
    connection: Connection,
    /// Only the two signals: call replies never queue here, where nobody reads
    /// them while a call runs.
    signals: [MessageStream; 2],
    /// The unique name serving notifications. Calls go to it, never to the
    /// well-known name: they neither start a server nor reach a new one with
    /// an old one's ids.
    server: Option<String>,
    log: Log,
}

impl Bus {
    fn connect() -> zbus::Result<Self> {
        let connection = zbus::blocking::connection::Builder::session()?
            .method_timeout(CALL_LIMIT)
            .build()?;
        // Subscribed before the owner is asked for, so no change is lost. The
        // action rule names no sender: zbus would compare a well-known name
        // with the unique one. `signal` checks it.
        let subscribe = |rule: String| {
            zbus::block_on(MessageStream::for_match_rule(
                rule.as_str(),
                connection.inner(),
                None,
            ))
        };
        let signals = [
            subscribe(format!(
                "type='signal',path='{PATH}',interface='{INTERFACE}',member='ActionInvoked'"
            ))?,
            subscribe(format!(
                "type='signal',sender='org.freedesktop.DBus',interface='org.freedesktop.DBus',member='NameOwnerChanged',arg0='{SERVICE}'"
            ))?,
        ];
        let daemon = zbus::blocking::fdo::DBusProxy::new(&connection)?;
        let service = zbus::names::BusName::try_from(SERVICE)?;
        // An error means nobody serves notifications yet.
        let server = daemon
            .get_name_owner(service)
            .ok()
            .map(|owner| owner.to_string());
        Ok(Self {
            connection,
            signals,
            server,
            log: Log::default(),
        })
    }

    /// `None` when the server did not answer.
    fn capable(&mut self) -> Option<bool> {
        let Some(server) = self.server.as_deref() else {
            return Some(false);
        };
        let answer = self
            .connection
            .call_method(Some(server), PATH, Some(INTERFACE), "GetCapabilities", &())
            .and_then(|reply| reply.body().deserialize::<Vec<String>>());
        match answer {
            Ok(capabilities) => Some(
                capabilities
                    .iter()
                    .any(|capability| capability == live_hint::CAPABILITY),
            ),
            Err(error) => {
                self.log.failure(&error);
                None
            }
        }
    }

    /// Asks the server what it takes and starts over with the answer.
    fn greet(&mut self, state: &mut State) {
        let capable = self.capable();
        state.server_changed(capable == Some(true));
        if capable.is_none() {
            state.failed(Instant::now());
        }
    }

    fn notify(&mut self, identity: &Identity, update: &Update) -> Option<u32> {
        let server = self.server.as_deref()?;
        let face = &update.face;
        let actions: Vec<&str> = face
            .actions
            .iter()
            .flat_map(|(key, label)| [key.as_str(), label.as_str()])
            .collect();
        let mut hints = HashMap::from([
            (live_hint::HINT, Value::from(true)),
            (
                "desktop-entry",
                Value::from(identity.desktop_entry.as_str()),
            ),
        ]);
        if let Some(percent) = face.percent {
            hints.insert("value", Value::from(i32::from(percent.min(100))));
        }
        let answer = self
            .connection
            .call_method(
                Some(server),
                PATH,
                Some(INTERFACE),
                "Notify",
                &(
                    identity.app_name.as_str(),
                    update.replaces_id,
                    "",
                    face.summary.as_str(),
                    face.body.as_str(),
                    actions,
                    hints,
                    0_i32,
                ),
            )
            .and_then(|reply| reply.body().deserialize::<u32>());
        answer.map_err(|error| self.log.failure(&error)).ok()
    }

    fn close(&mut self, id: u32) {
        let Some(server) = self.server.as_deref() else {
            return;
        };
        let answer = self.connection.call_method(
            Some(server),
            PATH,
            Some(INTERFACE),
            "CloseNotification",
            &(id),
        );
        if let Err(error) = answer {
            self.log.failure(&error);
        }
    }

    /// Handles every signal already received and leaves `waker` for the next.
    fn read(&mut self, waker: &Waker, state: &mut State, on_action: &dyn Fn(u64, &str)) {
        let mut context = Context::from_waker(waker);
        for index in 0..self.signals.len() {
            while let Poll::Ready(Some(item)) =
                Pin::new(&mut self.signals[index]).poll_next(&mut context)
            {
                match item {
                    Ok(message) => self.signal(&message, state, on_action),
                    Err(error) => self.log.failure(&error),
                }
            }
        }
    }

    fn signal(&mut self, message: &Message, state: &mut State, on_action: &dyn Fn(u64, &str)) {
        let header = message.header();
        let sender = header.sender().map(|name| name.as_str());
        match header.member().map(|member| member.as_str()) {
            Some("ActionInvoked") if sender.is_some() && sender == self.server.as_deref() => {
                if let Ok((id, key)) = message.body().deserialize::<(u32, String)>() {
                    if let Some(tag) = state.tag_of(id) {
                        on_action(tag, &key);
                    }
                }
            }
            Some("NameOwnerChanged") if sender == Some("org.freedesktop.DBus") => {
                if let Ok((name, _, new)) = message.body().deserialize::<(String, String, String)>()
                {
                    let new = Some(new).filter(|owner| !owner.is_empty());
                    if name == SERVICE && new != self.server {
                        self.server = new;
                        state.failures = 0;
                        self.greet(state);
                    }
                }
            }
            _ => {}
        }
    }
}

/// A new connection, already greeted.
fn open(state: &mut State, log: &mut Log) -> Option<Bus> {
    match Bus::connect() {
        Ok(mut bus) => {
            bus.log = *log;
            bus.greet(state);
            *log = bus.log;
            Some(bus)
        }
        Err(error) => {
            log.failure(&error);
            state.failed(Instant::now());
            None
        }
    }
}

fn run(
    identity: &Identity,
    inbox: &Receiver<Command>,
    wake: Sender<Command>,
    on_action: &dyn Fn(u64, &str),
) {
    let waker = Waker::from(Arc::new(BusWaker(wake)));
    let mut state = State::default();
    let mut log = Log::default();
    let mut bus = open(&mut state, &mut log);
    loop {
        if state.retry_due(Instant::now()) {
            // The old connection goes first: its notices go with it.
            if let Some(old) = bus.take() {
                log = old.log;
            }
            bus = open(&mut state, &mut log);
        }
        if let Some(bus) = bus.as_mut() {
            bus.read(&waker, &mut state, on_action);
            let updates = state.due(Instant::now());
            let mut clean = !updates.is_empty();
            for update in updates {
                match bus.notify(identity, &update) {
                    Some(id) => {
                        if let Some(late) = state.sent(update.tag, id) {
                            bus.close(late);
                        }
                    }
                    None => {
                        clean = false;
                        if update.replaces_id == 0 {
                            state.failed(Instant::now());
                            break;
                        }
                    }
                }
            }
            if clean {
                state.failures = 0;
            }
        }
        let first = match state.next_due(Instant::now()) {
            Some(wait) => match inbox.recv_timeout(wait) {
                Ok(command) => Some(command),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            },
            None => match inbox.recv() {
                Ok(command) => Some(command),
                Err(mpsc::RecvError) => return,
            },
        };
        for command in first.into_iter().chain(inbox.try_iter().take(BATCH)) {
            match command {
                Command::Show(tag, face) => state.show(tag, face),
                Command::End(tag) => {
                    if let (Some(id), Some(bus)) = (state.end(tag), bus.as_mut()) {
                        bus.close(id);
                    }
                }
                Command::Wake => {}
                Command::Shutdown(done) => {
                    if let Some(bus) = bus.as_mut() {
                        for id in state.ids() {
                            bus.close(id);
                        }
                    }
                    let _ = done.send(());
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Face, State, Update, PACE, RETRY};
    use std::time::{Duration, Instant};

    fn face(percent: u8) -> Face {
        Face {
            summary: "Copying".to_owned(),
            body: String::new(),
            percent: Some(percent),
            actions: Vec::new(),
        }
    }

    fn update(tag: u64, replaces_id: u32, percent: u8) -> Update {
        Update {
            tag,
            replaces_id,
            face: face(percent),
        }
    }

    fn serving() -> State {
        let mut state = State::default();
        state.server_changed(true);
        state
    }

    #[test]
    fn updates_are_coalesced_to_the_last() {
        let mut state = serving();
        let start = Instant::now();
        state.show(1, face(10));
        assert_eq!(state.due(start), [update(1, 0, 10)]);
        assert_eq!(state.sent(1, 7), None);

        state.show(1, face(20));
        state.show(1, face(30));
        let early = start + Duration::from_millis(100);
        assert_eq!(state.due(early), []);
        assert_eq!(state.next_due(early), Some(Duration::from_millis(150)));
        assert_eq!(state.due(start + PACE), [update(1, 7, 30)]);
        assert_eq!(state.next_due(start + PACE), None);
    }

    #[test]
    fn an_end_before_the_id_closes_the_late_notice() {
        let mut state = serving();
        state.show(1, face(10));
        state.due(Instant::now());
        assert_eq!(state.end(1), None);
        assert_eq!(state.sent(1, 7), Some(7));
        assert_eq!(state.tag_of(7), None);
    }

    #[test]
    fn without_the_capability_nothing_is_sent() {
        let mut state = State::default();
        let now = Instant::now();
        state.show(1, face(10));
        assert_eq!(state.due(now), []);
        assert_eq!(state.next_due(now), None);
        assert_eq!(state.end(1), None);
    }

    #[test]
    fn a_lost_first_post_waits_for_a_new_connection() {
        let mut state = serving();
        let start = Instant::now();
        state.show(1, face(10));
        state.due(start);
        state.failed(start);
        state.show(1, face(20));
        assert_eq!(state.due(start + PACE), []);
        assert_eq!(state.next_due(start), Some(RETRY));
        assert!(!state.retry_due(start + PACE));
        assert!(state.retry_due(start + RETRY));

        state.server_changed(true);
        assert_eq!(state.due(start + RETRY), [update(1, 0, 20)]);
        state.failed(start);
        assert_eq!(state.next_due(start), Some(RETRY * 2));
        for _ in 0..20 {
            state.failed(start);
        }
        assert_eq!(state.next_due(start), Some(RETRY * 32));
        state.end(1);
        assert_eq!(state.next_due(start), None);
        assert!(!state.retry_due(start + RETRY * 32));
    }

    #[test]
    fn a_new_server_gets_what_is_alive() {
        let mut state = serving();
        let now = Instant::now();
        state.show(1, face(10));
        state.show(2, face(20));
        state.due(now);
        state.sent(1, 7);
        state.sent(2, 8);
        assert_eq!(state.tag_of(8), Some(2));
        assert_eq!(state.end(2), Some(8));

        state.server_changed(false);
        assert_eq!(state.tag_of(7), None);
        state.show(1, face(50));
        assert_eq!(state.due(now), []);

        state.server_changed(true);
        assert_eq!(state.due(now), [update(1, 0, 50)]);
    }
}
