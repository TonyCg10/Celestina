//! "Traer de Bottles": lists Bottles' bottles, tells whether Wine runs in a
//! prefix, and copies the newer files of a bottle's users into an environment.
//! It never deletes, never follows a link and backs up what it may replace.
//! Every function blocks; call it from a worker.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use celestina_core::CancellationToken;
use pirita_core::import::{read_bottle, MAX_YAML_BYTES};
use pirita_core::ProgramId;

use super::copy::{clone_tree, CopyError};

/// The user folders of a prefix that hold saves and settings.
pub const USERS: [&str; 2] = ["steamuser", "Public"];
/// Bottles listed from one Bottles folder.
const MAX_BOTTLES: usize = 64;
/// Bytes read of one process's `environ`.
const MAX_ENVIRON: u64 = 64 * 1024;
const CHUNK: usize = 1 << 16;

#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    #[error("{path} is not a folder to read saves from")]
    NoUsers { path: PathBuf },
    #[error(transparent)]
    Copy(#[from] CopyError),
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("cancelled")]
    Cancelled,
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> SyncError + '_ {
    move |source| SyncError::Io {
        path: path.to_owned(),
        source,
    }
}

/// A bottle of Bottles that data can be brought from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub name: String,
    /// The bottle's folder, which is its prefix.
    pub dir: PathBuf,
    pub programs: Vec<ProgramId>,
}

/// The readable bottles of the Bottles folder `root`, by folder name.
pub fn list(root: &Path) -> Vec<Source> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(root.join("bottles"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("bottle.yml").is_file())
        .collect();
    dirs.sort();
    dirs.truncate(MAX_BOTTLES);
    dirs.into_iter()
        .filter_map(|dir| {
            let text = read_bounded(&dir.join("bottle.yml"), MAX_YAML_BYTES as u64 + 1)?;
            let imported = read_bottle(&String::from_utf8(text).ok()?, &dir).ok()?;
            Some(Source {
                name: imported.bottle.name,
                programs: imported.programs.into_iter().map(|p| p.id).collect(),
                dir,
            })
        })
        .collect()
}

fn read_bounded(path: &Path, cap: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(cap)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}

/// Whether a process under `proc_root` (`/proc`) has `prefix` as its
/// `WINEPREFIX`. A `/proc` that cannot be listed counts as running.
pub fn wine_running(proc_root: &Path, prefix: &Path) -> bool {
    let prefix = real(prefix);
    any_process(proc_root, b"WINEPREFIX=", |value| real(value) == prefix)
}

/// Whether a process runs the Wine of the runner in `dir` (its `WINE`).
pub fn runner_running(proc_root: &Path, dir: &Path) -> bool {
    let dir = real(dir);
    any_process(proc_root, b"WINE=", |value| real(value).starts_with(&dir))
}

fn real(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_owned())
}

fn any_process(proc_root: &Path, name: &[u8], is_it: impl Fn(&Path) -> bool) -> bool {
    let Ok(entries) = fs::read_dir(proc_root) else {
        return true;
    };
    entries.flatten().any(|entry| {
        let Some(environ) = read_bounded(&entry.path().join("environ"), MAX_ENVIRON) else {
            return false;
        };
        environ
            .split(|byte| *byte == 0)
            .filter_map(|var| var.strip_prefix(name))
            .any(|value| is_it(Path::new(std::ffi::OsStr::from_bytes(value))))
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncReport {
    /// Files and links written.
    pub copied: usize,
    /// Files that differ and are newer here, so they stay.
    pub kept_newer: usize,
}

/// Copies into `dst_users` (a prefix's `drive_c/users`) every file of
/// `src_users` that is missing there, or newer and different. `dst_users` is
/// copied whole to `backup_dir` first. A link is copied as a link where
/// nothing is, and no link on either side is ever followed.
///
/// # Errors
///
/// [`SyncError`]; what was already written stays, and the backup has what was.
pub fn apply(
    src_users: &Path,
    dst_users: &Path,
    backup_dir: &Path,
    cancel: &CancellationToken,
) -> Result<SyncReport, SyncError> {
    let real_dir = |path: &Path| fs::symlink_metadata(path).is_ok_and(|data| data.is_dir());
    // A `drive_c` or `users` that is a link would carry the writes elsewhere.
    let sound = |users: &Path| real_dir(users) && users.parent().is_some_and(&real_dir);
    if !sound(src_users) {
        return Err(SyncError::NoUsers {
            path: src_users.to_owned(),
        });
    }
    if fs::symlink_metadata(dst_users).is_err() {
        fs::create_dir_all(dst_users).map_err(io_error(dst_users))?;
    }
    if !sound(dst_users) {
        return Err(SyncError::NoUsers {
            path: dst_users.to_owned(),
        });
    }
    if let Some(parent) = backup_dir.parent() {
        fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    clone_tree(dst_users, backup_dir, cancel)?;
    let mut report = SyncReport::default();
    let mut pending: Vec<(PathBuf, PathBuf)> = USERS
        .iter()
        .map(|user| (src_users.join(user), dst_users.join(user)))
        .filter(|(from, _)| real_dir(from))
        .collect();
    while let Some((from_dir, to_dir)) = pending.pop() {
        match fs::symlink_metadata(&to_dir) {
            Ok(data) if data.is_dir() => {}
            // A link or a file where the folder should be: left as it is.
            Ok(_) => continue,
            Err(_) => fs::create_dir(&to_dir).map_err(io_error(&to_dir))?,
        }
        for entry in fs::read_dir(&from_dir).map_err(io_error(&from_dir))? {
            if cancel.is_cancelled() {
                return Err(SyncError::Cancelled);
            }
            let entry = entry.map_err(io_error(&from_dir))?;
            let from = entry.path();
            let to = to_dir.join(entry.file_name());
            let source = fs::symlink_metadata(&from).map_err(io_error(&from))?;
            let here = fs::symlink_metadata(&to).ok();
            if source.file_type().is_symlink() {
                if here.is_none() {
                    let target = fs::read_link(&from).map_err(io_error(&from))?;
                    std::os::unix::fs::symlink(target, &to).map_err(io_error(&to))?;
                    report.copied += 1;
                }
            } else if source.is_dir() {
                pending.push((from, to));
            } else if source.is_file() {
                if let Some(here) = here {
                    if !here.is_file() || same_bytes(&from, &to)? {
                        continue;
                    }
                    let theirs = source.modified().map_err(io_error(&from))?;
                    if theirs <= here.modified().map_err(io_error(&to))? {
                        report.kept_newer += 1;
                        continue;
                    }
                }
                replace(&from, &to, &source)?;
                report.copied += 1;
            }
        }
    }
    Ok(report)
}

fn same_bytes(a: &Path, b: &Path) -> Result<bool, SyncError> {
    let len = |path: &Path| fs::metadata(path).map(|m| m.len()).map_err(io_error(path));
    if len(a)? != len(b)? {
        return Ok(false);
    }
    let mut one = File::open(a).map_err(io_error(a))?;
    let mut two = File::open(b).map_err(io_error(b))?;
    let (mut left, mut right) = (vec![0; CHUNK], vec![0; CHUNK]);
    loop {
        let read = one.read(&mut left).map_err(io_error(a))?;
        if read == 0 {
            return Ok(true);
        }
        two.read_exact(&mut right[..read]).map_err(io_error(b))?;
        if left[..read] != right[..read] {
            return Ok(false);
        }
    }
}

/// Writes `from` beside `to` with its time, then renames it over `to`, so a
/// failure leaves the file that was there.
fn replace(from: &Path, to: &Path, data: &fs::Metadata) -> Result<(), SyncError> {
    let mut name = to.as_os_str().to_owned();
    name.push(".pirita-new");
    let temporary = PathBuf::from(name);
    let _ = fs::remove_file(&temporary);
    let written = (|| {
        let mut source = File::open(from)?;
        let mut target = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode((data.permissions().mode() & 0o777) | 0o200)
            .open(&temporary)?;
        io::copy(&mut source, &mut target)?;
        target.flush()?;
        target.set_modified(data.modified()?)?;
        target.sync_all()?;
        fs::rename(&temporary, to)
    })();
    written.map_err(|source| {
        let _ = fs::remove_file(&temporary);
        io_error(to)(source)
    })
}
