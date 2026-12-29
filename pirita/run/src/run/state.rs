//! Which programs a watcher is playing or holding paused, for the window:
//! one small file per watcher under `$XDG_RUNTIME_DIR/pirita/live/`. A
//! watcher whose sandbox could not start leaves `failed <kind>` there.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pirita_core::ids::ProgramId;

/// Watchers read per listing.
pub const MAX_ENTRIES: usize = 256;
const MAX_FILE: u64 = 64;
const MAX_CMDLINE: u64 = 4096;
const LOCK_POLL: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveState {
    /// Launched, with no window yet.
    Starting,
    Running,
    /// Melibea's id of the suspended window, when the watcher learnt it.
    Paused {
        window_id: Option<u64>,
    },
}

impl LiveState {
    /// The file's line; `window` is the running game's, when it was seen.
    fn line(self, window: Option<u64>) -> String {
        let pid = std::process::id();
        match self {
            Self::Starting => format!("starting {pid}\n"),
            Self::Running => match window {
                Some(window) => format!("running {pid} {window}\n"),
                None => format!("running {pid}\n"),
            },
            Self::Paused {
                window_id: Some(id),
            } => format!("paused {pid} {id}\n"),
            Self::Paused { window_id: None } => format!("paused {pid}\n"),
        }
    }
}

pub use pirita_core::activity::Failure;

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
        .and_then(|()| fs::write(&temporary, format!("failed {}\n", failure.words())))
        .and_then(|()| fs::rename(&temporary, &path));
    if let Err(error) = written {
        let _ = fs::remove_file(&temporary);
        eprintln!("pirita: failure not written: {error}");
    }
}

/// Every failure left by a watcher. A file stays until the program's next
/// start ([`clear_failure`]): the window and the layer both read it.
pub fn read_failures(runtime_dir: &Path) -> BTreeMap<ProgramId, Failure> {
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
        if let Some(failure) = failure_in(&entry.path()) {
            found.insert(id, failure);
        }
    }
    found
}

fn failure_in(path: &Path) -> Option<Failure> {
    let bytes = read_bounded(path, MAX_FILE)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut words = text.split_whitespace();
    (words.next() == Some("failed"))
        .then(|| Failure::from_words(words))
        .flatten()
}

/// Forgets why `id` did not open, before it is started again. A live
/// watcher's file is left alone.
pub fn clear_failure(runtime_dir: &Path, id: &ProgramId) {
    if !id.is_file_name() {
        return;
    }
    let path = live_dir(runtime_dir).join(&id.0);
    if failure_in(&path).is_some() {
        let _ = fs::remove_file(path);
    }
}

/// The niri window of the game of `id`, as its watcher marked it.
pub fn window_of(runtime_dir: &Path, id: &ProgramId) -> Option<u64> {
    if !id.is_file_name() {
        return None;
    }
    let bytes = read_bounded(&live_dir(runtime_dir).join(&id.0), MAX_FILE)?;
    let text = String::from_utf8_lossy(&bytes);
    let mut words = text.split_whitespace();
    match words.next()? {
        "running" | "paused" => words.nth(1)?.parse().ok(),
        _ => None,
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

/// Locks `id` while its after script runs, so a new start does not overlap it;
/// `None` when `cancelled` says so. A wait past `limit` goes on unlocked.
pub fn lock_scripts(
    runtime_dir: &Path,
    id: &ProgramId,
    limit: Duration,
    cancelled: &mut dyn FnMut() -> bool,
) -> Option<Option<File>> {
    if !id.is_file_name() {
        return Some(None);
    }
    let dir = live_dir(runtime_dir);
    let file = fs::create_dir_all(&dir).and_then(|()| {
        File::options()
            .append(true)
            .create(true)
            .open(dir.join(format!("{}.scripts.lock", id.0)))
    });
    let Ok(file) = file else {
        return Some(None);
    };
    let start = Instant::now();
    while file.try_lock().is_err() {
        if cancelled() {
            return None;
        }
        if start.elapsed() >= limit {
            return Some(None);
        }
        std::thread::sleep(LOCK_POLL);
    }
    Some(Some(file))
}

/// The empty file that makes the next watcher of `id` skip its before script.
fn skip_path(runtime_dir: &Path, id: &ProgramId) -> PathBuf {
    live_dir(runtime_dir).join(format!("{}.skip-script", id.0))
}

/// Says whether the next start of `id` runs without its before script; a
/// request left by a start that never ran is replaced.
pub fn set_skip_before_script(
    runtime_dir: &Path,
    id: &ProgramId,
    skip: bool,
) -> std::io::Result<()> {
    if !id.is_file_name() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    let path = skip_path(runtime_dir, id);
    if skip {
        fs::create_dir_all(live_dir(runtime_dir))?;
        return fs::write(path, b"");
    }
    match fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Whether this start skips the before script; the request is consumed.
pub fn take_skip_before_script(runtime_dir: &Path, id: &ProgramId) -> bool {
    id.is_file_name() && fs::remove_file(skip_path(runtime_dir, id)).is_ok()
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
    /// The game's first window.
    window: Option<u64>,
}

impl Marker {
    pub fn new(runtime_dir: Option<&Path>, id: &ProgramId) -> Self {
        let runtime_dir = runtime_dir.filter(|_| id.is_file_name());
        Self {
            path: runtime_dir.map(|runtime| live_dir(runtime).join(&id.0)),
            runtime_dir: runtime_dir.map(Path::to_path_buf),
            id: id.clone(),
            last: None,
            window: None,
        }
    }

    /// Whether a window left `ask` since the last call; the request is
    /// consumed.
    pub fn take(&self, ask: Ask) -> bool {
        self.runtime_dir
            .as_ref()
            .is_some_and(|runtime| fs::remove_file(ask_path(runtime, &self.id, ask)).is_ok())
    }

    /// The game's window, written with the next change of state.
    pub fn set_window(&mut self, window: Option<u64>) {
        self.window = window;
    }

    /// Whether a window asked to cancel, without consuming the request.
    pub fn cancel_asked(&self) -> bool {
        self.runtime_dir
            .as_ref()
            .is_some_and(|runtime| ask_path(runtime, &self.id, Ask::Close).exists())
    }

    /// Leaves `failure` in place of the live state; it outlives the watcher.
    pub fn fail(&mut self, failure: Failure) {
        if let Some(path) = self.path.take() {
            replace(&path, &format!("failed {}\n", failure.words()));
        }
    }

    /// Removes what an earlier watcher of the same program left unanswered.
    pub fn drop_asks(&self) {
        for ask in [Ask::Resume, Ask::Close] {
            self.take(ask);
        }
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
        replace(path, &state.line(self.window));
    }
}

/// Writes `text` over `path` at once. Best effort.
fn replace(path: &Path, text: &str) {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".new");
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
            Some("starting") => LiveState::Starting,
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
