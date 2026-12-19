//! The Trash as a listed location (Qt `controller/trash.rs`): read off the
//! loop through `siderita-ops`, one row per trashed entry. Restore, purge and
//! empty are jobs in `ops`; this file only reads.

use std::{path::Path, sync::Arc};

use siderita_ops::TrashEntry;

use crate::{
    copy,
    entry::{Entry, EntryKind},
};

/// Where the Trash is read from: the home Trash and the Trash of every
/// mounted volume (`siderita_ops::list_trash`), or a stand-in in tests.
pub type Source = Arc<dyn Fn() -> Result<Vec<TrashEntry>, String> + Send + Sync>;

/// The desktop's Trash, as `siderita-ops` reads it.
pub fn system_source() -> Source {
    Arc::new(|| siderita_ops::list_trash().map_err(|error| error.to_string()))
}

/// The rows of the Trash, newest first as listed. The row's path is the
/// trashed body (what restore and purge resolve their record from); dates
/// are made local with `utc_offset`.
pub fn read(source: &Source, utc_offset: i64) -> Result<Vec<Entry>, String> {
    Ok(source()?
        .iter()
        .map(|entry| row(entry, utc_offset))
        .collect())
}

/// One trashed entry as a row: what its body is and how big, where it came
/// from as the subtitle, when it went in.
pub fn row(entry: &TrashEntry, utc_offset: i64) -> Entry {
    let mut row = Entry::new(&entry.trashed, kind_of(&entry.trashed));
    if let Ok(meta) = std::fs::symlink_metadata(&entry.trashed) {
        if meta.is_file() {
            row.size = meta.len();
        }
    }
    row.deleted = deleted_at(&entry.deletion_date, utc_offset);
    row.subtitle = Some(copy::trash_origin(entry));
    row
}

fn kind_of(body: &Path) -> EntryKind {
    match std::fs::symlink_metadata(body) {
        Ok(meta) if meta.is_dir() => EntryKind::Folder,
        Ok(meta) if meta.is_symlink() => EntryKind::Symlink,
        Ok(meta) if meta.is_file() => EntryKind::File,
        // Unreadable is not a folder, and its size is not guessed.
        _ => EntryKind::Other,
    }
}

/// The `DeletionDate=` of a record (`2026-07-21T18:04:09`, local time) as
/// seconds since the epoch, taking the window's current offset as the zone.
pub fn deleted_at(raw: &str, utc_offset: i64) -> Option<i64> {
    let (date, time) = raw.split_once('T')?;
    let mut parts = date.split('-').map(str::parse::<i64>);
    let (year, month, day) = (
        parts.next()?.ok()?,
        parts.next()?.ok()?,
        parts.next()?.ok()?,
    );
    let mut clock = time.split(':').map(|part| part.parse::<i64>());
    let hour = clock.next()?.ok()?;
    let minute = clock.next().and_then(Result::ok).unwrap_or(0);
    let second = clock.next().and_then(Result::ok).unwrap_or(0);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(
        days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second
            - utc_offset,
    )
}

/// Days since 1970-01-01 of a civil date (Howard Hinnant's algorithm).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted = (month + 9) % 12;
    let day_of_year = (153 * shifted + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}
