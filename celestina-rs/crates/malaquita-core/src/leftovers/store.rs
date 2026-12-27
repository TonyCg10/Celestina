//! What Malaquita keeps between runs: the last inventory Calisto gave, for when it does not
//! answer, and the permissions that could not be withdrawn.

use std::{
    io::{self, Read, Write},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, PoisonError,
    },
};

use calisto_client::footprint::{Footprint, MAX_FOOTPRINT_ITEMS};
use serde::{Deserialize, Serialize};

/// Largest state file read.
const MAX_BYTES: u64 = 8 * 1024 * 1024;

/// The state file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub footprint: Footprint,
    /// Profiles whose handed files are still readable by a removed `AppImage`.
    #[serde(default)]
    pub withdrawals: Vec<String>,
}

/// The state at `path`; empty when there is none or it cannot be read.
#[must_use]
pub fn load(path: &Path) -> State {
    let mut bytes = Vec::new();
    let read =
        std::fs::File::open(path).and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes));
    if read.is_err() || bytes.len() as u64 > MAX_BYTES {
        return State::default();
    }
    let mut state: State = serde_json::from_slice(&bytes).unwrap_or_default();
    state.footprint.items.truncate(MAX_FOOTPRINT_ITEMS);
    state
}

/// Writes `state` at `path`, readable only by its owner, never half written.
///
/// # Errors
/// The folder or the file could not be written.
pub fn save(path: &Path, state: &State) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
    }
    static SERIAL: AtomicU64 = AtomicU64::new(0);
    let part = path.with_extension(format!(
        "part-{}-{}",
        std::process::id(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&part)?;
    file.write_all(&serde_json::to_vec(state).map_err(io::Error::other)?)?;
    file.sync_all()?;
    std::fs::rename(&part, path)
}

/// Loads, changes and saves the state at `path` as one step: two threads never lose each
/// other's change.
///
/// # Errors
/// The file could not be written.
pub fn update(path: &Path, change: &dyn Fn(&mut State)) -> io::Result<()> {
    static LOCK: Mutex<()> = Mutex::new(());
    let _held = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let mut state = load(path);
    change(&mut state);
    save(path, &state)
}
