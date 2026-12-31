//! Native Linux programs on the host: what kind of file the person picked,
//! its execute permission, and the loose folder (no prefix) that holds it.

use std::fs::{self, File};
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use pirita_core::{Bottle, BottleFile, BottleSlug, Home, Program};

use crate::library::{unique_dir, Entry, StateError};
use crate::manage::MANIFEST;
use crate::paths::Dirs;

/// The program's private home inside its folder, its `HOME` when isolated.
pub const NATIVE_HOME: &str = "home";
/// Bytes read from a file to tell what it is.
const HEAD_BYTES: u64 = 4;
/// Extensions Wine opens, whatever the file starts with.
const WINDOWS: &[&str] = &["exe", "msi", "bat", "cmd", "com", "lnk"];

/// What a picked file is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Elf,
    /// A script that names its interpreter with `#!`.
    Shebang,
    /// A `.sh` without `#!`, run with `bash`.
    Script,
    Windows,
    Unknown,
}

impl FileKind {
    pub fn is_native(self) -> bool {
        matches!(self, Self::Elf | Self::Shebang | Self::Script)
    }
}

/// The first bytes of `path`, for the launch planner.
///
/// # Errors
///
/// A file that cannot be read, or that is not a regular file (a pipe would
/// block).
pub fn read_head(path: &Path) -> std::io::Result<Vec<u8>> {
    if !fs::metadata(path)?.is_file() {
        return Err(std::io::Error::from(std::io::ErrorKind::InvalidInput));
    }
    let mut head = Vec::new();
    File::open(path)?.take(HEAD_BYTES).read_to_end(&mut head)?;
    Ok(head)
}

/// What `path` is, by its extension and then its first bytes.
///
/// # Errors
///
/// A path that is missing or not a regular file, whatever its name; else as
/// [`read_head`], which a Windows extension is spared.
pub fn file_kind(path: &Path) -> std::io::Result<FileKind> {
    if !fs::metadata(path)?.is_file() {
        return Err(std::io::Error::from(std::io::ErrorKind::InvalidInput));
    }
    let extension = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if WINDOWS.contains(&extension.as_str()) {
        return Ok(FileKind::Windows);
    }
    let head = read_head(path)?;
    Ok(if head.starts_with(b"\x7fELF") {
        FileKind::Elf
    } else if head.starts_with(b"#!") {
        FileKind::Shebang
    } else if extension == "sh" {
        FileKind::Script
    } else {
        FileKind::Unknown
    })
}

/// Whether this process may execute `path`.
pub fn is_executable(path: &Path) -> bool {
    rustix::fs::access(path, rustix::fs::Access::EXEC_OK).is_ok()
}

/// Gives the file's owner the execute permission, and touches nothing else.
///
/// # Errors
///
/// A file that is missing or is not the person's to change.
pub fn make_executable(path: &Path) -> std::io::Result<()> {
    let mode = fs::metadata(path)?.permissions().mode();
    fs::set_permissions(path, fs::Permissions::from_mode(mode | 0o100))
}

/// Makes a native program's folder under `loose/`: its private home and the
/// manifest, no prefix. A failure removes the folder.
///
/// # Errors
///
/// [`StateError`] for a folder or a manifest that cannot be written.
pub fn create_native(dirs: &Dirs, program: &Program) -> Result<Entry, StateError> {
    let io = |path: &Path| {
        let path = path.to_owned();
        move |source| StateError::Io { path, source }
    };
    let slug = BottleSlug::from_name(&program.name);
    fs::create_dir_all(&dirs.loose).map_err(io(&dirs.loose))?;
    let dir = unique_dir(&dirs.loose, slug.as_str());
    fs::create_dir(&dir).map_err(io(&dir))?;
    let mut bottle = Bottle::new(&program.name);
    bottle.base.isolate = false;
    let mut file = BottleFile::new(bottle);
    file.loose = true;
    let mut moved = program.clone();
    moved.home = Home::Loose;
    moved.native = true;
    file.programs = vec![moved];
    let home = dir.join(NATIVE_HOME);
    let made = fs::create_dir(&home)
        .map_err(io(&home))
        .and_then(|()| Ok(pirita_core::save(&dir.join(MANIFEST), &file)?));
    match made {
        Ok(()) => Ok(Entry { dir, file }),
        Err(error) => {
            let _ = fs::remove_dir_all(&dir);
            Err(error)
        }
    }
}

/// Writes `dir/xdg-open`, which drops the launch token and calls the host's
/// own. `None` when `path` has no `xdg-open`. A program opened from a game
/// inherits its wrapper's folder in `PATH`, so no folder of that name counts:
/// a wrapper never calls a wrapper.
pub fn write_opener(dir: &Path, path: &std::ffi::OsStr) -> io::Result<Option<PathBuf>> {
    let others = std::env::split_paths(path).filter(|entry| entry.file_name() != dir.file_name());
    let Ok(others) = std::env::join_paths(others) else {
        return Ok(None);
    };
    let Some(real) = crate::tools::which(&others, "xdg-open") else {
        return Ok(None);
    };
    // A single-quoted shell word; a quote inside closes and reopens it.
    let real = real.to_string_lossy().replace('\'', "'\\''");
    let script = format!("#!/bin/sh\nunset PIRITA_RUN\nexec '{real}' \"$@\"\n");
    fs::create_dir_all(dir)?;
    let file = dir.join("xdg-open");
    fs::write(&file, script)?;
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755))?;
    Ok(Some(dir.to_owned()))
}
