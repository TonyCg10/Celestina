//! The fallback copies of the forked niri: what `celestina-niri-session` can
//! start (`niri`, `niri.prev`), the hand-made `niri.pre-*` copies, whether the
//! fallback is installed and running, and the three writes: choose and pin the
//! backup, unpin it, delete an old copy. Nothing here needs root.

use std::{
    fs, io,
    os::unix::fs::MetadataExt as _,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime},
};

use crate::process;

const CURRENT: &str = "niri";
const PREVIOUS: &str = "niri.prev";
const OLD_PREFIX: &str = "niri.pre-";
const SUPERVISOR: &str = "celestina-niri-session";
/// The flag the supervisor reads before it replaces `niri.prev`.
const PIN: &str = "respaldo-fijo";
const STOCK: &str = "/usr/bin/niri";

/// The longest a read of the system waits.
const DEADLINE: Duration = Duration::from_secs(5);

#[derive(Clone, Debug)]
pub struct Paths {
    /// `~/.local/lib/celestina`.
    pub lib: PathBuf,
    /// `$XDG_STATE_HOME/celestina`.
    pub state: PathBuf,
    /// The user's drop-in of `niri.service`.
    pub dropin: PathBuf,
    /// The greeter's rescue entry.
    pub entry: PathBuf,
    /// The `pacman` hook.
    pub hook: PathBuf,
}

impl Paths {
    /// The installed paths of the person whose home is `home`.
    #[must_use]
    pub fn of(home: &Path, state_home: Option<&Path>) -> Paths {
        let state = state_home.map_or_else(|| home.join(".local/state"), Path::to_path_buf);
        Paths {
            lib: home.join(".local/lib/celestina"),
            state: state.join("celestina"),
            dropin: home.join(".config/systemd/user/niri.service.d/override.conf"),
            entry: PathBuf::from("/usr/share/wayland-sessions/rescate.desktop"),
            hook: PathBuf::from("/etc/pacman.d/hooks/95-celestina-libdisplay-info.hook"),
        }
    }
}

/// Why a copy does not say its version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    MissingLibrary(String),
    Other(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Copy {
    /// Which file this was when read: a command for it is refused if the
    /// name holds another one by then.
    pub id: CopyId,
    /// The file name inside [`Paths::lib`].
    pub name: String,
    /// Local time, `yyyy-mm-ddThh:mm`; empty when unknown.
    pub modified: String,
    pub size: u64,
    /// What `--version` prints in parentheses.
    pub version: Result<String, Problem>,
    /// Another name holds the same file: deleting this one frees nothing.
    pub shared: bool,
}

/// A file on disk, told apart from another one that takes its name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CopyId {
    pub device: u64,
    pub inode: u64,
    pub changed: Option<SystemTime>,
}

/// Which niri the supervisor has running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Running {
    Current,
    /// `niri` was installed again since this session started it.
    Replaced,
    Previous,
    Rescue,
}

/// What `niri.service` is doing now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Service {
    pub since: String,
    pub supervised: bool,
    pub running: Option<Running>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fallback {
    NotInstalled,
    /// Installed; `niri.service` did not say what it runs.
    Unknown,
    /// Installed; this session started without it.
    NextLogin {
        since: String,
    },
    Active {
        since: String,
        running: Running,
    },
}

/// The last time a niri failed at start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub at: String,
    pub code: i32,
    pub seconds: u64,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub fallback: Fallback,
    pub current: Option<Copy>,
    pub previous: Option<Copy>,
    /// The `niri.pre-*` copies, newest first.
    pub old: Vec<Copy>,
    /// `niri` and `niri.prev` are one file.
    pub same: bool,
    pub pinned: bool,
    /// The installed supervisor reads the pin.
    pub pin_honoured: bool,
    pub entry: bool,
    pub hook: bool,
    pub failure: Option<Failure>,
    /// The journal could not be read, so no failure proves nothing.
    pub failure_unread: bool,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not the name of a copy this can touch")]
    Name,
    #[error("the copy does not start")]
    Broken,
    #[error("the file changed since it was read")]
    Changed,
    #[error("could not {what}")]
    Io {
        what: &'static str,
        #[source]
        source: io::Error,
    },
}

fn io_error(what: &'static str) -> impl FnOnce(io::Error) -> Error {
    move |source| Error::Io { what, source }
}

/// The reads that run a process.
pub trait Probe: Send {
    fn service(&self) -> Option<Service>;
    fn version(&self, copy: &Path) -> Result<String, Problem>;
    /// Local time of `path`'s last change, `yyyy-mm-ddThh:mm`.
    fn modified(&self, path: &Path) -> String;
    /// The supervisor's and niri's error lines of `niri.service`, oldest
    /// first, each opening with a local ISO time; `None` when unreadable.
    fn journal(&self) -> Option<Vec<String>>;
}

pub struct Store<P: Probe> {
    paths: Paths,
    probe: P,
}

impl<P: Probe> Store<P> {
    pub fn new(paths: Paths, probe: P) -> Store<P> {
        Store { paths, probe }
    }

    pub fn snapshot(&mut self) -> Snapshot {
        let current = self.copy(CURRENT);
        let previous = self.copy(PREVIOUS);
        let mut names: Vec<String> = fs::read_dir(&self.paths.lib)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.starts_with(OLD_PREFIX))
            .collect();
        names.sort();
        let mut old: Vec<Copy> = names.iter().filter_map(|name| self.copy(name)).collect();
        old.sort_by(|a, b| b.modified.cmp(&a.modified));
        let supervisor = fs::read_to_string(self.paths.lib.join(SUPERVISOR));
        let journal = self.probe.journal();
        Snapshot {
            fallback: self.fallback(supervisor.is_ok()),
            current,
            previous,
            old,
            same: self.same_file(CURRENT, PREVIOUS),
            pinned: self.paths.state.join(PIN).exists(),
            pin_honoured: supervisor.is_ok_and(|script| script.contains(PIN)),
            entry: self.paths.entry.exists(),
            hook: self.paths.hook.exists(),
            failure_unread: journal.is_none(),
            failure: last_failure(&journal.unwrap_or_default()),
        }
    }

    /// Makes `name` (`niri` itself, or an old copy) the backup and pins it.
    /// The outgoing backup stays listed among the old copies.
    ///
    /// # Errors
    ///
    /// A name this does not touch, a file other than `seen`, a copy that does
    /// not start, or a write.
    pub fn use_as_backup(&mut self, name: &str, seen: CopyId) -> Result<(), Error> {
        if name != CURRENT && !is_old(name) {
            return Err(Error::Name);
        }
        let chosen = self.copy(name).ok_or(Error::Name)?;
        if chosen.id != seen {
            return Err(Error::Changed);
        }
        if chosen.version.is_err() {
            return Err(Error::Broken);
        }
        // Pinned first: the supervisor must not relink between the two writes.
        let was_pinned = self.paths.state.join(PIN).exists();
        fs::create_dir_all(&self.paths.state).map_err(io_error("create the state folder"))?;
        fs::write(self.paths.state.join(PIN), "").map_err(io_error("pin the backup"))?;
        let swapped = self.swap_backup(name, seen);
        if swapped.is_err() && !was_pinned {
            // The first failure is the one to report.
            let _ = self.unpin();
        }
        swapped
    }

    fn swap_backup(&mut self, name: &str, seen: CopyId) -> Result<(), Error> {
        if self.same_file(name, PREVIOUS) {
            return Ok(());
        }
        self.archive_previous()?;
        let lib = &self.paths.lib;
        let staged = lib.join(".niri.prev.new");
        match fs::remove_file(&staged) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                return Err(io_error("clear the staged copy")(error));
            }
            _ => {}
        }
        fs::hard_link(lib.join(name), &staged).map_err(io_error("link the chosen copy"))?;
        // What was linked is what gets checked: the name may have moved
        // while the version was read.
        if fs::symlink_metadata(&staged).ok().map(|meta| id_of(&meta)) != Some(seen) {
            fs::remove_file(&staged).map_err(io_error("clear the staged copy"))?;
            return Err(Error::Changed);
        }
        fs::rename(&staged, lib.join(PREVIOUS)).map_err(io_error("replace the backup"))
    }

    /// Lets the supervisor replace the backup again.
    ///
    /// # Errors
    ///
    /// The flag could not be removed.
    pub fn unpin(&mut self) -> Result<(), Error> {
        match fs::remove_file(self.paths.state.join(PIN)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                Err(io_error("unpin the backup")(error))
            }
            _ => Ok(()),
        }
    }

    /// Removes the old copy `name`, for good; the bytes it freed, `None` when
    /// another name keeps the file.
    ///
    /// # Errors
    ///
    /// Not an old copy (a link included), a file other than `seen`, or the
    /// removal failed.
    pub fn delete(&mut self, name: &str, seen: CopyId) -> Result<Option<u64>, Error> {
        let path = self.paths.lib.join(name);
        let meta = fs::symlink_metadata(&path)
            .ok()
            .filter(|meta| is_old(name) && meta.is_file())
            .ok_or(Error::Name)?;
        if id_of(&meta) != seen {
            return Err(Error::Changed);
        }
        fs::remove_file(path).map_err(io_error("delete the copy"))?;
        Ok((meta.nlink() == 1).then_some(meta.len()))
    }

    fn copy(&mut self, name: &str) -> Option<Copy> {
        let path = self.paths.lib.join(name);
        let meta = fs::symlink_metadata(&path).ok()?;
        if !meta.is_file() {
            return None;
        }
        Some(Copy {
            id: id_of(&meta),
            name: name.to_owned(),
            modified: self.probe.modified(&path),
            size: meta.len(),
            version: self.probe.version(&path),
            shared: meta.nlink() > 1,
        })
    }

    fn same_file(&self, a: &str, b: &str) -> bool {
        let id = |name: &str| {
            fs::symlink_metadata(self.paths.lib.join(name))
                .map(|meta| (meta.dev(), meta.ino()))
                .ok()
        };
        id(a).is_some_and(|left| id(b) == Some(left))
    }

    /// Gives the backup a `niri.pre-*` name, unless it has one already.
    fn archive_previous(&mut self) -> Result<(), Error> {
        let Some(previous) = self.copy(PREVIOUS) else {
            return Ok(());
        };
        let lib = self.paths.lib.clone();
        let listed = fs::read_dir(&lib)
            .map_err(io_error("list the copies"))?
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .any(|name| name.starts_with(OLD_PREFIX) && self.same_file(&name, PREVIOUS));
        if listed {
            return Ok(());
        }
        let commit = previous
            .version
            .ok()
            .and_then(|version| version.rsplit_once("-g").map(|(_, at)| at.to_owned()))
            .filter(|at| at.bytes().all(|byte| byte.is_ascii_alphanumeric()))
            .unwrap_or_else(|| "copia".to_owned());
        let date: String = previous
            .modified
            .chars()
            .take(10)
            .filter(char::is_ascii_digit)
            .collect();
        let base = format!("{OLD_PREFIX}{commit}-{date}");
        let mut target = lib.join(&base);
        let mut suffix = 2;
        while target.symlink_metadata().is_ok() {
            target = lib.join(format!("{base}-{suffix}"));
            suffix += 1;
        }
        fs::hard_link(lib.join(PREVIOUS), target).map_err(io_error("keep the outgoing backup"))
    }

    fn fallback(&self, has_supervisor: bool) -> Fallback {
        let wired = has_supervisor
            && fs::read_to_string(&self.paths.dropin).is_ok_and(|text| text.contains(SUPERVISOR));
        if !wired {
            return Fallback::NotInstalled;
        }
        match self.probe.service() {
            None => Fallback::Unknown,
            Some(Service {
                since,
                supervised: true,
                running,
            }) => Fallback::Active {
                since,
                running: running.unwrap_or(Running::Current),
            },
            Some(service) => Fallback::NextLogin {
                since: service.since,
            },
        }
    }
}

fn id_of(meta: &fs::Metadata) -> CopyId {
    CopyId {
        device: meta.dev(),
        inode: meta.ino(),
        changed: meta.modified().ok(),
    }
}

fn is_old(name: &str) -> bool {
    name.starts_with(OLD_PREFIX) && !name.contains('/')
}

/// `yyyy-mm-ddThh:mm` of a line that opens with a local ISO time.
fn stamp(line: &str) -> String {
    line.chars().take(16).collect()
}

fn last_failure(journal: &[String]) -> Option<Failure> {
    let mut error = None;
    let mut found = None;
    for line in journal {
        if line.contains("panicked") || line.contains("error while loading") {
            let text = line
                .split_once("]: ")
                .map_or(line.as_str(), |(_, text)| text);
            error = Some((stamp(line), text.to_owned()));
        } else if let Some((_, said)) = line.split_once("celestina-session: ") {
            if let Some((code, seconds)) = exit_of(said) {
                // The rescue line repeats the failure the previous copy was
                // started for: that one keeps its own error.
                let repeats = said.starts_with("rescue niri (code ")
                    && found
                        .as_ref()
                        .is_some_and(|last: &Failure| (last.code, last.seconds) == (code, seconds));
                if repeats {
                    error = None;
                    continue;
                }
                found = Some(Failure {
                    at: stamp(line),
                    code,
                    seconds,
                    error: error
                        .take()
                        .filter(|(at, _)| {
                            minutes_apart(at, &stamp(line)).is_some_and(|apart| apart <= 1)
                        })
                        .map(|(_, text)| text),
                });
            }
        }
    }
    found
}

/// The minutes between two stamps of one day: a panic older than that
/// belongs to another run.
fn minutes_apart(one: &str, other: &str) -> Option<u32> {
    let minute = |stamp: &str| {
        let (hours, minutes) = stamp.get(11..16)?.split_once(':')?;
        Some(hours.parse::<u32>().ok()? * 60 + minutes.parse::<u32>().ok()?)
    };
    (one.get(..10)? == other.get(..10)?).then_some(())?;
    Some(minute(one)?.abs_diff(minute(other)?))
}

/// The first `code N after Ms` of the supervisor's line.
fn exit_of(said: &str) -> Option<(i32, u64)> {
    let (_, rest) = said.split_once("code ")?;
    let (code, rest) = rest.split_once(" after ")?;
    let (seconds, _) = rest.split_once('s')?;
    Some((code.parse().ok()?, seconds.parse().ok()?))
}

/// The real reads: `systemctl`, `journalctl`, `date` and the copies themselves.
#[derive(Clone, Copy, Debug, Default)]
pub struct System;

/// Runs `command` within [`DEADLINE`]: whether it succeeded, and what it
/// printed on both streams.
fn bounded(command: &mut Command) -> io::Result<(bool, String)> {
    let finished = process::run_within(command, DEADLINE)?;
    let mut text = String::from_utf8_lossy(&finished.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&finished.stderr));
    Ok((finished.status.success(), text))
}

fn parse_version(success: bool, text: &str) -> Result<String, Problem> {
    if let Some((_, rest)) = text.split_once("error while loading shared libraries: ") {
        let library = rest.split(':').next().unwrap_or(rest);
        return Err(Problem::MissingLibrary(library.trim().to_owned()));
    }
    let inside = text
        .split_once('(')
        .and_then(|(_, rest)| rest.split_once(')'))
        .map(|(inside, _)| inside);
    match inside {
        Some(version) if success => Ok(version.to_owned()),
        _ => Err(Problem::Other(
            text.lines().next().unwrap_or_default().to_owned(),
        )),
    }
}

/// Which niri the link `/proc/<pid>/exe` of a child names.
fn running_of(exe: &str) -> Option<Running> {
    let replaced = exe.ends_with(" (deleted)");
    let exe = exe.trim_end_matches(" (deleted)");
    if exe == STOCK {
        return Some(Running::Rescue);
    }
    match Path::new(exe).file_name()?.to_str()? {
        PREVIOUS => Some(Running::Previous),
        CURRENT if replaced => Some(Running::Replaced),
        CURRENT => Some(Running::Current),
        _ => None,
    }
}

/// Which niri one of the supervisor's children is.
fn running_child(main: u32) -> Option<Running> {
    let children = fs::read_to_string(format!("/proc/{main}/task/{main}/children")).ok()?;
    children.split_whitespace().find_map(|child| {
        let exe = fs::read_link(format!("/proc/{child}/exe")).ok()?;
        running_of(&exe.to_string_lossy())
    })
}

/// Whether the unit's main process is the supervisor, or the rescue niri it
/// turned into (`exec` leaves nothing of the script behind), and which.
fn supervision(cmdline: &str, exe: &str, rescue_reason: bool) -> (bool, Option<Running>) {
    let rescue = exe.trim_end_matches(" (deleted)") == STOCK
        && (cmdline.contains("rescate.kdl") || rescue_reason);
    (
        rescue || cmdline.contains(SUPERVISOR),
        rescue.then_some(Running::Rescue),
    )
}

/// `Sun 2026-12-27 23:46:36 EST` as `2026-12-27T23:46`.
fn systemd_stamp(text: &str) -> String {
    let mut words = text.split_whitespace().skip(1);
    match (words.next(), words.next()) {
        (Some(date), Some(time)) => stamp(&format!("{date}T{time}")),
        _ => String::new(),
    }
}

impl Probe for System {
    fn service(&self) -> Option<Service> {
        let (success, text) = bounded(Command::new("systemctl").args([
            "--user",
            "show",
            "niri.service",
            "-p",
            "MainPID",
            "-p",
            "ActiveEnterTimestamp",
        ]))
        .ok()?;
        let value = |key: &str| {
            text.lines()
                .find_map(|line| line.strip_prefix(key)?.strip_prefix('='))
        };
        let main: u32 = value("MainPID")?.parse().ok()?;
        if !success || main == 0 {
            return None;
        }
        let cmdline = fs::read(format!("/proc/{main}/cmdline")).unwrap_or_default();
        let exe = fs::read_link(format!("/proc/{main}/exe")).unwrap_or_default();
        let rescue_reason = std::env::var_os("XDG_RUNTIME_DIR")
            .is_some_and(|dir| Path::new(&dir).join("celestina-rescate.motivo").exists());
        let (supervised, rescue) = supervision(
            &String::from_utf8_lossy(&cmdline),
            &exe.to_string_lossy(),
            rescue_reason,
        );
        Some(Service {
            since: systemd_stamp(value("ActiveEnterTimestamp").unwrap_or_default()),
            supervised,
            running: rescue.or_else(|| supervised.then(|| running_child(main)).flatten()),
        })
    }

    fn version(&self, copy: &Path) -> Result<String, Problem> {
        match bounded(Command::new(copy).arg("--version")) {
            Ok((success, text)) => parse_version(success, &text),
            Err(error) => Err(Problem::Other(error.to_string())),
        }
    }

    fn modified(&self, path: &Path) -> String {
        bounded(
            Command::new("date")
                .arg("-r")
                .arg(path)
                .arg("+%Y-%m-%dT%H:%M"),
        )
        .ok()
        .filter(|(success, _)| *success)
        .map(|(_, text)| text.trim().to_owned())
        .unwrap_or_default()
    }

    fn journal(&self) -> Option<Vec<String>> {
        // `--grep` lists newest first on some versions; `-r` makes it so on
        // all of them, and the lines are turned back. No match is not a
        // failed read.
        bounded(Command::new("journalctl").args([
            "--user",
            "-u",
            "niri.service",
            "-o",
            "short-iso",
            "--no-pager",
            "-q",
            "-r",
            "-n",
            "50",
            "-g",
            "celestina-session: |panicked|error while loading",
        ]))
        .ok()
        // No match is a failure with nothing said; anything said with a
        // failure is journalctl explaining why it could not read.
        .filter(|(success, text)| *success || text.trim().is_empty())
        .map(|(_, text)| text.lines().rev().map(str::to_owned).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_or_why_there_is_none() {
        assert_eq!(
            parse_version(true, "niri 26.04 (v26.04-516-g7d255c4c)\n"),
            Ok("v26.04-516-g7d255c4c".to_owned())
        );
        assert_eq!(
            parse_version(
                false,
                "./niri: error while loading shared libraries: libdisplay-info.so.3: cannot open"
            ),
            Err(Problem::MissingLibrary("libdisplay-info.so.3".to_owned()))
        );
        assert!(parse_version(false, "segfault (core)").is_err());
    }

    #[test]
    fn the_running_niri_is_told_by_its_link() {
        let fork = "/home/a/.local/lib/celestina/niri";
        assert_eq!(running_of(fork), Some(Running::Current));
        assert_eq!(
            running_of(&format!("{fork} (deleted)")),
            Some(Running::Replaced)
        );
        assert_eq!(running_of(&format!("{fork}.prev")), Some(Running::Previous));
        assert_eq!(running_of("/usr/bin/sleep"), None);
    }

    #[test]
    fn a_rescue_is_supervised_though_the_script_is_gone() {
        let rescue = "/usr/bin/niri\0--session\0-c\0/x/rescate.kdl";
        assert_eq!(
            supervision(rescue, STOCK, false),
            (true, Some(Running::Rescue))
        );
        assert_eq!(
            supervision(rescue, &format!("{STOCK} (deleted)"), false),
            (true, Some(Running::Rescue))
        );
        assert_eq!(
            supervision("/usr/bin/niri\0--session", STOCK, true),
            (true, Some(Running::Rescue))
        );
        assert_eq!(
            supervision("/x/niri\0--session", "/x/niri", true),
            (false, None)
        );
        assert_eq!(
            supervision("/bin/sh\0/x/celestina-niri-session", "/usr/bin/sh", false),
            (true, None)
        );
    }

    #[test]
    fn a_systemd_time_reads_as_iso() {
        assert_eq!(
            systemd_stamp("Sun 2026-12-27 23:46:36 EST"),
            "2026-12-27T23:46"
        );
        assert_eq!(systemd_stamp(""), "");
    }
}
