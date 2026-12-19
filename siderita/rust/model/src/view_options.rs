//! Per-folder view options: each folder remembers the view mode and sort a
//! person left it in (`folder_views.rs`); a folder never arranged follows the
//! last arrangement chosen anywhere (the global default in `settings.rs`).
//! The hidden toggle is global.

use std::path::Path;

use crate::{
    entry::{Sort, SortField, ViewMode},
    folder_views::{self, FolderView},
    pathkey, settings,
    sorting::sort_field_from_index,
};

/// How a folder is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Arrangement {
    pub mode: ViewMode,
    pub sort: Sort,
}

impl Arrangement {
    /// The arrangement a stored record or the settings name.
    pub fn from_stored(mode: &str, sort_field: i32, ascending: bool) -> Arrangement {
        let field = match sort_field_from_index(sort_field) {
            Some(siderita_core::SortField::Size) => SortField::Size,
            Some(siderita_core::SortField::Modified) => SortField::Date,
            Some(siderita_core::SortField::Kind) => SortField::Type,
            _ => SortField::Name,
        };
        Arrangement {
            mode: match mode {
                "grid" => ViewMode::Grid,
                "details" => ViewMode::Details,
                _ => ViewMode::List,
            },
            sort: Sort { field, ascending },
        }
    }

    fn mode_name(self) -> &'static str {
        match self.mode {
            ViewMode::Grid => "grid",
            ViewMode::List => "list",
            ViewMode::Details => "details",
        }
    }

    /// The index the settings file and the records speak (`sorting.rs`).
    fn field_index(self) -> i32 {
        match self.sort.field {
            SortField::Name => 0,
            SortField::Size => 1,
            SortField::Date => 2,
            SortField::Type => 3,
        }
    }
}

/// The records and the default; `persist` writes them to Siderita's config
/// (never in tests).
#[derive(Debug, Default)]
pub struct FolderViews {
    records: Vec<FolderView>,
    defaults: Arrangement,
    persist: bool,
}

impl FolderViews {
    /// Records kept in memory only, starting from `defaults`.
    pub fn in_memory(defaults: Arrangement) -> FolderViews {
        FolderViews {
            records: Vec::new(),
            defaults,
            persist: false,
        }
    }

    /// The records and default saved in Siderita's config.
    pub fn load(stored: &settings::Settings) -> FolderViews {
        FolderViews {
            records: folder_views::load(),
            defaults: Arrangement::from_stored(
                &stored.view_mode,
                stored.sort_field,
                stored.sort_ascending,
            ),
            persist: true,
        }
    }

    /// How `folder` is shown.
    pub fn for_folder(&self, folder: &Path) -> Arrangement {
        folder_views::find(&self.records, &pathkey::encode(folder))
            .map(|record| {
                Arrangement::from_stored(
                    &record.view_mode,
                    record.sort_field,
                    record.sort_ascending,
                )
            })
            .unwrap_or(self.defaults)
    }

    /// A person arranged `folder`: it keeps that, and it becomes the default
    /// for folders never arranged.
    pub fn remember(&mut self, folder: &Path, arrangement: Arrangement) {
        folder_views::remember(
            &mut self.records,
            FolderView {
                path: pathkey::encode(folder),
                view_mode: arrangement.mode_name().to_owned(),
                sort_field: arrangement.field_index(),
                sort_ascending: arrangement.sort.ascending,
            },
        );
        self.defaults = arrangement;
        if self.persist {
            let _ = folder_views::save(&self.records);
            // Read fresh and change only these fields: another window's
            // settings are not clobbered.
            let mut stored = settings::load();
            stored.view_mode = arrangement.mode_name().to_owned();
            stored.sort_field = arrangement.field_index();
            stored.sort_ascending = arrangement.sort.ascending;
            let _ = settings::save(&stored);
        }
    }
}
