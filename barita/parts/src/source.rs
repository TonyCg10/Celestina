//! Where the pages read Calisto from (the live client or the preview's fake), the wake-up the client
//! sends the loop, and the workers that run a blocking call.

use std::{
    io,
    sync::{Arc, Mutex, PoisonError},
};

use calisto_client::{
    Area, AreaView, CalistoConfig, Client, ConnectionItem, DestinationItem, DriftItem, FakeSource,
    FlatpakItem, Item, JournalItem, ListenerItem, OverviewItem, PendingReview, PermissionItem,
    ReviewItem, SensorItem, ServiceItem, Source, VulnerabilityItem,
};
use celestina_app::{
    mode::Mode,
    worker::{spawn_holding, Delivery, Posts},
    Sender,
};

use crate::message::Message;

/// 2026-12-24T22:00:00Z, just after the newest stamp of the preview's scans.
pub const TEST_NOW: i64 = 1_798_149_600;

/// The environment variable that selects the preview's data.
pub const VARIABLE: &str = "BARITA_FAKE";

/// The thread name of the workers.
const THREAD_NAME: &str = "barita-worker";

/// The way from the client's threads into the loop: it exists once the loop runs.
#[derive(Clone, Default)]
pub struct Wake {
    sender: Arc<Mutex<Option<Sender<Message>>>>,
}

impl Wake {
    pub fn new() -> Wake {
        Wake::default()
    }

    /// The loop runs: from now on a change reaches it.
    pub fn connect(&self, sender: Sender<Message>) {
        *self.sender.lock().unwrap_or_else(PoisonError::into_inner) = Some(sender);
    }

    /// Something changed in the client: the loop redraws.
    pub fn fire(&self) {
        let guard = self.sender.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(sender) = guard.as_ref() {
            // A loop that is gone has nobody to wake.
            let _ = sender.send(Message::Changed);
        }
    }
}

/// The source for `mode`: Calisto's socket, or the data of the approved preview.
pub fn source_of(mode: Mode, wake: &Wake) -> Arc<dyn Source> {
    match mode {
        Mode::Fake => Arc::new(FakeSource::preview()),
        Mode::Real => {
            let wake = wake.clone();
            Arc::new(Client::spawn(
                CalistoConfig::from_env(),
                &Area::ALL,
                move || {
                    wake.fire();
                },
            ))
        }
    }
}

/// What a page holds to start a worker: the way into the loop, which only exists once it runs.
#[derive(Clone, Debug, Default)]
pub struct Workers {
    posts: Posts<Message>,
}

impl Workers {
    pub fn new() -> Workers {
        Workers::default()
    }

    /// Called once by the setup of `run`.
    pub fn connect(&self, sender: Sender<Message>) {
        self.posts.connect(sender);
    }

    /// Starts `work` on a thread of its own and posts `wrap` of its result; `Ok(false)` before the
    /// loop runs, when there is nowhere to send it.
    ///
    /// # Errors
    ///
    /// The operating system refused the thread.
    pub fn spawn<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
        wrap: fn(T) -> Message,
    ) -> io::Result<bool> {
        let delivery: Option<Delivery<Message>> = self.posts.delivery();
        match delivery {
            Some(delivery) => spawn_holding(THREAD_NAME, (), delivery, move |post| {
                // A loop that is gone has nobody to tell.
                let _ = post(wrap(work()));
            })
            .map(|()| true),
            None => Ok(false),
        }
    }
}

/// What a page reads and acts through: the source, the workers and the session's time zone.
#[derive(Clone)]
pub struct Env {
    pub source: Arc<dyn Source>,
    pub workers: Workers,
    pub zone: crate::clock::Zone,
}

impl Env {
    /// The seconds since the epoch the pages measure ages against. The tests stand still, so no
    /// "hace N" in the preview's data changes with the day they run.
    pub fn now(&self) -> i64 {
        // `cfg!`, not `#[cfg]`: the checks build with the feature on and would skip the real clock.
        if cfg!(any(test, feature = "test-support")) {
            TEST_NOW
        } else {
            crate::clock::now()
        }
    }
}

/// The items of one kind in an area.
fn kind_of<'a, T>(view: &'a AreaView, pick: impl Fn(&'a Item) -> Option<&'a T>) -> Vec<&'a T> {
    view.items.iter().filter_map(pick).collect()
}

pub fn overview(view: &AreaView) -> Option<&OverviewItem> {
    view.items.iter().find_map(|item| match item {
        Item::Overview(item) => Some(item),
        _ => None,
    })
}

pub fn vulnerabilities(view: &AreaView) -> Vec<&VulnerabilityItem> {
    kind_of(view, |item| match item {
        Item::Vulnerability(item) => Some(item),
        _ => None,
    })
}

pub fn sensors(view: &AreaView) -> Vec<&SensorItem> {
    kind_of(view, |item| match item {
        Item::Sensor(item) => Some(item),
        _ => None,
    })
}

pub fn reviews(view: &AreaView) -> Vec<&ReviewItem> {
    kind_of(view, |item| match item {
        Item::Review(item) => Some(item),
        _ => None,
    })
}

pub fn pending_reviews(view: &AreaView) -> Vec<&PendingReview> {
    kind_of(view, |item| match item {
        Item::AurPending(item) => Some(item),
        _ => None,
    })
}

pub fn listeners(view: &AreaView) -> Vec<&ListenerItem> {
    kind_of(view, |item| match item {
        Item::Listener(item) => Some(item),
        _ => None,
    })
}

pub fn services(view: &AreaView) -> Vec<&ServiceItem> {
    kind_of(view, |item| match item {
        Item::Service(item) => Some(item),
        _ => None,
    })
}

pub fn journal(view: &AreaView) -> Vec<&JournalItem> {
    kind_of(view, |item| match item {
        Item::Journal(item) => Some(item),
        _ => None,
    })
}

pub fn permissions(view: &AreaView) -> Vec<&PermissionItem> {
    kind_of(view, |item| match item {
        Item::Permission(item) => Some(item),
        _ => None,
    })
}

pub fn flatpak(view: &AreaView) -> Vec<&FlatpakItem> {
    kind_of(view, |item| match item {
        Item::Flatpak(item) => Some(item),
        _ => None,
    })
}

pub fn connections(view: &AreaView) -> Vec<&ConnectionItem> {
    kind_of(view, |item| match item {
        Item::Connection(item) => Some(item),
        _ => None,
    })
}

pub fn destinations(view: &AreaView) -> Vec<&DestinationItem> {
    kind_of(view, |item| match item {
        Item::Destination(item) => Some(item),
        _ => None,
    })
}

pub fn drift(view: &AreaView) -> Vec<&DriftItem> {
    kind_of(view, |item| match item {
        Item::Drift(item) => Some(item),
        _ => None,
    })
}

/// What a worker that made a net request brings back to the loop.
#[derive(Debug)]
pub struct NetDone {
    /// Which of the window's net calls this answers.
    pub tag: u64,
    pub result: Result<calisto_client::NetResult, calisto_client::CallError>,
}

/// What a worker that asked for an application's folders brings back to the loop.
#[derive(Debug)]
pub struct Found {
    /// Which of the page's calls this answers.
    pub tag: u64,
    pub result: Result<Vec<calisto_client::FoundFolder>, calisto_client::CallError>,
}

/// What a worker that called `act` or `undo` brings back to the loop.
#[derive(Debug)]
pub struct Acted {
    /// The page that asked.
    pub section: crate::message::Section,
    /// Which of the page's calls this answers (the page numbers its own).
    pub tag: u64,
    pub result: Result<calisto_client::ActionResult, calisto_client::CallError>,
}
