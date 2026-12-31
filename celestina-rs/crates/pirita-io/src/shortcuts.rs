//! The `.lnk` shortcuts an installer leaves in a prefix's Start Menu: a
//! bounded walk, and the executables the new ones point at.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
};

use celestina_fileart::lnk::{read_lnk, windows_to_host};

/// The deepest folder and the most entries the Start Menu walk visits.
const MAX_DEPTH: usize = 6;
const MAX_VISITED: usize = 2048;

/// The Start Menu folders a prefix has: the shared one and each user's.
pub fn start_menus(prefix: &Path) -> Vec<PathBuf> {
    let c = prefix.join("drive_c");
    let mut menus = vec![c.join("ProgramData/Microsoft/Windows/Start Menu")];
    if let Ok(users) = fs::read_dir(c.join("users")) {
        let mut folders: Vec<PathBuf> = users
            .flatten()
            .map(|user| {
                user.path()
                    .join("AppData/Roaming/Microsoft/Windows/Start Menu")
            })
            .collect();
        folders.sort();
        menus.extend(folders);
    }
    menus
}

/// Every `.lnk` under the prefix's Start Menus, bounded in depth and count.
pub fn list_lnks(prefix: &Path) -> BTreeSet<PathBuf> {
    let mut found = BTreeSet::new();
    let mut visited = 0;
    let mut pending: Vec<(PathBuf, usize)> = start_menus(prefix)
        .into_iter()
        .map(|menu| (menu, 0))
        .collect();
    while let Some((dir, depth)) = pending.pop() {
        let Ok(read) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in read.flatten() {
            visited += 1;
            if visited > MAX_VISITED {
                return found;
            }
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() && depth < MAX_DEPTH {
                pending.push((path, depth + 1));
            } else if kind.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
            {
                found.insert(path);
            }
        }
    }
    found
}

/// A shortcut an installer left, with the executable it points at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    pub lnk: PathBuf,
    pub name: String,
    pub windows: String,
    pub exe: PathBuf,
}

fn looks_like_uninstaller(name: &str) -> bool {
    let name = name.to_lowercase();
    ["uninstall", "desinstal", "unins0"]
        .iter()
        .any(|word| name.contains(word))
}

/// The shortcuts of `prefix` that were not in `before`, whose target is an
/// existing `.exe` and that do not look like an uninstaller.
pub fn new_candidates(prefix: &Path, before: &BTreeSet<PathBuf>) -> Vec<Candidate> {
    list_lnks(prefix)
        .into_iter()
        .filter(|lnk| !before.contains(lnk))
        .filter_map(|lnk| {
            let name = lnk.file_stem()?.to_string_lossy().into_owned();
            if looks_like_uninstaller(&name) {
                return None;
            }
            let windows = read_lnk(&lnk)?;
            let exe = windows_to_host(prefix, &windows)?;
            exe.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                .then_some(Candidate {
                    lnk,
                    name,
                    windows,
                    exe,
                })
        })
        .collect()
}
