//! A folder watch that costs nothing while nothing changes: inotify events,
//! coalesced by a thread that sleeps until one arrives (a debouncer wakes
//! several times a second to look at its queue).

use std::path::Path;
use std::sync::mpsc::{self, TryRecvError};
use std::time::Duration;

use notify_debouncer_full::notify::{
    self, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher,
};

/// A running watch. Dropping it stops the watcher and any call not begun; its
/// thread ends once the coalescing under way is over.
pub struct QuietWatch {
    watcher: RecommendedWatcher,
}

impl QuietWatch {
    /// Calls `on_change` on a thread of its own, `coalesce` after the first
    /// event `concerns` accepts and once for all that came meanwhile. Reads of
    /// the files (`Access`) are no change; lost events always are one.
    ///
    /// # Errors
    ///
    /// The watcher or its thread cannot start.
    pub fn new(
        coalesce: Duration,
        concerns: impl Fn(&Event) -> bool + Send + 'static,
        mut on_change: impl FnMut() + Send + 'static,
    ) -> notify::Result<QuietWatch> {
        let (wake, woken) = mpsc::sync_channel::<()>(1);
        let watcher = notify::recommended_watcher(move |result: notify::Result<Event>| {
            let changed = match &result {
                Ok(event) => {
                    event.need_rescan()
                        || !matches!(event.kind, EventKind::Access(_)) && concerns(event)
                }
                Err(_) => true,
            };
            if changed {
                // Full: a call is already owed, and it will see this change.
                let _ = wake.try_send(());
            }
        })?;
        std::thread::Builder::new()
            .name("quiet-watch".to_owned())
            .spawn(move || {
                while woken.recv().is_ok() {
                    std::thread::sleep(coalesce);
                    // A change queued meanwhile hides whether the watch is gone.
                    let queued = woken.try_recv();
                    let last = queued.and_then(|()| woken.try_recv());
                    if last == Err(TryRecvError::Disconnected) {
                        return;
                    }
                    on_change();
                }
            })
            .map_err(notify::Error::io)?;
        Ok(QuietWatch { watcher })
    }

    /// Watches `directory`, not what is below it. It has to exist.
    ///
    /// # Errors
    ///
    /// inotify refuses it.
    pub fn watch(&mut self, directory: &Path) -> notify::Result<()> {
        self.watcher.watch(directory, RecursiveMode::NonRecursive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COALESCE: Duration = Duration::from_millis(60);
    const WAIT: Duration = Duration::from_secs(5);

    /// A folder of its own, removed at the end.
    struct Folder(std::path::PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path = std::env::temp_dir().join(format!(
                "celestina-settings-quiet-{name}-{}",
                std::process::id()
            ));
            std::fs::create_dir_all(&path).expect("a folder");
            Folder(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn watched(directory: &Path) -> (QuietWatch, mpsc::Receiver<()>) {
        let (told, calls) = mpsc::channel();
        let mut watch = QuietWatch::new(
            COALESCE,
            |event| event.paths.iter().any(|path| path.ends_with("known")),
            move || {
                let _ = told.send(());
            },
        )
        .expect("a watcher");
        watch.watch(directory).expect("a watch");
        (watch, calls)
    }

    #[test]
    fn a_burst_is_one_call_and_other_files_and_reads_are_none() {
        let directory = Folder::new("burst");
        let known = directory.path().join("known");
        let (_watch, calls) = watched(directory.path());
        std::fs::write(directory.path().join("other"), "x").expect("a file");
        assert!(calls.recv_timeout(COALESCE * 4).is_err());
        for text in ["a", "b", "c"] {
            std::fs::write(&known, text).expect("a file");
        }
        calls.recv_timeout(WAIT).expect("the change is told");
        assert!(calls.recv_timeout(COALESCE * 4).is_err(), "told once");
        let _ = std::fs::read(&known);
        assert!(calls.recv_timeout(COALESCE * 4).is_err());
    }

    #[test]
    fn a_watch_dropped_while_changes_wait_tells_nothing() {
        let directory = Folder::new("dropped");
        let (told, calls) = mpsc::channel();
        let mut watch = QuietWatch::new(
            WAIT / 10,
            |_| true,
            move || {
                let _ = told.send(());
            },
        )
        .expect("a watcher");
        watch.watch(directory.path()).expect("a watch");
        for name in ["a", "b", "c"] {
            std::fs::write(directory.path().join(name), "x").expect("a file");
            std::thread::sleep(COALESCE);
        }
        drop(watch);
        assert_eq!(
            calls.recv_timeout(WAIT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }

    #[test]
    fn a_change_after_a_call_is_told_again_and_a_dropped_watch_ends() {
        let directory = Folder::new("again");
        let known = directory.path().join("known");
        let (watch, calls) = watched(directory.path());
        for text in ["a", "b"] {
            std::fs::write(&known, text).expect("a file");
            calls.recv_timeout(WAIT).expect("the change is told");
        }
        drop(watch);
        assert_eq!(
            calls.recv_timeout(WAIT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }
}
