//! Where Melibea's socket is, whether it may be trusted (owner, mode, no
//! link), and the bounded line reader both clients share.

use std::ffi::OsString;
use std::io::{self, BufRead, Read};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};

use crate::MAX_MESSAGE_BYTES;

/// The variable that names the socket, when absolute.
pub const SOCKET_ENV: &str = "MELIBEA_SOCKET";
/// The directory the default socket lives in.
pub const RUNTIME_ENV: &str = "XDG_RUNTIME_DIR";
/// The default socket's name inside [`RUNTIME_ENV`].
pub const SOCKET_NAME: &str = "melibea.sock";

/// Where the socket is looked for. [`MelibeaConfig::from_env`] in production;
/// tests name a socket in a directory of their own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MelibeaConfig {
    /// The value of [`SOCKET_ENV`].
    pub melibea_socket: Option<OsString>,
    /// The value of [`RUNTIME_ENV`].
    pub runtime_dir: Option<OsString>,
}

impl MelibeaConfig {
    /// The process environment, read once.
    #[must_use]
    pub fn from_env() -> Self {
        Self {
            melibea_socket: std::env::var_os(SOCKET_ENV),
            runtime_dir: std::env::var_os(RUNTIME_ENV),
        }
    }

    /// The socket at exactly `path`.
    #[must_use]
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self {
            melibea_socket: Some(path.into().into_os_string()),
            runtime_dir: None,
        }
    }
}

/// The socket path a configuration names, and whether a relative
/// [`SOCKET_ENV`] was set aside on the way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub path: Option<PathBuf>,
    pub ignored_relative: bool,
}

/// Resolves the socket path: an absolute [`SOCKET_ENV`], else
/// [`SOCKET_NAME`] in an absolute [`RUNTIME_ENV`], else none.
#[must_use]
pub fn resolve(config: &MelibeaConfig) -> Resolved {
    let absolute = |value: &Option<OsString>| {
        value
            .as_ref()
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let mut ignored_relative = false;
    if let Some(path) = absolute(&config.melibea_socket) {
        if path.is_absolute() {
            return Resolved {
                path: Some(path),
                ignored_relative,
            };
        }
        ignored_relative = true;
    }
    let path = absolute(&config.runtime_dir)
        .filter(|directory| directory.is_absolute())
        .map(|directory| directory.join(SOCKET_NAME));
    Resolved {
        path,
        ignored_relative,
    }
}

/// Why a socket path is not used (D2).
#[derive(Debug, thiserror::Error)]
pub enum GuardError {
    #[error("{} does not exist", .0.display())]
    Missing(PathBuf),
    #[error("cannot inspect {}", path.display())]
    Inspect {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("{} is a symbolic link", .0.display())]
    Symlink(PathBuf),
    #[error("{} is not a socket", .0.display())]
    NotSocket(PathBuf),
    #[error("{} belongs to uid {owner}, not {expected}", path.display())]
    Owner {
        path: PathBuf,
        owner: u32,
        expected: u32,
    },
    #[error("{} is open to group or others (mode {mode:o})", path.display())]
    Permissions { path: PathBuf, mode: u32 },
}

/// Accepts `path` only as a socket owned by `uid` and closed to group and
/// others. The link itself is inspected: a symbolic link is refused rather
/// than followed out of the runtime directory.
///
/// # Errors
///
/// [`GuardError`] naming the first property that does not hold.
pub fn check_socket(path: &Path, uid: u32) -> Result<(), GuardError> {
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(GuardError::Missing(path.to_owned()));
        }
        Err(source) => {
            return Err(GuardError::Inspect {
                path: path.to_owned(),
                source,
            });
        }
    };
    let kind = meta.file_type();
    if kind.is_symlink() {
        return Err(GuardError::Symlink(path.to_owned()));
    }
    if !kind.is_socket() {
        return Err(GuardError::NotSocket(path.to_owned()));
    }
    if meta.uid() != uid {
        return Err(GuardError::Owner {
            path: path.to_owned(),
            owner: meta.uid(),
            expected: uid,
        });
    }
    let mode = meta.mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(GuardError::Permissions {
            path: path.to_owned(),
            mode,
        });
    }
    Ok(())
}

/// How one bounded read ended.
#[derive(Debug, PartialEq, Eq)]
pub enum LineRead {
    /// `line` holds one whole line, newline included.
    Line,
    /// The read timed out; the partial line is kept for the next read.
    Pending,
    /// The peer closed the connection.
    Closed,
    /// More than [`MAX_MESSAGE_BYTES`] arrived without a newline.
    TooLong,
}

/// Reads up to the next newline into `line`, never letting it grow past
/// [`MAX_MESSAGE_BYTES`] + 1 bytes.
pub fn read_line_bounded(reader: &mut impl BufRead, line: &mut Vec<u8>) -> io::Result<LineRead> {
    let room = (MAX_MESSAGE_BYTES + 1).saturating_sub(line.len());
    let room = u64::try_from(room).unwrap_or(u64::MAX);
    match reader.by_ref().take(room).read_until(b'\n', line) {
        Ok(_) if line.ends_with(b"\n") => Ok(LineRead::Line),
        Ok(_) if line.len() > MAX_MESSAGE_BYTES => Ok(LineRead::TooLong),
        Ok(_) => Ok(LineRead::Closed),
        Err(err)
            if matches!(
                err.kind(),
                io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
            ) =>
        {
            Ok(LineRead::Pending)
        }
        Err(err) => Err(err),
    }
}

/// `line` without its newline (and a carriage return before it).
pub fn strip(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}
