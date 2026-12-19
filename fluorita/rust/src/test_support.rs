//! Temporary directories for the tests: nothing outside them is read or
//! written.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// A directory under the system's temporary one that removes itself.
pub struct Scratch(PathBuf);

impl Scratch {
    pub fn new(label: &str) -> Scratch {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "fluorita-rust-{label}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        // A leftover of a crashed run is replaced.
        let _ = std::fs::remove_dir_all(&path);
        let _ = std::fs::create_dir_all(&path);
        Scratch(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Writes `bytes` under `name` and answers with its path.
    pub fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&path, bytes);
        path
    }
}

impl Scratch {
    /// The fixture film (three seconds, 30 fps, H.264 and AAC) copied to
    /// `relative` inside this folder, its parents made.
    pub fn video(&self, relative: &str) -> PathBuf {
        let path = self.0.join(relative);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let fixture =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/fixtures/three-seconds.mp4");
        let copied = std::fs::copy(fixture, &path);
        assert!(copied.is_ok(), "the fixture film: {:?}", copied.err());
        path
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `result`'s value, after asserting it is one: a test's way to go on without
/// `unwrap`.
pub fn ok<T, E: std::fmt::Debug>(result: Result<T, E>) -> Option<T> {
    assert!(result.is_ok(), "{:?}", result.as_ref().err());
    result.ok()
}
