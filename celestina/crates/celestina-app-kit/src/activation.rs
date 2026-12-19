//! The adapter between the suite's single-instance hand-off
//! (`celestina_core::activation`, the `org.celestina.Application1` interface
//! an application serves on its bus name) and the application's loop: a
//! second launch's `Activate` and `Open` arrive as the application's own
//! messages, queued as [`Activatable`] asks.
//!
//! The name is claimed before any window exists, and the loop only exists
//! later, so the adapter is made first ([`Handoff::new`]) and connected to the
//! loop's sender once it runs ([`Handoff::connect`]).

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
};

use celestina_core::activation::{self, Activatable, ActivationName, Owner};

use crate::worker::Poster;

/// How a request reaches the window's loop.
type Post<M> = Box<dyn Fn(M) + Send>;

/// Where the requests of other launches go: nowhere until the loop runs.
pub struct Handoff<M> {
    post: Arc<Mutex<Option<Post<M>>>>,
}

impl<M> Clone for Handoff<M> {
    fn clone(&self) -> Self {
        Handoff {
            post: Arc::clone(&self.post),
        }
    }
}

impl<M> Default for Handoff<M> {
    fn default() -> Self {
        Handoff {
            post: Arc::default(),
        }
    }
}

impl<M> std::fmt::Debug for Handoff<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Handoff").finish_non_exhaustive()
    }
}

impl<M: Send + 'static> Handoff<M> {
    /// A hand-off that reaches nobody yet.
    pub fn new() -> Handoff<M> {
        Handoff::default()
    }

    /// The loop runs: requests reach it through `post` from now on.
    pub fn connect(&self, post: impl Fn(M) + Send + 'static) {
        *self.post.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(post));
    }

    /// [`Handoff::connect`] to the loop's own sender.
    pub fn connect_sender(&self, sender: impl Poster<M>) {
        self.connect(move |message| {
            // A loop that is gone has nobody to raise.
            let _ = sender.post(message);
        });
    }

    fn post(&self, message: M) {
        let guard = self.post.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(post) = guard.as_ref() {
            post(message);
        }
    }
}

/// The served object: turns a request into the application's message and
/// queues it, never blocking the bus.
struct Served<M, A, O> {
    handoff: Handoff<M>,
    on_activate: A,
    on_open: O,
}

impl<M, A, O> Activatable for Served<M, A, O>
where
    M: Send + 'static,
    A: Fn() -> M + Send + 'static,
    O: Fn(Vec<PathBuf>) -> M + Send + 'static,
{
    fn activate(&self) {
        self.handoff.post((self.on_activate)());
    }

    fn open(&self, paths: Vec<PathBuf>) {
        self.handoff.post((self.on_open)(paths));
    }
}

/// Claims `name` before any window exists and serves `Activate` and `Open`
/// for `handoff`. A running instance takes this launch (with the paths in
/// `argv_paths`, if any) and the process exits 0 here; `None` means the bus
/// could not settle it (said on stderr) and the launch goes on alone.
/// `on_activate` and `on_open` make the message each request becomes.
pub fn serve<M, A, O>(
    name: ActivationName,
    handoff: &Handoff<M>,
    argv_paths: &[PathBuf],
    on_activate: A,
    on_open: O,
) -> Option<Owner>
where
    M: Send + 'static,
    A: Fn() -> M + Send + 'static,
    O: Fn(Vec<PathBuf>) -> M + Send + 'static,
{
    activation::claim_or_exit(name, served(handoff, on_activate, on_open), argv_paths)
}

/// The object [`serve`] puts on the bus, without the bus: what a request
/// becomes as the application's message, posted to `handoff`.
pub fn served<M, A, O>(handoff: &Handoff<M>, on_activate: A, on_open: O) -> Box<dyn Activatable>
where
    M: Send + 'static,
    A: Fn() -> M + Send + 'static,
    O: Fn(Vec<PathBuf>) -> M + Send + 'static,
{
    Box::new(Served {
        handoff: handoff.clone(),
        on_activate,
        on_open,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[derive(Debug, PartialEq)]
    enum Msg {
        Activate,
        Open(Vec<PathBuf>),
    }

    fn served(handoff: &Handoff<Msg>) -> Box<dyn Activatable> {
        super::served(handoff, || Msg::Activate, Msg::Open)
    }

    #[test]
    fn a_request_before_the_loop_runs_is_dropped_not_queued_here() {
        let handoff = Handoff::new();
        served(&handoff).activate();
        let (tx, rx) = mpsc::channel();
        handoff.connect(move |message| {
            let _ = tx.send(message);
        });
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn requests_become_the_applications_messages() {
        let handoff = Handoff::new();
        let (tx, rx) = mpsc::channel();
        handoff.connect(move |message| {
            let _ = tx.send(message);
        });
        let served = served(&handoff);
        served.activate();
        served.open(vec![PathBuf::from("/tmp/a")]);
        assert_eq!(rx.try_recv(), Ok(Msg::Activate));
        assert_eq!(rx.try_recv(), Ok(Msg::Open(vec![PathBuf::from("/tmp/a")])));
    }
}
