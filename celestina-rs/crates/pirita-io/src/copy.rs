//! Copies a prefix or a runner folder: by reflink when the filesystem shares
//! extents, else a real copy with progress and cancel. Both fill
//! `<dst>.partial` and rename it at the end; a failure removes it. Links are
//! recreated as they are, never followed.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use celestina_core::CancellationToken;
use rustix::io::Errno;

/// The chunk of a real copy between two cancel checks.
const CHUNK: usize = 1 << 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CopyReport {
    pub files: u64,
    pub bytes: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum CopyError {
    /// The two folders do not share extents (another filesystem, or one
    /// without reflinks): the caller offers a real copy.
    #[error("{path} cannot be copied by reflink")]
    NotReflinkable { path: PathBuf },
    #[error("{path} already exists")]
    Exists { path: PathBuf },
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("cancelled")]
    Cancelled,
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> CopyError + '_ {
    move |source| CopyError::Io {
        path: path.to_owned(),
        source,
    }
}

enum Mode<'a> {
    Reflink,
    Real {
        progress: &'a mut dyn FnMut(u64),
        cancel: &'a CancellationToken,
    },
}

/// Copies `src` to `dst` by reflink. `exclude` names top-level entries to
/// skip; a trailing `*` matches a prefix (`bottle.yml*`).
pub fn reflink_tree(src: &Path, dst: &Path, exclude: &[&str]) -> Result<CopyReport, CopyError> {
    copy_tree(src, dst, exclude, Mode::Reflink)
}

/// Copies `src` to `dst` byte by byte. `progress` receives the bytes copied
/// so far.
pub fn real_tree(
    src: &Path,
    dst: &Path,
    exclude: &[&str],
    progress: &mut dyn FnMut(u64),
    cancel: &CancellationToken,
) -> Result<CopyReport, CopyError> {
    copy_tree(src, dst, exclude, Mode::Real { progress, cancel })
}

/// Copies `src` to `dst` by reflink; a folder that cannot share extents is
/// copied for real.
///
/// # Errors
///
/// [`CopyError`].
pub fn clone_tree(src: &Path, dst: &Path, cancel: &CancellationToken) -> Result<(), CopyError> {
    match reflink_tree(src, dst, &[]) {
        Err(CopyError::NotReflinkable { .. }) => {
            real_tree(src, dst, &[], &mut |_| {}, cancel).map(|_| ())
        }
        other => other.map(|_| ()),
    }
}

fn copy_tree(
    src: &Path,
    dst: &Path,
    exclude: &[&str],
    mut mode: Mode<'_>,
) -> Result<CopyReport, CopyError> {
    if fs::symlink_metadata(dst).is_ok() {
        return Err(CopyError::Exists {
            path: dst.to_owned(),
        });
    }
    let partial = partial_of(dst);
    if fs::symlink_metadata(&partial).is_ok() {
        // A copy that died before cleaning up: the name is Pirita's own.
        fs::remove_dir_all(&partial).map_err(io_error(&partial))?;
    }
    let result = fill(src, &partial, exclude, &mut mode).and_then(|report| {
        fs::rename(&partial, dst)
            .map(|()| report)
            .map_err(io_error(dst))
    });
    if result.is_err() {
        let _ = fs::remove_dir_all(&partial);
    }
    result
}

fn partial_of(dst: &Path) -> PathBuf {
    let mut name = dst.as_os_str().to_owned();
    name.push(".partial");
    PathBuf::from(name)
}

fn excluded(name: &str, exclude: &[&str]) -> bool {
    exclude
        .iter()
        .any(|pattern| match pattern.strip_suffix('*') {
            Some(stem) => name.starts_with(stem),
            None => name == *pattern,
        })
}

fn fill(
    src: &Path,
    partial: &Path,
    exclude: &[&str],
    mode: &mut Mode<'_>,
) -> Result<CopyReport, CopyError> {
    let top = fs::symlink_metadata(src).map_err(io_error(src))?;
    if !top.is_dir() {
        return Err(CopyError::Io {
            path: src.to_owned(),
            source: io::ErrorKind::NotADirectory.into(),
        });
    }
    fs::create_dir(partial).map_err(io_error(partial))?;
    let mut report = CopyReport::default();
    let mut pending = vec![(src.to_owned(), partial.to_owned(), true)];
    while let Some((from_dir, to_dir, is_top)) = pending.pop() {
        for entry in fs::read_dir(&from_dir).map_err(io_error(&from_dir))? {
            let entry = entry.map_err(io_error(&from_dir))?;
            let name = entry.file_name();
            if is_top && excluded(&name.to_string_lossy(), exclude) {
                continue;
            }
            let from = entry.path();
            let to = to_dir.join(&name);
            let data = fs::symlink_metadata(&from).map_err(io_error(&from))?;
            let kind = data.file_type();
            if kind.is_symlink() {
                let target = fs::read_link(&from).map_err(io_error(&from))?;
                std::os::unix::fs::symlink(&target, &to).map_err(io_error(&to))?;
            } else if kind.is_dir() {
                fs::create_dir(&to).map_err(io_error(&to))?;
                // Owner rwx kept, so the copy can fill the folder and, on a
                // failure, remove it.
                let dir_mode = data.permissions().mode() | 0o700;
                fs::set_permissions(&to, fs::Permissions::from_mode(dir_mode))
                    .map_err(io_error(&to))?;
                pending.push((from, to, false));
            } else if kind.is_file() {
                copy_file(&from, &to, data.permissions().mode(), mode, &mut report)?;
            }
            // Sockets, FIFOs and devices have no place in a prefix: skipped.
        }
    }
    Ok(report)
}

fn copy_file(
    from: &Path,
    to: &Path,
    file_mode: u32,
    mode: &mut Mode<'_>,
    report: &mut CopyReport,
) -> Result<(), CopyError> {
    let mut source = File::open(from).map_err(io_error(from))?;
    let mut target = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(file_mode & 0o7777)
        .open(to)
        .map_err(io_error(to))?;
    match mode {
        Mode::Reflink => match rustix::fs::ioctl_ficlone(&target, &source) {
            Ok(()) => {
                report.bytes += source.metadata().map_err(io_error(from))?.len();
            }
            Err(Errno::XDEV | Errno::OPNOTSUPP | Errno::INVAL) => {
                return Err(CopyError::NotReflinkable {
                    path: from.to_owned(),
                })
            }
            Err(errno) => return Err(io_error(to)(errno.into())),
        },
        Mode::Real { progress, cancel } => {
            let mut buffer = vec![0u8; CHUNK];
            loop {
                if cancel.is_cancelled() {
                    return Err(CopyError::Cancelled);
                }
                let read = source.read(&mut buffer).map_err(io_error(from))?;
                if read == 0 {
                    break;
                }
                target.write_all(&buffer[..read]).map_err(io_error(to))?;
                report.bytes += read as u64;
                progress(report.bytes);
            }
        }
    }
    // A save's date says which copy is newer, so it travels with the bytes.
    let modified = source.metadata().and_then(|data| data.modified());
    target
        .set_modified(modified.map_err(io_error(from))?)
        .map_err(io_error(to))?;
    report.files += 1;
    Ok(())
}

/// The bytes of every regular file under `src`, links not followed.
pub fn tree_size(src: &Path) -> io::Result<u64> {
    let mut total = 0;
    let mut pending = vec![src.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file() {
                total += entry.metadata()?.len();
            }
        }
    }
    Ok(total)
}

/// Bytes an unprivileged writer may still use on `dir`'s filesystem.
pub fn free_space(dir: &Path) -> io::Result<u64> {
    let stats = rustix::fs::statvfs(dir)?;
    Ok(stats.f_bavail.saturating_mul(stats.f_frsize))
}
