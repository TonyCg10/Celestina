//! Finds a launch's processes by the `PIRITA_RUN` token in their environment
//! and reads whether Melibea froze their cgroup.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use pirita_core::launch::TOKEN_VAR;

/// Bytes read of one `environ`. The design said 4 KiB; a Wine child's
/// environment can pass that, and `Command` sorts the variables, so the token
/// sits wherever `PIRITA_RUN` falls.
pub const MAX_ENVIRON: u64 = 128 * 1024;
/// Processes looked at per scan.
pub const MAX_PIDS: usize = 4096;
const MAX_SMALL: u64 = 4096;
/// The scope Melibea moves a suspended game into.
pub const GAME_SCOPE: &str = "app-melibea-game-";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scan {
    pub alive: Vec<u32>,
    /// Every token process is a `wineserver` (or there is none).
    pub only_wineserver: bool,
    /// A token process sits in a frozen Melibea game scope.
    pub frozen: bool,
    /// `/proc` could not be listed: the scan says nothing.
    pub unknown: bool,
}

/// Scans `proc_root` (`/proc`) for `token`; cgroup paths are read under
/// `cgroup_root` (`/sys/fs/cgroup`).
pub fn scan(proc_root: &Path, cgroup_root: &Path, token: &str) -> Scan {
    let needle = format!("{TOKEN_VAR}={token}");
    let mut found = Scan::default();
    let Ok(entries) = fs::read_dir(proc_root) else {
        found.unknown = true;
        return found;
    };
    let mut wineservers = 0;
    let pids = entries.flatten().filter_map(|entry| {
        let pid = entry.file_name().to_str()?.parse::<u32>().ok()?;
        Some((pid, entry.path()))
    });
    for (pid, dir) in pids.take(MAX_PIDS) {
        let Some(environ) = read_bounded(&dir.join("environ"), MAX_ENVIRON) else {
            continue;
        };
        if !environ
            .split(|b| *b == 0)
            .any(|var| var == needle.as_bytes())
        {
            continue;
        }
        found.alive.push(pid);
        let comm = read_bounded(&dir.join("comm"), MAX_SMALL).unwrap_or_default();
        if comm.trim_ascii() == b"wineserver" {
            wineservers += 1;
        }
        if !found.frozen {
            found.frozen = frozen_scope(&dir.join("cgroup"), cgroup_root);
        }
    }
    found.only_wineserver = wineservers == found.alive.len();
    found
}

fn read_bounded(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(limit)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

/// The unified (`0::`) cgroup of a process names a game scope whose
/// `cgroup.events` says `frozen 1`.
fn frozen_scope(cgroup_file: &Path, cgroup_root: &Path) -> bool {
    let Some(bytes) = read_bounded(cgroup_file, MAX_SMALL) else {
        return false;
    };
    let text = String::from_utf8_lossy(&bytes);
    let Some(path) = text.lines().find_map(|line| line.strip_prefix("0::")) else {
        return false;
    };
    let relative = Path::new(path.trim())
        .strip_prefix("/")
        .unwrap_or(Path::new(""));
    let plain = relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    let in_scope = relative.components().any(|part| {
        part.as_os_str()
            .to_str()
            .is_some_and(|name| name.starts_with(GAME_SCOPE))
    });
    if !plain || !in_scope || relative.as_os_str() == OsStr::new("") {
        return false;
    }
    let events: PathBuf = cgroup_root.join(relative).join("cgroup.events");
    read_bounded(&events, MAX_SMALL).is_some_and(|bytes| {
        String::from_utf8_lossy(&bytes)
            .lines()
            .any(|line| line.trim() == "frozen 1")
    })
}

/// Ends a session after two scans in a row with nothing but `wineserver`.
#[derive(Debug, Default)]
pub struct Liveness {
    idle: u8,
}

impl Liveness {
    /// Feeds one scan; `true` when the session is over.
    pub fn feed(&mut self, scan: &Scan) -> bool {
        if scan.unknown {
            return false;
        }
        if scan.only_wineserver {
            self.idle = self.idle.saturating_add(1);
        } else {
            self.idle = 0;
        }
        self.idle >= 2
    }
}
