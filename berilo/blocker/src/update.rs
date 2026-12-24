//! Filter list refresh (threat model 5.7): lists older than a day are
//! fetched through the engine, checked, written whole (temp + rename) and
//! the engines rebuilt off the UI thread. A bad or failed list keeps the
//! previous copy.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
    time::{Duration, SystemTime},
};

use berilo_engine::{FetchError, FetchId};

use super::{lists, load_cached, Blocker, Lists};

/// A list is fetched again once its copy is this old.
pub const REFRESH_AFTER: Duration = Duration::from_secs(24 * 3600);
pub const FETCH_TIMEOUT: Duration = Duration::from_secs(60);

pub fn list_path(dir: &Path, source: &lists::Source) -> PathBuf {
    dir.join(format!("{}.txt", source.id))
}

/// Indices into `lists::SOURCES` whose copy is missing or stale (blocking).
pub fn due(dir: &Path, now: SystemTime) -> Vec<usize> {
    lists::SOURCES
        .iter()
        .enumerate()
        .filter(|(_, source)| {
            let modified = std::fs::metadata(list_path(dir, source)).and_then(|m| m.modified());
            modified.map_or(true, |at| {
                now.duration_since(at).is_ok_and(|age| age >= REFRESH_AFTER)
            })
        })
        .map(|(i, _)| i)
        .collect()
}

/// Fetches in flight and the thread that applies their answers.
pub struct Updater {
    pending: HashMap<FetchId, usize>,
    writer: Option<mpsc::Sender<(usize, Vec<u8>)>>,
}

impl Updater {
    pub fn new(dir: PathBuf, blocker: Arc<Blocker>) -> Self {
        let (writer, answers) = mpsc::channel::<(usize, Vec<u8>)>();
        let spawned = std::thread::Builder::new()
            .name("berilo-list-writer".to_owned())
            .spawn(move || {
                for (index, bytes) in answers {
                    if let Some(lists) = apply(&dir, index, &bytes) {
                        blocker.swap(Arc::new(lists));
                    }
                }
            });
        Self {
            pending: HashMap::new(),
            writer: spawned.ok().map(|_| writer),
        }
    }

    pub fn started(&mut self, id: FetchId, index: usize) {
        self.pending.insert(id, index);
    }

    /// Whether `id` was one of the list fetches (its answer is consumed).
    pub fn fetched(&mut self, id: FetchId, result: &Result<Vec<u8>, FetchError>) -> bool {
        let Some(index) = self.pending.remove(&id) else {
            return false;
        };
        match result {
            Ok(bytes) => {
                if let Some(writer) = &self.writer {
                    let _ = writer.send((index, bytes.clone()));
                }
            }
            Err(error) => {
                let id = lists::SOURCES.get(index).map_or("?", |s| s.id);
                eprintln!("berilo: filter list {id} refresh failed: {error}");
            }
        }
        true
    }
}

/// Checks a fetched list, stores it and rebuilds the engines; `None` keeps
/// what is loaded.
fn apply(dir: &Path, index: usize, bytes: &[u8]) -> Option<Lists> {
    let source = lists::SOURCES.get(index)?;
    if let Err(error) = lists::prepare(bytes, 0) {
        eprintln!("berilo: filter list {} refused: {error}", source.id);
        return None;
    }
    if let Err(error) = write_whole(&list_path(dir, source), bytes) {
        eprintln!("berilo: filter list {} not stored: {error}", source.id);
        return None;
    }
    Some(load_cached(dir))
}

fn write_whole(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    berilo_core::store::write_private(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("berilo-update-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn missing_lists_are_due_fresh_ones_not() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir("due");
        assert_eq!(due(&dir, SystemTime::now()).len(), lists::SOURCES.len());
        std::fs::create_dir_all(&dir)?;
        std::fs::write(list_path(&dir, &lists::SOURCES[0]), "||a.example^\n")?;
        let now = SystemTime::now();
        assert!(!due(&dir, now).contains(&0));
        assert!(due(&dir, now + REFRESH_AFTER).contains(&0));
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn refreshed_list_swaps_and_bad_one_keeps_the_old() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir("apply");
        let lists = apply(&dir, 0, b"||ads.example^\n").ok_or("value missing")?;
        let blocker = Blocker::new(Arc::new(lists));
        assert!(blocker.blocks(
            "https://ads.example/a.js",
            "https://x.example/",
            crate::Kind::Script
        ));
        assert!(apply(&dir, 0, &[0xff, 0xfe]).is_none());
        let kept = std::fs::read(list_path(&dir, &lists::SOURCES[0]))?;
        assert_eq!(kept, b"||ads.example^\n");
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
}
