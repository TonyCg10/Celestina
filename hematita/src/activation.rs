//! The single-instance hand-off: a second launch asks the running window to
//! raise itself, or to browse a folder, and exits
//! (`celestina_app::activation`, over `celestina_core::activation`).

use std::path::PathBuf;

use celestina_app::activation::{self, Handoff};
use celestina_core::activation::{self as bus, ActivationName, Owner};

use crate::app::Message;

/// Hematita's bus name and app id, the suite's shared constant.
pub const NAME: ActivationName = bus::HEMATITA;

/// Claims [`NAME`] before any window exists. A running instance takes this
/// launch, with the folder `argv_paths` names if any, and the process exits 0
/// here; `None` means the bus could not settle it (said on stderr) and the
/// launch goes on alone.
pub fn claim(raise: &Handoff<Message>, argv_paths: &[PathBuf]) -> Option<Owner> {
    activation::serve(NAME, raise, argv_paths, || Message::Activate, open)
}

/// The object [`claim`] serves, without the bus: the tests' way to reach
/// Hematita's own `open`.
#[cfg(test)]
pub fn served(raise: &Handoff<Message>) -> Box<dyn bus::Activatable> {
    activation::served(raise, || Message::Activate, open)
}

/// One storage view: the first folder is browsed, the rest are not (as the
/// Qt build's hand-off).
fn open(paths: Vec<PathBuf>) -> Message {
    if paths.len() > 1 {
        eprintln!("hematita: browsing the first of {} folders", paths.len());
    }
    match paths.into_iter().next() {
        Some(path) => Message::Open(path),
        None => Message::Activate,
    }
}
