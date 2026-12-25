//! SteamGridDB API v2 through the host `curl`: game search, grids of a game,
//! and a bounded image fetch. The API key goes on curl's stdin, never in argv.

use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use celestina_core::CancellationToken;
use serde::Deserialize;

use super::download::{self, DownloadError};

const API: &str = "https://www.steamgriddb.com/api/v2";
const KEY_CAP: u64 = 4096;
/// JSON answers over this are refused.
const JSON_CAP: u64 = 1 << 20;
/// Cover images over this are refused.
pub const IMAGE_CAP: u64 = 8 << 20;
const TIMEOUT_SECS: &str = "15";
const GRID_QUERY: &str = "dimensions=600x900&types=static&nsfw=false&humor=false&epilepsy=false";

/// The person's key. `Debug` never shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct ApiKey(String);

impl std::fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ApiKey(…)")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameHit {
    pub id: u64,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    pub id: u64,
    pub url: String,
    pub thumb: String,
    pub score: i64,
}

/// Nothing here carries the key.
#[derive(Debug, thiserror::Error)]
pub enum SgdbError {
    #[error("no SteamGridDB key")]
    NoKey,
    #[error("SteamGridDB refused the key")]
    Rejected,
    #[error("SteamGridDB is unreachable")]
    Offline,
    #[error("SteamGridDB has no such game or grid")]
    NotFound,
    #[error("the answer or image is too large")]
    TooLarge,
    #[error("unexpected SteamGridDB answer: {0}")]
    Malformed(String),
    #[error("running curl: {0}")]
    Io(#[from] io::Error),
}

/// Reads `api_key = "…"` from the key file. Missing, unreadable, over
/// 4 KiB, empty or with characters a header cannot carry all mean no key.
pub fn read_key(path: &Path) -> Option<ApiKey> {
    let mut text = String::new();
    let read = File::open(path)
        .ok()?
        .take(KEY_CAP + 1)
        .read_to_string(&mut text)
        .ok()?;
    if read as u64 > KEY_CAP {
        return None;
    }
    let value = text.lines().find_map(|line| {
        let (name, rest) = line.trim().split_once('=')?;
        (name.trim() == "api_key").then_some(rest)
    })?;
    let quoted = value.trim().strip_prefix('"')?;
    let key = quoted[..quoted.find('"')?].trim();
    let plain = key.chars().all(|c| c.is_ascii_graphic() && c != '\\');
    (!key.is_empty() && plain).then(|| ApiKey(key.to_owned()))
}

/// What goes on curl's stdin.
pub fn curl_config(key: &ApiKey) -> String {
    format!("header = \"Authorization: Bearer {}\"\n", key.0)
}

/// What goes in curl's argv: no key, https only, bounded in time and size.
pub fn curl_args(url: &str) -> Vec<OsString> {
    // `-q` first: curl reads `~/.curlrc` otherwise.
    let mut args: Vec<OsString> = [
        "-q",
        "--silent",
        "--show-error",
        "--proto",
        "=https",
        "--max-time",
        TIMEOUT_SECS,
        "--max-filesize",
    ]
    .map(OsString::from)
    .into();
    args.push(JSON_CAP.to_string().into());
    for arg in ["--write-out", "\n%{http_code}", "--config", "-", "--", url] {
        args.push(arg.into());
    }
    args
}

/// The name SteamGridDB is asked for: no `®`, `™`, `(x64)` or trailing
/// `Launcher`, spaces collapsed. A name that is only noise stays as it is.
pub fn search_term(name: &str) -> String {
    let stripped = name.replace(['®', '™'], " ");
    let lowered = stripped.to_lowercase();
    let mut cleaned = stripped.clone();
    if let Some(at) = lowered.find("(x64)") {
        if lowered.len() == stripped.len() {
            cleaned.replace_range(at..at + 5, " ");
        }
    }
    let mut words: Vec<&str> = cleaned.split_whitespace().collect();
    if words.len() > 1
        && words
            .last()
            .is_some_and(|w| w.eq_ignore_ascii_case("launcher"))
    {
        words.pop();
    }
    let result = words.join(" ");
    if result.is_empty() {
        name.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        result
    }
}

/// `term` as one URL path segment.
pub fn encode_segment(term: &str) -> String {
    let mut out = String::with_capacity(term.len());
    for byte in term.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn search(curl: &Path, key: &ApiKey, term: &str) -> Result<Vec<GameHit>, SgdbError> {
    let url = format!("{API}/search/autocomplete/{}", encode_segment(term));
    parse_search(&get(curl, key, &url)?)
}

/// Static 600×900 grids without nsfw, humor or epilepsy, best score first;
/// equal scores keep SteamGridDB's order.
pub fn grids(curl: &Path, key: &ApiKey, game: u64) -> Result<Vec<Grid>, SgdbError> {
    let url = format!("{API}/grids/game/{game}?{GRID_QUERY}");
    parse_grids(&get(curl, key, &url)?)
}

/// Downloads a grid image to `dest` (8 MiB cap, atomic). Only https hosts
/// under `steamgriddb.com` are fetched.
pub fn fetch_image(
    curl: &Path,
    url: &str,
    dest: &Path,
    cancel: &CancellationToken,
) -> Result<PathBuf, SgdbError> {
    if !allowed_image_url(url) {
        return Err(SgdbError::Malformed("image host".into()));
    }
    download::fetch_direct(curl, url, dest, IMAGE_CAP, &mut |_| {}, cancel).map_err(|error| {
        match error {
            DownloadError::TooLarge { .. } => SgdbError::TooLarge,
            DownloadError::Failed(_) => SgdbError::Offline,
            DownloadError::NotHttps(url) => SgdbError::Malformed(url),
            DownloadError::Io { source, .. } => SgdbError::Io(source),
            other => SgdbError::Io(io::Error::other(other.to_string())),
        }
    })
}

fn allowed_image_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    host.ends_with(".steamgriddb.com")
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
}

fn get(curl: &Path, key: &ApiKey, url: &str) -> Result<Vec<u8>, SgdbError> {
    let mut child = spawn(curl, url)?;
    if let Some(mut stdin) = child.stdin.take() {
        // A curl that exited early leaves a broken pipe; its status says why.
        let _ = stdin.write_all(curl_config(key).as_bytes());
    }
    let mut out = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        stdout.take(JSON_CAP + 16).read_to_end(&mut out)?;
    }
    let status = child.wait()?;
    match status.code() {
        Some(0) => {}
        Some(63) => return Err(SgdbError::TooLarge),
        Some(6 | 7 | 28 | 35 | 52 | 55 | 56) => return Err(SgdbError::Offline),
        other => {
            return Err(SgdbError::Io(io::Error::other(format!(
                "curl exit {other:?}"
            ))))
        }
    }
    let cut = out
        .iter()
        .rposition(|b| *b == b'\n')
        .ok_or_else(|| SgdbError::Malformed("no status".into()))?;
    let code = std::str::from_utf8(&out[cut + 1..])
        .ok()
        .and_then(|text| text.trim().parse::<u16>().ok())
        .ok_or_else(|| SgdbError::Malformed("no status".into()))?;
    out.truncate(cut);
    match code {
        200..=299 => {}
        401 | 403 => return Err(SgdbError::Rejected),
        404 => return Err(SgdbError::NotFound),
        other => return Err(SgdbError::Malformed(format!("status {other}"))),
    }
    if out.len() as u64 > JSON_CAP {
        return Err(SgdbError::TooLarge);
    }
    Ok(out)
}

fn spawn(curl: &Path, url: &str) -> Result<std::process::Child, SgdbError> {
    let mut tries = 0;
    loop {
        let result = Command::new(curl)
            .args(curl_args(url))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        match result {
            // A freshly written executable can still be open for writing.
            Err(error) if error.raw_os_error() == Some(26) && tries < 5 => {
                tries += 1;
                thread::sleep(Duration::from_millis(20));
            }
            other => return other.map_err(SgdbError::Io),
        }
    }
}

#[derive(Deserialize)]
struct Envelope<T> {
    success: bool,
    #[serde(default = "Vec::new")]
    data: Vec<T>,
}

#[derive(Deserialize)]
struct RawGame {
    id: u64,
    name: String,
}

#[derive(Deserialize)]
struct RawGrid {
    id: u64,
    url: String,
    thumb: String,
    #[serde(default)]
    score: i64,
}

fn envelope<T: for<'de> Deserialize<'de>>(body: &[u8]) -> Result<Vec<T>, SgdbError> {
    let parsed: Envelope<T> =
        serde_json::from_slice(body).map_err(|error| SgdbError::Malformed(error.to_string()))?;
    if parsed.success {
        Ok(parsed.data)
    } else {
        Err(SgdbError::Malformed("success is false".into()))
    }
}

fn parse_search(body: &[u8]) -> Result<Vec<GameHit>, SgdbError> {
    Ok(envelope::<RawGame>(body)?
        .into_iter()
        .map(|game| GameHit {
            id: game.id,
            name: game.name,
        })
        .collect())
}

fn parse_grids(body: &[u8]) -> Result<Vec<Grid>, SgdbError> {
    let mut grids: Vec<Grid> = envelope::<RawGrid>(body)?
        .into_iter()
        .map(|grid| Grid {
            id: grid.id,
            url: grid.url,
            thumb: grid.thumb,
            score: grid.score,
        })
        .collect();
    grids.sort_by_key(|grid| std::cmp::Reverse(grid.score));
    Ok(grids)
}

#[cfg(test)]
mod tests;
