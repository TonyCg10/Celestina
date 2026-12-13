//! The one signal path: which PID may be signalled, and the signal itself.
//!
//! [`gate`] decides, before any syscall, whether a PID is a target at all:
//! it must be one the latest listing shows, never `init` nor this process,
//! and `/proc` must still show the start time and owner the listing showed,
//! because the listing is up to two seconds old and a PID that died in that
//! gap may already belong to somebody else's new process. [`send`] then
//! signals what the gate let through: the user's own process directly through
//! `rustix`, somebody else's through [`crate::privilege`], which is the whole
//! of Hematita's privilege (ADR 0010).
//!
//! A caller runs the gate when the person confirms, never only when a
//! confirmation dialog opened: a dialog can stand open long enough for the
//! PID to change hands. The polkit prompt of a foreign send comes after the
//! gate, inside `pkexec`; a PID reused while that prompt stands is not
//! caught, and that window is accepted (it was already so in the Qt build).

use std::path::Path;

use hematita_core::process;
use hematita_core::services::Outcome;

use crate::privilege;
use crate::sampler::{self, ProcessSnapshot};

/// What a signal path answers: done, failed, or what polkit made of a
/// foreign process's request.
pub use hematita_core::services::Outcome as SignalOutcome;

/// The two signals a person may send.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    Terminate,
    Kill,
}

/// Why a PID is not signalled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// `init`, this very process, a PID the latest listing does not show, or
    /// a number that is not a PID at all. Hematita never asks for these.
    NotAllowed,
    /// The PID is listed, but `/proc` no longer shows the start time and
    /// owner the listing showed: the process is gone or the number was
    /// reused.
    NotTheSameProcess,
}

/// A PID the gate let through, and whose it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gated {
    pid: u32,
    foreign: bool,
}

impl Gated {
    #[must_use]
    pub fn pid(self) -> u32 {
        self.pid
    }

    /// Another user's process: the kernel refuses the signal, and
    /// `pkexec kill` is the sanctioned way to ask for it. Sending it blocks
    /// until polkit and the person have answered.
    #[must_use]
    pub fn is_foreign(self) -> bool {
        self.foreign
    }
}

/// Who a PID is: when it started, and whose it is. A PID number alone is not
/// an identity, because the kernel reuses numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ProcessIdentity {
    start_ticks: u64,
    uid: u32,
}

/// Whether `pid` may be signalled now, against the `latest` listing and what
/// `/proc` says of it at this moment.
///
/// This reads two small files of `/proc`, bounded like every kernel file the
/// sampler reads, once per signal a person asked for. It is the only way to
/// close the gap between a listing up to two seconds old and the syscall.
///
/// # Errors
///
/// [`Refusal`] says why the PID is not a target.
pub fn gate(latest: &ProcessSnapshot, pid: i32) -> Result<Gated, Refusal> {
    gate_with(latest, pid, read_identity_now)
}

fn gate_with(
    latest: &ProcessSnapshot,
    pid: i32,
    identity_now: impl FnOnce(u32) -> Option<ProcessIdentity>,
) -> Result<Gated, Refusal> {
    let Ok(pid) = u32::try_from(pid) else {
        return Err(Refusal::NotAllowed);
    };
    if pid <= 1 || pid == std::process::id() {
        return Err(Refusal::NotAllowed);
    }
    let Some(reading) = latest.readings.iter().find(|reading| reading.pid == pid) else {
        return Err(Refusal::NotAllowed);
    };
    let expected = ProcessIdentity {
        start_ticks: reading.start_ticks,
        uid: reading.uid,
    };
    if !still_the_same(&expected, &identity_now(pid)) {
        return Err(Refusal::NotTheSameProcess);
    }
    Ok(Gated {
        pid,
        foreign: reading.uid != latest.own_uid,
    })
}

/// Sends `signal` to what the gate let through. The user's own process is
/// signalled at once; somebody else's runs `pkexec kill` and blocks until
/// polkit and the person have answered, so a caller with a window runs a
/// foreign send on a worker thread.
#[must_use]
pub fn send(gated: Gated, signal: Signal) -> SignalOutcome {
    if gated.foreign {
        return privilege::signal_as_root(gated.pid, signal);
    }
    let Some(target) = i32::try_from(gated.pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw)
    else {
        return Outcome::Refused;
    };
    let signal = match signal {
        Signal::Terminate => rustix::process::Signal::TERM,
        Signal::Kill => rustix::process::Signal::KILL,
    };
    match rustix::process::kill_process(target, signal) {
        Ok(()) => Outcome::Done,
        Err(_) => Outcome::Failed,
    }
}

/// Whether the PID `/proc` describes now is the one the listing described.
/// `None` on the right means `/proc` could not answer — the process is gone,
/// or unreadable — which is never the same process.
fn still_the_same(expected: &ProcessIdentity, current: &Option<ProcessIdentity>) -> bool {
    current.as_ref() == Some(expected)
}

/// Reads one PID's start time and owner from `/proc`, now.
fn read_identity_now(pid: u32) -> Option<ProcessIdentity> {
    let directory = Path::new("/proc").join(pid.to_string());
    let stat_text = sampler::read(&directory.join("stat")).ok()?;
    let stat = process::parse_stat(&stat_text).ok()?;
    let status_text = sampler::read(&directory.join("status")).ok()?;
    let status = process::parse_status(&status_text).ok()?;
    // `/proc/<pid>/stat` names the pid it describes; if it does not name the
    // one that was asked for, this is not the file it was meant to be.
    (stat.pid == pid).then_some(ProcessIdentity {
        start_ticks: stat.start_ticks,
        uid: status.uid,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sampler::ProcessReading;
    use std::collections::HashMap;
    use std::sync::Arc;

    const START: u64 = 67_467_262;

    fn reading(pid: u32, uid: u32) -> ProcessReading {
        ProcessReading {
            pid,
            start_ticks: START,
            name: "zsh".to_owned(),
            uid,
            cpu_percent: Some(1.5),
            memory_kib: 4736,
            io_rate: Some([10.0, 20.0]),
            application: Some("kitty".to_owned()),
        }
    }

    fn listing(own_uid: u32, readings: Vec<ProcessReading>) -> ProcessSnapshot {
        ProcessSnapshot {
            own_uid,
            readings,
            users: Arc::new(HashMap::new()),
            applications: Arc::new(HashMap::new()),
        }
    }

    /// `/proc` answering exactly what the listing showed.
    fn unchanged(latest: &ProcessSnapshot) -> impl Fn(u32) -> Option<ProcessIdentity> + '_ {
        move |pid| {
            latest
                .readings
                .iter()
                .find(|reading| reading.pid == pid)
                .map(|reading| ProcessIdentity {
                    start_ticks: reading.start_ticks,
                    uid: reading.uid,
                })
        }
    }

    #[test]
    fn a_pid_is_classified_as_a_target_a_foreign_process_or_not_allowed() {
        let own = std::process::id();
        let latest = listing(
            1000,
            vec![
                reading(0, 1000),
                reading(1, 1000),
                reading(own, 1000),
                reading(4242, 0),
                reading(4243, 1000),
            ],
        );
        let gate = |pid: i32| gate_with(&latest, pid, unchanged(&latest));
        // `init`, the kernel's pid 0 and Hematita itself are never asked for.
        assert_eq!(gate(0), Err(Refusal::NotAllowed));
        assert_eq!(gate(1), Err(Refusal::NotAllowed));
        assert_eq!(
            gate(i32::try_from(own).expect("a pid fits an i32")),
            Err(Refusal::NotAllowed)
        );
        // A number that is not a PID, and a PID no listing showed.
        assert_eq!(gate(-7), Err(Refusal::NotAllowed));
        assert_eq!(gate(9_999_999), Err(Refusal::NotAllowed));
        // Another user's listed process is the one polkit can answer for.
        assert_eq!(
            gate(4242),
            Ok(Gated {
                pid: 4242,
                foreign: true
            })
        );
        assert_eq!(
            gate(4243),
            Ok(Gated {
                pid: 4243,
                foreign: false
            })
        );
    }

    #[test]
    fn pid_one_and_self_are_never_gated() {
        let own = std::process::id();
        let latest = listing(1000, vec![reading(1, 1000), reading(own, 1000)]);
        // Even when `/proc` agrees with the listing.
        let same = |_| {
            Some(ProcessIdentity {
                start_ticks: START,
                uid: 1000,
            })
        };
        assert_eq!(gate_with(&latest, 1, same), Err(Refusal::NotAllowed));
        let own = i32::try_from(own).expect("a pid fits an i32");
        assert_eq!(gate_with(&latest, own, same), Err(Refusal::NotAllowed));
    }

    #[test]
    fn a_pid_reused_after_the_listing_is_refused() {
        let latest = listing(1000, vec![reading(4243, 1000), reading(4244, 1000)]);
        let reused = |_| {
            Some(ProcessIdentity {
                start_ticks: 99_000_000,
                uid: 1000,
            })
        };
        assert_eq!(
            gate_with(&latest, 4243, reused),
            Err(Refusal::NotTheSameProcess)
        );
        // Gone from `/proc` since the listing.
        assert_eq!(
            gate_with(&latest, 4244, |_| None),
            Err(Refusal::NotTheSameProcess)
        );
    }

    #[test]
    fn a_pid_is_the_same_process_only_with_the_same_start_time_and_owner() {
        let expected = ProcessIdentity {
            start_ticks: START,
            uid: 1000,
        };
        assert!(still_the_same(&expected, &Some(expected)));
        // The PID was recycled between the listing and the signal.
        assert!(!still_the_same(
            &expected,
            &Some(ProcessIdentity {
                start_ticks: 99_000_000,
                uid: 1000,
            })
        ));
        // The same start time but another owner cannot happen through reuse;
        // it is refused anyway, because it is not what the table showed.
        assert!(!still_the_same(
            &expected,
            &Some(ProcessIdentity {
                start_ticks: START,
                uid: 0,
            })
        ));
        // `/proc` had no answer: the process is gone, which is never the
        // same process.
        assert!(!still_the_same(&expected, &None));
    }

    #[test]
    fn without_a_snapshot_nothing_is_a_target() {
        let empty = listing(1000, Vec::new());
        assert_eq!(
            gate_with(&empty, 4243, unchanged(&empty)),
            Err(Refusal::NotAllowed)
        );
    }
}
