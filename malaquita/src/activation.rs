//! The single-instance hand-off: a second launch asks the running window to raise itself,
//! and to open a page or a search (`--page`, `--search`), and exits
//! (`celestina_app::activation`, over `celestina_core::activation`).

use std::path::PathBuf;

use celestina_app::activation::{self, Handoff};
use celestina_core::activation::{self as bus, ActivationName, Owner};

use crate::{app::Message, args::Open};

/// Malaquita's bus name and app id.
pub const NAME: ActivationName = bus::MALAQUITA;

/// Claims [`NAME`] before any window exists. A running instance takes this launch, with
/// the words of `open`, and the process exits 0 here; `None` means the bus could not
/// settle it (said on stderr) and the launch goes on alone.
pub fn claim(raise: &Handoff<Message>, open: &Open) -> Option<Owner> {
    activation::serve(NAME, raise, &open.words(), || Message::Activate, read)
}

/// The object [`claim`] serves, without the bus: the tests' way to reach this window's own `open`.
#[cfg(test)]
pub fn served(raise: &Handoff<Message>) -> Box<dyn celestina_core::activation::Activatable> {
    activation::served(raise, || Message::Activate, read)
}

/// The words of a second launch as the window's message.
fn read(words: Vec<PathBuf>) -> Message {
    let open = Open::from_words(&words);
    if open == Open::default() {
        Message::Activate
    } else {
        Message::Open(open)
    }
}
