//! Browsing history: append-only `historial.tsv`, compacted at start (90 days, one row per URL).

use std::collections::HashMap;
use std::fs::OpenOptions;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use crate::store::{read_bounded, write_atomic, StoreError};
use crate::tab::{clamp_title, is_restorable_url, MAX_TITLE_BYTES, MAX_URL_BYTES};

/// Largest history file read or written (threat model 8.2).
pub const MAX_HISTORY_BYTES: u64 = 64 * 1024 * 1024;
/// Entries older than this many days are dropped when compacting.
pub const RETENTION_DAYS: u64 = 90;
/// Longest line read: URL, title and the numeric fields, with escape and tab margin.
pub const MAX_LINE_BYTES: usize = 2 * (MAX_URL_BYTES + MAX_TITLE_BYTES) + 128;

const DAY_SECONDS: u64 = 86_400;

/// The visit writer, a compaction and a removal never interleave.
static LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("history entry is not a web address within the size caps")]
    Rejected,
    #[error("cannot append to {path}: {source}")]
    Append {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Seconds since the Unix epoch of the latest visit.
    pub time: u64,
    pub url: String,
    pub title: String,
    pub visits: u32,
}

impl Entry {
    pub fn new(time: u64, url: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            time,
            url: url.into(),
            title: title.into(),
            visits: 1,
        }
    }
}

/// What a removal took and what it left, by address.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Forgotten {
    pub removed: Vec<String>,
    pub left: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    entries: Vec<Entry>,
}

impl History {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Reads and compacts the file; rewrites it atomically when compaction
    /// changed anything. A missing file is an empty history.
    pub fn load(path: &Path, now: u64) -> Result<History, HistoryError> {
        Self::load_keeping(path, now, Some(RETENTION_DAYS))
    }

    /// [`History::load`] with the person's retention: `Some(0)` keeps
    /// nothing, `None` drops nothing for its age.
    pub fn load_keeping(path: &Path, now: u64, days: Option<u64>) -> Result<History, HistoryError> {
        let _one = lock();
        let bytes = match read_bounded(path, MAX_HISTORY_BYTES) {
            Ok(bytes) => bytes,
            Err(StoreError::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
                return Ok(History::default());
            }
            Err(e) => return Err(e.into()),
        };
        let mut rows = 0usize;
        let mut history = History::default();
        let mut index: HashMap<String, usize> = HashMap::new();
        let cutoff = days.map_or(0, |days| now.saturating_sub(days * DAY_SECONDS));
        for line in bytes.split(|&b| b == b'\n') {
            if line.is_empty() {
                continue;
            }
            rows += 1;
            let Some(entry) = parse_line(line) else {
                continue;
            };
            if entry.time < cutoff || days == Some(0) {
                continue;
            }
            history.merge(entry, &mut index);
        }
        history.entries.sort_by_key(|e| e.time);
        if history.entries.len() != rows {
            history.compact_into(path)?;
        }
        Ok(history)
    }

    fn merge(&mut self, entry: Entry, index: &mut HashMap<String, usize>) {
        if let Some(&i) = index.get(&entry.url) {
            let kept = &mut self.entries[i];
            kept.visits = kept.visits.saturating_add(entry.visits);
            if entry.time >= kept.time {
                kept.time = entry.time;
                kept.title = entry.title;
            }
        } else {
            index.insert(entry.url.clone(), self.entries.len());
            self.entries.push(entry);
        }
    }

    /// Adds one visit to the file; the line is escaped so it stays one line.
    pub fn append(path: &Path, entry: &Entry) -> Result<(), HistoryError> {
        if !is_restorable_url(&entry.url) {
            return Err(HistoryError::Rejected);
        }
        let mut title = entry.title.clone();
        clamp_title(&mut title);
        let line = format_line(&Entry {
            title,
            ..entry.clone()
        });
        let _one = lock();
        let append = |source| HistoryError::Append {
            path: path.to_path_buf(),
            source,
        };
        let size = std::fs::metadata(path).map_or(0, |m| m.len());
        if size + line.len() as u64 > MAX_HISTORY_BYTES {
            return Err(StoreError::TooLarge {
                path: path.to_path_buf(),
                cap: MAX_HISTORY_BYTES,
            }
            .into());
        }
        OpenOptions::new()
            .append(true)
            .create(true)
            .mode(0o600)
            .open(path)
            .and_then(|mut f| f.write_all(line.as_bytes()))
            .map_err(append)
    }

    /// Removes from the file every line visited at `since` or later, and
    /// answers the addresses removed and those left. Older lines of a
    /// removed address stay. Blocks.
    pub fn forget_since(path: &Path, since: u64) -> Result<Forgotten, HistoryError> {
        let _one = lock();
        let bytes = match read_bounded(path, MAX_HISTORY_BYTES) {
            Ok(bytes) => bytes,
            Err(StoreError::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Forgotten::default());
            }
            Err(e) => return Err(e.into()),
        };
        let mut out = Forgotten::default();
        let mut left = History::default();
        for entry in bytes.split(|&b| b == b'\n').filter_map(parse_line) {
            if entry.time >= since {
                out.removed.push(entry.url);
            } else {
                out.left.push(entry.url.clone());
                left.entries.push(entry);
            }
        }
        left.compact_into(path)?;
        Ok(out)
    }

    /// The in-memory half of a shorter retention.
    pub fn retain_since(&mut self, cutoff: u64) {
        self.entries.retain(|e| e.time >= cutoff);
    }

    /// Writes the in-memory history, oldest first, replacing the file atomically.
    pub fn compact_into(&self, path: &Path) -> Result<(), HistoryError> {
        let mut out = String::new();
        for entry in &self.entries {
            out.push_str(&format_line(entry));
        }
        write_atomic(path, out.as_bytes(), MAX_HISTORY_BYTES)?;
        Ok(())
    }

    /// Entries whose URL or title contains `query` (case-insensitive), newest
    /// first, then most visited.
    pub fn matches(&self, query: &str, limit: usize) -> Vec<&Entry> {
        let needle = query.to_lowercase();
        let mut found: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| {
                e.url.to_lowercase().contains(&needle) || e.title.to_lowercase().contains(&needle)
            })
            .collect();
        found.sort_by(|a, b| b.time.cmp(&a.time).then(b.visits.cmp(&a.visits)));
        found.truncate(limit);
        found
    }
}

fn escape_into(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
}

fn unescape(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        out.push(match chars.next()? {
            '\\' => '\\',
            't' => '\t',
            'n' => '\n',
            'r' => '\r',
            _ => return None,
        });
    }
    Some(out)
}

/// `time TAB url TAB title TAB visits NEWLINE`, text fields escaped.
fn format_line(entry: &Entry) -> String {
    let mut line = format!("{}\t", entry.time);
    escape_into(&mut line, &entry.url);
    line.push('\t');
    escape_into(&mut line, &entry.title);
    line.push_str(&format!("\t{}\n", entry.visits));
    line
}

/// Parses one line; a missing visits field counts as one visit.
fn parse_line(line: &[u8]) -> Option<Entry> {
    if line.len() > MAX_LINE_BYTES {
        return None;
    }
    let text = std::str::from_utf8(line).ok()?;
    let mut fields = text.split('\t');
    let time = fields.next()?.parse().ok()?;
    let url = unescape(fields.next()?)?;
    let mut title = unescape(fields.next()?)?;
    let visits = match fields.next() {
        Some(v) => v.parse().ok()?,
        None => 1,
    };
    if fields.next().is_some() || !is_restorable_url(&url) {
        return None;
    }
    clamp_title(&mut title);
    Some(Entry {
        time,
        url,
        title,
        visits,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    struct Dir(std::path::PathBuf);

    impl Dir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("berilo-core-history-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("test dir");
            Self(dir)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const NOW: u64 = 200 * DAY_SECONDS;

    #[test]
    fn history_compacts_beyond_90_days() {
        let dir = Dir::new("compact");
        let path = dir.0.join("historial.tsv");
        let old = NOW - 91 * DAY_SECONDS;
        let text = format!(
            "{old}\thttps://old.example/\tOld\n\
             {}\thttps://a.example/\tFirst\n\
             {}\thttps://a.example/\tSecond\n",
            NOW - 100,
            NOW - 10
        );
        fs::write(&path, text).expect("write");
        let history = History::load(&path, NOW).expect("load");
        assert_eq!(history.entries().len(), 1);
        let kept = &history.entries()[0];
        assert_eq!(
            (kept.title.as_str(), kept.visits, kept.time),
            ("Second", 2, NOW - 10)
        );
        let rewritten = fs::read_to_string(&path).expect("read");
        assert_eq!(rewritten.lines().count(), 1);
        assert!(!rewritten.contains("old.example"));
    }

    #[test]
    fn history_rejects_long_lines() {
        let dir = Dir::new("long");
        let path = dir.0.join("historial.tsv");
        let long = format!(
            "{NOW}\thttps://x.example/{}\tT\n",
            "a".repeat(MAX_LINE_BYTES)
        );
        let text = format!("{long}{NOW}\thttps://ok.example/\tOk\n");
        fs::write(&path, text).expect("write");
        let history = History::load(&path, NOW).expect("load");
        assert_eq!(history.entries().len(), 1);
        assert_eq!(history.entries()[0].url, "https://ok.example/");
        let too_long = Entry::new(NOW, format!("https://x.example/{}", "a".repeat(9000)), "T");
        assert!(matches!(
            History::append(&path, &too_long),
            Err(HistoryError::Rejected)
        ));
    }

    #[test]
    fn history_escapes_tab_and_newline() {
        let dir = Dir::new("escape");
        let path = dir.0.join("historial.tsv");
        let entry = Entry::new(NOW, "https://a.example/", "a\tb\nc\\d\re");
        History::append(&path, &entry).expect("append");
        let raw = fs::read_to_string(&path).expect("read");
        assert_eq!(raw.lines().count(), 1);
        assert_eq!(raw.matches('\t').count(), 3);
        let history = History::load(&path, NOW).expect("load");
        assert_eq!(history.entries()[0].title, "a\tb\nc\\d\re");
    }

    #[test]
    fn history_matches_by_substring_newest_first() {
        let dir = Dir::new("match");
        let path = dir.0.join("historial.tsv");
        for (t, url, title) in [
            (NOW - 30, "https://rust-lang.example/", "Docs"),
            (NOW - 20, "https://b.example/", "RUST book"),
            (NOW - 10, "https://c.example/", "Other"),
        ] {
            History::append(&path, &Entry::new(t, url, title)).expect("append");
        }
        let history = History::load(&path, NOW).expect("load");
        let urls: Vec<&str> = history
            .matches("rUsT", 10)
            .iter()
            .map(|e| e.url.as_str())
            .collect();
        assert_eq!(urls, ["https://b.example/", "https://rust-lang.example/"]);
        assert_eq!(history.matches("rust", 1).len(), 1);
    }

    #[test]
    fn retention_keeps_what_the_person_chose() {
        let dir = Dir::new("keep");
        let path = dir.0.join("historial.tsv");
        let old = Entry::new(NOW - 100 * DAY_SECONDS, "https://old.example/", "Old");
        let new = Entry::new(NOW - 10 * DAY_SECONDS, "https://new.example/", "New");
        let write = || {
            let _ = fs::remove_file(&path);
            History::append(&path, &old).expect("append");
            History::append(&path, &new).expect("append");
        };
        let left = |days| {
            write();
            let history = History::load_keeping(&path, NOW, days).expect("load");
            let on_disk = fs::read_to_string(&path).expect("read").lines().count();
            assert_eq!(history.entries().len(), on_disk);
            on_disk
        };
        assert_eq!(left(None), 2);
        assert_eq!(left(Some(365)), 2);
        assert_eq!(left(Some(30)), 1);
        assert_eq!(left(Some(0)), 0);
    }

    #[test]
    fn forgetting_a_range_keeps_older_lines() {
        let dir = Dir::new("forget");
        let path = dir.0.join("historial.tsv");
        for (t, url) in [
            (NOW - 9000, "https://a.example/"),
            (NOW - 10, "https://a.example/"),
            (NOW - 5, "https://b.example/"),
        ] {
            History::append(&path, &Entry::new(t, url, "T")).expect("append");
        }
        let gone = History::forget_since(&path, NOW - 3600).expect("forget");
        assert_eq!(gone.removed, ["https://a.example/", "https://b.example/"]);
        assert_eq!(gone.left, ["https://a.example/"]);
        let history = History::load(&path, NOW).expect("load");
        assert_eq!(history.entries().len(), 1);
        assert_eq!(history.entries()[0].time, NOW - 9000);
        History::forget_since(&path, 0).expect("forget all");
        assert_eq!(fs::read_to_string(&path).expect("read"), "");
    }

    #[test]
    fn history_missing_file_is_empty() {
        let dir = Dir::new("missing");
        let history = History::load(&dir.0.join("none.tsv"), NOW).expect("load");
        assert!(history.entries().is_empty());
    }
}
