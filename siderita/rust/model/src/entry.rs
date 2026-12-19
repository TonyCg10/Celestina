//! What one listed entry is (kind, size, dates, the search section it falls
//! under), how a folder's entries are drawn and ordered, and the size and
//! date formats the window and the dialogs show.

use std::{os::unix::ffi::OsStrExt, path::PathBuf};

use crate::copy;

/// How the folder's entries are drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewMode {
    Grid,
    #[default]
    List,
    Details,
}

/// What the entries are ordered by (the header's cells in order).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortField {
    #[default]
    Name,
    Size,
    Date,
    Type,
}

impl SortField {
    pub const ALL: [SortField; 4] = [
        SortField::Name,
        SortField::Size,
        SortField::Date,
        SortField::Type,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SortField::Name => copy::COLUMN_NAME,
            SortField::Size => copy::COLUMN_SIZE,
            SortField::Date => copy::COLUMN_DATE,
            SortField::Type => copy::COLUMN_TYPE,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    pub field: SortField,
    pub ascending: bool,
}

impl Default for Sort {
    fn default() -> Sort {
        Sort {
            field: SortField::Name,
            ascending: true,
        }
    }
}

impl Sort {
    /// A click on a header cell: the same field flips the direction, another
    /// one orders ascending.
    pub fn click(&mut self, field: SortField) {
        if self.field == field {
            self.ascending = !self.ascending;
        } else {
            *self = Sort {
                field,
                ascending: true,
            };
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Folder,
    File,
    Symlink,
    Other,
}

/// One row of what the window lists. Identity is the byte path, never the
/// name shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    pub kind: EntryKind,
    pub size: u64,
    /// Seconds since the epoch.
    pub modified: Option<i64>,
    /// When it went to the trash, in the trash.
    pub deleted: Option<i64>,
    pub favorite: bool,
    /// The folder a search result lives in.
    pub subtitle: Option<String>,
    /// The section a search result is listed under.
    pub section: Option<Group>,
}

/// The two sections of a search's results.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// Directly in the folder searched.
    Here,
    /// Deeper down.
    Deeper,
}

impl Group {
    pub fn title(self) -> &'static str {
        match self {
            Group::Here => copy::SEARCH_HERE,
            Group::Deeper => copy::SEARCH_DEEPER,
        }
    }
}

impl Entry {
    pub fn new(path: impl Into<PathBuf>, kind: EntryKind) -> Entry {
        Entry {
            path: path.into(),
            kind,
            size: 0,
            modified: None,
            deleted: None,
            favorite: false,
            subtitle: None,
            section: None,
        }
    }

    /// The name shown (lossy: only on screen).
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or(self.path.as_os_str())
            .to_string_lossy()
            .into_owned()
    }

    pub fn hidden(&self) -> bool {
        self.path
            .file_name()
            .is_some_and(|name| name.as_bytes().first() == Some(&b'.'))
    }

    pub fn is_folder(&self) -> bool {
        self.kind == EntryKind::Folder
    }

    /// The kind's name (folder, file, symbolic link, other).
    pub fn kind_label(&self) -> &'static str {
        match self.kind {
            EntryKind::Folder => copy::KIND_FOLDER,
            EntryKind::File => copy::KIND_FILE,
            EntryKind::Symlink => copy::KIND_SYMLINK,
            EntryKind::Other => copy::KIND_OTHER,
        }
    }

    /// The details table's short kind.
    pub fn type_label(&self) -> &'static str {
        match self.kind {
            EntryKind::Symlink => copy::TYPE_LINK,
            _ => self.kind_label(),
        }
    }

    /// The list row's second line.
    pub fn subtitle_line(&self) -> String {
        if let Some(parent) = &self.subtitle {
            return parent.clone();
        }
        match self.kind {
            EntryKind::Folder => copy::KIND_FOLDER.to_owned(),
            _ => copy::kind_and_size(self.kind_label(), &crate::format::size(self.size)),
        }
    }
}

/// Year, month, day, hour and minute of `secs` at `offset` seconds from UTC.
fn civil(secs: i64, offset: i64) -> (i64, usize, i64, i64, i64) {
    let local = secs + offset;
    let (days, rest) = (local.div_euclid(86_400), local.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month as usize, day, rest / 3600, rest % 3600 / 60)
}

/// `2026-07-28 19:51`, the details column.
pub fn format_date(secs: i64, offset: i64) -> String {
    let (y, m, d, h, min) = civil(secs, offset);
    format!("{y:04}-{m:02}-{d:02} {h:02}:{min:02}")
}

/// The compact date of the info panel.
pub fn format_date_compact(secs: i64, offset: i64) -> String {
    let (y, m, d, h, min) = civil(secs, offset);
    copy::date_compact(d, m, y, h, min)
}
