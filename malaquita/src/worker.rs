//! How the window runs a blocking call: on a thread of its own, publishing the result
//! through the window's [`Sender`] as a [`Message`]. Every read of the machine goes here.

use std::io;

use celestina_app::{
    worker::{spawn_holding, Delivery, Posts},
    Sender,
};

use crate::app::Message;

/// The name of the threads the window's workers run on.
const THREAD_NAME: &str = "malaquita-worker";

/// The way into the window's loop, which only exists once the loop runs (`run`'s setup
/// hands it over through [`Workers::connect`]).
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

    /// A way to post for a worker that answers more than once; `None` before the loop runs.
    pub fn delivery(&self) -> Option<Delivery<Message>> {
        self.posts.delivery()
    }

    /// Starts `work` on a thread of its own and posts `wrap` of its result; `Ok(false)`
    /// before the loop runs, when there is nowhere to send it.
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

impl Workers {
    /// Starts `work` on a thread of its own with a way to post as often as it likes;
    /// `Ok(false)` before the loop runs.
    ///
    /// # Errors
    ///
    /// The operating system refused the thread.
    pub fn spawn_stream(
        &self,
        work: impl FnOnce(&dyn Fn(Message) -> bool) + Send + 'static,
    ) -> io::Result<bool> {
        match self.posts.delivery() {
            Some(delivery) => spawn_holding(THREAD_NAME, (), delivery, move |post| {
                work(&*post);
            })
            .map(|()| true),
            None => Ok(false),
        }
    }
}
