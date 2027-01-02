//! The models on disk, `~/.local/share/berilo/traduccion/` (0600): a file is kept only when its size and
//! SHA-256 are the catalogue's, and both are checked again each time it is read. All of it blocks.

use std::{
    fs, io,
    io::Read as _,
    os::unix::fs::OpenOptionsExt as _,
    path::{Path, PathBuf},
};

use rustix::{fs::OFlags, io::Errno};
use sha2::{Digest, Sha256};

use crate::{
    catalogue::{self, File, Model},
    Kind,
};

/// The folder's name inside Berilo's data.
pub const FOLDER: &str = "traduccion";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("the file is not the catalogue's")]
    Wrong,
    #[error("the model is not whole on disk")]
    Missing,
    #[error("the models' folder: {0}")]
    Io(#[from] io::Error),
}

pub fn folder(data: &Path) -> PathBuf {
    data.join(FOLDER)
}

fn check(file: &File, bytes: &[u8]) -> Result<(), StoreError> {
    let same = bytes.len() as u64 == file.size()
        && Sha256::digest(bytes).as_slice() == file.sha256().as_slice();
    same.then_some(()).ok_or(StoreError::Wrong)
}

/// Keeps what was downloaded as `file`. Bytes that are not the catalogue's
/// never reach the disk, and a file already there under its name goes too.
pub fn keep(dir: &Path, file: &File, bytes: &[u8]) -> Result<(), StoreError> {
    let path = dir.join(file.kept_as());
    if let Err(error) = check(file, bytes) {
        remove(&path)?;
        return Err(error);
    }
    Ok(berilo_core::store::write_private(&path, bytes)?)
}

/// The bytes of a model's files, for the translation engine. A file that is
/// not the catalogue's is removed and nothing is handed over.
pub fn load(dir: &Path, model: &Model) -> Result<Vec<(Kind, Vec<u8>)>, StoreError> {
    let files = model.files().iter();
    files.map(|f| Ok((f.kind(), load_file(dir, f)?))).collect()
}

fn load_file(dir: &Path, file: &File) -> Result<Vec<u8>, StoreError> {
    let path = dir.join(file.kept_as());
    // No link is followed, and a pipe in its place does not wait.
    let flags = OFlags::NOFOLLOW | OFlags::NONBLOCK;
    let opened = fs::File::options()
        .read(true)
        .custom_flags(flags.bits() as i32)
        .open(&path);
    let opened = match opened {
        Ok(opened) => opened,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(StoreError::Missing),
        Err(e) if Errno::from_io_error(&e) == Some(Errno::LOOP) => return Err(StoreError::Wrong),
        Err(e) => return Err(e.into()),
    };
    if !opened.metadata()?.is_file() {
        return Err(StoreError::Wrong);
    }
    let mut bytes = Vec::new();
    opened.take(file.size() + 1).read_to_end(&mut bytes)?;
    if let Err(error) = check(file, &bytes) {
        remove(&path)?;
        return Err(error);
    }
    Ok(bytes)
}

/// The catalogue's files found on disk, by name and size alone: their
/// content is checked when they are read. Anything else left in the folder
/// (an older version, a write cut short) is removed.
pub fn scan(dir: &Path) -> Vec<&'static File> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        let name = entry.file_name();
        let known = catalogue::models()
            .iter()
            .flat_map(Model::files)
            .find(|f| name.to_str() == Some(f.kept_as()));
        match known {
            Some(file) if meta.is_file() && meta.len() == file.size() => found.push(file),
            _ if meta.is_dir() => {}
            _ => {
                if let Err(error) = remove(&entry.path()) {
                    eprintln!("berilo: a leftover model file stays: {error}");
                }
            }
        }
    }
    found
}

/// Deletes a model the person no longer wants.
pub fn delete(dir: &Path, model: &Model) -> io::Result<()> {
    for file in model.files() {
        remove(&dir.join(file.kept_as()))?;
    }
    Ok(())
}

fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    type Checked = Result<(), Box<dyn std::error::Error>>;

    struct Dir(PathBuf);

    impl Dir {
        fn new(tag: &str) -> io::Result<Self> {
            let name = format!("berilo-models-{tag}-{}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir)?;
            Ok(Self(dir))
        }

        fn names(&self) -> io::Result<Vec<String>> {
            fs::read_dir(&self.0)?
                .map(|e| Ok(e?.file_name().to_string_lossy().into_owned()))
                .collect()
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_good_file_is_kept_private_and_read_back() -> Checked {
        let dir = Dir::new("good")?;
        let inside = dir.0.join(FOLDER);
        let file = File::of_bytes(b"a model");
        keep(&inside, &file, b"a model")?;
        let mode = |path: &Path| Ok::<_, io::Error>(fs::metadata(path)?.permissions().mode());
        assert_eq!(mode(&inside)? & 0o777, 0o700);
        assert_eq!(mode(&inside.join(file.kept_as()))? & 0o777, 0o600);
        assert_eq!(load_file(&inside, &file)?, b"a model");
        Ok(())
    }

    #[test]
    fn a_wrong_hash_is_deleted() -> Checked {
        let dir = Dir::new("hash")?;
        let file = File::of_bytes(b"a model");
        fs::write(dir.0.join(file.kept_as()), b"old")?;
        let kept = keep(&dir.0, &file, b"a mOdel");
        assert!(matches!(kept, Err(StoreError::Wrong)));
        assert!(dir.names()?.is_empty(), "no file and no temporary one");
        Ok(())
    }

    #[test]
    fn a_deleted_model_takes_only_its_own_files() -> Checked {
        let dir = Dir::new("delete")?;
        let [first, second, ..] = catalogue::models() else {
            return Err("two models".into());
        };
        for file in first.files().iter().chain(second.files()) {
            fs::write(dir.0.join(file.kept_as()), b"kept")?;
        }
        delete(&dir.0, first)?;
        delete(&dir.0, first)?;
        let mut left = dir.names()?;
        let mut others: Vec<_> = second.files().iter().map(File::kept_as).collect();
        left.sort();
        others.sort();
        assert_eq!(left, others);
        Ok(())
    }

    #[test]
    fn a_longer_file_is_refused() -> Checked {
        let dir = Dir::new("long")?;
        let file = File::of_bytes(b"a model");
        for bytes in [&b"a model and more"[..], b"a mode", b""] {
            assert!(matches!(keep(&dir.0, &file, bytes), Err(StoreError::Wrong)));
        }
        fs::write(dir.0.join(file.kept_as()), b"a model and more")?;
        assert!(matches!(load_file(&dir.0, &file), Err(StoreError::Wrong)));
        assert!(dir.names()?.is_empty());
        Ok(())
    }

    #[test]
    fn a_tampered_model_does_not_load() -> Checked {
        let dir = Dir::new("tampered")?;
        let file = File::of_bytes(b"a model");
        keep(&dir.0, &file, b"a model")?;
        let path = dir.0.join(file.kept_as());
        fs::write(&path, b"A model")?;
        assert!(matches!(load_file(&dir.0, &file), Err(StoreError::Wrong)));
        assert!(!path.exists());
        assert!(matches!(load_file(&dir.0, &file), Err(StoreError::Missing)));
        // A link is not followed, whatever it names.
        let outside = dir.0.join("outside");
        fs::write(&outside, b"a model")?;
        std::os::unix::fs::symlink(&outside, &path)?;
        assert!(matches!(load_file(&dir.0, &file), Err(StoreError::Wrong)));
        fs::remove_file(&path)?;
        fs::create_dir(&path)?;
        assert!(matches!(load_file(&dir.0, &file), Err(StoreError::Wrong)));
        Ok(())
    }

    #[test]
    fn a_scan_removes_what_is_not_the_catalogues() -> Checked {
        let dir = Dir::new("scan")?;
        let file = catalogue::models()
            .iter()
            .flat_map(Model::files)
            .min_by_key(|f| f.size())
            .ok_or("no file")?;
        let whole = fs::File::create(dir.0.join(file.kept_as()))?;
        whole.set_len(file.size())?;
        fs::write(dir.0.join("en-es-0.9-model.bin"), b"old")?;
        fs::write(dir.0.join(".en-es-2.1-lex.bin.tmp-1-2"), b"cut")?;
        assert_eq!(scan(&dir.0), [file]);
        assert_eq!(dir.names()?, [file.kept_as()]);
        whole.set_len(file.size() - 1)?;
        assert!(scan(&dir.0).is_empty());
        assert!(scan(&dir.0.join("none")).is_empty());
        Ok(())
    }
}
