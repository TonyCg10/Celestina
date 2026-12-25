//! The single-instance hand-off: a second launch raises the running window and exits; and the way to
//! raise Hematita from the Inicio page.

use std::{process::Command, time::Duration};

use celestina_app::activation::{self, Handoff};
use celestina_core::activation::{self as bus, ActivationName, Owner};

use crate::app::Message;

/// Barita's bus name and app id.
pub const NAME: ActivationName = bus::BARITA;

/// How long the call to a running Hematita may take.
const HAND_OFF: Duration = Duration::from_secs(3);

/// Claims [`NAME`] before any window exists. A running instance takes this launch and the process
/// exits 0 here; `None` means the bus could not settle it (said on stderr) and the launch goes on alone.
pub fn claim(raise: &Handoff<Message>) -> Option<Owner> {
    activation::serve(
        NAME,
        raise,
        &[],
        || Message::Activate,
        |_| Message::Activate,
    )
}

/// The object [`claim`] serves, without the bus: the tests' way to reach Barita's own hand-off.
#[cfg(test)]
pub fn served(raise: &Handoff<Message>) -> Box<dyn bus::Activatable> {
    activation::served(raise, || Message::Activate, |_| Message::Activate)
}

/// Raises Hematita, or starts it when nobody owns its name. Hematita takes no section argument
/// (`hematita/src/args.rs` reads only the common words and a folder), so it opens as it was.
///
/// # Errors
///
/// The bus failed or Hematita could not start; the text is for a notice's log line.
pub fn open_hematita() -> Result<(), String> {
    match bus::open_in(bus::HEMATITA, &[], HAND_OFF) {
        Ok(true) => Ok(()),
        Ok(false) => {
            let mut child = Command::new("hematita")
                .spawn()
                .map_err(|error| format!("hematita: {error}"))?;
            // Waited for on a thread, so no zombie is left per click.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(())
        }
        Err(error) => Err(error.to_string()),
    }
}
