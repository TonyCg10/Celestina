//! Removing a profile's history: by range from the dialog, or past the retention the person chose. The host icons go with it.

use std::{collections::HashSet, path::Path, process::Command};

use berilo_core::{history::HistoryError, History, HistoryEntry};
use berilo_session_io::icons;
use berilo_settings::History as Kept;

use crate::{pager_memory, zoom_memory};

const HISTORY_FILE: &str = "historial.tsv";

/// The ranges of the clear dialog, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Range {
    Hour,
    Today,
    Week,
    All,
}

impl Range {
    pub const ALL: [Range; 4] = [Self::Hour, Self::Today, Self::Week, Self::All];

    /// The first moment the range covers; `None` when the local midnight
    /// cannot be known, and nothing should be removed. Blocks for today.
    pub fn since(self, now: u64) -> Option<u64> {
        match self {
            Self::Hour => Some(now.saturating_sub(3600)),
            Self::Today => midnight(),
            Self::Week => Some(now.saturating_sub(7 * 86_400)),
            Self::All => Some(0),
        }
    }
}

/// The visit to keep of a page, if the person keeps history at all.
pub fn visit(kept: Kept, now: u64, url: String, title: &str) -> Option<HistoryEntry> {
    (kept.days() != Some(0)).then(|| HistoryEntry::new(now, url, title))
}

/// The days of history a file read keeps. `unread`: `ajustes.toml` could
/// not say, and nothing is dropped for its age.
pub fn retention(kept: Kept, unread: bool) -> Option<u64> {
    kept.days().map(u64::from).filter(|_| !unread)
}

/// The days to prune to now, when the person went from `old` to a shorter
/// `new`.
pub fn shortened(old: Kept, new: Kept) -> Option<u64> {
    let days = |kept: Kept| kept.days().map_or(u64::MAX, u64::from);
    (days(new) < days(old)).then(|| days(new))
}

/// The oldest moment a retention of `days` keeps; nothing at all for 0.
pub fn cutoff(now: u64, days: u64) -> u64 {
    match days {
        0 => u64::MAX,
        days => now.saturating_sub(days * 86_400),
    }
}

/// Local midnight, asked of coreutils: the suite has no time zone library.
fn midnight() -> Option<u64> {
    let out = Command::new("date")
        .args(["-d", "today 00:00", "+%s"])
        .output()
        .ok()
        .filter(|out| out.status.success())?;
    String::from_utf8(out.stdout).ok()?.trim().parse().ok()
}

/// Removes the visits of the profile directory `dir` from `since` on. From
/// 0, every host icon goes; else those of the hosts left without a visit.
/// `false` when the visits went and the icons did not.
pub fn clear(dir: &Path, since: u64) -> Result<bool, HistoryError> {
    zoom_memory::forget(dir, |memory| memory.forget_since(since));
    pager_memory::forget(dir, |memory| memory.forget_since(since));
    let gone = History::forget_since(&dir.join(HISTORY_FILE), since)?;
    let left: HashSet<&str> = gone.left.iter().filter_map(|u| icons::host_of(u)).collect();
    let removed: HashSet<&str> = gone
        .removed
        .iter()
        .filter_map(|u| icons::host_of(u))
        .filter(|host| !left.contains(host))
        .collect();
    Ok(drop_icons(dir, &|host| {
        since != 0 && !removed.contains(host)
    }))
}

/// The visits a profile's file keeps, whatever their age.
pub fn read(dir: &Path, now: u64) -> History {
    History::load_keeping(&dir.join(HISTORY_FILE), now, None).unwrap_or_default()
}

fn drop_icons(dir: &Path, keep: &dyn Fn(&str) -> bool) -> bool {
    let kept = icons::retain(&dir.join(icons::ICONS_FILE), keep);
    if let Err(error) = &kept {
        eprintln!("berilo: the icons of cleared sites stay: {error}");
    }
    kept.is_ok()
}

/// Applies a retention of `days` to every profile under `data` at once; 0
/// removes all of each history.
pub fn prune_all(data: &Path, now: u64, days: u64) {
    let Ok(profiles) = std::fs::read_dir(data.join("perfiles")) else {
        return;
    };
    let cutoff = cutoff(now, days);
    for dir in profiles.flatten().map(|entry| entry.path()) {
        let file = dir.join(HISTORY_FILE);
        if dir.is_dir() {
            zoom_memory::forget(&dir, |memory| memory.prune(cutoff));
            pager_memory::forget(&dir, |memory| memory.prune(cutoff));
        }
        if !dir.is_dir() || !file.is_file() {
            continue;
        }
        if days == 0 {
            if let Err(error) = clear(&dir, 0) {
                eprintln!("berilo: the history stays: {error}");
            }
            continue;
        }
        let hosts = |history: &History| -> HashSet<String> {
            history
                .entries()
                .iter()
                .filter_map(|e| icons::host_of(&e.url).map(str::to_owned))
                .collect()
        };
        let Ok(before) = History::load_keeping(&file, now, None) else {
            continue;
        };
        if !before.entries().iter().any(|e| e.time < cutoff) {
            continue;
        }
        match History::load_keeping(&file, now, Some(days)) {
            Ok(after) => {
                let (before, after) = (hosts(&before), hosts(&after));
                drop_icons(&dir, &|host| after.contains(host) || !before.contains(host));
            }
            Err(error) => eprintln!("berilo: the history stays: {error}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, path::PathBuf};

    use berilo_core::HistoryEntry;
    use berilo_session_io::icons::IconCache;

    use super::*;

    type Checked<T = ()> = Result<T, Box<dyn std::error::Error>>;

    const NOW: u64 = 1000 * 86_400;

    fn dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("berilo-data-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    /// A profile with a visit and an icon for each `(age, host)`, and the
    /// files a removal must not touch.
    fn profile(dir: &Path, visits: &[(u64, &str)]) -> Checked {
        fs::create_dir_all(dir)?;
        for (age, host) in visits {
            let url = format!("https://{host}/p");
            let entry = HistoryEntry::new(NOW - age, url, "T");
            History::append(&dir.join(HISTORY_FILE), &entry)?;
            icons::remember(&dir.join(icons::ICONS_FILE), host, &[0; 4], (1, 1))?;
        }
        for other in ["marcadores.json", "permisos.toml", "descargas.json"] {
            fs::write(dir.join(other), other)?;
        }
        Ok(())
    }

    fn untouched(dir: &Path) -> Checked {
        for other in ["marcadores.json", "permisos.toml", "descargas.json"] {
            assert_eq!(fs::read_to_string(dir.join(other))?, other);
        }
        Ok(())
    }

    fn visited(dir: &Path) -> Checked<Vec<String>> {
        Ok(History::load_keeping(&dir.join(HISTORY_FILE), NOW, None)?
            .entries()
            .iter()
            .filter_map(|e| icons::host_of(&e.url).map(str::to_owned))
            .collect())
    }

    fn icon(dir: &Path, host: &str) -> bool {
        IconCache::load(&dir.join(icons::ICONS_FILE))
            .get(host)
            .is_some()
    }

    #[test]
    fn the_history_choice_decides_what_is_written_read_and_pruned() {
        let seen = |kept| visit(kept, NOW, "https://a.example/".into(), "A").is_some();
        assert!(!seen(Kept::Off));
        assert!(seen(Kept::Days30) && seen(Kept::Always));
        assert_eq!(retention(Kept::Days90, false), Some(90));
        assert_eq!(retention(Kept::Always, false), None);
        assert_eq!(retention(Kept::Days90, true), None);
        assert_eq!(shortened(Kept::Always, Kept::Days90), Some(90));
        assert_eq!(shortened(Kept::Days90, Kept::Off), Some(0));
        assert_eq!(shortened(Kept::Days90, Kept::Year), None);
        assert_eq!(shortened(Kept::Days90, Kept::Days90), None);
    }

    #[test]
    fn clearing_everything_empties_history_and_icons_of_that_profile_only() -> Checked {
        let root = dir("all");
        let (mine, other) = (root.join("a"), root.join("b"));
        for d in [&mine, &other] {
            profile(d, &[(10, "x.example"), (9000, "y.example")])?;
        }
        clear(&mine, Range::All.since(NOW).ok_or("since")?)?;
        assert!(visited(&mine)?.is_empty());
        assert!(!icon(&mine, "x.example") && !icon(&mine, "y.example"));
        assert_eq!(visited(&other)?.len(), 2);
        assert!(icon(&other, "x.example"));
        untouched(&mine)?;
        let _ = fs::remove_dir_all(root);
        Ok(())
    }

    #[test]
    fn clearing_a_range_keeps_older_visits_and_their_icons() -> Checked {
        let root = dir("hour");
        profile(&root, &[(9000, "old.example"), (10, "new.example")])?;
        clear(&root, Range::Hour.since(NOW).ok_or("since")?)?;
        assert_eq!(visited(&root)?, ["old.example"]);
        assert!(icon(&root, "old.example") && !icon(&root, "new.example"));
        untouched(&root)?;
        let _ = fs::remove_dir_all(root);
        Ok(())
    }

    #[test]
    fn a_shorter_retention_prunes_every_profile_at_once() -> Checked {
        let root = dir("prune");
        let data = root.join("data");
        let (a, b) = (data.join("perfiles/a"), data.join("perfiles/b"));
        for d in [&a, &b] {
            profile(d, &[(40 * 86_400, "old.example"), (10, "new.example")])?;
        }
        prune_all(&data, NOW, 30);
        for d in [&a, &b] {
            assert_eq!(visited(d)?, ["new.example"]);
            assert!(!icon(d, "old.example") && icon(d, "new.example"));
        }
        prune_all(&data, NOW, 0);
        for d in [&a, &b] {
            assert!(visited(d)?.is_empty() && !icon(d, "new.example"));
            untouched(d)?;
        }
        let _ = fs::remove_dir_all(root);
        Ok(())
    }
}
