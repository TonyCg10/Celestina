//! Installs the winetricks script from its release tarball, lists its verbs
//! and runs one in a prefix.

use std::fs::{self, File};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use celestina_core::CancellationToken;
use pirita_core::catalogue::Release;

use super::child::{self, ChildError, Limits};
use super::download::{self, DownloadError};
use super::extract::{self, ExtractError};
use super::sandbox::{Sandbox, SandboxError};

pub const LIST_TIMEOUT: Duration = Duration::from_secs(60);
pub const VERB_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// The source tarball is about 1 MiB.
pub const MAX_TARBALL: u64 = 16 << 20;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verb {
    pub name: String,
    pub title: String,
    pub category: String,
}

#[derive(Debug, thiserror::Error)]
pub enum WinetricksError {
    #[error("{0:?} is not a winetricks tag or verb")]
    BadName(String),
    #[error(transparent)]
    Download(#[from] DownloadError),
    #[error(transparent)]
    Extract(#[from] ExtractError),
    #[error("the tarball has no src/winetricks")]
    NoScript,
    #[error(transparent)]
    Child(#[from] ChildError),
    #[error("winetricks failed: {0}")]
    Failed(String),
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error(transparent)]
    Sandbox(#[from] SandboxError),
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> WinetricksError + '_ {
    move |source| WinetricksError::Io {
        path: path.to_owned(),
        source,
    }
}

/// Verb names and tags are passed to `bash` and used in a file name.
fn plain(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['-', '.'])
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._=-".contains(&b))
}

/// Installs `tools/winetricks-<tag>` from `release`'s source tarball and
/// returns its path; an installed one is returned as it is.
pub fn install(
    curl: &Path,
    tar: &Path,
    tools: &Path,
    release: &Release,
    cancel: &CancellationToken,
) -> Result<PathBuf, WinetricksError> {
    if !plain(&release.tag) {
        return Err(WinetricksError::BadName(release.tag.clone()));
    }
    let dest = tools.join(format!("winetricks-{}", release.tag));
    if dest.is_file() {
        return Ok(dest);
    }
    fs::create_dir_all(tools).map_err(io_error(tools))?;
    let archive = tools.join(format!("winetricks-{}.tar.gz", release.tag));
    download::fetch(
        curl,
        &release.asset_url,
        &archive,
        MAX_TARBALL,
        &mut |_| {},
        cancel,
    )?;
    let staging = tools.join(format!("winetricks-{}.staging", release.tag));
    if fs::symlink_metadata(&staging).is_ok() {
        fs::remove_dir_all(&staging).map_err(io_error(&staging))?;
    }
    let result = extract::untar(tar, &archive, &staging)
        .map_err(WinetricksError::from)
        .and_then(|top| place_script(&top.join("src/winetricks"), &dest));
    let _ = fs::remove_dir_all(&staging);
    let _ = fs::remove_file(&archive);
    result.map(|()| dest)
}

fn place_script(script: &Path, dest: &Path) -> Result<(), WinetricksError> {
    if !fs::symlink_metadata(script).is_ok_and(|data| data.is_file()) {
        return Err(WinetricksError::NoScript);
    }
    let mut temporary = dest.as_os_str().to_owned();
    temporary.push(".new");
    let temporary = PathBuf::from(temporary);
    let placed = fs::copy(script, &temporary)
        .and_then(|_| fs::set_permissions(&temporary, fs::Permissions::from_mode(0o755)))
        .and_then(|()| File::open(&temporary)?.sync_all())
        .and_then(|()| fs::rename(&temporary, dest));
    if placed.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    placed.map_err(io_error(dest))
}

/// Every verb of `winetricks list-all`, with its category.
pub fn verbs(
    bash: &Path,
    script: &Path,
    env: &[(String, String)],
) -> Result<Vec<Verb>, WinetricksError> {
    let mut command = Command::new(bash);
    command
        .arg(script)
        .arg("list-all")
        .env_clear()
        .envs(env.iter().map(|(name, value)| (name, value)));
    let limits = Limits {
        timeout: LIST_TIMEOUT,
        max_output: 1 << 20,
    };
    let output = child::run(command, limits, None, &mut || true)?;
    if !output.status.success() {
        return Err(WinetricksError::Failed(output.stderr_tail()));
    }
    Ok(parse_verbs(&String::from_utf8_lossy(&output.stdout)))
}

/// Reads `===== <category> =====` headings and `<verb>  <title>` lines.
pub fn parse_verbs(text: &str) -> Vec<Verb> {
    let mut category = String::new();
    let mut verbs = Vec::new();
    for line in text.lines() {
        let line = line.trim_end();
        if let Some(heading) = line
            .strip_prefix("=====")
            .and_then(|rest| rest.strip_suffix("====="))
        {
            category = heading.trim().to_owned();
            continue;
        }
        let mut parts = line.splitn(2, char::is_whitespace);
        let (Some(name), Some(title)) = (parts.next(), parts.next()) else {
            continue;
        };
        if category.is_empty() || !plain(name) {
            continue;
        }
        verbs.push(Verb {
            name: name.to_owned(),
            title: title.trim().to_owned(),
            category: category.clone(),
        });
    }
    verbs
}

/// Runs `verb` unattended in `sandbox`, which also sees the script and
/// `cache` (winetricks' download cache, in place of `~/.cache/winetricks`)
/// and has the network for its downloads; `env` is the prefix's
/// (`prefix_env`).
pub fn run(
    sandbox: Sandbox,
    bash: &Path,
    script: &Path,
    cache: &Path,
    verb: &str,
    env: &[(String, String)],
    cancel: &CancellationToken,
) -> Result<(), WinetricksError> {
    if !plain(verb) {
        return Err(WinetricksError::BadName(verb.to_owned()));
    }
    fs::create_dir_all(cache).map_err(io_error(cache))?;
    let sandbox = sandbox
        .with_read_only(script)
        .with_writable(cache)
        .with_network();
    let mut env = env.to_vec();
    env.retain(|(name, _)| name != "W_CACHE");
    env.push(("W_CACHE".to_owned(), cache.to_string_lossy().into_owned()));
    let inner = [
        bash.as_os_str().to_owned(),
        script.as_os_str().to_owned(),
        "-q".into(),
        verb.into(),
    ];
    let cwd = env
        .iter()
        .find(|(name, _)| name == "WINEPREFIX")
        .map_or_else(|| Path::new("/").to_owned(), |(_, prefix)| prefix.into());
    let command = sandbox.command(&[], &inner, &env, &cwd)?;
    let limits = Limits {
        timeout: VERB_TIMEOUT,
        max_output: 256 * 1024,
    };
    let output = child::run(command, limits, Some(cancel), &mut || true)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(WinetricksError::Failed(output.stderr_tail()))
    }
}
