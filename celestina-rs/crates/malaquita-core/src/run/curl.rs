//! Fetching a URL with `curl` as a child: https only, size and time caps,
//! landed atomically in the cache directory. No HTTP crate.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// One bounded fetch.
#[derive(Debug, Clone)]
pub struct Fetch<'a> {
    pub url: &'a str,
    pub dest_dir: &'a Path,
    pub max_bytes: u64,
    pub max_secs: u32,
}

#[derive(Debug)]
pub enum FetchError {
    /// Not an `https://` URL, or it holds a space or control character.
    BadUrl,
    Io(io::Error),
    /// curl failed (offline, 404, too big, too slow).
    Curl(Option<i32>),
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadUrl => write!(f, "not an https URL"),
            Self::Io(error) => write!(f, "{error}"),
            Self::Curl(code) => write!(f, "curl failed ({code:?})"),
        }
    }
}

impl std::error::Error for FetchError {}

impl From<io::Error> for FetchError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// FNV-1a of the URL: a stable cache file name.
fn key(url: &str) -> String {
    let hash = url.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

/// The cache path `url` lands at.
#[must_use]
pub fn cache_path(dest_dir: &Path, url: &str) -> PathBuf {
    dest_dir.join(key(url))
}

/// The curl arguments for `fetch`, writing to `output`.
#[must_use]
pub fn argv(fetch: &Fetch<'_>, output: &Path) -> Vec<String> {
    vec![
        "--fail".into(),
        "--silent".into(),
        "--show-error".into(),
        "--location".into(),
        "--proto".into(),
        "=https".into(),
        "--proto-redir".into(),
        "=https".into(),
        "--max-redirs".into(),
        "5".into(),
        "--max-filesize".into(),
        fetch.max_bytes.to_string(),
        "--max-time".into(),
        fetch.max_secs.to_string(),
        "--output".into(),
        output.display().to_string(),
        "--".into(),
        fetch.url.into(),
    ]
}

/// Fetches into `dest_dir` and returns the cached path; an existing file is
/// reused.
///
/// # Errors
/// [`FetchError`].
pub fn fetch(curl: &Path, fetch: &Fetch<'_>) -> Result<PathBuf, FetchError> {
    if !fetch.url.starts_with("https://") || fetch.url.bytes().any(|b| b <= b' ' || b == 0x7f) {
        return Err(FetchError::BadUrl);
    }
    let target = cache_path(fetch.dest_dir, fetch.url);
    if target.is_file() {
        return Ok(target);
    }
    fs::create_dir_all(fetch.dest_dir)?;
    let partial = target.with_extension("part");
    let status = Command::new(curl)
        .args(argv(fetch, &partial))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    let too_big = fs::metadata(&partial)
        .map(|m| m.len() > fetch.max_bytes)
        .unwrap_or(false);
    if !status.success() || too_big {
        let _ = fs::remove_file(&partial);
        return Err(FetchError::Curl(status.code()));
    }
    fs::rename(&partial, &target)?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::testing::{dir, script};

    #[test]
    fn only_https_urls_are_fetched() {
        let _guard = crate::run::testing::lock();
        let d = dir("curl");
        for url in ["http://a/b", "file:///etc/passwd", "https://a b", "ftp://x"] {
            let f = Fetch {
                url,
                dest_dir: &d,
                max_bytes: 10,
                max_secs: 5,
            };
            assert!(
                matches!(
                    fetch(Path::new("/nonexistent"), &f),
                    Err(FetchError::BadUrl)
                ),
                "{url}"
            );
        }
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn a_fetch_lands_atomically_and_is_reused() {
        let _guard = crate::run::testing::lock();
        let d = dir("curl");
        let fake = script(
            &d,
            "curl",
            "while [ \"$1\" != --output ]; do shift; done; echo data > \"$2\"",
        );
        let f = Fetch {
            url: "https://example.org/a.png",
            dest_dir: &d.join("cache"),
            max_bytes: 100,
            max_secs: 5,
        };
        let path = fetch(&fake, &f).expect("fetch");
        assert_eq!(fs::read_to_string(&path).expect("read"), "data\n");
        assert!(!path.with_extension("part").exists());
        assert_eq!(fetch(Path::new("/nonexistent"), &f).expect("reused"), path);
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn an_oversized_or_failed_fetch_leaves_nothing() {
        let _guard = crate::run::testing::lock();
        let d = dir("curl");
        let big = script(
            &d,
            "big",
            "while [ \"$1\" != --output ]; do shift; done; echo 0123456789 > \"$2\"",
        );
        let f = Fetch {
            url: "https://example.org/b",
            dest_dir: &d,
            max_bytes: 4,
            max_secs: 5,
        };
        assert!(matches!(fetch(&big, &f), Err(FetchError::Curl(_))));
        assert!(!cache_path(&d, f.url).exists());
        assert!(!cache_path(&d, f.url).with_extension("part").exists());
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn argv_pins_https_and_the_caps() {
        let _guard = crate::run::testing::lock();
        let f = Fetch {
            url: "https://x/y",
            dest_dir: Path::new("/c"),
            max_bytes: 9,
            max_secs: 3,
        };
        let args = argv(&f, Path::new("/c/o"));
        assert!(args.windows(2).any(|w| w == ["--proto", "=https"]));
        assert!(args.windows(2).any(|w| w == ["--max-filesize", "9"]));
        assert_eq!(args.last().map(String::as_str), Some("https://x/y"));
    }
}
