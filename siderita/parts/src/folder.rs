//! One tab's folder: its history, the scan in flight (generations: a
//! superseded scan is dropped), the navigation held back until its scan
//! lands, the snapshot on screen, the watch's freshness and the 500 ms
//! loading notice. Pure state: the scans run on [`crate::scan`], the watch
//! is [`crate::watch`], and the window shows what lands.

use std::{
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use siderita_core::{
    DirectorySnapshot, EntryKind as CoreKind, NavigationHistory, PublishOutcome, ScanCoordinator,
    ScanError, ScanRequest, ScanResult, SnapshotFreshness, WatchState,
};

use siderita_model::entry::{Entry, EntryKind};

use crate::{copy, display, navigation::Go, pendingnav::PendingNav};

/// A tab's identity, stable while it lives (its index is not).
pub type TabId = u64;

/// How long a read may run before the loading notice shows (today's rule).
pub const LOADING_NOTICE_AFTER: Duration = Duration::from_millis(500);

/// A read that failed: the folder, the kind the notice is keyed on, and the
/// English text for the log only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadError {
    pub location: PathBuf,
    pub kind: io::ErrorKind,
    pub log: String,
}

impl ReadError {
    /// The one Spanish notice of this failure.
    pub fn notice_text(&self) -> String {
        copy::read_error(self.kind, &display::display_name(&self.location))
    }
}

/// What a scan's answer did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Landing {
    /// The snapshot is on screen; `noticed` when the loading notice showed.
    Shown { noticed: bool },
    /// A superseded or cancelled scan: nothing changes.
    Dropped,
    /// The read failed: the location stays, one notice says why.
    Failed(ReadError),
    /// A quiet rescan failed: the folder on screen stays, nothing is said.
    Quiet,
}

/// A read that has not landed: when it began and whether its notice showed.
#[derive(Clone, Copy, Debug)]
struct Reading {
    since: Instant,
    noticed: bool,
}

#[derive(Debug, Default)]
pub struct Folder {
    history: Option<NavigationHistory>,
    coordinator: ScanCoordinator,
    pending: Option<PendingNav>,
    snapshot: Option<DirectorySnapshot>,
    /// The scan in flight is a watcher's rescan: no notice, no error.
    quiet: bool,
    watch: Option<WatchState>,
    reading: Option<Reading>,
}

impl Folder {
    /// The folder the history stands on: only a landed scan moves it.
    pub fn location(&self) -> Option<&Path> {
        self.history.as_ref().and_then(NavigationHistory::current)
    }

    pub fn snapshot(&self) -> Option<&DirectorySnapshot> {
        self.snapshot.as_ref()
    }

    /// Where a navigation waiting on its scan goes.
    pub fn pending(&self) -> Option<&Path> {
        self.pending.as_ref().map(PendingNav::destination)
    }

    pub fn can_go_back(&self) -> bool {
        self.history
            .as_ref()
            .is_some_and(NavigationHistory::can_go_back)
    }

    pub fn can_go_forward(&self) -> bool {
        self.history
            .as_ref()
            .is_some_and(NavigationHistory::can_go_forward)
    }

    /// The held-back move `go` names from here, or `None` when there is
    /// nowhere to go (no back, no parent). A typed path is resolved first
    /// ([`crate::navigation::resolve_location`]).
    pub fn plan(&self, go: Go, home: &Path) -> Option<PendingNav> {
        let history = self.history.as_ref();
        match go {
            Go::Home => Some(PendingNav::To(home.to_path_buf())),
            Go::To(path) => Some(PendingNav::To(path)),
            Go::Back => history
                .and_then(NavigationHistory::peek_back)
                .map(|path| PendingNav::Back(path.to_path_buf())),
            Go::Forward => history
                .and_then(NavigationHistory::peek_forward)
                .map(|path| PendingNav::Forward(path.to_path_buf())),
            Go::Up => self
                .location()
                .and_then(Path::parent)
                .map(|path| PendingNav::To(path.to_path_buf())),
        }
    }

    /// Starts the scan of `nav`'s destination; the history moves only when
    /// it lands. `None` when no scan could be issued.
    pub fn go(&mut self, nav: PendingNav, now: Instant) -> Option<ScanRequest> {
        let destination = nav.destination().to_path_buf();
        self.pending = Some(nav);
        self.begin(&destination, false, now)
    }

    /// Reads the folder on screen again, with the notice rules of a read
    /// a person asked for.
    pub fn refresh(&mut self, now: Instant) -> Option<ScanRequest> {
        let location = self.location()?.to_path_buf();
        self.pending = None;
        self.begin(&location, false, now)
    }

    /// A watcher's rescan. It never overrides a read a person asked for: a
    /// pending navigation or a loud scan in flight leaves the watch stale,
    /// and that read's landing replays it.
    pub fn refresh_quiet(&mut self, now: Instant) -> Option<ScanRequest> {
        let busy = self.pending.is_some() || (self.coordinator.in_flight() && !self.quiet);
        if busy {
            return None;
        }
        let location = self.location()?.to_path_buf();
        self.begin(&location, true, now)
    }

    /// The watch says `folder` changed (or, `degraded`, that changes were
    /// lost); answers the quiet rescan to run, if any.
    pub fn changed(&mut self, folder: &Path, degraded: bool, now: Instant) -> Option<ScanRequest> {
        let watch = self.watch.as_mut()?;
        if watch.location() != folder {
            return None;
        }
        if degraded {
            watch.degrade(folder, "watch lost events");
        } else {
            watch.observe_change(folder);
        }
        self.refresh_quiet(now)
    }

    /// Whether a change reached the folder after its scan began, so one more
    /// quiet rescan is due.
    pub fn stale(&self) -> bool {
        self.watch
            .as_ref()
            .is_some_and(|watch| watch.freshness() == SnapshotFreshness::Stale)
    }

    fn begin(&mut self, destination: &Path, quiet: bool, now: Instant) -> Option<ScanRequest> {
        let Ok(request) = self.coordinator.begin(destination) else {
            self.pending = None;
            return None;
        };
        self.quiet = quiet;
        if let Some(watch) = self.watch.as_mut() {
            watch.begin_rescan(destination);
        }
        self.reading = if quiet {
            None
        } else {
            Some(Reading {
                since: now,
                noticed: false,
            })
        };
        Some(request)
    }

    /// The scan could not be handed to a worker: it is forgotten and the
    /// location stays.
    pub fn abandon(&mut self) {
        self.coordinator.cancel_active();
        self.pending = None;
        self.reading = None;
    }

    /// Takes a scan's answer. Only the scan in flight is heard; a superseded
    /// one is dropped.
    pub fn land(&mut self, result: ScanResult) -> Landing {
        match result {
            Ok(snapshot) => match self.coordinator.publish(snapshot) {
                PublishOutcome::Stale(_) => Landing::Dropped,
                PublishOutcome::Accepted(snapshot) => self.show(snapshot),
            },
            Err(error) => {
                if !self.coordinator.publish_error(&error) {
                    return Landing::Dropped;
                }
                self.pending = None;
                self.reading = None;
                if self.quiet {
                    return Landing::Quiet;
                }
                let log = error.to_string();
                match error {
                    ScanError::Cancelled { .. } => Landing::Dropped,
                    ScanError::Io { location, kind, .. } => Landing::Failed(ReadError {
                        location,
                        kind,
                        log,
                    }),
                }
            }
        }
    }

    fn show(&mut self, snapshot: DirectorySnapshot) -> Landing {
        let location = snapshot.location().to_path_buf();
        if self
            .pending
            .as_ref()
            .is_some_and(|nav| nav.destination() == location)
        {
            if let Some(nav) = self.pending.take() {
                match self.history.as_mut() {
                    Some(history) => nav.commit(history),
                    None => self.history = Some(NavigationHistory::new(location.clone())),
                }
            }
        }
        match self.watch.as_mut() {
            Some(watch) if watch.location() == location => {
                watch.mark_rescanned(&location);
            }
            _ => self.watch = Some(WatchState::active(location)),
        }
        self.snapshot = Some(snapshot);
        let noticed = self.reading.take().is_some_and(|reading| reading.noticed);
        Landing::Shown { noticed }
    }

    /// Whether the loading notice is due at `now`: a read a person asked for
    /// has run [`LOADING_NOTICE_AFTER`] without landing. Answers `true` once
    /// per read.
    pub fn loading_due(&mut self, now: Instant) -> bool {
        match self.reading.as_mut() {
            Some(reading)
                if !reading.noticed
                    && now.saturating_duration_since(reading.since) >= LOADING_NOTICE_AFTER =>
            {
                reading.noticed = true;
                true
            }
            _ => false,
        }
    }
}

/// The snapshot as the window's entries, byte paths kept.
pub fn entries(snapshot: &DirectorySnapshot) -> Vec<Entry> {
    snapshot
        .entries()
        .iter()
        .map(|entry| {
            let kind = match entry.kind() {
                CoreKind::Directory => EntryKind::Folder,
                CoreKind::Symlink if entry.targets_directory() => EntryKind::Folder,
                CoreKind::Symlink => EntryKind::Symlink,
                CoreKind::File => EntryKind::File,
                CoreKind::Other => EntryKind::Other,
            };
            let mut row = Entry::new(entry.path(), kind);
            row.size = entry.size();
            row.modified = entry.modified().and_then(seconds);
            row
        })
        .collect()
}

/// The size of the folder's own files (not its subfolders').
pub fn direct_size(snapshot: &DirectorySnapshot) -> u64 {
    snapshot
        .entries()
        .iter()
        .filter(|entry| entry.kind() != CoreKind::Directory)
        .map(|entry| entry.size())
        .sum()
}

fn seconds(time: SystemTime) -> Option<i64> {
    time.duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_secs()).ok())
}
