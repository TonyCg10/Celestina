//! Recursive filename search: a bounded, cancellable, non-indexed walk that is
//! truthful about the scope it covered. This is the boundary the Non-goals
//! allow — not a global indexer: it walks from one folder, on demand, stops at a
//! match cap, and never follows symlinks (so it can't loop or escape the tree).

use std::fs;
use std::path::{Path, PathBuf};

use celestina_core::CancellationToken;

/// How many matches a search lists before it says it stopped at the cap.
pub const SEARCH_LIMIT: usize = 500;

/// One entry whose name matched the query.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SearchHit {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    /// Bytes, 0 for a folder or when it could not be read.
    pub size: u64,
    /// Seconds since the epoch, when readable.
    pub modified: Option<i64>,
}

/// The result of a search, including how far it got — so the UI never implies it
/// covered more than it did.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct SearchOutcome {
    pub hits: Vec<SearchHit>,
    /// The match cap was reached, so more may exist beyond what is listed.
    pub truncated: bool,
    /// Directories actually read (skipped-unreadable ones are not counted).
    pub dirs_scanned: usize,
    /// The walk was cancelled before it finished.
    pub cancelled: bool,
}

/// The hits as entries: each under the folder it is in, in the `Here`
/// section when that is `scope` itself and `Deeper` otherwise.
pub fn hit_entries(outcome: &SearchOutcome, scope: Option<&Path>) -> Vec<crate::entry::Entry> {
    use crate::entry::{Entry, EntryKind, Group};
    outcome
        .hits
        .iter()
        .map(|hit| {
            let kind = if hit.is_dir {
                EntryKind::Folder
            } else {
                EntryKind::File
            };
            let mut entry = Entry::new(&hit.path, kind);
            entry.size = hit.size;
            entry.modified = hit.modified;
            let parent = hit.path.parent();
            entry.subtitle = parent.map(|p| p.to_string_lossy().into_owned());
            entry.section = Some(if parent == scope {
                Group::Here
            } else {
                Group::Deeper
            });
            entry
        })
        .collect()
}

/// Walks `root` recursively for entries whose name contains `query`
/// (case-insensitive), collecting up to `limit` hits. Symlinks are never
/// followed. An unreadable directory is skipped, not fatal.
pub fn search(
    root: &Path,
    query: &str,
    limit: usize,
    cancellation: &CancellationToken,
) -> SearchOutcome {
    let mut outcome = SearchOutcome::default();
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return outcome;
    }

    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if cancellation.is_cancelled() {
            outcome.cancelled = true;
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        outcome.dirs_scanned += 1;

        for entry in entries.flatten() {
            if cancellation.is_cancelled() {
                outcome.cancelled = true;
                break;
            }
            let Ok(file_type) = entry.file_type() else {
                continue;
            };
            // Never traverse or match through a symlink.
            if file_type.is_symlink() {
                continue;
            }
            let is_dir = file_type.is_dir();
            let name = entry.file_name();
            let name = name.to_string_lossy();

            if name.to_lowercase().contains(&needle) {
                if outcome.hits.len() >= limit {
                    outcome.truncated = true;
                    return outcome;
                }
                let meta = entry.metadata().ok();
                outcome.hits.push(SearchHit {
                    name: name.clone().into_owned(),
                    path: entry.path(),
                    is_dir,
                    size: meta.as_ref().filter(|m| m.is_file()).map_or(0, |m| m.len()),
                    modified: meta
                        .and_then(|m| m.modified().ok())
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .and_then(|d| i64::try_from(d.as_secs()).ok()),
                });
            }

            if is_dir {
                stack.push(entry.path());
            }
        }
    }

    outcome
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use celestina_core::CancellationToken;

    use super::search;

    struct TestDir(PathBuf);

    impl TestDir {
        fn new() -> Result<Self, Box<dyn std::error::Error>> {
            let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
            let path = std::env::temp_dir()
                .join(format!("siderita-search-{}-{nonce}", std::process::id()));
            fs::create_dir(&path)?;
            Ok(Self(path))
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn live() -> CancellationToken {
        CancellationToken::new()
    }

    #[test]
    fn finds_matches_recursively_case_insensitively() -> Result<(), Box<dyn std::error::Error>> {
        let dir = TestDir::new()?;
        fs::write(dir.0.join("Informe.txt"), b"x")?;
        fs::create_dir(dir.0.join("sub"))?;
        fs::write(dir.0.join("sub").join("informe-2.md"), b"x")?;
        fs::write(dir.0.join("otro.txt"), b"x")?;

        let outcome = search(&dir.0, "informe", 100, &live());
        assert_eq!(outcome.hits.len(), 2);
        assert!(outcome.dirs_scanned >= 2, "walked the subdir too");
        assert!(!outcome.truncated);
        Ok(())
    }

    #[test]
    fn hits_carry_their_size_and_date() -> Result<(), Box<dyn std::error::Error>> {
        let dir = TestDir::new()?;
        fs::write(dir.0.join("Informe.txt"), b"xyz")?;
        let out = search(&dir.0, "informe", 10, &CancellationToken::new());
        let entries = super::hit_entries(&out, Some(&dir.0));
        assert_eq!(entries[0].size, 3);
        assert!(entries[0].modified.is_some());
        Ok(())
    }

    #[test]
    fn respects_the_match_cap_and_reports_truncation() -> Result<(), Box<dyn std::error::Error>> {
        let dir = TestDir::new()?;
        for i in 0..10 {
            fs::write(dir.0.join(format!("match-{i}.txt")), b"x")?;
        }
        let outcome = search(&dir.0, "match", 3, &live());
        assert_eq!(outcome.hits.len(), 3);
        assert!(outcome.truncated);
        Ok(())
    }

    #[test]
    fn an_empty_query_walks_nothing() -> Result<(), Box<dyn std::error::Error>> {
        let dir = TestDir::new()?;
        fs::write(dir.0.join("a.txt"), b"x")?;
        let outcome = search(&dir.0, "   ", 100, &live());
        assert!(outcome.hits.is_empty());
        assert_eq!(outcome.dirs_scanned, 0);
        Ok(())
    }
}
