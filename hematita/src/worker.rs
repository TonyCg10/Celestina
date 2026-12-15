//! How a section runs a blocking call: on a thread of its own, publishing the
//! result through the window's [`Sender`] as a [`Message`] (the base's one
//! loop with workers). Every section of the later units goes through here,
//! and so does the window's one subscription to the snapshots.

use std::{cell::OnceCell, io, rc::Rc, sync::Arc, thread};

use celestina_app::{worker::spawn_worker, Sender};
use hematita_engine::sampler::{self, Snapshot};

use crate::{
    app::Message,
    fake::{Mode, Script},
};

/// The name of the threads the sections' workers run on.
const THREAD_NAME: &str = "hematita-worker";

/// What a section holds to start workers: the window's sender, which only
/// exists once the loop runs (`run`'s setup hands it over through
/// [`Workers::connect`]).
#[derive(Clone, Debug, Default)]
pub struct Workers {
    sender: Rc<OnceCell<Sender<Message>>>,
}

impl Workers {
    pub fn new() -> Workers {
        Workers::default()
    }

    /// Called once by the setup of `run`.
    pub fn connect(&self, sender: Sender<Message>) {
        // Set once, here: it cannot be set already.
        let _ = self.sender.set(sender);
    }

    /// The window's sender once the loop runs, for a worker that answers
    /// more than once (a scan's progress, an action's count); `None` before.
    pub fn sender(&self) -> Option<Sender<Message>> {
        self.sender.get().cloned()
    }

    /// Starts `work` as [`spawn_worker`] does; `Ok(false)` before the loop
    /// runs, when there is nowhere to send the result.
    ///
    /// # Errors
    ///
    /// The operating system refused the thread.
    pub fn spawn<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
        wrap: fn(T) -> Message,
    ) -> io::Result<bool> {
        match self.sender.get() {
            Some(sender) => spawn_worker(THREAD_NAME, sender, work, wrap).map(|()| true),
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
