//! Which programs a watcher is playing or holding paused, for the window:
//! one small file per watcher under `$XDG_RUNTIME_DIR/pirita/live/`. A
//! watcher whose sandbox could not start leaves `failed <kind>` there.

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

/// Why an isolated program did not start; the window names it in Spanish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// `bwrap` is not installed.
    NoBwrap,
    /// `bwrap` did not start, or ended before the program appeared.
    Start,
    /// GameMode's D-Bus proxy did not start.
    Bus,
}

impl Failure {
    fn word(self) -> &'static str {
        match self {
            Self::NoBwrap => "bwrap",
            Self::Start => "start",
            Self::Bus => "bus",
        }
    }

    fn from_word(word: &str) -> Option<Self> {
        [Self::NoBwrap, Self::Start, Self::Bus]
            .into_iter()
            .find(|failure| failure.word() == word)
    }
}

/// Leaves `failure` as the state of `id`. It outlives the watcher: the
/// program's next start overwrites it, or the window removes it once shown
/// ([`take_failures`]). Best effort.
pub fn write_failure(runtime_dir: &Path, id: &ProgramId, failure: Failure) {
    write_failure_in(runtime_dir, Path::new("/proc"), id, failure);
}

/// [`write_failure`] with the process table at `proc_root`. A live watcher
/// of the same program (a second start that failed) keeps its state.
pub fn write_failure_in(runtime_dir: &Path, proc_root: &Path, id: &ProgramId, failure: Failure) {
    if !id.is_file_name() || read_all(runtime_dir, proc_root).contains_key(id) {
        return;
    }
    let path = live_dir(runtime_dir).join(&id.0);
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".new");
    let written = fs::create_dir_all(live_dir(runtime_dir))
        .and_then(|()| fs::write(&temporary, format!("failed {}\n", failure.word())))
        .and_then(|()| fs::rename(&temporary, &path));
    if let Err(error) = written {
        let _ = fs::remove_file(&temporary);
        eprintln!("pirita: failure not written: {error}");
    }
}

/// Every failure left by a watcher, each file removed once read: the window
/// keeps showing it until the program starts again.
pub fn take_failures(runtime_dir: &Path) -> BTreeMap<ProgramId, Failure> {
    let mut found = BTreeMap::new();
    let Ok(entries) = fs::read_dir(live_dir(runtime_dir)) else {
        return found;
    };
    for entry in entries.flatten().take(MAX_ENTRIES) {
        let Some(id) = entry
            .file_name()
            .to_str()
            .map(|name| ProgramId(name.to_owned()))
        else {
            continue;
        };
        if !id.is_file_name() {
            continue;
        }
        // Only a failure is claimed: a live state is never moved.
        let failed =
            read_bounded(&entry.path(), MAX_FILE).is_some_and(|b| b.starts_with(b"failed "));
        if !failed {
            continue;
        }
        // Claimed by a rename first, so a start that rewrites the file in
        // the meantime is never removed: its new file takes the name again.
        let claimed = live_dir(runtime_dir).join(format!(".taken-{}-{}", std::process::id(), id.0));
        if fs::rename(entry.path(), &claimed).is_err() {
            continue;
        }
        let failure = read_bounded(&claimed, MAX_FILE).and_then(|bytes| {
            let text = String::from_utf8_lossy(&bytes);
            let mut words = text.split_whitespace();
            (words.next() == Some("failed"))
                .then(|| words.next().and_then(Failure::from_word))
                .flatten()
        });
        match failure {
            Some(failure) => {
                found.insert(id, failure);
            }
            // A live state: back under its name, unless a newer one is there.
            None => {
                let _ = fs::hard_link(&claimed, entry.path());
            }
        }
        let _ = fs::remove_file(&claimed);
    }
    found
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
    pub fn pause_state(&self) -> pirita_io::watch::pause::PauseState {
        match self.last {
            Some(LiveState::Paused { window_id }) => {
                pirita_io::watch::pause::PauseState::Paused { window_id }
            }
            _ => pirita_io::watch::pause::PauseState::Running,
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

/// The program paused last among all watchers: its live file is rewritten
/// when the state changes, so the newest paused file is the last pause.
pub fn last_paused(runtime_dir: &Path, proc_root: &Path) -> Option<ProgramId> {
    read_all(runtime_dir, proc_root)
        .into_iter()
        .filter(|(_, state)| matches!(state, LiveState::Paused { .. }))
        .max_by_key(|(id, _)| {
            fs::metadata(live_dir(runtime_dir).join(&id.0))
                .and_then(|meta| meta.modified())
                .ok()
        })
        .map(|(id, _)| id)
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
