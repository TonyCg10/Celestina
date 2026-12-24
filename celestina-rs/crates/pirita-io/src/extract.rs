//! Unpacks a downloaded tarball with the host `tar` into a staging folder,
//! checks that nothing leaves it, and installs its one top folder.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use pirita_core::catalogue::ChecksumKind;

use super::child::{self, ChildError, Limits};
use super::download::{self, DownloadError};

pub const TIMEOUT: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, thiserror::Error)]
pub enum ExtractError {
    #[error("tar failed: {0}")]
    Tar(String),
    #[error(transparent)]
    Child(#[from] ChildError),
    #[error("the archive reaches outside its folder: {0}")]
    Unsafe(siderita_archive::ArchiveError),
    #[error("the archive does not hold exactly one folder")]
    Shape,
    #[error("{path} already exists")]
    Exists { path: PathBuf },
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error(transparent)]
    Download(#[from] DownloadError),
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> ExtractError + '_ {
    move |source| ExtractError::Io {
        path: path.to_owned(),
        source,
    }
}

/// Extracts `archive` into `staging` (created here; it must not exist) and
/// returns the archive's single top folder. Any failure removes `staging`.
pub fn untar(tar: &Path, archive: &Path, staging: &Path) -> Result<PathBuf, ExtractError> {
    fs::create_dir(staging).map_err(io_error(staging))?;
    let result = untar_into(tar, archive, staging);
    if result.is_err() {
        let _ = fs::remove_dir_all(staging);
    }
    result
}

fn untar_into(tar: &Path, archive: &Path, staging: &Path) -> Result<PathBuf, ExtractError> {
    let mut command = Command::new(tar);
    command
        .args(["-x", "--no-same-owner", "--no-same-permissions", "-f"])
        .arg(archive)
        .arg("-C")
        .arg(staging);
    let limits = Limits {
        timeout: TIMEOUT,
        max_output: 4096,
    };
    let output = child::run(command, limits, None, &mut || true)?;
    if !output.status.success() {
        return Err(ExtractError::Tar(output.stderr_tail()));
    }
    siderita_archive::verify_tree(staging).map_err(ExtractError::Unsafe)?;
    let mut entries = fs::read_dir(staging).map_err(io_error(staging))?;
    let top = match (entries.next(), entries.next()) {
        (Some(entry), None) => entry.map_err(io_error(staging))?,
        _ => return Err(ExtractError::Shape),
    };
    let is_dir = top.file_type().map_err(io_error(staging))?.is_dir();
    if !is_dir {
        return Err(ExtractError::Shape);
    }
    Ok(top.path())
}

/// Checks `archive` when a digest is given, extracts it next to `dest`, and
/// renames its top folder to `dest`. Nothing is left at `dest` on failure.
pub fn install(
    tar: &Path,
    archive: &Path,
    expected: Option<(&str, ChecksumKind)>,
    dest: &Path,
) -> Result<(), ExtractError> {
    if fs::symlink_metadata(dest).is_ok() {
        return Err(ExtractError::Exists {
            path: dest.to_owned(),
        });
    }
    if let Some((hex, kind)) = expected {
        download::verify(archive, hex, kind)?;
    }
    let mut staging = dest.as_os_str().to_owned();
    staging.push(".staging");
    let staging = PathBuf::from(staging);
    if fs::symlink_metadata(&staging).is_ok() {
        fs::remove_dir_all(&staging).map_err(io_error(&staging))?;
    }
    let top = untar(tar, archive, &staging)?;
    let moved = fs::rename(&top, dest).map_err(io_error(dest));
    let _ = fs::remove_dir_all(&staging);
    moved
}
