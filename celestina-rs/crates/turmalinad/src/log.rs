//! The daemon's log lines on stdout (journald under systemd), and a guard
//! that logs a repeating fault once per state change.

use std::io::Write;

pub(crate) fn log(tag: &str, message: &str) {
    println!("[{tag}] {message}");
    let _ = std::io::stdout().flush();
}

/// Remembers the last line it logged, so a device that keeps failing the same
/// way logs once, and again only when the failure changes or clears.
#[derive(Default)]
pub(crate) struct Once {
    last: Option<String>,
}

impl Once {
    pub(crate) fn fault(&mut self, tag: &str, message: &str) {
        if self.last.as_deref() != Some(message) {
            log(tag, message);
            self.last = Some(message.to_owned());
        }
    }

    pub(crate) fn clear(&mut self, tag: &str, message: &str) {
        if self.last.take().is_some() {
            log(tag, message);
        }
    }
}
