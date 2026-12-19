//! Where a window or a side-panel row looks: home, a folder, the recent
//! files, the Trash or a search.

use std::path::PathBuf;

/// Where the window is looking.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Location {
    #[default]
    Home,
    Folder(PathBuf),
    Recent,
    Trash,
    Search {
        query: String,
    },
}
