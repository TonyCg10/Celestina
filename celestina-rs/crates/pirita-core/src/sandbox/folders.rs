//! Folder rules: which folders may be shared with a sandboxed program, and Bottles migration.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// A folder a program sees inside the sandbox.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Folder {
    pub path: PathBuf,
    pub writable: bool,
}

/// Why a folder cannot be shared.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum FolderRefusal {
    #[error("the folder path must be absolute")]
    NotAbsolute,
    #[error("the whole filesystem cannot be shared")]
    Root,
    #[error("the home folder cannot be shared")]
    Home,
    #[error("a parent of the home folder cannot be shared")]
    ParentOfHome,
    #[error("{0} holds secrets and cannot be shared")]
    Secret(&'static str),
    #[error("Pirita's own data folder cannot be shared")]
    PiritaData,
    /// A system folder the sandbox builds itself (`/run`, `/tmp`, `/proc`…):
    /// binding the host's over it would undo the isolation.
    #[error("the system folder {0} cannot be shared")]
    System(&'static str),
    /// A hidden home entry (`~/.bashrc`, `~/.local`…): settings, keys and
    /// startup files live there.
    #[error("a hidden entry of the home folder cannot be shared")]
    Hidden,
    /// A file, not a folder: a writable `~/.profile` would run code.
    #[error("only folders can be shared")]
    NotFolder,
    #[error("the folder does not exist")]
    Missing,
}

/// Home subfolders that hold keys or browser profiles, or whose writing runs
/// code at the next login. Hidden ones are refused anyway; listed, they are
/// named in the refusal and still guarded when they link elsewhere.
const SECRETS: [&str; 7] = [
    ".ssh",
    ".gnupg",
    ".password-store",
    ".mozilla",
    ".local/share/keyrings",
    ".local",
    ".config",
];
/// System folders: refused themselves, under them and above them.
const SYSTEM: [&str; 13] = [
    "/proc", "/sys", "/dev", "/run", "/tmp", "/etc", "/usr", "/boot", "/var", "/bin", "/lib",
    "/lib64", "/sbin",
];
/// Folders under [`SYSTEM`] that hold the person's own disks.
const MOUNTS: [&str; 2] = ["/run/media", "/run/mount"];

fn canon(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Returns the canonical path when `path` may be shared.
pub fn check_folder(
    path: &Path,
    home: &Path,
    pirita_data: &Path,
) -> Result<PathBuf, FolderRefusal> {
    if !path.is_absolute() {
        return Err(FolderRefusal::NotAbsolute);
    }
    let path = path.canonicalize().map_err(|_| FolderRefusal::Missing)?;
    let home = canon(home);
    let data = canon(pirita_data);
    if path == Path::new("/") {
        return Err(FolderRefusal::Root);
    }
    if path == home {
        return Err(FolderRefusal::Home);
    }
    if home.starts_with(&path) {
        return Err(FolderRefusal::ParentOfHome);
    }
    if path.starts_with(&data) || data.starts_with(&path) {
        return Err(FolderRefusal::PiritaData);
    }
    // Under the home is never a system folder, even with the home in
    // `/var/home` (ostree systems).
    let mounted = path.starts_with(&home)
        || MOUNTS
            .iter()
            .any(|mount| path.starts_with(mount) && path != Path::new(mount));
    for system in SYSTEM {
        let dir = Path::new(system);
        if !mounted && (path.starts_with(dir) || dir.starts_with(&path)) {
            return Err(FolderRefusal::System(system));
        }
    }
    for secret in SECRETS {
        // Canonical: a `~/.ssh` that links elsewhere still guards its target.
        let secret_dir = canon(&home.join(secret));
        if path.starts_with(&secret_dir) || secret_dir.starts_with(&path) {
            return Err(FolderRefusal::Secret(secret));
        }
    }
    let hidden = path
        .strip_prefix(&home)
        .ok()
        .and_then(|rest| rest.components().next())
        .is_some_and(|first| first.as_os_str().to_string_lossy().starts_with('.'));
    if hidden {
        return Err(FolderRefusal::Hidden);
    }
    if !path.is_dir() {
        return Err(FolderRefusal::NotFolder);
    }
    Ok(path)
}

/// Folders from Bottles' `filesystems=` line (`override_text`), else `exe_dirs` read-write.
pub fn migrated_folders(bottles_override: Option<&str>, exe_dirs: &[PathBuf]) -> Vec<Folder> {
    let from_override: Vec<Folder> = bottles_override
        .map(|text| {
            text.lines()
                .filter_map(|l| l.trim().strip_prefix("filesystems="))
                .flat_map(|v| v.split(';'))
                .filter_map(parse_entry)
                .collect()
        })
        .unwrap_or_default();
    let found = if from_override.is_empty() {
        exe_dirs
            .iter()
            .filter(|p| p.is_absolute())
            .map(|p| Folder {
                path: p.clone(),
                writable: true,
            })
            .collect()
    } else {
        from_override
    };
    let mut out: Vec<Folder> = Vec::new();
    for f in found {
        if !out.iter().any(|o| o.path == f.path) {
            out.push(f);
        }
    }
    out
}

fn parse_entry(entry: &str) -> Option<Folder> {
    let entry = entry.trim();
    if entry.is_empty()
        || entry.starts_with('!')
        || entry.starts_with("xdg-")
        || entry.starts_with('~')
        || entry.starts_with("home")
        || entry.starts_with("host")
        || entry.starts_with("/run/")
    {
        return None;
    }
    let (raw, writable) = if let Some(p) = entry.strip_suffix(":ro") {
        (p, false)
    } else if let Some(p) = entry
        .strip_suffix(":rw")
        .or_else(|| entry.strip_suffix(":create"))
    {
        (p, true)
    } else {
        (entry, true)
    };
    // A missing folder is kept: the sandbox skips it until it exists.
    let path = PathBuf::from(raw);
    path.is_absolute().then_some(Folder { path, writable })
}

/// `base` order, then `own`'s new folders; a path in both takes `own`'s mode.
pub fn merge_folders(base: &[Folder], own: &[Folder]) -> Vec<Folder> {
    let mut out: Vec<Folder> = base.to_vec();
    for f in own {
        match out.iter_mut().find(|o| o.path == f.path) {
            Some(existing) => existing.writable = f.writable,
            None => out.push(f.clone()),
        }
    }
    out
}
