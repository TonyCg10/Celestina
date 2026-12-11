//! How a section runs a blocking call: on a thread of its own, publishing the
//! result through the window's [`Sender`] as a [`Message`] (the base's one
//! loop with workers). Every section of the later units goes through here.

use std::{cell::OnceCell, io, rc::Rc, thread};

use celestina_app::Sender;

use crate::app::Message;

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
        .name("cuprita-worker".to_owned())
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
