//! The first start: where Bottles keeps its data, which host tools are
//! missing, and whether to open the import page.

use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
};

use pirita_io::library::Library;
use pirita_io::tools;

/// Bottles' data folder under the home: Flatpak first, then native.
pub const BOTTLES_ROOTS: [&str; 2] = [
    ".var/app/com.usebottles.bottles/data/bottles",
    ".local/share/bottles",
];

/// The first of [`BOTTLES_ROOTS`] under `home` that has a `bottles` folder.
pub fn find_bottles(home: &Path) -> Option<PathBuf> {
    BOTTLES_ROOTS
        .iter()
        .map(|rel| home.join(rel))
        .find(|root| root.join("bottles").is_dir())
}

/// What the first read of the host found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Probe {
    pub bottles_root: Option<PathBuf>,
    /// The tools a download or a dependency needs that are not installed.
    pub missing: Vec<&'static str>,
}

/// Looks for Bottles under `home` and the tools on `path`. Blocking: a worker runs it.
pub fn probe(home: &Path, path: &OsStr) -> Probe {
    Probe {
        bottles_root: find_bottles(home),
        missing: tools::check(path).missing(),
    }
}

/// Bottles were found and Pirita has no bottle of its own yet.
pub fn opens_import(probe: &Probe, library: &Library) -> bool {
    probe.bottles_root.is_some() && library.bottles().is_empty()
}
