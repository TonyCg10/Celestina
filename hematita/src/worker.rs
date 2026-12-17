//! How a section runs a blocking call: on a thread of its own, publishing the
//! result through the window's [`Sender`] as a [`Message`] (the base's one
//! loop with workers). Every section of the later units goes through here,
//! and so does the window's one subscription to the snapshots.

use std::{io, sync::Arc, thread};

use celestina_app::{
    worker::{spawn_holding, Delivery, Posts},
    Sender,
};
use hematita_engine::sampler::{self, Snapshot};

use crate::{
    app::Message,
    fake::{Mode, Script},
};

/// The name of the threads the sections' workers run on.
const THREAD_NAME: &str = "hematita-worker";

/// What a section holds to start workers: the way into the window's loop,
/// which only exists once the loop runs (`run`'s setup hands it over through
/// [`Workers::connect`]).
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

    /// A way to post for a worker that answers more than once (a scan's
    /// progress, an action's count); `None` before the loop runs.
    pub fn delivery(&self) -> Option<Delivery<Message>> {
        self.posts.delivery()
    }

    /// Starts `work` on a thread of its own and posts `wrap` of its result;
    /// `Ok(false)` before the loop runs, when there is nowhere to send it.
    ///
    /// # Errors
    ///
    /// The operating system refused the thread.
    pub fn spawn<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
        wrap: fn(T) -> Message,
    ) -> io::Result<bool> {
        match self.posts.delivery() {
            Some(delivery) => spawn_holding(THREAD_NAME, (), delivery, move |post| {
                // A loop that is gone has nobody to tell.
                let _ = post(wrap(work()));
            })
            .map(|()| true),
            None => Ok(false),
        }
    }
}

/// Starts the window's one source of snapshots: the engine's sampler, or in
/// fake mode the scripted machine on a thread of its own at the sampler's
/// cadence. `post` gets each snapshot and says whether anyone still listens;
/// the scripted thread ends when nobody does (the sampler's hub outlives its
/// subscribers by design). The window drops a stale snapshot.
///
/// # Errors
///
/// The operating system refused the thread, or the sampler's hub is broken.
pub fn subscribe(
    mode: Mode,
    post: impl Fn(Arc<Snapshot>) -> bool + Send + 'static,
) -> io::Result<()> {
    match mode {
        Mode::Real => sampler::subscribe(move |snapshot| {
            post(Arc::new(snapshot.clone()));
        }),
        Mode::Fake => thread::Builder::new()
            .name("hematita-fake-sampler".to_owned())
            .spawn(move || {
                let mut script = Script::new();
                while post(Arc::new(script.next_snapshot())) {
                    thread::sleep(sampler::INTERVAL);
                }
            })
            .map(|_| ()),
    }
}
