//! The single-instance hand-off: a second `pirita` raises the running window,
//! and a second `pirita --consola` also switches it to console mode
//! (`celestina_app::activation`, over `celestina_core::activation`).

use std::path::{Path, PathBuf};

use celestina_app::activation::{self, Handoff};
use celestina_core::activation::{self as bus, ActivationName, Owner};

use crate::app::Message;

/// Pirita's bus name and app id, the suite's shared constant.
pub const NAME: ActivationName = bus::PIRITA;

/// `Activate` carries no arguments and Pirita opens no files, so console
/// mode travels as an `Open` of this path; nothing reads it.
const CONSOLE: &str = "/pirita/consola";

/// Claims [`NAME`] before any window exists. A running instance takes this
/// launch and the process exits 0 here; `None` means the bus could not
/// settle it (said on stderr) and the launch goes on alone.
pub fn claim(raise: &Handoff<Message>, console: bool) -> Option<Owner> {
    let argv: Vec<PathBuf> = if console {
        vec![PathBuf::from(CONSOLE)]
    } else {
        Vec::new()
    };
    activation::serve(NAME, raise, &argv, || Message::Activate, open)
}

/// The object [`claim`] serves, without the bus.
#[cfg(test)]
pub fn served(raise: &Handoff<Message>) -> Box<dyn bus::Activatable> {
    activation::served(raise, || Message::Activate, open)
}

fn open(paths: Vec<PathBuf>) -> Message {
    if paths.iter().any(|path| path == Path::new(CONSOLE)) {
        Message::EnterConsole
    } else {
        Message::Activate
    }
}
