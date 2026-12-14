//! The single-instance hand-off: a second launch asks the running window to
//! raise itself and exits (`celestina_core::activation`, used unchanged).

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
};

use celestina_core::activation::{self, Activatable, ActivationName, Owner};

use crate::app::Message;

/// The bus name of the Rust build while it is validated beside the Qt build,
/// which owns `org.celestina.Hematita`. The switch unit changes this one
/// constant to the real name.
pub const NAME: ActivationName = ActivationName("org.celestina.HematitaRust");

/// How a request reaches the window's loop: its sender's `send`.
type Post = Box<dyn Fn(Message) + Send>;

/// Turns a request from another launch into a [`Message::Activate`], or a
/// [`Message::Open`] of the folder it handed over, for the window's loop. It
/// only queues, as [`Activatable`] asks.
#[derive(Clone, Default)]
pub struct Raise {
    post: Arc<Mutex<Option<Post>>>,
}

impl std::fmt::Debug for Raise {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Raise").finish_non_exhaustive()
    }
}

impl Raise {
    pub fn new() -> Raise {
        Raise::default()
    }

    /// The loop runs: requests reach it through `post` from now on.
    pub fn connect(&self, post: impl Fn(Message) + Send + 'static) {
        *self.post.lock().unwrap_or_else(PoisonError::into_inner) = Some(Box::new(post));
    }

    fn post(&self, message: Message) {
        let guard = self.post.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(post) = guard.as_ref() {
            post(message);
        }
    }
}

impl Activatable for Raise {
    fn activate(&self) {
        self.post(Message::Activate);
    }

    /// One storage view: the first folder is browsed, the rest are not (as
    /// the Qt build's hand-off).
    fn open(&self, paths: Vec<PathBuf>) {
        if paths.len() > 1 {
            eprintln!(
                "hematita-rust: browsing the first of {} folders",
                paths.len()
            );
        }
        match paths.into_iter().next() {
            Some(path) => self.post(Message::Open(path)),
            None => self.post(Message::Activate),
        }
    }
}

/// Claims [`NAME`] before any window exists. A running instance takes this
/// launch, with the folder `argv_paths` names if any, and the process exits 0
/// here; `None` means the bus could not settle it (said on stderr) and the
/// launch goes on alone.
pub fn claim(raise: &Raise, argv_paths: &[PathBuf]) -> Option<Owner> {
    activation::claim_or_exit(NAME, Box::new(raise.clone()), argv_paths)
}
