//! Whether Solaar holds a `hidraw` node: a process named `solaar` with the
//! node open. While it does, Turmalina diverts nothing on that node.

use std::path::Path;

use turmalina_dualsense::busy;

/// `comm` is at most 16 bytes; anything longer is not a process name.
const COMM_MAX: u64 = 64;

pub(crate) fn holds(proc_root: &Path, node: &Path) -> bool {
    busy::holders(proc_root, node, std::process::id())
        .into_iter()
        .any(|pid| comm(proc_root, pid).as_deref() == Some("solaar"))
}

fn comm(proc_root: &Path, pid: u32) -> Option<String> {
    let path = proc_root.join(pid.to_string()).join("comm");
    let bytes = celestina_core::atomic_file::read_bounded(&path, COMM_MAX).ok()??;
    Some(String::from_utf8_lossy(&bytes).trim_end().to_owned())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    /// A `/proc` with one process `comm` holding `node` open.
    pub(crate) fn proc_holding(root: &Path, pid: u32, comm: &str, node: &Path) -> PathBuf {
        let dir = root.join("proc").join(pid.to_string());
        let _ = fs::create_dir_all(dir.join("fd"));
        let _ = fs::write(dir.join("comm"), format!("{comm}\n"));
        let _ = std::os::unix::fs::symlink(node, dir.join("fd/7"));
        root.join("proc")
    }

    #[test]
    fn only_solaar_counts() {
        let tree = crate::discover::hidraw::tests::Tree::new("solaar");
        let node = tree.0.join("hidraw3");
        let _ = fs::write(&node, b"");
        let other = proc_holding(&tree.0, 4000, "python3", &node);
        assert!(!holds(&other, &node));
        let solaar = proc_holding(&tree.0, 4001, "solaar", &node);
        assert!(holds(&solaar, &node));
        assert!(!holds(&solaar, &tree.0.join("hidraw4")));
    }
}
