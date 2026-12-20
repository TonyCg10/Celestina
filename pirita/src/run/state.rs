//! Which programs a watcher is playing or holding paused, for the window:
//! one small file per watcher under `$XDG_RUNTIME_DIR/pirita/live/`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use pirita_core::ids::ProgramId;

/// Watchers read per listing.
pub const MAX_ENTRIES: usize = 256;
const MAX_FILE: u64 = 64;
const MAX_CMDLINE: u64 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveState {
    Running,
    /// Melibea's id of the suspended window, when the watcher learnt it.
    Paused {
        window_id: Option<u64>,
    },
}

impl LiveState {
    fn line(self) -> String {
        let pid = std::process::id();
        match self {
            Self::Running => format!("running {pid}\n"),
            Self::Paused {
                window_id: Some(id),
            } => format!("paused {pid} {id}\n"),
            Self::Paused { window_id: None } => format!("paused {pid}\n"),
        }
    }
}

/// What a window can ask the watcher of a game, as the control centre's
/// buttons do: `"Seguir"` and `"Cerrar el juego"`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Resume,
    Close,
}

impl Ask {
    fn suffix(self) -> &'static str {
        match self {
            Self::Resume => "resume",
            Self::Close => "close",
        }
    }
}

/// The empty file that carries `ask` for the watcher of `id`.
fn ask_path(runtime_dir: &Path, id: &ProgramId, ask: Ask) -> PathBuf {
    live_dir(runtime_dir).join(format!("{}.{}", id.0, ask.suffix()))
}

/// Leaves `ask` for the watcher of `id`; it acts on it within a scan.
pub fn request(runtime_dir: &Path, id: &ProgramId, ask: Ask) -> std::io::Result<()> {
    if !id.is_file_name() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    fs::write(ask_path(runtime_dir, id, ask), b"")
}

/// `$XDG_RUNTIME_DIR/pirita/live`.
pub fn live_dir(runtime_dir: &Path) -> PathBuf {
    runtime_dir.join("pirita").join("live")
}

/// The watcher's own file: written on every change of state, removed when
/// the marker is dropped.
#[derive(Debug)]
pub struct Marker {
    path: Option<PathBuf>,
    runtime_dir: Option<PathBuf>,
    id: ProgramId,
    last: Option<LiveState>,
}

impl Marker {
    pub fn new(runtime_dir: Option<&Path>, id: &ProgramId) -> Self {
        let runtime_dir = runtime_dir.filter(|_| id.is_file_name());
        Self {
            path: runtime_dir.map(|runtime| live_dir(runtime).join(&id.0)),
            runtime_dir: runtime_dir.map(Path::to_path_buf),
            id: id.clone(),
            last: None,
        }
    }

    /// Whether a window left `ask` since the last call; the request is
    /// consumed.
    pub fn take(&self, ask: Ask) -> bool {
        self.runtime_dir
            .as_ref()
            .is_some_and(|runtime| fs::remove_file(ask_path(runtime, &self.id, ask)).is_ok())
    }

    /// The game's state as last published.
    pub fn pause_state(&self) -> super::pause::PauseState {
        match self.last {
            Some(LiveState::Paused { window_id }) => super::pause::PauseState::Paused { window_id },
            _ => super::pause::PauseState::Running,
        }
    }

    /// Best effort: a window that cannot read it shows the program idle.
    pub fn set(&mut self, state: LiveState) {
        if self.last == Some(state) {
            return;
        }
        self.last = Some(state);
        let Some(path) = &self.path else {
            return;
        };
        let mut temporary = path.as_os_str().to_owned();
        temporary.push(".new");
        let text = state.line();
        let written = path
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| fs::write(&temporary, text))
            .and_then(|()| fs::rename(&temporary, path));
        if let Err(error) = written {
            let _ = fs::remove_file(&temporary);
            eprintln!("pirita: live state not written: {error}");
        }
    }
}

impl Drop for Marker {
    fn drop(&mut self) {
        if let Some(path) = &self.path {
            let _ = fs::remove_file(path);
        }
        if let Some(runtime) = &self.runtime_dir {
            for ask in [Ask::Resume, Ask::Close] {
                let _ = fs::remove_file(ask_path(runtime, &self.id, ask));
            }
        }
    }
}

/// Every program a live watcher marked. A file whose pid is gone, or is no
/// longer a `pirita --run`, is a crashed watcher's and is skipped.
pub fn read_all(runtime_dir: &Path, proc_root: &Path) -> BTreeMap<ProgramId, LiveState> {
    let mut found = BTreeMap::new();
    let Ok(entries) = fs::read_dir(live_dir(runtime_dir)) else {
        return found;
    };
    for entry in entries.flatten().take(MAX_ENTRIES) {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let id = ProgramId(name);
        if !id.is_file_name() {
            continue;
        }
        let Some(text) = read_bounded(&entry.path(), MAX_FILE) else {
            continue;
        };
        let text = String::from_utf8_lossy(&text);
        let mut words = text.split_whitespace();
        let word = words.next();
        let Some(pid) = words.next().and_then(|pid| pid.parse::<u32>().ok()) else {
            continue;
        };
        let state = match word {
            Some("running") => LiveState::Running,
            Some("paused") => LiveState::Paused {
                window_id: words.next().and_then(|id| id.parse().ok()),
            },
            _ => continue,
        };
        let alive = read_bounded(
            &proc_root.join(pid.to_string()).join("cmdline"),
            MAX_CMDLINE,
        )
        .is_some_and(|cmdline| cmdline.split(|b| *b == 0).any(|arg| arg == b"--run"));
        if alive {
            found.insert(id, state);
        }
    }
    found
}

fn read_bounded(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(limit)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(bytes)
}
