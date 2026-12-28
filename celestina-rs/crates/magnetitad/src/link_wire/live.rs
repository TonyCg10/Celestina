//! Live notices (`x-celestina-live`) of the phone's file transfers: progress,
//! its throttle and the cancel press, posted from one owned thread.

use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tokio::sync::Notify;
use zbus::blocking::Connection;

use super::copy::{self, Direction};
use crate::lock::LockOk;

/// The least time between two updates of one notice.
const PACE: Duration = Duration::from_millis(250);
/// How long an unchanged percentage may hold back the byte count.
const REFRESH: Duration = Duration::from_secs(1);

/// What a notice says now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Face {
    pub(crate) summary: String,
    pub(crate) body: String,
    pub(crate) percent: u8,
}

/// What became of a post.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Posted {
    /// On screen under this id.
    Shown(u32),
    /// The server takes no live notices: this one is not to be tried again.
    Refused,
    /// Nobody answered.
    Failed,
}

/// Where the notices are shown; called only from the notices' thread.
pub(crate) trait LiveServer: Send {
    /// Who serves notifications now; its ids mean nothing to another one.
    fn owner(&mut self) -> Option<String>;
    /// Shows or replaces (`replaces` non-zero).
    fn post(&mut self, replaces: u32, face: &Face) -> Posted;
    fn close(&mut self, id: u32);
}

/// The session's `org.freedesktop.Notifications`.
pub(crate) struct DbusLive {
    connection: Connection,
    /// The server's `body-markup`, as last asked.
    markup: bool,
}

impl DbusLive {
    pub(crate) fn new(connection: Connection) -> Self {
        Self {
            connection,
            markup: true,
        }
    }
}

impl LiveServer for DbusLive {
    fn owner(&mut self) -> Option<String> {
        crate::notify::owner(&self.connection)
    }

    fn post(&mut self, replaces: u32, face: &Face) -> Posted {
        // Asked before each new notice: without the capability every update
        // would be a banner.
        if replaces == 0 {
            match crate::notify::live_server(&self.connection) {
                Some(Some(markup)) => self.markup = markup,
                Some(None) => return Posted::Refused,
                None => return Posted::Failed,
            }
        }
        let body = crate::notify::plain_body(&face.body, self.markup);
        crate::notify::post_live(
            &self.connection,
            replaces,
            &face.summary,
            &body,
            face.percent,
        )
        .map_or(Posted::Failed, Posted::Shown)
    }

    fn close(&mut self, id: u32) {
        crate::notify::close(&self.connection, id);
    }
}

struct Entry {
    face: Face,
    /// The server's id; 0 until it answers.
    id: u32,
    /// Who gave `id`.
    server: Option<String>,
    /// The server takes no live notices.
    refused: bool,
    dirty: bool,
    ended: bool,
    cancel: Arc<Notify>,
}

#[derive(Default)]
struct State {
    next: u64,
    entries: BTreeMap<u64, Entry>,
    /// The entry whose post is in flight.
    posting: Option<u64>,
    stopping: bool,
}

type Shared = Arc<(Mutex<State>, Condvar)>;

/// The daemon's live notices. An update overwrites the one still waiting, so
/// a slow server holds one entry per transfer and never a queue. The default
/// has no server and shows nothing.
#[derive(Default)]
pub(crate) struct Notices {
    shared: Option<Shared>,
}

impl Notices {
    pub(crate) fn on(server: impl LiveServer + 'static) -> Self {
        let shared: Shared = Arc::default();
        let worker = Arc::clone(&shared);
        let spawned = thread::Builder::new()
            .name("magnetita-live".into())
            .spawn(move || run(&worker, server));
        Self {
            shared: spawned.is_ok().then_some(shared),
        }
    }

    /// The notice of one transfer of `size` bytes, `done` of them already
    /// there. Dropping the ticket closes it.
    pub(crate) fn start(
        self: &Arc<Self>,
        direction: Direction,
        file: &str,
        device: &str,
        size: u64,
        done: u64,
    ) -> Ticket {
        let mut ticket = Ticket {
            notices: Arc::clone(self),
            key: 0,
            cancel: Arc::default(),
            direction,
            device: device.to_owned(),
            summary: copy::summary(direction, file),
            size,
            throttle: Throttle::default(),
        };
        if let Some(shared) = &self.shared {
            let face = ticket.face(done);
            ticket.throttle.due(Instant::now(), face.percent);
            let mut state = shared.0.lock_ok();
            state.next += 1;
            ticket.key = state.next;
            let entry = Entry {
                face,
                id: 0,
                server: None,
                refused: false,
                dirty: true,
                ended: false,
                cancel: Arc::clone(&ticket.cancel),
            };
            state.entries.insert(ticket.key, entry);
            shared.1.notify_one();
        }
        ticket
    }

    /// The server's notice `id` had its cancel button pressed.
    pub(crate) fn cancel(&self, id: u32) {
        let Some(shared) = &self.shared else { return };
        let state = shared.0.lock_ok();
        if let Some(entry) = state.entries.values().find(|e| e.id == id && id != 0) {
            // Kept as a permit if the transfer is not waiting right now.
            entry.cancel.notify_one();
        }
    }

    fn update(&self, key: u64, face: Face) {
        let Some(shared) = &self.shared else { return };
        if let Some(entry) = shared.0.lock_ok().entries.get_mut(&key) {
            entry.face = face;
            entry.dirty = true;
            shared.1.notify_one();
        }
    }

    fn end(&self, key: u64) {
        let Some(shared) = &self.shared else { return };
        let mut state = shared.0.lock_ok();
        let posting = state.posting == Some(key);
        let Some(entry) = state.entries.get_mut(&key) else {
            return;
        };
        entry.ended = true;
        // Never shown and nothing on its way: there is nothing to close.
        if entry.id == 0 && !posting {
            state.entries.remove(&key);
        }
        shared.1.notify_one();
    }
}

impl Drop for Notices {
    /// Lets the thread close what ended, then leave. Not joined: a hung
    /// server must not hold the daemon, and leaving the bus retires the rest.
    fn drop(&mut self) {
        if let Some(shared) = &self.shared {
            shared.0.lock_ok().stopping = true;
            shared.1.notify_one();
        }
    }
}

fn run(shared: &Shared, mut server: impl LiveServer) {
    let (lock, wake) = &**shared;
    let mut state = lock.lock_ok();
    loop {
        let ended = state.entries.iter().find(|(_, e)| e.ended);
        if let Some((&key, _)) = ended {
            let entry = state.entries.remove(&key);
            if let Some(entry) = entry.filter(|e| e.id != 0) {
                drop(state);
                // Another server may have given that id to another notice.
                if server.owner() == entry.server {
                    server.close(entry.id);
                }
                state = lock.lock_ok();
            }
            continue;
        }
        let dirty = state
            .entries
            .iter_mut()
            .find(|(_, e)| e.dirty && !e.refused);
        if let Some((&key, entry)) = dirty {
            entry.dirty = false;
            let (id, face, gave) = (entry.id, entry.face.clone(), entry.server.clone());
            state.posting = Some(key);
            drop(state);
            let owner = server.owner();
            let replaces = if gave == owner { id } else { 0 };
            let posted = server.post(replaces, &face);
            state = lock.lock_ok();
            state.posting = None;
            if let Some(entry) = state.entries.get_mut(&key) {
                match posted {
                    Posted::Shown(new) => {
                        entry.id = new;
                        entry.server = owner;
                    }
                    Posted::Refused => entry.refused = true,
                    Posted::Failed => {}
                }
            }
            continue;
        }
        if state.stopping {
            return;
        }
        state = wake.wait(state).unwrap_or_else(|e| e.into_inner());
    }
}

/// At most one update per [`PACE`], and only for a new percentage or after
/// [`REFRESH`].
#[derive(Default)]
pub(crate) struct Throttle {
    last: Option<(Instant, u8)>,
}

impl Throttle {
    pub(crate) fn due(&mut self, now: Instant, percent: u8) -> bool {
        let due = self.last.is_none_or(|(at, shown)| {
            let since = now.saturating_duration_since(at);
            since >= PACE && (percent != shown || since >= REFRESH)
        });
        if due {
            self.last = Some((now, percent));
        }
        due
    }
}

/// One transfer's notice.
pub(crate) struct Ticket {
    notices: Arc<Notices>,
    key: u64,
    cancel: Arc<Notify>,
    direction: Direction,
    device: String,
    summary: String,
    size: u64,
    throttle: Throttle,
}

impl Ticket {
    /// Resolves when the cancel button of this notice is pressed.
    pub(crate) fn cancel_signal(&self) -> Arc<Notify> {
        Arc::clone(&self.cancel)
    }

    /// `done` bytes have crossed.
    pub(crate) fn progress(&mut self, done: u64) {
        let face = self.face(done);
        if self.throttle.due(Instant::now(), face.percent) {
            self.notices.update(self.key, face);
        }
    }

    fn face(&self, done: u64) -> Face {
        let percent = done.saturating_mul(100).checked_div(self.size);
        Face {
            summary: self.summary.clone(),
            body: copy::body(self.direction, &self.device, done, self.size),
            percent: percent.map_or(100, |p| p.min(100) as u8),
        }
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.notices.end(self.key);
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;

    /// What would be on screen; ids count up from 1.
    #[derive(Clone, Default)]
    pub(crate) struct Recorder {
        pub(crate) posted: Arc<Mutex<Vec<(u32, Face)>>>,
        pub(crate) closed: Arc<Mutex<Vec<u32>>>,
        pub(crate) next: u32,
        /// Stands for the server's unique name.
        pub(crate) serving: Arc<Mutex<u32>>,
        pub(crate) refuses: bool,
        /// Every post asked for, shown or not.
        pub(crate) asked: Arc<Mutex<u32>>,
    }

    impl LiveServer for Recorder {
        fn owner(&mut self) -> Option<String> {
            Some(format!(":1.{}", self.serving.lock_ok()))
        }

        fn post(&mut self, replaces: u32, face: &Face) -> Posted {
            *self.asked.lock_ok() += 1;
            if self.refuses {
                return Posted::Refused;
            }
            let id = if replaces != 0 {
                replaces
            } else {
                self.next += 1;
                self.next
            };
            self.posted.lock_ok().push((id, face.clone()));
            Posted::Shown(id)
        }

        fn close(&mut self, id: u32) {
            self.closed.lock_ok().push(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::Recorder;
    use super::*;

    fn wait(done: impl Fn() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while !done() {
            assert!(Instant::now() < deadline, "the notices' thread did not act");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn face(percent: u8) -> Face {
        Face {
            summary: "a.iso".to_owned(),
            body: String::new(),
            percent,
        }
    }

    fn start(notices: &Arc<Notices>) -> Ticket {
        notices.start(Direction::Receive, "a.iso", "phone", 100, 0)
    }

    #[test]
    fn a_new_server_gets_a_new_notice_and_no_old_close() {
        let recorder = Recorder::default();
        let notices = Arc::new(Notices::on(recorder.clone()));
        let ticket = start(&notices);
        wait(|| recorder.posted.lock_ok().len() == 1);
        *recorder.serving.lock_ok() = 1;
        notices.update(ticket.key, face(50));
        wait(|| recorder.posted.lock_ok().len() == 2);
        assert_eq!(recorder.posted.lock_ok()[1].0, 2);

        *recorder.serving.lock_ok() = 2;
        drop(ticket);
        let next = start(&notices);
        wait(|| recorder.posted.lock_ok().len() == 3);
        assert_eq!(*recorder.closed.lock_ok(), [0u32; 0]);
        drop(next);
        wait(|| *recorder.closed.lock_ok() == [3]);
    }

    #[test]
    fn a_refused_notice_is_not_posted_again() {
        let recorder = Recorder {
            refuses: true,
            ..Recorder::default()
        };
        let notices = Arc::new(Notices::on(recorder.clone()));
        let ticket = start(&notices);
        wait(|| *recorder.asked.lock_ok() == 1);
        notices.update(ticket.key, face(50));
        // A later notice is asked for: by then the update has had its turn.
        let other = start(&notices);
        wait(|| *recorder.asked.lock_ok() >= 2);
        thread::sleep(Duration::from_millis(50));
        assert_eq!(*recorder.asked.lock_ok(), 2);
        drop((ticket, other));
    }
}
