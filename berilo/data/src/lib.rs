//! What Berilo's data rows do to files: each [`Job`] runs on a worker and answers a [`Done`].

pub mod copy;
pub mod history;
pub mod pager_memory;
pub mod sites;
pub mod zoom_memory;

use std::path::PathBuf;

use berilo_core::{History, ProfileId};
use berilo_settings::{Loaded, Settings};

/// Work of a data row. Blocking: workers only.
#[derive(Debug)]
pub enum Job {
    /// The history of one profile, from a moment on.
    ClearHistory {
        profile: ProfileId,
        dir: PathBuf,
        range: history::Range,
        now: u64,
    },
    /// Every profile's history past the retention the person just chose.
    Prune {
        data: PathBuf,
        now: u64,
        days: u64,
    },
    Export {
        path: PathBuf,
        settings: Box<Settings>,
    },
    Import {
        path: PathBuf,
    },
}

#[derive(Debug)]
pub enum Done {
    /// The visits of `profile` from `since` on are gone from its files.
    HistoryCleared {
        profile: ProfileId,
        since: u64,
        /// What the file keeps now: a page may have older visits.
        left: Box<History>,
        /// Whether the icons of the cleared sites went too.
        icons: bool,
    },
    HistoryFailed,
    Pruned,
    Exported(bool),
    /// What the chosen copy gave; `None` when it could not be read.
    Imported(Option<Box<Loaded>>),
}

pub fn run(job: Job) -> Done {
    match job {
        Job::ClearHistory {
            profile,
            dir,
            range,
            now,
        } => {
            let cleared = range
                .since(now)
                .and_then(|since| Some((since, history::clear(&dir, since).ok()?)));
            match cleared {
                Some((since, icons)) => Done::HistoryCleared {
                    profile,
                    since,
                    left: Box::new(history::read(&dir, now)),
                    icons,
                },
                None => Done::HistoryFailed,
            }
        }
        Job::Prune { data, now, days } => {
            history::prune_all(&data, now, days);
            Done::Pruned
        }
        Job::Export { path, settings } => Done::Exported(copy::export(&path, &settings).is_ok()),
        Job::Import { path } => Done::Imported(copy::import(&path).map(Box::new)),
    }
}
