//! The watcher's host side: the game's processes, the pause state, the Melibea
//! client, the Guide lock, the close sequence and the play-session ledger.

pub mod close;
pub mod guide;
pub mod liveness;
pub mod melibea;
pub mod output;
pub mod pause;
pub mod place;
pub mod session;

/// Where the kernel lists processes.
pub const PROC: &str = "/proc";
/// The cgroup v2 mount.
pub const CGROUP: &str = "/sys/fs/cgroup";
