//! The item menu: which verbs an item offers (an entry that would refuse is
//! not shown) and its rows.

use std::path::Path;

use celestina_app::{MenuItem, MenuItemKind};
use fluorita_core::{EditCapabilities, MediaKind, MetadataCapabilities};

use crate::copy;

/// One row of the item menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    Edit,
    Trim,
    FileData,
    Properties,
    Trash,
}

/// The rows `path` of `kind` offers, in menu order. A file the library saw
/// gone offers nothing that has to read it.
pub fn entries(kind: MediaKind, path: &Path, available: bool) -> Vec<Entry> {
    let mut out = Vec::new();
    if available {
        match kind {
            MediaKind::Image if EditCapabilities::of(kind, path).is_editable() => {
                out.push(Entry::Edit);
            }
            MediaKind::Video => out.push(Entry::Trim),
            _ => {}
        }
        if MetadataCapabilities::of(kind, path).format().is_some() {
            out.push(Entry::FileData);
        }
    }
    out.push(Entry::Properties);
    out.push(Entry::Trash);
    out
}

/// The menu's rows for `entries`.
pub fn items(entries: &[Entry]) -> Vec<MenuItem> {
    entries
        .iter()
        .map(|entry| MenuItem {
            label: match entry {
                Entry::Edit => copy::EDIT,
                Entry::Trim => copy::TRIM,
                Entry::FileData => copy::FILE_DATA,
                Entry::Properties => copy::PROPERTIES,
                Entry::Trash => copy::MOVE_TO_TRASH,
            }
            .to_owned(),
            kind: if *entry == Entry::Trash {
                MenuItemKind::Destructive
            } else {
                MenuItemKind::Action
            },
            enabled: true,
            ..MenuItem::default()
        })
        .collect()
}
