//! Package files paru built: opened with the caller's rights and without
//! following any symlink, checked (regular, owned by the caller, named
//! `.pkg.tar.zst`, bounded), and copied into a root-only directory. libalpm
//! installs the copy, so changing the path afterwards changes nothing.

use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use malaquita_proto::MAX_PACKAGE_FILE_BYTES;
use rustix::fs::{AtFlags, FileType, Mode, OFlags, ResolveFlags, CWD};
use rustix::process::{Gid, Uid};

/// Where production stages copies: on disk (not a tmpfs), sticky, so only
/// root can rename or remove the root-owned directory made inside it.
pub const STAGING_BASE: &str = "/var/tmp";

/// The group the opening thread takes while it acts as the caller.
const NOGROUP: u32 = 65534;

const SUFFIX: &str = ".pkg.tar.zst";

#[derive(Debug)]
pub enum FileError {
    /// The opening thread could not take the caller's identity.
    Credentials(io::Error),
    /// Open failed; `ELOOP`/`EXDEV` here is a symlink somewhere in the path.
    Open {
        path: PathBuf,
        source: io::Error,
    },
    NotRegular(PathBuf),
    Owner {
        path: PathBuf,
        owner: u32,
        caller: u32,
    },
    BadName(PathBuf),
    TooLarge(PathBuf),
    Copy {
        path: PathBuf,
        source: io::Error,
    },
    Staging(io::Error),
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Credentials(source) => write!(f, "cannot act as the caller: {source}"),
            Self::Open { path, source } => write!(f, "cannot open {}: {source}", path.display()),
            Self::NotRegular(path) => write!(f, "{} is not a regular file", path.display()),
            Self::Owner {
                path,
                owner,
                caller,
            } => {
                write!(
                    f,
                    "{} belongs to uid {owner}, not the caller {caller}",
                    path.display()
                )
            }
            Self::BadName(path) => write!(f, "{} is not a {SUFFIX} file", path.display()),
            Self::TooLarge(path) => {
                write!(
                    f,
                    "{} is larger than {MAX_PACKAGE_FILE_BYTES} bytes",
                    path.display()
                )
            }
            Self::Copy { path, source } => write!(f, "cannot copy {}: {source}", path.display()),
            Self::Staging(source) => write!(f, "cannot make the staging directory: {source}"),
        }
    }
}

impl std::error::Error for FileError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Credentials(source) | Self::Staging(source) => Some(source),
            Self::Open { source, .. } | Self::Copy { source, .. } => Some(source),
            _ => None,
        }
    }
}

/// The checked copies, removed with their directory on drop.
#[derive(Debug)]
pub struct Staged {
    dir: OwnedFd,
    path: PathBuf,
    names: Vec<String>,
}

impl Staged {
    /// The copies' paths, in the order of the request.
    #[must_use]
    pub fn paths(&self) -> Vec<PathBuf> {
        self.names.iter().map(|name| self.path.join(name)).collect()
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        for name in &self.names {
            let _ = rustix::fs::unlinkat(&self.dir, name.as_str(), AtFlags::empty());
        }
        let _ = std::fs::remove_dir(&self.path);
    }
}

/// Opens, checks and copies every file, or none: the first failure removes
/// what was staged.
///
/// # Errors
/// [`FileError`] for the first file that fails a check.
pub fn stage(paths: &[PathBuf], caller: u32, base: &Path) -> Result<Staged, FileError> {
    stage_bounded(paths, caller, base, MAX_PACKAGE_FILE_BYTES)
}

fn stage_bounded(
    paths: &[PathBuf],
    caller: u32,
    base: &Path,
    copy_limit: u64,
) -> Result<Staged, FileError> {
    let opened = open_as_caller(paths, caller)?;
    let mut staged = make_staging_dir(base)?;
    for (index, (path, fd)) in opened.into_iter().enumerate() {
        let name = check(&path, &fd, caller)?;
        let copy_name = format!("{index}-{name}");
        // Recorded before the copy: a copy that fails midway leaves a file
        // that `Drop` must still unlink for the directory to go.
        staged.names.push(copy_name.clone());
        copy_into(&staged.dir, &copy_name, fd, &path, copy_limit)?;
    }
    Ok(staged)
}

/// Opens each path with the caller's uid when running as root, on a thread
/// whose identity is dropped for good (Linux credentials are per thread), so
/// the root thread never resolves a path the caller could not.
fn open_as_caller(paths: &[PathBuf], caller: u32) -> Result<Vec<(PathBuf, OwnedFd)>, FileError> {
    let paths = paths.to_vec();
    let as_root = rustix::process::geteuid().is_root();
    let worker = std::thread::Builder::new()
        .name("open-as-caller".into())
        .spawn(move || {
            if as_root {
                drop_to(caller).map_err(FileError::Credentials)?;
            }
            paths
                .into_iter()
                .map(|path| match open_no_symlinks(&path) {
                    Ok(fd) => Ok((path, fd)),
                    Err(source) => Err(FileError::Open { path, source }),
                })
                .collect::<Result<Vec<_>, FileError>>()
        });
    let worker = worker.map_err(FileError::Credentials)?;
    worker.join().unwrap_or_else(|_| {
        Err(FileError::Credentials(io::Error::other(
            "the opening thread failed",
        )))
    })
}

fn drop_to(caller: u32) -> io::Result<()> {
    let gid = Gid::from_raw(NOGROUP);
    rustix::thread::set_thread_groups(&[])?;
    rustix::thread::set_thread_res_gid(gid, gid, gid)?;
    let uid = Uid::from_raw(caller);
    rustix::thread::set_thread_res_uid(uid, uid, uid)?;
    Ok(())
}

fn open_no_symlinks(path: &Path) -> io::Result<OwnedFd> {
    // O_NONBLOCK: a FIFO in place of the file must not hang the helper.
    let flags =
        OFlags::RDONLY | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let resolve = ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS;
    Ok(rustix::fs::openat2(
        CWD,
        path,
        flags,
        Mode::empty(),
        resolve,
    )?)
}

/// The checks run on the open descriptor, so what was checked is what is
/// copied. Returns the file name.
fn check(path: &Path, fd: &OwnedFd, caller: u32) -> Result<String, FileError> {
    let name = path
        .file_name()
        .and_then(|name| std::str::from_utf8(name.as_bytes()).ok())
        .filter(|name| {
            name.ends_with(SUFFIX)
                && name.len() > SUFFIX.len()
                && name.len() <= 255
                && !name.starts_with('.')
                && !name.chars().any(char::is_control)
        })
        .ok_or_else(|| FileError::BadName(path.to_owned()))?
        .to_owned();
    let stat = rustix::fs::fstat(fd).map_err(|source| FileError::Open {
        path: path.to_owned(),
        source: source.into(),
    })?;
    if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
        return Err(FileError::NotRegular(path.to_owned()));
    }
    if stat.st_uid != caller {
        return Err(FileError::Owner {
            path: path.to_owned(),
            owner: stat.st_uid,
            caller,
        });
    }
    if u64::try_from(stat.st_size).map_or(true, |size| size > MAX_PACKAGE_FILE_BYTES) {
        return Err(FileError::TooLarge(path.to_owned()));
    }
    Ok(name)
}

fn copy_into(
    dir: &OwnedFd,
    name: &str,
    source: OwnedFd,
    path: &Path,
    limit: u64,
) -> Result<(), FileError> {
    let copy_error = |source: io::Error| FileError::Copy {
        path: path.to_owned(),
        source,
    };
    let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let target = rustix::fs::openat(dir, name, flags, Mode::from_raw_mode(0o600))
        .map_err(|error| copy_error(error.into()))?;
    let mut target = File::from(target);
    // The file may grow after fstat: the bound holds on the bytes copied.
    let mut source = File::from(source).take(limit + 1);
    let copied = io::copy(&mut source, &mut target).map_err(copy_error)?;
    if copied > limit {
        return Err(FileError::TooLarge(path.to_owned()));
    }
    target.sync_all().map_err(copy_error)
}

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A fresh 0700 directory owned by the helper's uid under `base`. `mkdir`
/// never follows a planted name; the directory is then checked through its
/// own descriptor.
fn make_staging_dir(base: &Path) -> Result<Staged, FileError> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.subsec_nanos());
    let mut last = io::Error::other("no attempt");
    for _ in 0..16 {
        let name = format!(
            "malaquita-helper.{}.{nanos}.{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = base.join(name);
        match rustix::fs::mkdirat(CWD, &path, Mode::from_raw_mode(0o700)) {
            Ok(()) => return open_staging_dir(path),
            Err(rustix::io::Errno::EXIST) => last = io::Error::from(rustix::io::Errno::EXIST),
            Err(error) => return Err(FileError::Staging(error.into())),
        }
    }
    Err(FileError::Staging(last))
}

fn open_staging_dir(path: PathBuf) -> Result<Staged, FileError> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let dir = rustix::fs::openat2(CWD, &path, flags, Mode::empty(), ResolveFlags::NO_SYMLINKS)
        .map_err(|error| FileError::Staging(error.into()))?;
    let staged = Staged {
        dir,
        path,
        names: Vec::new(),
    };
    let stat = rustix::fs::fstat(&staged.dir).map_err(|error| FileError::Staging(error.into()))?;
    let mine = stat.st_uid == rustix::process::geteuid().as_raw();
    if !mine || stat.st_mode & 0o077 != 0 {
        return Err(FileError::Staging(io::Error::other(
            "the staging directory is not private",
        )));
    }
    Ok(staged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_copy_leaves_no_staging_directory() {
        let base = std::env::temp_dir().join(format!("mal-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("base");
        let file = base.join("big.pkg.tar.zst");
        std::fs::write(&file, [0_u8; 10]).expect("file");
        let staging = base.join("staging");
        std::fs::create_dir(&staging).expect("staging");
        let caller = rustix::process::geteuid().as_raw();
        let result = stage_bounded(&[file], caller, &staging, 4);
        assert!(matches!(result, Err(FileError::TooLarge(_))));
        assert_eq!(std::fs::read_dir(&staging).expect("read").count(), 0);
        let _ = std::fs::remove_dir_all(&base);
    }
}
