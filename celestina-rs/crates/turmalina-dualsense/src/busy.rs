//! Busy rule: which processes hold a device node open, read from a `/proc`-shaped tree.

use std::fs;
use std::path::Path;

const MAX_PIDS: usize = 4096;
const MAX_FDS: usize = 1024;

/// Pids (ascending, `own_pid` excluded) with an fd symlink pointing at `node_path`.
/// Scans at most `MAX_PIDS` numeric dirs and `MAX_FDS` fds each; unreadable entries are skipped.
pub fn holders(proc_root: &Path, node_path: &Path, own_pid: u32) -> Vec<u32> {
    let Ok(entries) = fs::read_dir(proc_root) else {
        return Vec::new();
    };
    let mut pids: Vec<u32> = entries
        .filter_map(|e| e.ok()?.file_name().to_str()?.parse::<u32>().ok())
        .collect();
    pids.sort_unstable();
    pids.truncate(MAX_PIDS);

    let mut found = Vec::new();
    for pid in pids {
        if pid == own_pid {
            continue;
        }
        let Ok(fds) = fs::read_dir(proc_root.join(pid.to_string()).join("fd")) else {
            continue;
        };
        let holds = fds
            .take(MAX_FDS)
            .filter_map(Result::ok)
            .any(|fd| fs::read_link(fd.path()).is_ok_and(|target| target == node_path));
        if holds {
            found.push(pid);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn tree(name: &str) -> std::path::PathBuf {
        let root =
            std::env::temp_dir().join(format!("turmalina-busy-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("tree");
        root
    }

    fn hold(root: &Path, pid: &str, target: &str) {
        let fd = root.join(pid).join("fd");
        fs::create_dir_all(&fd).expect("fd dir");
        symlink(target, fd.join("3")).expect("link");
    }

    #[test]
    fn holders_ignores_own_pid() {
        let root = tree("own");
        hold(&root, "100", "/dev/hidraw3");
        hold(&root, "200", "/dev/hidraw3");
        hold(&root, "300", "/dev/hidraw4");
        hold(&root, "self", "/dev/hidraw3");
        fs::create_dir_all(root.join("400")).expect("no fd dir");
        let found = holders(&root, Path::new("/dev/hidraw3"), 100);
        let _ = fs::remove_dir_all(&root);
        assert_eq!(found, vec![200]);
    }
}
