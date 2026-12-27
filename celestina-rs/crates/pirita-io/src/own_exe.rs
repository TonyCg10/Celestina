//! The path Pirita starts itself again from, also after a deploy replaced the
//! running file.

use std::{ffi::OsStr, io, os::unix::ffi::OsStrExt, path::PathBuf};

/// What `/proc/self/exe` adds once its file was removed or renamed over.
const REPLACED: &[u8] = b" (deleted)";

/// The executable to start Pirita with.
pub fn own_exe() -> io::Result<PathBuf> {
    installed(std::env::current_exe()?)
}

/// `running` as the kernel names it, or the path it was installed at when a
/// deploy put another file there.
fn installed(running: PathBuf) -> io::Result<PathBuf> {
    if running.is_file() {
        return Ok(running);
    }
    let path = running
        .as_os_str()
        .as_bytes()
        .strip_suffix(REPLACED)
        .map(|path| PathBuf::from(OsStr::from_bytes(path)))
        .filter(|path| path.is_file());
    path.ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("{} is gone", running.display()),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::installed;
    use std::{fs, path::PathBuf};

    #[test]
    fn a_replaced_binary_starts_from_where_it_was_installed() -> std::io::Result<()> {
        let dir = std::env::temp_dir().join(format!("pirita-own-exe-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let path = dir.join("pirita");
        fs::write(&path, b"new")?;
        let replaced = PathBuf::from(format!("{} (deleted)", path.display()));
        assert_eq!(installed(replaced.clone())?, path);
        assert_eq!(installed(path.clone())?, path);
        fs::remove_file(&path)?;
        // Nothing to start: the caller has a failure to show.
        assert!(installed(replaced).is_err());
        fs::remove_dir_all(dir)
    }
}
