//! Downloads a release asset through the host `curl` into `<dest>.part`,
//! bounded in size and time, and checks its SHA-512 or SHA-256.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use celestina_core::CancellationToken;
use pirita_core::catalogue::ChecksumKind;
use sha2::{Digest, Sha256, Sha512};

use super::child::{self, ChildError, Limits};

/// A runner tarball is a few hundred MiB; nothing Pirita fetches takes
/// longer on a slow line.
pub const TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Slack over an asset's stated size, for a forge that rounds it.
pub const SLACK: u64 = 1 << 20;

#[derive(Debug, thiserror::Error)]
pub enum DownloadError {
    #[error("only https addresses are fetched: {0}")]
    NotHttps(String),
    #[error("the download passed {limit} bytes")]
    TooLarge { limit: u64 },
    #[error("curl failed: {0}")]
    Failed(String),
    #[error(transparent)]
    Child(#[from] ChildError),
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("checksum of {path} does not match")]
    Checksum { path: PathBuf },
}

/// Fetches `url` into `dest` with `curl`. `progress` receives the bytes on
/// disk so far. A failure leaves neither `dest` nor its `.part`.
pub fn fetch(
    curl: &Path,
    url: &str,
    dest: &Path,
    max_bytes: u64,
    progress: &mut dyn FnMut(u64),
    cancel: &CancellationToken,
) -> Result<PathBuf, DownloadError> {
    fetch_with(curl, url, dest, max_bytes, true, progress, cancel)
}

/// Like [`fetch`], but a redirect is an error: the address is the host the
/// caller checked.
pub fn fetch_direct(
    curl: &Path,
    url: &str,
    dest: &Path,
    max_bytes: u64,
    progress: &mut dyn FnMut(u64),
    cancel: &CancellationToken,
) -> Result<PathBuf, DownloadError> {
    fetch_with(curl, url, dest, max_bytes, false, progress, cancel)
}

fn fetch_with(
    curl: &Path,
    url: &str,
    dest: &Path,
    max_bytes: u64,
    redirects: bool,
    progress: &mut dyn FnMut(u64),
    cancel: &CancellationToken,
) -> Result<PathBuf, DownloadError> {
    if !url.starts_with("https://") {
        return Err(DownloadError::NotHttps(url.to_owned()));
    }
    let part = part_of(dest);
    let result = fetch_into(curl, url, &part, max_bytes, redirects, progress, cancel)
        .and_then(|()| fs::rename(&part, dest).map_err(|source| io_error(dest, source)));
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result.map(|()| dest.to_owned())
}

fn fetch_into(
    curl: &Path,
    url: &str,
    part: &Path,
    max_bytes: u64,
    redirects: bool,
    progress: &mut dyn FnMut(u64),
    cancel: &CancellationToken,
) -> Result<(), DownloadError> {
    let mut command = Command::new(curl);
    // `-q` first: curl reads `~/.curlrc` otherwise.
    command
        .arg("-q")
        .args(["--fail", "--location", "--silent", "--show-error"])
        .args(["--proto", "=https", "--proto-redir", "=https"]);
    if !redirects {
        command.args(["--max-redirs", "0"]);
    }
    command
        .arg("--max-filesize")
        .arg(max_bytes.to_string())
        .arg("--output")
        .arg(part)
        .arg("--")
        .arg(url);
    let mut watch = || {
        let size = fs::metadata(part).map_or(0, |data| data.len());
        progress(size);
        // `--max-filesize` trusts the stated length; a stream without one is
        // stopped here instead.
        size <= max_bytes
    };
    let limits = Limits {
        timeout: TIMEOUT,
        max_output: 4096,
    };
    let output = match child::run(command, limits, Some(cancel), &mut watch) {
        Err(ChildError::Stopped) => return Err(DownloadError::TooLarge { limit: max_bytes }),
        other => other?,
    };
    let size = fs::metadata(part).map_or(0, |data| data.len());
    if size > max_bytes {
        return Err(DownloadError::TooLarge { limit: max_bytes });
    }
    if !output.status.success() {
        return Err(DownloadError::Failed(output.stderr_tail()));
    }
    Ok(())
}

fn part_of(dest: &Path) -> PathBuf {
    let mut name = dest.as_os_str().to_owned();
    name.push(".part");
    PathBuf::from(name)
}

fn io_error(path: &Path, source: io::Error) -> DownloadError {
    DownloadError::Io {
        path: path.to_owned(),
        source,
    }
}

/// Checks `path` against `expected_hex` (case ignored).
pub fn verify(path: &Path, expected_hex: &str, kind: ChecksumKind) -> Result<(), DownloadError> {
    // The digest's length says which it is, whatever the source declared.
    let kind = match expected_hex.trim().len() {
        64 => ChecksumKind::Sha256,
        128 => ChecksumKind::Sha512,
        _ => kind,
    };
    let actual = match kind {
        ChecksumKind::Sha512 => digest::<Sha512>(path)?,
        ChecksumKind::Sha256 => digest::<Sha256>(path)?,
    };
    if actual.eq_ignore_ascii_case(expected_hex.trim()) {
        Ok(())
    } else {
        Err(DownloadError::Checksum {
            path: path.to_owned(),
        })
    }
}

fn digest<D: Digest>(path: &Path) -> Result<String, DownloadError> {
    let mut file = File::open(path).map_err(|source| io_error(path, source))?;
    let mut hasher = D::new();
    let mut buffer = vec![0u8; 1 << 16];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|source| io_error(path, source))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// The digest for `file_name` in a `sha512sum`-style listing
/// (`<hex>  <name>`, or `<hex> *<name>`); a one-line listing with no name
/// matches any file.
pub fn sum_for(listing: &str, file_name: &str) -> Option<String> {
    let mut lines = listing.lines().filter(|line| !line.trim().is_empty());
    let mut only = None;
    for line in lines.by_ref() {
        let mut words = line.split_whitespace();
        let hex = words.next()?;
        match words.next() {
            Some(name) if name.trim_start_matches('*') == file_name => return Some(hex.to_owned()),
            Some(_) => {}
            None => only = Some(hex.to_owned()),
        }
    }
    only
}
