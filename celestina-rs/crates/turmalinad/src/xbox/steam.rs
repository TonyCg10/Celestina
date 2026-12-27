//! Whether a Steam game is running, so Xbox mode steps aside for Steam Input:
//! Steam starts each game under `reaper SteamLaunch AppId=<id> -- …`.

use std::fs::File;
use std::io::Read;
use std::path::Path;

/// `reaper`'s own arguments come first, so a prefix of a long line is enough.
const CMDLINE_MAX: u64 = 4096;
const PIDS_MAX: usize = 32_768;

pub(super) fn game_running(proc_root: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(proc_root) else {
        return false;
    };
    entries
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()))
        })
        .take(PIDS_MAX)
        .any(|e| is_reaper(&e.path().join("cmdline")))
}

fn is_reaper(cmdline: &Path) -> bool {
    let mut bytes = Vec::new();
    let read = File::open(cmdline).and_then(|f| f.take(CMDLINE_MAX).read_to_end(&mut bytes));
    if read.is_err() {
        return false;
    }
    let mut args = bytes.split(|b| *b == 0);
    let launch = args.clone().any(|a| a == b"SteamLaunch");
    launch && args.any(|a| a.starts_with(b"AppId="))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::discover::hidraw::tests::Tree;

    /// Writes `<root>/<pid>/cmdline` with `args`.
    pub(in crate::xbox) fn process(root: &Path, pid: u32, args: &[&str]) {
        let dir = root.join(pid.to_string());
        let _ = std::fs::create_dir_all(&dir);
        let line: String = args.iter().map(|a| format!("{a}\0")).collect();
        let _ = std::fs::write(dir.join("cmdline"), line);
    }

    #[test]
    fn reaper_argv_matches() {
        let tree = Tree::new("steam-reaper");
        process(&tree.0, 41, &["/usr/bin/bash"]);
        assert!(!game_running(&tree.0));
        let reaper = "/home/a/.steam/root/ubuntu12_32/reaper";
        process(
            &tree.0,
            42,
            &[reaper, "SteamLaunch", "AppId=620", "--", "game"],
        );
        assert!(game_running(&tree.0));
    }

    #[test]
    fn a_grep_for_it_does_not() {
        let tree = Tree::new("steam-grep");
        process(&tree.0, 42, &["grep", "SteamLaunch"]);
        process(&tree.0, 43, &["grep", "SteamLaunch AppId="]);
        process(&tree.0, 44, &["echo", "AppId=620"]);
        assert!(!game_running(&tree.0));
    }
}
