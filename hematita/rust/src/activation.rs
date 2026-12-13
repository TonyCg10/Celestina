//! The single-instance hand-off: a second launch asks the running window to
//! raise itself and exits (`celestina_core::activation`, used unchanged).

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
};

use celestina_app::Sender;
use celestina_core::activation::{self, Activatable, ActivationName, Owner};

use crate::app::Message;

/// The bus name of the Rust build while it is validated beside the Qt build,
/// which owns `org.celestina.Hematita`. The switch unit changes this one
/// constant to the real name.
pub const NAME: ActivationName = ActivationName("org.celestina.HematitaRust");

/// Turns a request from another launch into a [`Message::Activate`] for the
/// window's loop. It only queues, as [`Activatable`] asks.
#[derive(Clone, Debug, Default)]
pub struct Raise {
    sender: Arc<Mutex<Option<Sender<Message>>>>,
}

impl Raise {
    pub fn new() -> Raise {
        Raise::default()
    }

    /// The loop runs: requests reach it from now on.
    pub fn connect(&self, sender: Sender<Message>) {
        *self.sender.lock().unwrap_or_else(PoisonError::into_inner) = Some(sender);
    }

    fn post(&self) {
        let guard = self.sender.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(sender) = guard.as_ref() {
            // A loop that is gone has nobody to raise.
            let _ = sender.send(Message::Activate);
        }
    }
}

impl Activatable for Raise {
    fn activate(&self) {
        self.post();
    }

    /// Hematita opens no files from a hand-off yet: a request with paths only
    /// raises the window (the folder argument of Almacenamiento comes with H5).
    fn open(&self, _paths: Vec<PathBuf>) {
        self.post();
    }
}

/// Claims [`NAME`] before any window exists. A running instance takes this
/// launch and the process exits 0 here; `None` means the bus could not settle
/// it (said on stderr) and the launch goes on alone.
pub fn claim(raise: &Raise) -> Option<Owner> {
    activation::claim_or_exit(NAME, Box::new(raise.clone()), &[])
}
