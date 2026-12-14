//! How a section runs a blocking call: on a thread of its own, publishing the
//! result through the window's [`Sender`] as a [`Message`] (the base's one
//! loop with workers). Every section of the later units goes through here,
//! and so does the window's one subscription to the snapshots.

use std::{cell::OnceCell, io, rc::Rc, sync::Arc, thread};

use celestina_app::Sender;
use hematita_engine::sampler::{self, Snapshot};

use crate::{
    app::Message,
    fake::{Mode, Script},
};

/// Runs `work` on a new thread and sends `wrap(result)` through `sender`.
/// The window being gone is not an error: nobody is left to tell.
///
/// # Errors
///
/// The operating system refused the thread.
pub fn spawn_worker<T: Send + 'static>(
    sender: &Sender<Message>,
    work: impl FnOnce() -> T + Send + 'static,
    wrap: fn(T) -> Message,
) -> io::Result<()> {
    let sender = sender.clone();
    run_worker(work, wrap, move |message| {
        // A loop that is gone has nobody to tell.
        let _ = sender.send(message);
    })
    .map(|_| ())
}

/// [`spawn_worker`] over any way of posting; the handle is the thread's.
///
/// # Errors
///
/// The operating system refused the thread.
pub fn run_worker<T, M>(
    work: impl FnOnce() -> T + Send + 'static,
    wrap: impl FnOnce(T) -> M + Send + 'static,
    post: impl FnOnce(M) + Send + 'static,
) -> io::Result<thread::JoinHandle<()>>
where
    T: Send + 'static,
{
    thread::Builder::new()
        .name("hematita-worker".to_owned())
        .spawn(move || post(wrap(work())))
}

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
            Some(sender) => spawn_worker(sender, work, wrap).map(|()| true),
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
