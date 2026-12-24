//! Bottles' Flatpak override file and the folders it gives a migrated bottle.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use pirita_core::{check_folder, migrated_folders, BottleFile, FolderRefusal, Program};

/// Cap on the override file; a bigger one is ignored.
pub const MAX_OVERRIDE_BYTES: u64 = 64 * 1024;

/// Bottles' Flatpak override text under `home`; `None` when missing, over the
/// cap, unreadable or not UTF-8. Blocks: call from a worker.
pub fn read(home: &Path) -> Option<String> {
    let path = home.join(".local/share/flatpak/overrides/com.usebottles.bottles");
    let mut bytes = Vec::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_OVERRIDE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_OVERRIDE_BYTES {
        return None;
    }
    String::from_utf8(bytes).ok()
}

/// Folders holding each program's executables and its secondaries'.
pub fn exe_dirs(programs: &[Program]) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for program in programs {
        let exes = std::iter::once(&program.exe).chain(program.secondary.iter().map(|s| &s.exe));
        for dir in exes.filter_map(|exe| exe.parent()) {
            if !dirs.iter().any(|d| d == dir) {
                dirs.push(dir.to_path_buf());
            }
        }
    }
    dirs
}

/// Migrates a file loaded from `path` that predates isolation (`apply`),
/// saving it once; a failed save is logged and the migrated file still used.
pub fn migrate(
    path: &Path,
    file: &mut BottleFile,
    bottles_override: Option<&str>,
    home: &Path,
    pirita_data: &Path,
) {
    apply(file, bottles_override, Some(home), pirita_data);
    file.isolation_unset = false;
    if let Err(error) = pirita_core::save(path, file) {
        eprintln!("pirita: cannot save {}: {error}", path.display());
    }
}

/// Gives `file` isolation on, network on and its folders: Bottles' override
/// when it keeps any, else the programs' executable folders. Folders the
/// window would refuse (`check_folder`) are dropped; missing ones are kept.
/// With no known `home` nothing can be checked, so no folder is given.
pub fn apply(
    file: &mut BottleFile,
    bottles_override: Option<&str>,
    home: Option<&Path>,
    pirita_data: &Path,
) {
    let allowed = |mut folders: Vec<pirita_core::Folder>| {
        folders.retain(|folder| {
            let Some(home) = home else {
                return false;
            };
            match check_folder(&folder.path, home, pirita_data) {
                Ok(_) | Err(FolderRefusal::Missing) => true,
                Err(refusal) => {
                    eprintln!("pirita: not sharing {}: {refusal}", folder.path.display());
                    false
                }
            }
        });
        folders
    };
    let from_override = allowed(migrated_folders(bottles_override, &[]));
    file.bottle.folders_from_bottles = !from_override.is_empty();
    file.bottle.base.folders = if from_override.is_empty() {
        allowed(migrated_folders(None, &exe_dirs(&file.programs)))
    } else {
        from_override
    };
    file.bottle.base.isolate = true;
    file.bottle.base.network = true;
}
