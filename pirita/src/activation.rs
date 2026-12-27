//! The single-instance hand-off: a second `pirita` raises the running window,
//! and a second `pirita --consola` also switches it to console mode
//! (`celestina_app::activation`, over `celestina_core::activation`).

use std::path::{Path, PathBuf};

use celestina_app::activation::{self, Handoff};
use celestina_core::activation::{self as bus, ActivationName, Owner};

use pirita_core::ProgramId;

use crate::app::Message;

/// What a launch wants of the running window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Window,
    Console,
    Program(ProgramId),
}

/// Pirita's bus name and app id, the suite's shared constant.
pub const NAME: ActivationName = bus::PIRITA;

/// `Activate` carries no arguments and Pirita opens no files, so console
/// mode travels as an `Open` of this path; nothing reads it.
const CONSOLE: &str = "/pirita/consola";
/// The folder whose file name is the program a launch asks to see.
const PROGRAM: &str = "/pirita/programa";

/// Claims [`NAME`] before any window exists. A running instance takes this
/// launch and the process exits 0 here; `None` means the bus could not
/// settle it (said on stderr) and the launch goes on alone.
pub fn claim(raise: &Handoff<Message>, ask: &Ask) -> Option<Owner> {
    let argv: Vec<PathBuf> = match ask {
        Ask::Window => Vec::new(),
        Ask::Console => vec![PathBuf::from(CONSOLE)],
        Ask::Program(id) => vec![Path::new(PROGRAM).join(&id.0)],
    };
    activation::serve(NAME, raise, &argv, || Message::Activate, open)
}

/// The object [`claim`] serves, without the bus.
#[cfg(test)]
pub fn served(raise: &Handoff<Message>) -> Box<dyn bus::Activatable> {
    activation::served(raise, || Message::Activate, open)
}

fn open(paths: Vec<PathBuf>) -> Message {
    for path in &paths {
        if path == Path::new(CONSOLE) {
            return Message::EnterConsole;
        }
        let program = path
            .strip_prefix(PROGRAM)
            .ok()
            .and_then(|id| id.to_str())
            .map(|id| ProgramId(id.to_owned()))
            .filter(ProgramId::is_file_name);
        if let Some(id) = program {
            return Message::OpenProgram(id);
        }
    }
    Message::Activate
}
