//! What the greeter does first, before it reads a byte of anything (design
//! §6 items 3 and 8): refuse to run as root, not dumpable, no core file, and
//! a umask of its own.
//!
//! The recipe is the lock verifier's (`celestina-lock-verify`'s
//! `hardening.rs`) through `rustix`. The greeter runs as the `greeter` user
//! greetd gives it; as root it would hand a root-owned socket conversation
//! and root-written state to a screen anyone at the seat can type into.
#![forbid(unsafe_code)]

use std::fmt;

use rustix::fs::Mode;
use rustix::io::Errno;
use rustix::process::{
    geteuid, set_dumpable_behavior, setrlimit, umask, DumpableBehavior, Resource, Rlimit,
};

/// The umask the greeter gives itself: the remembered user is written `0644`
/// and its directory entries `0755`, whatever greetd's own mask was.
pub const UMASK: u32 = 0o022;

/// Why the greeter must not start.
#[derive(Debug, PartialEq, Eq)]
pub enum HardenError {
    /// The effective uid is 0.
    RunningAsRoot,
    /// `PR_SET_DUMPABLE 0` was refused.
    Dumpable(Errno),
    /// `RLIMIT_CORE 0` was refused.
    CoreLimit(Errno),
}

impl fmt::Display for HardenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RunningAsRoot => f.write_str("the greeter refuses to run as root"),
            Self::Dumpable(errno) => write!(f, "cannot make the process non-dumpable: {errno}"),
            Self::CoreLimit(errno) => write!(f, "cannot set the core limit to zero: {errno}"),
        }
    }
}

impl std::error::Error for HardenError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::RunningAsRoot => None,
            Self::Dumpable(errno) | Self::CoreLimit(errno) => Some(errno),
        }
    }
}

/// Hardens the process.
///
/// # Errors
///
/// The step that failed; the process must exit without reading anything.
pub fn apply() -> Result<(), HardenError> {
    apply_as(geteuid().as_raw())
}

/// [`apply`] for a given effective uid: the tests cannot become root.
///
/// # Errors
///
/// [`HardenError::RunningAsRoot`] for uid 0, before any step is taken; else
/// the step that failed.
pub fn apply_as(euid: u32) -> Result<(), HardenError> {
    if euid == 0 {
        return Err(HardenError::RunningAsRoot);
    }
    set_dumpable_behavior(DumpableBehavior::NotDumpable).map_err(HardenError::Dumpable)?;
    setrlimit(
        Resource::Core,
        Rlimit {
            current: Some(0),
            maximum: Some(0),
        },
    )
    .map_err(HardenError::CoreLimit)?;
    // Cannot fail; the mask it replaces is of no interest.
    umask(Mode::from_raw_mode(UMASK));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustix::process::{dumpable_behavior, getrlimit};

    #[test]
    fn apply_leaves_the_process_non_dumpable_with_no_core_and_the_umask() {
        // A uid that is not root, whatever runs the tests.
        apply_as(1000).expect("hardening");
        assert_eq!(dumpable_behavior(), Ok(DumpableBehavior::NotDumpable));
        let core = getrlimit(Resource::Core);
        assert_eq!((core.current, core.maximum), (Some(0), Some(0)));
        // Setting a mask is the only way to read it.
        let previous = umask(Mode::from_raw_mode(UMASK));
        assert_eq!(previous.as_raw_mode() & 0o777, UMASK);
        set_dumpable_behavior(DumpableBehavior::Dumpable).expect("restore");
    }
}
