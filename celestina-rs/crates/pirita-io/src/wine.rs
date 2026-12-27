//! Asks a runner's `wine` for its version (cached by path and time) and
//! imports registry edits into a prefix with `regedit`.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, SystemTime};

use pirita_core::launch::{reg_file, RegEdit};
use pirita_core::version::WineVersion;

use super::child::{self, ChildError, Limits};
use super::sandbox::{Sandbox, SandboxError};

pub const VERSION_TIMEOUT: Duration = Duration::from_secs(5);
pub const REGEDIT_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, thiserror::Error)]
pub enum WineError {
    #[error(transparent)]
    Child(#[from] ChildError),
    #[error("{program} failed: {message}")]
    Failed { program: PathBuf, message: String },
    #[error("{0:?} is not a Wine version")]
    Unparsed(String),
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error(transparent)]
    Sandbox(#[from] SandboxError),
}

type Cache = Mutex<HashMap<(PathBuf, SystemTime), WineVersion>>;

fn cache() -> &'static Cache {
    static CACHE: OnceLock<Cache> = OnceLock::new();
    CACHE.get_or_init(Cache::default)
}

/// `wine --version`, asked once per binary and modification time.
pub fn version(wine: &Path) -> Result<WineVersion, WineError> {
    version_within(wine, VERSION_TIMEOUT)
}

/// [`version`] with the caller's deadline.
pub fn version_within(wine: &Path, timeout: Duration) -> Result<WineVersion, WineError> {
    let modified = fs::metadata(wine)
        .and_then(|data| data.modified())
        .map_err(|source| WineError::Io {
            path: wine.to_owned(),
            source,
        })?;
    let key = (wine.to_owned(), modified);
    if let Some(known) = cache()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key)
    {
        return Ok(known.clone());
    }
    let mut command = Command::new(wine);
    command.arg("--version").env_clear();
    let limits = Limits {
        timeout,
        max_output: 4096,
    };
    let output = child::run(command, limits, None, &mut || true)?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    if !output.status.success() {
        return Err(WineError::Failed {
            program: wine.to_owned(),
            message: output.stderr_tail(),
        });
    }
    let parsed = WineVersion::parse(&text).map_err(|_| WineError::Unparsed(text))?;
    cache()
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .insert(key, parsed.clone());
    Ok(parsed)
}

/// Imports `edits` into the prefix `env` names (`WINEPREFIX` and the rest of
/// `prefix_env`), through a `.reg` file written in the prefix and removed
/// afterwards.
pub fn reg_import(
    sandbox: &Sandbox,
    wine: &Path,
    env: &[(String, String)],
    prefix: &Path,
    edits: &[RegEdit],
    keep_going: &mut dyn FnMut() -> bool,
) -> Result<(), WineError> {
    let file = prefix.join("pirita-registry.reg");
    fs::write(&file, reg_file(edits)).map_err(|source| WineError::Io {
        path: file.clone(),
        source,
    })?;
    let inner = [
        wine.as_os_str().to_owned(),
        "regedit".into(),
        "/S".into(),
        file.as_os_str().to_owned(),
    ];
    let command = match sandbox.command(&[], &inner, env, prefix) {
        Ok(command) => command,
        Err(error) => {
            let _ = fs::remove_file(&file);
            return Err(WineError::Sandbox(error));
        }
    };
    let limits = Limits {
        timeout: REGEDIT_TIMEOUT,
        max_output: 64 * 1024,
    };
    let result = child::run(command, limits, None, keep_going);
    let _ = fs::remove_file(&file);
    let output = result?;
    if output.status.success() {
        Ok(())
    } else {
        Err(WineError::Failed {
            program: wine.to_owned(),
            message: output.stderr_tail(),
        })
    }
}
