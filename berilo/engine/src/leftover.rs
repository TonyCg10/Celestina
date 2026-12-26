//! The "clear at next start" markers of clearing at exit: a file beside each profile's engine folder, written only while that setting asks.

use std::path::{Path, PathBuf};

const SUFFIX: &str = ".clear-pending";

fn marker(profile_dir: &Path) -> PathBuf {
    let mut name = profile_dir.as_os_str().to_owned();
    name.push(SUFFIX);
    PathBuf::from(name)
}

/// Whether a clearing of this profile is still owed.
pub fn pending(profile_dir: &Path) -> bool {
    marker(profile_dir).is_file()
}

/// Writes or removes the profile's marker.
pub fn set(profile_dir: &Path, owed: bool) {
    let path = marker(profile_dir);
    let done = if owed {
        std::fs::write(&path, b"")
    } else {
        std::fs::remove_file(&path)
    };
    match done {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            tracing::warn!(kind = %e.kind(), "the pending clearing was not noted");
        }
        _ => {}
    }
}

/// Removes every marker under the engine's root: the setting went back.
pub fn drop_all(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for path in entries.flatten().map(|e| e.path()) {
        if path.to_string_lossy().ends_with(SUFFIX) && path.is_file() {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marker_lives_beside_the_profile_and_touches_nothing_else() {
        let root = std::env::temp_dir().join(format!("berilo-leftover-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (a, b) = (root.join("a"), root.join("b.c"));
        for dir in [&a, &b] {
            assert!(std::fs::create_dir_all(dir).is_ok());
            assert!(std::fs::write(dir.join("Cookies"), b"x").is_ok());
        }
        assert!(!pending(&a));
        set(&a, true);
        set(&b, true);
        assert!(pending(&a) && pending(&b));
        set(&a, false);
        set(&a, false);
        assert!(!pending(&a) && pending(&b));
        drop_all(&root);
        assert!(!pending(&b));
        assert!(a.join("Cookies").is_file() && b.join("Cookies").is_file());
        let _ = std::fs::remove_dir_all(root);
    }
}
