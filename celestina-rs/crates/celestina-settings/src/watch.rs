//! Following the settings files while a window is open.
//!
//! The watch is on each file's directory, not the file: [`crate::save`] and
//! any careful editor publish a new file by renaming a sibling over it, which
//! a watch on the old inode would never see. Events are coalesced for 300 ms,
//! the value is read again, and the callback runs only when the value it
//! answers differs from the last one, so a rewrite of the same bytes — or an
//! unrelated file in `~/.config/celestina` — is silent.
//!
//! One debouncer path serves every follower: [`watch_files`] takes the files
//! to watch and a loader, so [`watch`] (the appearance file) and
//! [`crate::look::follow_look`] (the appearance file and the wallpaper palette)
//! share it.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use notify_debouncer_full::notify::{EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{new_debouncer, DebounceEventResult, Debouncer, RecommendedCache};

use crate::appearance::{load, load_from, located};
use crate::{Appearance, SettingsError};

const COALESCE: Duration = Duration::from_millis(300);

/// A running watch. Dropping it stops the watcher and its thread.
pub struct WatchHandle {
    _debouncer: Debouncer<RecommendedWatcher, RecommendedCache>,
}

/// Calls `on_change` on the watcher's thread with the new appearance each time
/// the file's value changes.
///
/// The value the watch starts from is read here, before it returns; a caller
/// that needs the current value reads [`crate::load`] after starting the
/// watch, so nothing that changes in between is missed. The configuration
/// directory is created if it does not exist, since a missing directory cannot
/// be watched.
///
/// # Errors
///
/// [`SettingsError::NoConfigHome`] without a configuration directory,
/// [`SettingsError::Write`] when `~/.config/celestina` cannot be created, and
/// [`SettingsError::Watch`] when the watcher cannot start.
pub fn watch(
    on_change: impl Fn(Appearance) + Send + 'static,
) -> Result<WatchHandle, SettingsError> {
    let path = located().ok_or(SettingsError::NoConfigHome)?;
    let file = path.clone();
    watch_files(&[path], move || load_from(&file), on_change)
}

/// Watches the directories of `files` and calls `on_change` on the watcher's
/// thread with `read()`'s answer each time it differs from the last one, after
/// an event on any of the files (or a lost event).
///
/// The first file is required. A directory that does not exist is created
/// before it is watched, since inotify cannot watch one that is missing and
/// the file must be seen from its first save; this happens only here, when a
/// window starts following, never when a value is read. The other files are
/// best effort: if their directory cannot be created or watched, that is
/// logged and the first file is still followed.
pub(crate) fn watch_files<T>(
    files: &[PathBuf],
    read: impl Fn() -> T + Send + 'static,
    on_change: impl Fn(T) + Send + 'static,
) -> Result<WatchHandle, SettingsError>
where
    T: Clone + PartialEq + Send + 'static,
{
    let mut directories: Vec<PathBuf> = Vec::new();
    for file in files {
        let directory = file
            .parent()
            .map(PathBuf::from)
            .ok_or(SettingsError::NoConfigHome)?;
        if !directories.contains(&directory) {
            directories.push(directory);
        }
    }
    let names: Vec<OsString> = files
        .iter()
        .filter_map(|file| file.file_name().map(OsString::from))
        .collect();

    // inotify can only watch a directory that exists.
    let mut usable: Vec<PathBuf> = Vec::new();
    for (index, directory) in directories.iter().enumerate() {
        match std::fs::create_dir_all(directory) {
            Ok(()) => usable.push(directory.clone()),
            Err(source) if index == 0 => {
                return Err(SettingsError::Write {
                    path: directory.clone(),
                    source,
                })
            }
            Err(error) => eprintln!(
                "celestina-settings: {} is not followed: {error}",
                directory.display()
            ),
        }
    }

    let mut last = read();
    let mut debouncer = new_debouncer(COALESCE, None, move |result: DebounceEventResult| {
        let concerned = match &result {
            Ok(events) => events.iter().any(|event| {
                !matches!(event.event.kind, EventKind::Access(_))
                    && event.event.paths.iter().any(|changed| {
                        changed
                            .file_name()
                            .is_some_and(|name| names.iter().any(|known| known == name))
                    })
            }),
            // Lost events: a file may have changed unseen, so read.
            Err(_) => true,
        };
        if !concerned {
            return;
        }
        let next = read();
        if next != last {
            last = next.clone();
            on_change(next);
        }
    })
    .map_err(|source| SettingsError::Watch {
        path: usable.first().cloned().unwrap_or_default(),
        source,
    })?;
    for (index, directory) in usable.into_iter().enumerate() {
        match debouncer.watch(&directory, RecursiveMode::NonRecursive) {
            Ok(()) => {}
            Err(source) if index == 0 => {
                return Err(SettingsError::Watch {
                    path: directory,
                    source,
                })
            }
            Err(error) => eprintln!(
                "celestina-settings: {} is not followed: {error}",
                directory.display()
            ),
        }
    }
    Ok(WatchHandle {
        _debouncer: debouncer,
    })
}

/// A running [`follow`]. Dropping it ends the follower's thread, which drops
/// its watch.
pub struct Follower {
    _stop: Option<mpsc::Sender<()>>,
}

/// Follows the appearance file for a window, on a thread of its own.
///
/// The thread starts [`watch`] first and then delivers [`load`]'s answer, so a
/// change made in between reaches `deliver` through one or the other; after
/// that, `deliver` runs on the watcher's thread for each change. The first
/// delivery is the current value: a caller that already seeded itself with
/// [`load`] sees it as no change. A watch that cannot start is logged and the
/// first delivery still happens.
pub fn follow(deliver: impl Fn(Appearance) + Clone + Send + 'static) -> Follower {
    follow_with("appearance", "the appearance file", deliver, watch, load)
}

/// The follower both [`follow`] and [`crate::look::follow_look`] run: a thread
/// that starts the watch with `start`, delivers `current()`, and then waits
/// for the follower to be dropped.
pub(crate) fn follow_with<T, D>(
    thread: &'static str,
    what: &'static str,
    deliver: D,
    start: impl FnOnce(D) -> Result<WatchHandle, SettingsError> + Send + 'static,
    current: impl FnOnce() -> T + Send + 'static,
) -> Follower
where
    T: Send + 'static,
    D: Fn(T) + Clone + Send + 'static,
{
    let (stop, stopped) = mpsc::channel::<()>();
    let spawned = std::thread::Builder::new()
        .name(thread.to_owned())
        .spawn(move || {
            let handle = match start(deliver.clone()) {
                Ok(handle) => Some(handle),
                Err(error) => {
                    eprintln!("celestina-settings: {what} is not followed: {error}");
                    None
                }
            };
            deliver(current());
            // Blocks until the follower is dropped, then drops the watch.
            let _ = stopped.recv();
            drop(handle);
        });
    match spawned {
        Ok(_) => Follower { _stop: Some(stop) },
        Err(error) => {
            eprintln!("celestina-settings: the {thread} follower did not start: {error}");
            Follower { _stop: None }
        }
    }
}
