//! The person's scripts before and after a game: run outside the sandbox,
//! and refused when an isolated game could change them.

use std::collections::VecDeque;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use pirita_core::sandbox::{check_folder, FolderRefusal};
use pirita_core::store;
use pirita_core::{resolve, Effective, ScriptFault};

use crate::child;
use crate::native::{is_executable, read_head, NATIVE_HOME};
use crate::paths::Dirs;

/// How long the watcher waits for a script.
pub const LIMIT: Duration = Duration::from_secs(60);
const POLL: Duration = Duration::from_millis(50);
/// The kernel's own bound on the links of one lookup.
const MAX_LINKS: usize = 40;
/// Manifests read per root.
const MAX_HOMES: usize = 1024;
/// Bytes of the record of writable folders.
const MAX_RECORD: u64 = 4 * 1024 * 1024;
/// The watcher's launch token: a script carrying it would count as the game.
const TOKEN_VARIABLE: &str = "PIRITA_RUN";

/// One script to run.
#[derive(Clone, Copy, Debug)]
pub struct Call<'a> {
    pub script: &'a Path,
    /// The program's name and folder, which the script is told.
    pub program: &'a str,
    pub folder: &'a Path,
    /// The host's environment.
    pub env: &'a [(String, String)],
}

/// What happens to a script that runs past the wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtLimit {
    /// Its process group is killed and it counts as failed.
    Kill,
    /// It is left running.
    Leave,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done,
    Failed(ScriptFault),
    Cancelled,
    /// Past the wait, under [`AtLimit::Leave`].
    StillRunning,
}

/// Runs a script in its own process group and waits for it. What it leaves
/// running is not touched unless it is killed; it gets no pipes, so nothing
/// it leaves can hold the caller.
pub fn run(
    call: Call<'_>,
    limit: Duration,
    at_limit: AtLimit,
    cancelled: &mut dyn FnMut() -> bool,
) -> Outcome {
    let failed = |error: io::Error| {
        eprintln!("pirita: script {}: {error}", call.script.display());
        Outcome::Failed(ScriptFault::Spawn)
    };
    let head = match read_head(call.script) {
        Ok(head) => head,
        Err(error) => return failed(error),
    };
    let shell = call
        .script
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("sh"))
        && !(is_executable(call.script) && head.starts_with(b"#!"));
    let mut command = if shell {
        let mut command = Command::new("bash");
        command.arg("--").arg(call.script);
        command
    } else {
        Command::new(call.script)
    };
    command
        .env_clear()
        .envs(
            call.env
                .iter()
                .filter(|(name, _)| name != TOKEN_VARIABLE)
                .map(|(name, value)| (name, value)),
        )
        .env("PIRITA_PROGRAM", call.program)
        .env("PIRITA_FOLDER", call.folder)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    if let Some(folder) = call.script.parent() {
        command.current_dir(folder);
    }
    let mut running = match child::spawn(&mut command, call.script) {
        Ok(running) => running,
        Err(error) => {
            eprintln!("pirita: script: {error}");
            return Outcome::Failed(ScriptFault::Spawn);
        }
    };
    let start = Instant::now();
    loop {
        match running.try_wait() {
            Ok(Some(status)) => return ended(status),
            Ok(None) => {}
            Err(error) => {
                child::stop(&mut running);
                return failed(error);
            }
        }
        if cancelled() {
            child::stop(&mut running);
            return Outcome::Cancelled;
        }
        if start.elapsed() >= limit {
            return match at_limit {
                AtLimit::Kill => {
                    child::stop(&mut running);
                    Outcome::Failed(ScriptFault::TimedOut)
                }
                AtLimit::Leave => Outcome::StillRunning,
            };
        }
        thread::sleep(POLL);
    }
}

fn ended(status: ExitStatus) -> Outcome {
    match status.code() {
        Some(0) => Outcome::Done,
        Some(code) => Outcome::Failed(ScriptFault::Exit(code)),
        None => Outcome::Failed(ScriptFault::Signal),
    }
}

/// Whether a game that may write `places` could change what `script` runs.
pub fn writable_by_game(script: &Path, places: &[PathBuf]) -> bool {
    checked(script, places).is_none()
}

/// The real file `script` leads to, when no name looked up on the way (a
/// link, a folder, the file, `..` included) sits in a folder of `places`:
/// there the game could replace it. `None` also for a path that cannot be
/// followed. Run the returned path, not the given one.
pub fn checked(script: &Path, places: &[PathBuf]) -> Option<PathBuf> {
    let places: Vec<PathBuf> = places
        .iter()
        .filter_map(|place| walk(place, &mut |_| true))
        .collect();
    // By inode too: a bind mount or a case-blind filesystem gives a folder a
    // second name.
    let inodes: Vec<(u64, u64)> = places.iter().filter_map(|place| inode(place)).collect();
    walk(script, &mut |folder| {
        !folder.ancestors().any(|above| {
            places.iter().any(|place| place == above)
                || inode(above).is_some_and(|found| inodes.contains(&found))
        })
    })
}

fn inode(path: &Path) -> Option<(u64, u64)> {
    fs::metadata(path).ok().map(|meta| (meta.dev(), meta.ino()))
}

/// Follows `path` as the kernel would, asking `allowed` about the real folder
/// each name is looked up in; a missing name is kept as written.
fn walk(path: &Path, allowed: &mut dyn FnMut(&Path) -> bool) -> Option<PathBuf> {
    fn names(path: &Path) -> impl DoubleEndedIterator<Item = OsString> + '_ {
        path.components()
            .filter(|part| matches!(part, Component::Normal(_) | Component::ParentDir))
            .map(|part| part.as_os_str().to_owned())
    }
    if !path.is_absolute() {
        return None;
    }
    let mut left: VecDeque<OsString> = names(path).collect();
    let mut at = PathBuf::from("/");
    let mut links = 0;
    while let Some(name) = left.pop_front() {
        if name == ".." {
            at.pop();
            continue;
        }
        if !allowed(&at) {
            return None;
        }
        let next = at.join(name);
        match fs::symlink_metadata(&next) {
            Ok(meta) if meta.file_type().is_symlink() => {
                links += 1;
                if links > MAX_LINKS {
                    return None;
                }
                let target = fs::read_link(&next).ok()?;
                if target.is_absolute() {
                    at = PathBuf::from("/");
                }
                for name in names(&target).rev() {
                    left.push_front(name);
                }
            }
            Ok(_) => at = next,
            Err(error)
                if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) =>
            {
                at = next;
            }
            Err(_) => return None,
        }
    }
    Some(at)
}

/// Where every folder a sandbox ever bound writable is kept, outside all of
/// them: a game can leave a link that widens one launch's binds, change a
/// script there and remove the link, so today's settings are not enough.
fn record_path(dirs: &Dirs) -> PathBuf {
    dirs.sessions.with_file_name("writable-folders")
}

/// The recorded folders, NUL-terminated; an unreadable or oversized record is
/// an error.
fn recorded(dirs: &Dirs) -> io::Result<Vec<PathBuf>> {
    let mut bytes = Vec::new();
    match File::open(record_path(dirs)) {
        Ok(file) => file.take(MAX_RECORD + 1).read_to_end(&mut bytes)?,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    if bytes.len() as u64 > MAX_RECORD {
        return Err(io::Error::other("the record of writable folders is full"));
    }
    Ok(bytes
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .map(|path| PathBuf::from(OsStr::from_bytes(path)))
        .collect())
}

/// Adds the folders a sandbox is about to bind writable.
pub(crate) fn record_writable(dirs: &Dirs, folders: &[&Path]) -> io::Result<()> {
    let known = recorded(dirs)?;
    let mut new = Vec::new();
    for folder in folders {
        if !known.iter().any(|old| old == folder) {
            new.extend_from_slice(folder.as_os_str().as_bytes());
            new.push(0);
        }
    }
    if new.is_empty() {
        return Ok(());
    }
    let path = record_path(dirs);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    // One write in append mode: watchers do not cut each other's lines.
    OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)?
        .write_all(&new)
}

/// Every folder an isolated game of the library may write, or could once: the
/// record, Pirita's data (the prefixes) and runtime folders, and each isolated
/// program's shared and own folders, by the sandbox's rules. All programs, not
/// only the one starting: another game could change the script too. An
/// unreadable record makes it `/`, which refuses every script.
pub fn writable_places(dirs: &Dirs, home: &Path, runtime: Option<&Path>) -> Vec<PathBuf> {
    let mut places = vec![dirs.data()];
    places.extend(runtime.map(|runtime| runtime.join("pirita")));
    match recorded(dirs) {
        Ok(folders) => places.extend(folders),
        Err(error) => {
            eprintln!("pirita: writable folders: {error}");
            places.push(PathBuf::from("/"));
        }
    }
    let data = dirs.data();
    // A folder the rules refuse is never bound; a missing one may appear.
    let shared = |folder: &Path| match check_folder(folder, home, &data) {
        Ok(real) => Some(real),
        Err(FolderRefusal::Missing) => Some(folder.to_owned()),
        Err(_) => None,
    };
    let folders = |settings: &Effective| -> Vec<PathBuf> {
        settings
            .folders
            .iter()
            .filter(|folder| folder.writable)
            .filter_map(|folder| shared(&folder.path))
            .collect()
    };
    for root in [&dirs.bottles, &dirs.loose] {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten().take(MAX_HOMES) {
            let dir = entry.path();
            let Ok(file) = store::load(&dir.join("pirita.toml")) else {
                continue;
            };
            // Either may be a link to another disk; the environment's tools
            // write them too.
            places.push(dir.join("prefix"));
            places.push(dir.join(NATIVE_HOME));
            // The environment's own tools (an installer) run with these.
            if file.bottle.base.isolate {
                places.extend(folders(&file.bottle.base));
            }
            for program in &file.programs {
                let effective = resolve(&file.bottle.base, &program.settings);
                if !effective.isolate {
                    continue;
                }
                places.extend(folders(&effective));
                let real = fs::canonicalize(&program.exe).ok();
                let own = [
                    program.exe.parent(),
                    real.as_deref().and_then(Path::parent),
                    program.cwd.as_deref(),
                ];
                places.extend(own.into_iter().flatten().filter_map(shared));
            }
        }
    }
    places
}
