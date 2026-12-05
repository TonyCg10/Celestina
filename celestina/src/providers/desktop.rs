//! The desktop index: the session's `.desktop` applications for the
//! launcher (design §5.5, Launcher).
//!
//! A named worker reads the XDG application directories through
//! `celestina_core::desktop_entry::scan` (bounded to [`MAX_INDEXED_ENTRIES`]
//! files of at most 64 KiB each, a user override shadowing a system entry of
//! the same id) at start, whenever an application directory changes
//! ([`watch`]) and, as a net for what a watch cannot see, every [`RESCAN`],
//! keeps the entries a person should be offered on this desktop, and publishes them as
//! [`Message::DesktopIndex`] whenever they differ from the last ones sent.
//! The wait between scans looks at the shutdown flag every
//! [`WAIT_SLICE`], and the scan itself stops within one file read once the
//! indexer is joined, which cancels its token.

use std::{
    io,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

use celestina_core::{
    desktop_entry::{self, DesktopEntry, ScanCancelled},
    CancellationToken,
};
use celestina_wayland::Sender;
use notify_debouncer_full::notify::{EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{new_debouncer, DebounceEventResult, Debouncer, RecommendedCache};

use super::Worker;
use crate::message::Message;

/// How long a burst of changes in an application directory is coalesced
/// before the index is read again: an installer writes many files, and a
/// package manager writes the entry before the program it starts.
pub const COALESCE: Duration = Duration::from_secs(2);
/// How often the index is read again whatever the watch saw: the net for a
/// directory that did not exist at start, a mount, or a lost event.
pub const RESCAN: Duration = Duration::from_secs(5 * 60);
/// More ids than this is not a session's applications but a directory tree
/// gone wrong; a desktop offers a few hundred to a couple of thousand.
pub const MAX_INDEXED_ENTRIES: usize = 4096;
/// How often the wait between scans looks at the shutdown flag.
pub const WAIT_SLICE: Duration = Duration::from_millis(100);

/// The index's worker and the token that stops a scan in flight.
#[derive(Debug)]
pub struct DesktopIndexer {
    worker: Worker,
    cancel: CancellationToken,
}

impl DesktopIndexer {
    /// Cancels a scan in flight and joins the worker, waiting at most
    /// `wait`; whether it stopped in time.
    pub fn join_within(self, wait: Duration) -> bool {
        self.cancel.cancel();
        self.worker.join_within(wait)
    }
}

/// The desktop name `OnlyShowIn` and `NotShowIn` are compared with: the
/// first name of `$XDG_CURRENT_DESKTOP`; empty when the session names none,
/// which excludes nothing.
pub(crate) fn current_desktop() -> String {
    std::env::var("XDG_CURRENT_DESKTOP")
        .ok()
        .and_then(|value| value.split(':').next().map(str::to_owned))
        .unwrap_or_default()
}

/// The entries of one scan of `dirs` a person should be offered on
/// `desktop`.
///
/// # Errors
///
/// [`ScanCancelled`] when `cancel` was cancelled before the scan ended.
pub fn index_in(
    dirs: &[PathBuf],
    cancel: &CancellationToken,
    desktop: &str,
) -> Result<Vec<DesktopEntry>, ScanCancelled> {
    let scan = desktop_entry::scan(dirs, cancel, MAX_INDEXED_ENTRIES)?;
    if scan.truncated {
        tracing::warn!(
            limit = MAX_INDEXED_ENTRIES,
            "desktop index: more applications than the limit; the rest are not offered"
        );
    }
    Ok(scan
        .entries
        .into_iter()
        .filter(|entry| entry.is_listable() && entry.shows_in(desktop))
        .collect())
}

/// Starts the index's worker, publishing into `sender`; it stops when
/// `shutdown` is raised or the indexer is joined.
///
/// # Errors
///
/// The failure to start the thread.
pub fn spawn(sender: Sender<Message>, shutdown: &Arc<AtomicBool>) -> io::Result<DesktopIndexer> {
    let cancel = CancellationToken::new();
    let token = cancel.clone();
    let flag = Arc::clone(shutdown);
    let worker = Worker::spawn("desktop-index", shutdown, move || {
        run(&sender, &flag, &token);
    })?;
    Ok(DesktopIndexer { worker, cancel })
}

/// A watch on the application directories: a change in one of them, once
/// coalesced, puts one `()` on [`Watch::changes`]. Dropping it stops the
/// watcher.
struct Watch {
    changes: Receiver<()>,
    _debouncer: Debouncer<RecommendedWatcher, RecommendedCache>,
}

/// Watches each of `dirs` that exists (inotify cannot watch one that does
/// not; the periodic rescan covers it), coalescing events for `coalesce`.
/// Reads of the files (`Access`) are no change. `None` when no directory
/// could be watched: the index then follows the periodic rescan alone.
fn watch(dirs: &[PathBuf], coalesce: Duration) -> Option<Watch> {
    let (sender, changes) = mpsc::channel();
    let mut debouncer = match new_debouncer(coalesce, None, move |result: DebounceEventResult| {
        let concerned = match &result {
            Ok(events) => events
                .iter()
                .any(|event| !matches!(event.event.kind, EventKind::Access(_))),
            // Lost events: anything may have changed.
            Err(_) => true,
        };
        if concerned {
            // The worker may be gone: nothing to tell then.
            let _ = sender.send(());
        }
    }) {
        Ok(debouncer) => debouncer,
        Err(err) => {
            tracing::warn!(%err, "desktop index: the directories are not watched");
            return None;
        }
    };
    let watched = dirs
        .iter()
        .filter(|dir| debouncer.watch(dir, RecursiveMode::NonRecursive).is_ok())
        .count();
    if watched == 0 {
        tracing::warn!("desktop index: no application directory could be watched");
        return None;
    }
    tracing::debug!(directories = watched, "desktop index: watching");
    Some(Watch {
        changes,
        _debouncer: debouncer,
    })
}

fn run(sender: &Sender<Message>, shutdown: &AtomicBool, cancel: &CancellationToken) {
    let desktop = current_desktop();
    let mut last: Option<Vec<DesktopEntry>> = None;
    // Before the first scan, so a change in between is not missed.
    let watch = watch(&desktop_entry::application_search_dirs(), COALESCE);
    loop {
        if shutdown.load(Ordering::Acquire) {
            return;
        }
        let dirs = desktop_entry::application_search_dirs();
        let started = Instant::now();
        let Ok(entries) = index_in(&dirs, cancel, &desktop) else {
            return;
        };
        tracing::debug!(
            entries = entries.len(),
            ms = started.elapsed().as_millis(),
            "desktop index: scanned"
        );
        if last.as_ref() != Some(&entries) {
            if sender.send(Message::DesktopIndex(entries.clone())).is_err() {
                return;
            }
            last = Some(entries);
        }
        let changes = watch.as_ref().map(|watch| &watch.changes);
        if wait(RESCAN, shutdown, cancel, changes) == Wake::Stop {
            return;
        }
    }
}

/// Why the wait between scans ended.
#[derive(Debug, PartialEq, Eq)]
enum Wake {
    /// The shutdown flag or the token says to stop.
    Stop,
    /// A directory changed or `total` passed: scan again.
    Rescan,
}

/// Waits up to `total` in slices of [`WAIT_SLICE`], ending at once on the
/// shutdown flag, the token, or a change on `changes` (the burst it carries
/// is drained, so one scan answers it).
fn wait(
    total: Duration,
    shutdown: &AtomicBool,
    cancel: &CancellationToken,
    changes: Option<&Receiver<()>>,
) -> Wake {
    let deadline = Instant::now() + total;
    loop {
        if shutdown.load(Ordering::Acquire) || cancel.is_cancel_requested() {
            return Wake::Stop;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Wake::Rescan;
        }
        let slice = left.min(WAIT_SLICE);
        let Some(changes) = changes else {
            thread::sleep(slice);
            continue;
        };
        match changes.recv_timeout(slice) {
            Ok(()) => {
                while changes.try_recv().is_ok() {}
                return Wake::Rescan;
            }
            Err(RecvTimeoutError::Timeout) => {}
            // The watcher is gone: the periodic rescan remains.
            Err(RecvTimeoutError::Disconnected) => thread::sleep(slice),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh directory for one test, removed when the guard drops.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let directory = std::env::temp_dir()
                .join(format!("celestina-desktop-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&directory);
            std::fs::create_dir_all(&directory).expect("a test directory");
            Self(directory)
        }

        fn dir(&self, name: &str) -> PathBuf {
            let dir = self.0.join(name);
            std::fs::create_dir_all(&dir).expect("a directory");
            dir
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn write(dir: &std::path::Path, id: &str, body: &str) {
        std::fs::write(dir.join(id), body).expect("a desktop file");
    }

    #[test]
    fn the_index_offers_listable_entries_for_this_desktop_and_honours_overrides() {
        let scratch = Scratch::new("index");
        let user = scratch.dir("user");
        let system = scratch.dir("system");
        let app = |name: &str, extra: &str| {
            format!("[Desktop Entry]\nType=Application\nName={name}\nExec={name}\n{extra}")
        };
        write(&system, "files.desktop", &app("Files", ""));
        write(&system, "hidden.desktop", &app("Gone", ""));
        write(&user, "hidden.desktop", &app("Gone", "Hidden=true\n"));
        write(
            &system,
            "nodisplay.desktop",
            &app("Helper", "NoDisplay=true\n"),
        );
        write(&system, "kde.desktop", &app("Kde", "OnlyShowIn=KDE;\n"));
        write(
            &system,
            "link.desktop",
            "[Desktop Entry]\nType=Link\nName=Web\n",
        );
        write(&system, "notes.txt", &app("Notes", ""));

        let entries =
            index_in(&[user, system], &CancellationToken::new(), "niri").expect("not cancelled");
        let mut ids: Vec<&str> = entries.iter().map(|e| e.id.as_str()).collect();
        ids.sort_unstable();
        assert_eq!(ids, ["files.desktop"]);
    }

    #[test]
    fn a_cancelled_scan_publishes_nothing() {
        let scratch = Scratch::new("cancelled");
        let dir = scratch.dir("apps");
        write(
            &dir,
            "a.desktop",
            "[Desktop Entry]\nType=Application\nName=A\nExec=a\n",
        );
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert_eq!(index_in(&[dir], &cancel, ""), Err(ScanCancelled));
    }

    #[test]
    fn the_wait_ends_at_once_on_shutdown_or_cancel() {
        let started = Instant::now();
        let stop = AtomicBool::new(true);
        assert_eq!(
            wait(RESCAN, &stop, &CancellationToken::new(), None),
            Wake::Stop
        );
        let token = CancellationToken::new();
        token.cancel();
        assert_eq!(
            wait(RESCAN, &AtomicBool::new(false), &token, None),
            Wake::Stop
        );
        assert!(started.elapsed() < Duration::from_secs(1));
        assert_eq!(
            wait(
                Duration::from_millis(10),
                &AtomicBool::new(false),
                &CancellationToken::new(),
                None
            ),
            Wake::Rescan
        );
    }

    #[test]
    fn a_change_ends_the_wait_and_a_burst_counts_once() {
        let (sender, changes) = mpsc::channel();
        sender.send(()).expect("open");
        sender.send(()).expect("open");
        let started = Instant::now();
        let none = AtomicBool::new(false);
        let token = CancellationToken::new();
        assert_eq!(wait(RESCAN, &none, &token, Some(&changes)), Wake::Rescan);
        assert!(started.elapsed() < Duration::from_secs(1));
        // The second signal was drained with the first: this one waits out.
        let again = Instant::now();
        assert_eq!(
            wait(Duration::from_millis(250), &none, &token, Some(&changes)),
            Wake::Rescan
        );
        assert!(again.elapsed() >= Duration::from_millis(250));
    }

    #[test]
    fn a_new_desktop_file_is_seen_within_the_coalescing_time() {
        let scratch = Scratch::new("watch");
        let dir = scratch.dir("apps");
        let watch = watch(std::slice::from_ref(&dir), Duration::from_millis(100)).expect("a watch");
        write(
            &dir,
            "new.desktop",
            "[Desktop Entry]\nType=Application\nName=New\nExec=new\n",
        );
        assert!(watch.changes.recv_timeout(Duration::from_secs(10)).is_ok());
    }

    #[test]
    fn reading_a_desktop_file_is_no_change() {
        let scratch = Scratch::new("read");
        let dir = scratch.dir("apps");
        write(
            &dir,
            "a.desktop",
            "[Desktop Entry]\nType=Application\nName=A\nExec=a\n",
        );
        let watch = watch(std::slice::from_ref(&dir), Duration::from_millis(100)).expect("a watch");
        let _ = std::fs::read(dir.join("a.desktop")).expect("a read");
        assert!(watch
            .changes
            .recv_timeout(Duration::from_millis(600))
            .is_err());
    }

    #[test]
    fn a_missing_directory_is_skipped_and_none_at_all_is_no_watch() {
        let scratch = Scratch::new("missing");
        let there = scratch.dir("there");
        let gone = scratch.0.join("gone");
        assert!(watch(&[gone.clone(), there], Duration::from_millis(100)).is_some());
        assert!(watch(&[gone], Duration::from_millis(100)).is_none());
    }
}
