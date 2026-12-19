//! One filesystem watch per folder, shared by every tab looking at it: three
//! tabs on a folder hold one inotify watch and wake together. A folder no tab
//! shows any more is unwatched. Same register as the Qt build's
//! `controller/watchreg.rs`, owned by the app instead of a process global.

use std::{
    collections::{HashMap, HashSet},
    fmt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use notify_debouncer_full::{
    new_debouncer_opt,
    notify::{Config, EventKind, RecommendedWatcher, RecursiveMode},
    DebounceEventResult, Debouncer, NoCache,
};

use crate::folder::TabId;

/// How long changes are gathered before a folder is told: a program writing
/// in bursts wakes the window once, a moved file still shows at once.
const COALESCE: Duration = Duration::from_millis(200);

/// What watches folders: inotify through the debouncer, or a test's fake.
pub trait Backend {
    /// Starts watching `folder`; `false` when it cannot be watched.
    fn watch(&mut self, folder: &Path) -> bool;
    fn unwatch(&mut self, folder: &Path);
}

/// The window's watches: one backend, and which tabs show each folder.
#[derive(Default)]
pub struct Watches {
    backend: Option<Box<dyn Backend>>,
    interested: HashMap<PathBuf, Vec<TabId>>,
}

impl fmt::Debug for Watches {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Watches")
            .field("backend", &self.backend.is_some())
            .field("interested", &self.interested)
            .finish()
    }
}

impl Watches {
    pub fn set_backend(&mut self, backend: Box<dyn Backend>) {
        self.backend = Some(backend);
    }

    /// `tab` now shows `folder`: it leaves the folder it showed before, and
    /// joins the watch of `folder` (made if nobody held one). Answers whether
    /// the folder is watched.
    pub fn follow(&mut self, tab: TabId, folder: &Path) -> bool {
        if self
            .interested
            .get(folder)
            .is_some_and(|tabs| tabs.contains(&tab))
        {
            return true;
        }
        self.release(tab);
        if let Some(tabs) = self.interested.get_mut(folder) {
            tabs.push(tab);
            return true;
        }
        let Some(backend) = self.backend.as_mut() else {
            return false;
        };
        if !backend.watch(folder) {
            return false;
        }
        self.interested.insert(folder.to_path_buf(), vec![tab]);
        true
    }

    /// `tab` shows no folder any more (it closed, or it left for a location
    /// that is not one).
    pub fn release(&mut self, tab: TabId) {
        let mut emptied = Vec::new();
        for (folder, tabs) in &mut self.interested {
            tabs.retain(|t| *t != tab);
            if tabs.is_empty() {
                emptied.push(folder.clone());
            }
        }
        for folder in emptied {
            self.interested.remove(&folder);
            if let Some(backend) = self.backend.as_mut() {
                backend.unwatch(&folder);
            }
        }
    }

    /// The tabs showing `folder`, to wake when it changes.
    pub fn listeners(&self, folder: &Path) -> Vec<TabId> {
        self.interested.get(folder).cloned().unwrap_or_default()
    }

    /// Every watched folder, for a backend that lost events.
    pub fn folders(&self) -> Vec<PathBuf> {
        self.interested.keys().cloned().collect()
    }
}

/// The inotify backend.
pub struct Notify {
    /// `NoCache`: the default cache stats the whole folder inside `watch`,
    /// on the loop thread; a rescan on change needs no rename stitching.
    debouncer: Debouncer<RecommendedWatcher, NoCache>,
    /// The folders watched, so a burst posts only what someone shows.
    watched: Arc<Mutex<HashSet<PathBuf>>>,
}

impl Notify {
    /// A debouncer whose thread posts each watched folder that changed
    /// (`Some`, once per debounce) or that it lost events (`None`); `post`
    /// answers whether the window still listens. `None` when inotify is
    /// unavailable.
    pub fn new(post: impl Fn(Option<PathBuf>) -> bool + Send + 'static) -> Option<Notify> {
        let watched: Arc<Mutex<HashSet<PathBuf>>> = Arc::default();
        let known = Arc::clone(&watched);
        let handler = move |result: DebounceEventResult| match result {
            Ok(events) => {
                let mut changed: HashSet<PathBuf> = HashSet::new();
                for event in &events {
                    // Our own scan opens the folder (IN_OPEN): reacting to
                    // access events would loop scan → open → scan.
                    if matches!(event.event.kind, EventKind::Access(_)) {
                        continue;
                    }
                    // An event names the entry; the watched folder is its
                    // parent, or the path itself for the folder's own event.
                    for path in &event.event.paths {
                        changed.extend(path.parent().map(Path::to_path_buf));
                        changed.insert(path.clone());
                    }
                }
                let held = known.lock().unwrap_or_else(|e| e.into_inner());
                let told: Vec<PathBuf> = changed.into_iter().filter(|f| held.contains(f)).collect();
                drop(held);
                for folder in told {
                    post(Some(folder));
                }
            }
            Err(_) => {
                post(None);
            }
        };
        new_debouncer_opt::<_, RecommendedWatcher, NoCache>(
            COALESCE,
            None,
            handler,
            NoCache::new(),
            Config::default(),
        )
        .ok()
        .map(|debouncer| Notify { debouncer, watched })
    }
}

impl Backend for Notify {
    fn watch(&mut self, folder: &Path) -> bool {
        let mut held = self.watched.lock().unwrap_or_else(|e| e.into_inner());
        held.insert(folder.to_path_buf());
        drop(held);
        let ok = self
            .debouncer
            .watch(folder, RecursiveMode::NonRecursive)
            .is_ok();
        if !ok {
            self.watched
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(folder);
        }
        ok
    }

    fn unwatch(&mut self, folder: &Path) {
        self.watched
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(folder);
        let _ = self.debouncer.unwatch(folder);
    }
}
