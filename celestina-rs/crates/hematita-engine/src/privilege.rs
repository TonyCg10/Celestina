//! The one place Hematita runs something as root: `pkexec` around
//! `/usr/bin/kill`, with a fixed argument shape. See ADR 0010. Nothing here
//! inherits privilege: pkexec runs `kill` and exits. Only
//! [`crate::signal::send`] calls it, after the signal gate.

use std::process::Command;

use hematita_core::services::{outcome_of_pkexec, Outcome};

use crate::signal::Signal;

const PKEXEC: &str = "/usr/bin/pkexec";
const KILL: &str = "/usr/bin/kill";

/// The flag `kill` takes for `signal`, and nothing else.
fn flag(signal: Signal) -> &'static str {
    match signal {
        Signal::Terminate => "-TERM",
        Signal::Kill => "-KILL",
    }
}

/// Runs `pkexec kill -SIG PID` and waits for it: until polkit and the person
/// have answered, which can be minutes. A caller with a window runs it on a
/// worker thread.
#[must_use]
pub(crate) fn signal_as_root(pid: u32, signal: Signal) -> Outcome {
    let status = Command::new(PKEXEC)
        .arg(KILL)
        .arg(flag(signal))
        .arg(pid.to_string())
        .status();
    match status {
        Ok(status) => outcome_of_pkexec(status.code()),
        Err(_) => Outcome::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_signal_is_the_flag_kill_takes_and_nothing_else() {
        assert_eq!(flag(Signal::Terminate), "-TERM");
        assert_eq!(flag(Signal::Kill), "-KILL");
    }
}
