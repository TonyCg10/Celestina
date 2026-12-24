//! The peripherals worker (TUR-1): asks Turmalina's daemon for its devices
//! over the session bus and publishes them reduced to
//! [`crate::peripherals::Peripheral`]. One thread reads the snapshot (at
//! start, on each `Changed` and every [`POLL`] to notice the daemon coming or
//! going); a second one blocks on the signals and only wakes the first. An
//! absent daemon, or a failed call, publishes the empty list.

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

use celestina_wayland::Sender;
use turmalina_client::Client;

use super::Worker;
use crate::{
    message::Message,
    peripherals::{reduce, Peripheral},
};

/// The switch variable: `0` or `false` turns the worker off for the process
/// (nests set it), by the shared rule of
/// [`crate::providers::brightness::switch_allows`].
pub const PERIPHERALS_ENABLED_VAR: &str = "CELESTINA_PERIPHERALS";

/// How long the snapshot goes unread without a signal.
const POLL: Duration = Duration::from_secs(30);
/// The longest the worker sleeps, so the shutdown flag is seen.
const SLICE: Duration = Duration::from_millis(500);

/// Whether this process may run the worker, with one line when the variable
/// forbids it.
#[must_use]
pub fn allowed_in_env() -> bool {
    let allowed =
        super::brightness::switch_allows(std::env::var(PERIPHERALS_ENABLED_VAR).ok().as_deref());
    if !allowed {
        tracing::info!("peripherals: {PERIPHERALS_ENABLED_VAR} forbids the worker");
    }
    allowed
}

/// What to publish after reading `now`, given the `last` published: `None`
/// when nothing changed.
fn changed(last: &mut Option<Vec<Peripheral>>, now: Vec<Peripheral>) -> Option<Vec<Peripheral>> {
    if last.as_ref() == Some(&now) {
        return None;
    }
    *last = Some(now.clone());
    Some(now)
}

fn read(client: &Client) -> Vec<Peripheral> {
    match client.snapshot() {
        Ok(devices) => reduce(&devices),
        Err(_) => Vec::new(),
    }
}

/// Starts the worker; `sender` carries each new list to the loop.
///
/// # Errors
///
/// The failure to start a thread.
pub fn spawn(sender: Sender<Message>, shutdown: &Arc<AtomicBool>) -> io::Result<Vec<Worker>> {
    let (wake, woken) = mpsc::channel::<()>();
    let flag = Arc::clone(shutdown);
    let reader = Worker::spawn("peripherals", shutdown, move || {
        let mut client: Option<Client> = None;
        let mut last = None;
        while !flag.load(Ordering::Acquire) {
            if client.is_none() {
                client = Client::session().ok();
            }
            let list = client.as_ref().map(read).unwrap_or_default();
            if let Some(list) = changed(&mut last, list) {
                if sender.send(Message::Peripherals(list)).is_err() {
                    return;
                }
            }
            let mut waited = Duration::ZERO;
            while waited < POLL && !flag.load(Ordering::Acquire) {
                match woken.recv_timeout(SLICE) {
                    Ok(()) => {
                        while woken.try_recv().is_ok() {}
                        break;
                    }
                    Err(RecvTimeoutError::Timeout) => waited += SLICE,
                    Err(RecvTimeoutError::Disconnected) => {
                        std::thread::sleep(SLICE);
                        waited += SLICE;
                    }
                }
            }
        }
    })?;
    // Blocks on the bus between signals: the join at exit is bounded and
    // leaves it behind.
    let signals = Worker::spawn("peripherals-signals", shutdown, move || {
        let Ok(client) = Client::session() else {
            tracing::info!("peripherals: no session bus; changes are read every {POLL:?}");
            return;
        };
        let Ok(stream) = client.changed_signals() else {
            tracing::info!("peripherals: no signal subscription; changes are read every {POLL:?}");
            return;
        };
        for _ in stream {
            if wake.send(()).is_err() {
                return;
            }
        }
    })?;
    Ok(vec![reader, signals])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(percent: u8) -> Vec<Peripheral> {
        vec![Peripheral {
            glyph: "mouse",
            name: "MX".to_owned(),
            detail: String::new(),
            percent: Some(percent),
            charging: false,
            connected: true,
        }]
    }

    #[test]
    fn a_list_is_published_once_until_it_changes() {
        let mut last = None;
        assert_eq!(changed(&mut last, Vec::new()), Some(Vec::new()));
        assert_eq!(changed(&mut last, Vec::new()), None);
        assert_eq!(changed(&mut last, one(20)), Some(one(20)));
        assert_eq!(changed(&mut last, one(20)), None);
        assert_eq!(changed(&mut last, one(19)), Some(one(19)));
    }
}
