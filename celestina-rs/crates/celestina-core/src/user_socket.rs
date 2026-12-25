//! The checks every client of a per-user Unix socket makes before it talks:
//! owner, mode, no link; plus the bounded line reader.

use std::ffi::OsString;
use std::io::{self, BufRead, Read};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};

/// The socket path a configuration names, and whether a relative explicit
/// path was set aside on the way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub path: Option<PathBuf>,
    pub ignored_relative: bool,
}

/// Resolves a socket path: an absolute `explicit`, else `name` inside an
/// absolute `runtime_dir`, else none. Empty values count as unset.
#[must_use]
pub fn resolve(
    explicit: &Option<OsString>,
    runtime_dir: &Option<OsString>,
    name: &str,
) -> Resolved {
    let value = |value: &Option<OsString>| {
        value
            .as_ref()
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let mut ignored_relative = false;
    if let Some(path) = value(explicit) {
        if path.is_absolute() {
            return Resolved {
                path: Some(path),
                ignored_relative,
            };
        }
        ignored_relative = true;
    }
    let path = value(runtime_dir)
        .filter(|directory| directory.is_absolute())
        .map(|directory| directory.join(name));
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
    /// More than the bound arrived without a newline.
    TooLong,
}

/// Reads up to the next newline into `line`, never letting it grow past
/// `max` + 1 bytes.
pub fn read_line_bounded(
    reader: &mut impl BufRead,
    line: &mut Vec<u8>,
    max: usize,
) -> io::Result<LineRead> {
    let room = (max + 1).saturating_sub(line.len());
    let room = u64::try_from(room).unwrap_or(u64::MAX);
    match reader.by_ref().take(room).read_until(b'\n', line) {
        Ok(_) if line.ends_with(b"\n") => Ok(LineRead::Line),
        Ok(_) if line.len() > max => Ok(LineRead::TooLong),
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

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::UnixListener;

    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "celestina-core-user-socket-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch directory");
        dir
    }

    #[test]
    fn a_private_socket_passes_and_a_loose_one_does_not() {
        let dir = scratch("mode");
        let path = dir.join("s.sock");
        let _listener = UnixListener::bind(&path).expect("bind");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("chmod");
        let uid = crate::xdg::effective_uid().expect("uid");
        assert!(check_socket(&path, uid).is_ok());
        assert!(matches!(
            check_socket(&path, uid + 1),
            Err(GuardError::Owner { .. })
        ));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o666)).expect("chmod");
        assert!(matches!(
            check_socket(&path, uid),
            Err(GuardError::Permissions { mode: 0o666, .. })
        ));
        assert!(matches!(
            check_socket(&dir.join("none"), uid),
            Err(GuardError::Missing(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_link_is_not_followed() {
        let dir = scratch("link");
        let target = dir.join("s.sock");
        let _listener = UnixListener::bind(&target).expect("bind");
        let link = dir.join("l.sock");
        std::os::unix::fs::symlink(&target, &link).expect("symlink");
        let uid = crate::xdg::effective_uid().expect("uid");
        assert!(matches!(
            check_socket(&link, uid),
            Err(GuardError::Symlink(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_line_never_grows_past_the_bound() {
        let mut reader = Cursor::new(vec![b'a'; 100]);
        let mut line = Vec::new();
        assert_eq!(
            read_line_bounded(&mut reader, &mut line, 10).expect("read"),
            LineRead::TooLong
        );
        assert_eq!(line.len(), 11);
        let mut reader = Cursor::new(b"ok\nrest".to_vec());
        let mut line = Vec::new();
        assert_eq!(
            read_line_bounded(&mut reader, &mut line, 10).expect("read"),
            LineRead::Line
        );
        assert_eq!(strip(&line), b"ok");
    }

    #[test]
    fn resolve_prefers_an_absolute_explicit_path() {
        let explicit = Some(OsString::from("/run/x.sock"));
        let runtime = Some(OsString::from("/run/user/1000"));
        assert_eq!(
            resolve(&explicit, &runtime, "n.sock").path,
            Some(PathBuf::from("/run/x.sock"))
        );
        let relative = Some(OsString::from("x.sock"));
        let resolved = resolve(&relative, &runtime, "n.sock");
        assert_eq!(resolved.path, Some(PathBuf::from("/run/user/1000/n.sock")));
        assert!(resolved.ignored_relative);
        assert_eq!(resolve(&None, &None, "n.sock").path, None);
    }
}
