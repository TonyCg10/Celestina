//! The single-instance hand-off: a second launch asks the running window to
//! raise itself, or to open its files, and exits
//! (`celestina_app::activation`, over `celestina_core::activation`).

use std::path::PathBuf;

use celestina_app::activation::{self, Handoff};
use celestina_core::activation::{ActivationName, Owner};

use crate::app::Message;

/// The bus name and app id: what the compositor matches a window against, the
/// desktop entry's name and the single-instance name.
pub const NAME: ActivationName = ActivationName(celestina_core::activation::SIDERITA.0);

/// Claims [`NAME`] before any window exists. A running instance takes this
/// launch, with `argv_paths` if any, and the process exits 0 here; `None`
/// means the bus could not settle it (said on stderr) and the launch goes on
/// alone.
pub fn claim(raise: &Handoff<Message>, argv_paths: &[PathBuf]) -> Option<Owner> {
    activation::serve(NAME, raise, argv_paths, || Message::Activate, Message::Open)
}

/// The object [`claim`] serves, without the bus: the tests' way to reach the
/// window's own requests.
#[cfg(test)]
pub fn served(raise: &Handoff<Message>) -> Box<dyn celestina_core::activation::Activatable> {
    activation::served(raise, || Message::Activate, Message::Open)
}
