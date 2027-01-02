//! A full-page capture on disk (design 3.8, threat model 6.8): Chromium's PNG written as it came, with `O_EXCL`, into Selenita's captures folder, and Selenita told to show it. Nothing here decodes a picture. Blocking: workers only.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::{fs::OpenOptionsExt, process::CommandExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::SystemTime,
};

use berilo_engine::world::{BASE64_MAX, PNG_MAX};
use selenita_core::{capture_file_name, names};

use crate::{KEPT_MODE, MAX_ATTEMPTS};

/// The first bytes of any PNG.
const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Selenita's captures folder, found as Selenita finds it: inside the
/// pictures folder, or inside `home` when none is named.
pub fn folder(home: Option<PathBuf>) -> Option<PathBuf> {
    let pictures = selenita_core::pictures_dir().or(home)?;
    Some(names::captures_dir_in(&pictures))
}

/// Writes the screenshot `base64` holds as a new capture of `folder`, made
/// when missing, named by `stem` and `now` as Selenita names its own. The
/// bytes must be a PNG of at most [`PNG_MAX`]: the size is checked before
/// and after decoding. Never follows a link or opens an existing file.
pub fn save(folder: &Path, stem: &str, now: SystemTime, base64: &str) -> io::Result<PathBuf> {
    let refused = || io::Error::from(io::ErrorKind::InvalidData);
    if base64.len() > BASE64_MAX {
        return Err(refused());
    }
    let png = berilo_print::decode_base64(base64, PNG_MAX)
        .filter(|bytes| bytes.starts_with(SIGNATURE))
        .ok_or_else(refused)?;
    fs::create_dir_all(folder)?;
    let name = capture_file_name(stem, now, "png");
    for n in 1..=MAX_ATTEMPTS {
        let path = folder.join(names::numbered(&name, n));
        let opened = OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .mode(KEPT_MODE)
            .open(&path);
        let mut file = match opened {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        };
        return match file.write_all(&png) {
            Ok(()) => Ok(path),
            Err(error) => {
                let _ = fs::remove_file(&path);
                Err(error)
            }
        };
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "no free name"))
}

/// Selenita's absolute path: the installed one, else the user's.
pub fn selenita(home: Option<&Path>, exists: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let system = PathBuf::from("/usr/bin/selenita");
    if exists(&system) {
        return Some(system);
    }
    let local = home?.join(".local/bin/selenita");
    exists(&local).then_some(local)
}

/// `program --open-capture <capture>`, without a shell, in a process group of
/// its own with no stdin or output. A thread reaps it.
pub fn open(program: &Path, capture: &Path) -> io::Result<()> {
    let mut child = Command::new(program)
        .arg("--open-capture")
        .arg(capture)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::Builder::new()
        .name("berilo-capture-reap".to_owned())
        .spawn(move || {
            let _ = child.wait();
        })
        .map(|_| ())
}

#[cfg(test)]
mod tests {
    use std::{os::unix::fs::PermissionsExt, time::Duration};

    use super::*;

    /// The signature and nothing else, in base64.
    const PNG: &str = "iVBORw0KGgo=";

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("berilo-capture-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_capture_is_written_as_it_came_and_overwrites_nothing() {
        let folder = scratch("write").join("Capturas");
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let first = save(&folder, "Captura", now, PNG).ok();
        let second = save(&folder, "Captura", now, PNG).ok();
        let name = |p: &Option<PathBuf>| {
            let p = p.as_ref()?;
            Some(p.file_name()?.to_string_lossy().into_owned())
        };
        assert!(
            name(&first).is_some_and(|n| n.starts_with("Captura 2023-11-1") && n.ends_with(".png"))
        );
        assert!(name(&second).is_some_and(|n| n.ends_with(" (2).png")));
        let first = first.unwrap_or_default();
        assert_eq!(fs::read(&first).ok().as_deref(), Some(SIGNATURE));
        let mode = fs::metadata(&first).map(|m| m.permissions().mode() & 0o111);
        assert_eq!(mode.ok(), Some(0));
        let _ = fs::remove_dir_all(folder.parent().unwrap_or(&folder));
    }

    #[test]
    fn what_is_no_png_or_too_long_leaves_nothing() {
        let folder = scratch("refused");
        let now = SystemTime::UNIX_EPOCH;
        for refused in ["", "aGVsbG8=", "not base64!"] {
            assert!(save(&folder, "Captura", now, refused).is_err(), "{refused}");
        }
        let long = "A".repeat(BASE64_MAX + 4);
        assert!(save(&folder, "Captura", now, &long).is_err());
        assert!(!folder.exists(), "not even the folder");
    }

    #[test]
    fn a_link_where_the_name_would_go_is_not_followed() {
        let dir = scratch("link");
        let folder = dir.join("Capturas");
        let made = fs::create_dir_all(&folder);
        let now = SystemTime::UNIX_EPOCH;
        let taken = folder.join(capture_file_name("Captura", now, "png"));
        let target = dir.join("target");
        let linked = std::os::unix::fs::symlink(&target, &taken);
        assert!(made.is_ok() && linked.is_ok());
        let path = save(&folder, "Captura", now, PNG).ok();
        assert!(path.is_some_and(|p| p != taken));
        assert!(!target.exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn selenita_is_the_installed_one_or_the_user_s() {
        let home = Path::new("/h");
        let found = |only: &str| selenita(Some(home), |p| p == Path::new(only));
        assert_eq!(found("/usr/bin/selenita"), Some("/usr/bin/selenita".into()));
        assert_eq!(
            found("/h/.local/bin/selenita"),
            Some("/h/.local/bin/selenita".into())
        );
        assert_eq!(found("/nowhere"), None);
    }
}
