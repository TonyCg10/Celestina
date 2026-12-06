//! The pending updates worker (CEL-I-043, design
//! `docs/superpowers/specs/2026-12-04-celestina-third-wave-design.md`,
//! "CEL-I-043").
//!
//! `celestina_shell::updates` owns every rule: what the tools' output and exit
//! codes mean, how two answers merge, and when a check is due. This module
//! only runs the check, on one named thread behind the [`Worker`] guard:
//!
//! - A check is `nice -n 19 checkupdates` and then, unless `checkupdates` is
//!   missing, `nice -n 19 paru -Qua`, then `nice -n 19 flatpak remote-ls
//!   --updates` and, only when that listed something, `nice -n 19 flatpak
//!   list` for the installed versions (CEL-I-053); nothing else is ever run
//!   (`flatpak update` never), never through a shell, never as root. Each child gets `LC_ALL=C`, stdin on
//!   `/dev/null`, its stdout read to at most [`OUTPUT_CAP`], its stderr to at
//!   most [`STDERR_CAP`] (the rest is drained and dropped), a process group
//!   of its own, and [`RUN_BOUND`]: past the bound, on the shutdown flag, on
//!   an oversized answer or a read error the whole group gets `SIGTERM`, then
//!   `SIGKILL` after [`TERM_GRACE`], and the child is reaped. The check runs on the worker's thread, so no second one
//!   can start while it runs.
//! - `checkupdates` not on the search path: [`UpdatesEvent::Unavailable`] is
//!   published once and the worker never spawns again. `paru` missing: the
//!   repositories count alone; `flatpak` missing: no Flatpak count (each is
//!   logged once). `flatpak list` failing only empties the old versions.
//! - [`UpdatesEvent::Checking`] is published around each check.
//! - The triggers come through a queue of [`QUEUE`]: the loop's requests and
//!   a debounced watch on `/var/lib/pacman/local`. A resume is seen by the
//!   wall clock gaining on the monotonic one between two wakes ([`TICK`]
//!   apart while idle).
//! - A snapshot is published only when it differs from the last published.

use std::ffi::OsString;
use std::io::{self, Read};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use celestina_shell::updates::{
    checkupdates_outcome, flatpak_outcome, paru_outcome, resumed, Outcome, Schedule, Snapshot,
    Trigger, DEBOUNCE, RUN_BOUND,
};
use celestina_wayland::Sender;
use notify_debouncer_full::notify::{EventKind, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{new_debouncer, DebounceEventResult, Debouncer, RecommendedCache};
use rustix::process::{kill_process_group, Pid, Signal};

use super::Worker;
use crate::message::Message;

/// The switch variable: `0` or `false` turns the updates worker off for the
/// process (nests set it), by the shared rule of
/// [`crate::providers::brightness::switch_allows`].
pub const UPDATES_ENABLED_VAR: &str = "CELESTINA_UPDATES";

/// Whether a value of [`UPDATES_ENABLED_VAR`] allows the updates worker.
fn allowed_by(value: Option<&str>) -> bool {
    crate::providers::brightness::switch_allows(value)
}

/// Whether this process may run the updates worker at all, read from the
/// environment, with one line when [`UPDATES_ENABLED_VAR`] forbids it. When
/// it does, no worker starts and the row never appears.
#[must_use]
pub fn allowed_in_env() -> bool {
    let allowed = allowed_by(std::env::var(UPDATES_ENABLED_VAR).ok().as_deref());
    if !allowed {
        tracing::info!("updates: {UPDATES_ENABLED_VAR} forbids the worker");
    }
    allowed
}

/// Triggers that may wait for the worker; more are refused.
pub const QUEUE: usize = 8;
/// The most bytes of a tool's stdout that are read; a longer answer is cut
/// short and counts as a failure.
pub const OUTPUT_CAP: usize = 4 * 1024 * 1024;
/// The longest the idle worker waits before it looks at the shutdown flag
/// and the clocks again.
pub const TICK: Duration = Duration::from_millis(200);
/// How often a running child is looked at.
const POLL: Duration = Duration::from_millis(100);
/// How long the output reader is waited for once its child was killed.
const READER_WAIT: Duration = Duration::from_secs(1);
/// The most bytes of a tool's stderr that are kept; the rest is drained.
pub const STDERR_CAP: usize = 64 * 1024;
/// How long a child has to end on `SIGTERM` before the group is killed.
pub const TERM_GRACE: Duration = Duration::from_millis(1500);
/// pacman's database of installed packages, which changes on every update.
const PACMAN_DB: &str = "/var/lib/pacman/local";
/// The search path when the shell has none.
const DEFAULT_PATH: &str = "/usr/local/bin:/usr/bin:/bin";
/// What every tool runs under.
const NICE: [&str; 3] = ["nice", "-n", "19"];

/// What the worker publishes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdatesEvent {
    /// A check ended with a snapshot different from the last published.
    Snapshot(Snapshot),
    /// Whether `paru` is missing from the search path, as the last check
    /// found it; sent after a snapshot, and only when it differs from what
    /// was last sent (the loop assumes `paru` is there until told).
    ParuMissing(bool),
    /// No `checkupdates` on the search path; sent once, and nothing is ever
    /// counted.
    Unavailable,
    /// A check started (`true`) or ended (`false`, after its snapshot, when
    /// it published one); sent only while the loop is still there.
    Checking(bool),
}

/// One of the programs the worker may run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    /// `checkupdates`: the repositories, with its own temporary database.
    Checkupdates,
    /// `paru -Qua`: the AUR, read only.
    ParuQua,
    /// `flatpak remote-ls --updates`: the Flatpak updates of every installation.
    FlatpakUpdates,
    /// `flatpak list`: the installed versions, for the old side of each row.
    FlatpakInstalled,
}

impl Program {
    /// The program and its arguments, run under `nice -n 19`.
    #[must_use]
    pub fn argv(self) -> &'static [&'static str] {
        match self {
            Self::Checkupdates => &["checkupdates"],
            Self::ParuQua => &["paru", "-Qua"],
            Self::FlatpakUpdates => &[
                "flatpak",
                "remote-ls",
                "--updates",
                "--columns=application,arch,branch,version,name",
            ],
            Self::FlatpakInstalled => &[
                "flatpak",
                "list",
                "--columns=application,arch,branch,version",
            ],
        }
    }
}

/// What one run gave.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    /// The exit code; `None` when the run was killed or ended by a signal.
    pub exit: Option<i32>,
    /// What it printed, at most [`OUTPUT_CAP`] bytes, lossily decoded.
    pub stdout: String,
    /// What it said on stderr, at most [`STDERR_CAP`] bytes, lossily decoded.
    pub stderr: String,
    /// The program was not found; nothing ran.
    pub missing: bool,
}

/// Runs one of the programs to its end, its bound or the shutdown flag.
pub trait Runner: Send {
    /// Runs `program`; a raised `shutdown` cuts the run short.
    fn run(&mut self, program: Program, shutdown: &AtomicBool) -> Run;
}

/// The intervals of the worker, so a test need not wait minutes.
#[derive(Clone, Copy, Debug)]
pub struct Timing {
    /// How many times faster than real time the schedule's constants run
    /// (1 in the shell); at least 1.
    pub speedup: u32,
    /// The longest one tool may run.
    pub run_bound: Duration,
    /// How long the pacman database must stay quiet before the watch speaks.
    pub watch_debounce: Duration,
    /// The longest idle wait between two looks at the flag and the clocks.
    pub tick: Duration,
    /// The wall clock: the snapshot's times and the resume's gap.
    pub wall: fn() -> SystemTime,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            speedup: 1,
            run_bound: RUN_BOUND,
            watch_debounce: DEBOUNCE,
            tick: TICK,
            wall: SystemTime::now,
        }
    }
}

impl Timing {
    fn speedup(&self) -> u32 {
        self.speedup.max(1)
    }

    /// The schedule's time at `at`: real time since `origin`, sped up.
    fn schedule_time(&self, origin: Instant, at: Instant) -> Duration {
        at.saturating_duration_since(origin)
            .checked_mul(self.speedup())
            .unwrap_or(Duration::MAX)
    }

    /// A wait in the schedule's time as real time.
    fn real(&self, wait: Duration) -> Duration {
        wait / self.speedup()
    }

    fn unix_now(&self) -> u64 {
        (self.wall)()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_secs())
    }
}

/// The real runner: `nice -n 19` and the program, found on its search path.
#[derive(Clone, Debug)]
pub struct SystemRunner {
    search_path: OsString,
    bound: Duration,
}

impl SystemRunner {
    /// A runner on the shell's own `PATH`, bounded by `timing.run_bound`.
    #[must_use]
    pub fn new(timing: &Timing) -> Self {
        let path = std::env::var_os("PATH").unwrap_or_else(|| DEFAULT_PATH.into());
        Self::with_search_path(path, timing)
    }

    /// A runner whose children look for `nice` and the programs on
    /// `search_path` alone (their `PATH`).
    #[must_use]
    pub fn with_search_path(search_path: impl Into<OsString>, timing: &Timing) -> Self {
        Self {
            search_path: search_path.into(),
            bound: timing.run_bound,
        }
    }

    fn found(&self, name: &str) -> bool {
        std::env::split_paths(&self.search_path).any(|dir| executable(&dir.join(name)))
    }
}

fn executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

impl Runner for SystemRunner {
    fn run(&mut self, program: Program, shutdown: &AtomicBool) -> Run {
        let argv = program.argv();
        if !argv.first().is_some_and(|name| self.found(name)) {
            return Run {
                missing: true,
                ..Run::default()
            };
        }
        let mut command = Command::new(NICE[0]);
        command
            .args(&NICE[1..])
            .args(argv)
            .env("PATH", &self.search_path)
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Its own group, so a kill reaches what it started too.
            .process_group(0);
        let child = match command.spawn() {
            Ok(child) => child,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                tracing::warn!(%err, "updates: nice could not be started");
                return Run {
                    missing: true,
                    ..Run::default()
                };
            }
            Err(err) => {
                tracing::warn!(%err, ?program, "updates: the check could not be started");
                return Run::default();
            }
        };
        Running::start(child).finish(Instant::now() + self.bound, shutdown)
    }
}

/// A started child and the thread reading its stdout.
struct Running {
    child: Child,
    reader: Option<JoinHandle<()>>,
    output: Receiver<io::Result<Vec<u8>>>,
    err_reader: Option<JoinHandle<()>>,
    err_output: Receiver<Vec<u8>>,
}

/// How a child's run is going.
enum Step {
    Waiting,
    Done(Vec<u8>, ExitStatus),
    Cut,
}

impl Running {
    fn start(mut child: Child) -> Self {
        let (done, output) = mpsc::sync_channel(1);
        let reader = child.stdout.take().and_then(|stdout| {
            thread::Builder::new()
                .name("updates-read".to_owned())
                .spawn(move || {
                    let limit = u64::try_from(OUTPUT_CAP).map_or(u64::MAX, |cap| cap + 1);
                    let mut bytes = Vec::new();
                    let result = stdout.take(limit).read_to_end(&mut bytes).map(|_| bytes);
                    let _ = done.send(result);
                })
                .map_err(|err| tracing::warn!(%err, "updates: no thread to read the check"))
                .ok()
        });
        // stderr is read apart: the first bytes are kept, the rest drained so
        // the child never blocks on a full pipe.
        let (err_done, err_output) = mpsc::sync_channel(1);
        let err_reader = child.stderr.take().and_then(|stderr| {
            thread::Builder::new()
                .name("updates-err".to_owned())
                .spawn(move || {
                    let mut stderr = stderr;
                    let limit = u64::try_from(STDERR_CAP).unwrap_or(u64::MAX);
                    let mut bytes = Vec::new();
                    let _ = (&mut stderr).take(limit).read_to_end(&mut bytes);
                    let _ = io::copy(&mut stderr, &mut io::sink());
                    let _ = err_done.send(bytes);
                })
                .map_err(|err| tracing::warn!(%err, "updates: no thread to read stderr"))
                .ok()
        });
        // Without a reader the sender is gone: the first look cuts the run.
        Self {
            child,
            reader,
            output,
            err_reader,
            err_output,
        }
    }

    /// What stderr said, once the child is gone: waited for a moment only,
    /// since something it started may still hold the pipe.
    fn take_stderr(&mut self) -> String {
        let bytes = match self.err_output.recv_timeout(READER_WAIT) {
            Ok(bytes) => {
                if let Some(reader) = self.err_reader.take() {
                    let _ = reader.join();
                }
                bytes
            }
            Err(_) => Vec::new(),
        };
        String::from_utf8_lossy(&bytes[..bytes.len().min(STDERR_CAP)]).into_owned()
    }

    /// Waits for the output and the exit until `deadline` or `shutdown`;
    /// cuts the run on either, on an oversized output or a read error. The
    /// child is reaped on every path.
    fn finish(mut self, deadline: Instant, shutdown: &AtomicBool) -> Run {
        let mut bytes: Option<Vec<u8>> = None;
        let mut status: Option<ExitStatus> = None;
        let step = loop {
            match self.look(&mut bytes, &mut status) {
                Step::Waiting => {}
                step => break step,
            }
            if shutdown.load(Ordering::Acquire) || Instant::now() >= deadline {
                break Step::Cut;
            }
            if bytes.is_none() {
                match self.output.recv_timeout(POLL) {
                    Ok(Ok(read)) => bytes = Some(read),
                    Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => break Step::Cut,
                    Err(RecvTimeoutError::Timeout) => {}
                }
            } else {
                thread::sleep(POLL);
            }
        };
        match step {
            Step::Done(read, status) => {
                self.join_reader();
                Run {
                    exit: status.code(),
                    stdout: String::from_utf8_lossy(&read).into_owned(),
                    stderr: self.take_stderr(),
                    missing: false,
                }
            }
            Step::Waiting | Step::Cut => {
                self.kill(status.is_some(), bytes.is_some());
                let read = match bytes {
                    Some(read) => {
                        self.join_reader();
                        read
                    }
                    None => self.reader_after_kill(),
                };
                let kept = &read[..read.len().min(OUTPUT_CAP)];
                Run {
                    exit: None,
                    stdout: String::from_utf8_lossy(kept).into_owned(),
                    stderr: self.take_stderr(),
                    missing: false,
                }
            }
        }
    }

    /// Takes what the reader and the child have to say without waiting.
    fn look(&mut self, bytes: &mut Option<Vec<u8>>, status: &mut Option<ExitStatus>) -> Step {
        if bytes.is_none() {
            match self.output.try_recv() {
                Ok(Ok(read)) => *bytes = Some(read),
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => return Step::Cut,
                Err(TryRecvError::Empty) => {}
            }
        }
        if bytes.as_ref().is_some_and(|read| read.len() > OUTPUT_CAP) {
            return Step::Cut;
        }
        if status.is_none() {
            match self.child.try_wait() {
                Ok(exited) => *status = exited,
                Err(_) => return Step::Cut,
            }
        }
        match (bytes.take(), *status) {
            (Some(read), Some(exited)) => Step::Done(read, exited),
            (read, _) => {
                *bytes = read;
                Step::Waiting
            }
        }
    }

    /// Ends the child's whole group and reaps the child, unless it was
    /// reaped already (`reaped`): then only what it left in its group is
    /// ended, and not at all once its output reader finished too
    /// (`reader_done`), since the group id may belong to someone else by now.
    /// The group gets `SIGTERM`, [`TERM_GRACE`] to leave, then `SIGKILL`.
    fn kill(&mut self, reaped: bool, reader_done: bool) {
        if reaped && reader_done {
            return;
        }
        let group = Pid::from_child(&self.child);
        // Errors mean the group is already empty.
        let _ = kill_process_group(group, Signal::TERM);
        let mut reaped = reaped;
        if !reaped {
            let until = Instant::now() + TERM_GRACE;
            while Instant::now() < until {
                match self.child.try_wait() {
                    Ok(None) => thread::sleep(Duration::from_millis(10)),
                    Ok(Some(_)) | Err(_) => {
                        reaped = true;
                        break;
                    }
                }
            }
        }
        let _ = kill_process_group(group, Signal::KILL);
        if reaped {
            return;
        }
        let _ = self.child.kill();
        if let Err(err) = self.child.wait() {
            tracing::warn!(%err, "updates: the check could not be reaped");
        }
    }

    /// The reader's bytes once the child is dead: the pipe is closed, so it
    /// ends; it is joined only once it said so, keeping this bounded.
    fn reader_after_kill(&mut self) -> Vec<u8> {
        match self.output.recv_timeout(READER_WAIT) {
            Ok(result) => {
                self.join_reader();
                result.unwrap_or_default()
            }
            Err(_) => {
                tracing::warn!("updates: the output reader did not end; it is left behind");
                Vec::new()
            }
        }
    }

    fn join_reader(&mut self) {
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

/// The loop's handle on the worker: the bounded trigger queue.
#[derive(Clone, Debug)]
pub struct UpdatesProvider {
    triggers: SyncSender<Trigger>,
}

impl UpdatesProvider {
    /// Asks the worker to weigh `trigger`; false when [`QUEUE`] triggers
    /// already wait or the worker has stopped.
    pub fn request(&self, trigger: Trigger) -> bool {
        self.triggers.try_send(trigger).is_ok()
    }
}

/// Starts the worker with the real tools, watching pacman's database and
/// publishing into `sender`.
///
/// # Errors
///
/// The failure to start the thread.
pub fn spawn(
    sender: Sender<Message>,
    shutdown: &Arc<AtomicBool>,
) -> io::Result<(UpdatesProvider, Worker)> {
    let timing = Timing::default();
    spawn_with(
        SystemRunner::new(&timing),
        Some(PathBuf::from(PACMAN_DB)),
        timing,
        shutdown,
        move |event| sender.send(Message::Updates(event)).is_ok(),
    )
}

/// [`spawn`] with its runner, watched directory (none: no watch), intervals
/// and sink given; `publish` returns whether the event was accepted (false
/// ends the worker).
///
/// # Errors
///
/// The failure to start the thread.
pub fn spawn_with(
    runner: impl Runner + 'static,
    watch_dir: Option<PathBuf>,
    timing: Timing,
    shutdown: &Arc<AtomicBool>,
    publish: impl FnMut(UpdatesEvent) -> bool + Send + 'static,
) -> io::Result<(UpdatesProvider, Worker)> {
    let (triggers, queue) = mpsc::sync_channel(QUEUE);
    let watcher = triggers.clone();
    let flag = Arc::clone(shutdown);
    let worker = Worker::spawn("updates", shutdown, move || {
        // Dropped when the worker returns, which ends the watch.
        let _watch = watch_dir
            .as_deref()
            .and_then(|dir| watch(dir, timing.watch_debounce, watcher));
        run(runner, timing, &queue, &flag, publish);
    })?;
    Ok((UpdatesProvider { triggers }, worker))
}

/// Watches `dir`; a change once quiet for `debounce` queues
/// [`Trigger::PacmanChanged`]. `None`, logged once, when it cannot be watched:
/// the other triggers still work.
fn watch(
    dir: &Path,
    debounce: Duration,
    triggers: SyncSender<Trigger>,
) -> Option<Debouncer<RecommendedWatcher, RecommendedCache>> {
    let mut debouncer = match new_debouncer(debounce, None, move |result: DebounceEventResult| {
        let concerned = match &result {
            Ok(events) => events
                .iter()
                .any(|event| !matches!(event.event.kind, EventKind::Access(_))),
            // Lost events: anything may have changed.
            Err(_) => true,
        };
        if concerned {
            // A full queue already holds a check; a gone worker hears nothing.
            let _ = triggers.try_send(Trigger::PacmanChanged);
        }
    }) {
        Ok(debouncer) => debouncer,
        Err(err) => {
            tracing::warn!(%err, "updates: the pacman database is not watched");
            return None;
        }
    };
    if let Err(err) = debouncer.watch(dir, RecursiveMode::NonRecursive) {
        tracing::warn!(%err, "updates: the pacman database is not watched");
        return None;
    }
    Some(debouncer)
}

/// What one check came to.
enum Check {
    /// The shutdown flag rose during it: nothing to publish.
    Stopped,
    /// No `checkupdates`.
    Unavailable,
    /// The merged snapshot.
    Done(Snapshot),
}

/// What the worker knows between checks.
struct State {
    last: Snapshot,
    unavailable: bool,
    paru_missing_told: bool,
    flatpak_missing_told: bool,
    /// What the last check found.
    paru_missing: bool,
    /// What the loop was last told.
    paru_published: bool,
}

fn run(
    mut runner: impl Runner,
    timing: Timing,
    queue: &Receiver<Trigger>,
    shutdown: &AtomicBool,
    mut publish: impl FnMut(UpdatesEvent) -> bool,
) {
    let origin = Instant::now();
    let mut schedule = Schedule::new(Duration::ZERO);
    let mut state = State {
        last: Snapshot::default(),
        unavailable: false,
        paru_missing_told: false,
        flatpak_missing_told: false,
        paru_missing: false,
        paru_published: false,
    };
    let mut mono = origin;
    let mut wall = (timing.wall)();
    loop {
        if shutdown.load(Ordering::Acquire) {
            return;
        }
        let (now_mono, now_wall) = (Instant::now(), (timing.wall)());
        let wall_elapsed = now_wall.duration_since(wall).unwrap_or(Duration::ZERO);
        let now = timing.schedule_time(origin, now_mono);
        if resumed(now_mono.saturating_duration_since(mono), wall_elapsed) {
            tracing::debug!("updates: a resume; checking");
            schedule.on(Trigger::Resumed, now);
        }
        (mono, wall) = (now_mono, now_wall);

        if schedule.due(now) {
            let mut ok = true;
            if !state.unavailable {
                if !publish(UpdatesEvent::Checking(true)) {
                    return;
                }
                match check_and_publish(&mut runner, &timing, shutdown, &mut state, &mut publish) {
                    Some(done) => ok = done,
                    None => return,
                }
                if !publish(UpdatesEvent::Checking(false)) {
                    return;
                }
            }
            schedule.finished(timing.schedule_time(origin, Instant::now()), ok);
            continue;
        }
        let wait = timing.real(schedule.next_wake(now)).min(timing.tick);
        match queue.recv_timeout(wait) {
            Ok(trigger) => schedule.on(trigger, timing.schedule_time(origin, Instant::now())),
            Err(RecvTimeoutError::Timeout) => {}
            // Nobody can ask any more; the clock still can.
            Err(RecvTimeoutError::Disconnected) => thread::sleep(wait),
        }
    }
}

/// Runs one check and publishes what changed; `None` when the worker must
/// end (shutdown, or the loop is gone), else whether the check succeeded.
fn check_and_publish(
    runner: &mut impl Runner,
    timing: &Timing,
    shutdown: &AtomicBool,
    state: &mut State,
    publish: &mut impl FnMut(UpdatesEvent) -> bool,
) -> Option<bool> {
    match check(runner, timing, shutdown, state) {
        Check::Stopped => None,
        Check::Unavailable => {
            tracing::info!("updates: no checkupdates on the path; pending updates are not counted");
            state.unavailable = true;
            publish(UpdatesEvent::Unavailable).then_some(true)
        }
        Check::Done(snapshot) => {
            let ok = !snapshot.has_error();
            if snapshot != state.last {
                state.last = snapshot.clone();
                if !publish(UpdatesEvent::Snapshot(snapshot)) {
                    return None;
                }
            }
            if state.paru_missing != state.paru_published {
                state.paru_published = state.paru_missing;
                return publish(UpdatesEvent::ParuMissing(state.paru_missing)).then_some(ok);
            }
            Some(ok)
        }
    }
}

fn check(
    runner: &mut impl Runner,
    timing: &Timing,
    shutdown: &AtomicBool,
    state: &mut State,
) -> Check {
    let repo = runner.run(Program::Checkupdates, shutdown);
    if shutdown.load(Ordering::Acquire) {
        return Check::Stopped;
    }
    if repo.missing {
        return Check::Unavailable;
    }
    let aur = runner.run(Program::ParuQua, shutdown);
    if shutdown.load(Ordering::Acquire) {
        return Check::Stopped;
    }
    state.paru_missing = aur.missing;
    let aur = if aur.missing {
        if !state.paru_missing_told {
            tracing::info!("updates: no paru on the path; the repositories count alone");
            state.paru_missing_told = true;
        }
        None
    } else {
        let outcome = paru_outcome(aur.exit, &aur.stdout, &aur.stderr);
        if outcome == Outcome::Failed {
            tracing::warn!(exit = ?aur.exit, "updates: paru -Qua failed");
        }
        Some(outcome)
    };
    let flatpak = runner.run(Program::FlatpakUpdates, shutdown);
    if shutdown.load(Ordering::Acquire) {
        return Check::Stopped;
    }
    let mut installed = String::new();
    let flatpak = if flatpak.missing {
        if !state.flatpak_missing_told {
            tracing::info!("updates: no flatpak on the path; Flatpak updates are not counted");
            state.flatpak_missing_told = true;
        }
        None
    } else {
        let outcome = flatpak_outcome(flatpak.exit, &flatpak.stdout);
        match outcome {
            Outcome::Failed => {
                tracing::warn!(exit = ?flatpak.exit, "updates: flatpak remote-ls failed");
            }
            Outcome::List(_) => {
                let list = runner.run(Program::FlatpakInstalled, shutdown);
                if shutdown.load(Ordering::Acquire) {
                    return Check::Stopped;
                }
                // Failing only loses the old versions; never a failed check.
                if list.exit == Some(0) {
                    installed = list.stdout;
                } else {
                    tracing::warn!(exit = ?list.exit, "updates: flatpak list failed");
                }
            }
            Outcome::None => {}
        }
        Some(outcome)
    };
    let outcome = checkupdates_outcome(repo.exit, &repo.stdout);
    if outcome == Outcome::Failed {
        tracing::warn!(exit = ?repo.exit, "updates: checkupdates failed");
    }
    Check::Done(Snapshot::merged(
        outcome,
        aur,
        flatpak,
        &installed,
        timing.unix_now(),
        &state.last,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::VecDeque;
    use std::sync::mpsc::Receiver;
    use std::sync::Mutex;
    use std::time::UNIX_EPOCH;

    /// A runner answering from a script, one answer per call in order, and
    /// recording what it was asked and when.
    #[derive(Clone)]
    struct Fake {
        answers: Arc<Mutex<VecDeque<(Program, Run)>>>,
        calls: Arc<Mutex<Vec<(Program, Instant)>>>,
    }

    impl Fake {
        fn new(answers: Vec<(Program, Run)>) -> Self {
            Self {
                answers: Arc::new(Mutex::new(answers.into())),
                calls: Arc::new(Mutex::new(Vec::new())),
            }
        }

        /// The calls to the repository and AUR tools, in order.
        fn calls(&self) -> Vec<(Program, Instant)> {
            self.all_calls()
                .into_iter()
                .filter(|(program, _)| {
                    !matches!(program, Program::FlatpakUpdates | Program::FlatpakInstalled)
                })
                .collect()
        }

        /// Every call, the Flatpak ones too.
        fn all_calls(&self) -> Vec<(Program, Instant)> {
            self.calls.lock().expect("the calls").clone()
        }

        fn wait_calls(&self, count: usize, within: Duration) -> bool {
            let until = Instant::now() + within;
            while Instant::now() < until {
                if self.calls().len() >= count {
                    return true;
                }
                thread::sleep(Duration::from_millis(5));
            }
            false
        }
    }

    impl Runner for Fake {
        fn run(&mut self, program: Program, _shutdown: &AtomicBool) -> Run {
            self.calls
                .lock()
                .expect("the calls")
                .push((program, Instant::now()));
            let mut answers = self.answers.lock().expect("the answers");
            let flatpak = matches!(program, Program::FlatpakUpdates | Program::FlatpakInstalled);
            // A script that does not mention Flatpak is a host without it.
            if flatpak && answers.front().is_none_or(|(next, _)| *next != program) {
                return missing();
            }
            match answers.pop_front() {
                Some((expected, run)) => {
                    assert_eq!(expected, program, "the programs run in order");
                    run
                }
                None => exited(Some(1), ""),
            }
        }
    }

    fn exited(exit: Option<i32>, stdout: &str) -> Run {
        Run {
            exit,
            stdout: stdout.to_owned(),
            stderr: String::new(),
            missing: false,
        }
    }

    fn missing() -> Run {
        Run {
            exit: None,
            stdout: String::new(),
            stderr: String::new(),
            missing: true,
        }
    }

    fn fixed_wall() -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_800_000_000)
    }

    /// A wall clock one second later at every read. Each thread has its own,
    /// and each test's worker is its own thread, so tests running in parallel
    /// never move each other's clock into a false resume.
    fn ticking_wall() -> SystemTime {
        thread_local! {
            static SECONDS: Cell<u64> = const { Cell::new(1_800_000_000) };
        }
        let seconds = SECONDS.with(|seconds| {
            let now = seconds.get();
            seconds.set(now + 1);
            now
        });
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    /// The constants as the shell has them, but `speedup` times faster.
    fn timing(speedup: u32, wall: fn() -> SystemTime) -> Timing {
        Timing {
            speedup,
            watch_debounce: Duration::from_millis(100),
            tick: Duration::from_millis(20),
            wall,
            ..Timing::default()
        }
    }

    struct Started {
        provider: UpdatesProvider,
        worker: Worker,
        events: Receiver<UpdatesEvent>,
        shutdown: Arc<AtomicBool>,
        at: Instant,
    }

    fn start(fake: &Fake, watch_dir: Option<PathBuf>, timing: Timing) -> Started {
        let shutdown = Arc::new(AtomicBool::new(false));
        let (sender, events) = mpsc::channel();
        let at = Instant::now();
        let (provider, worker) = spawn_with(fake.clone(), watch_dir, timing, &shutdown, move |e| {
            sender.send(e).is_ok()
        })
        .expect("the worker starts");
        Started {
            provider,
            worker,
            events,
            shutdown,
            at,
        }
    }

    /// The next event that is not a [`UpdatesEvent::Checking`].
    fn next_event(events: &Receiver<UpdatesEvent>, within: Duration) -> Option<UpdatesEvent> {
        let until = Instant::now() + within;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match events.recv_timeout(left) {
                Ok(UpdatesEvent::Checking(_)) => {}
                Ok(event) => return Some(event),
                Err(_) => return None,
            }
        }
    }

    fn snapshot(events: &Receiver<UpdatesEvent>) -> Snapshot {
        match next_event(events, Duration::from_secs(5)) {
            Some(UpdatesEvent::Snapshot(snapshot)) => snapshot,
            other => panic!("expected a snapshot, got {other:?}"),
        }
    }

    const ONE: &str = "a 1 -> 2\n";

    #[test]
    fn first_check_runs_two_minutes_after_start() {
        // 1000 times faster: two minutes are 120 ms.
        let fake = Fake::new(vec![
            (Program::Checkupdates, exited(Some(0), ONE)),
            (Program::ParuQua, exited(Some(1), "")),
        ]);
        let started = start(&fake, None, timing(1000, ticking_wall));
        let first = snapshot(&started.events);
        assert_eq!(first.count(), 1);
        assert!(first.checked_at_unix.is_some());
        let calls = fake.calls();
        assert_eq!(calls.len(), 2);
        let after = calls[0].1.duration_since(started.at);
        assert!(after >= Duration::from_millis(115), "{after:?}");
        assert!(after < Duration::from_secs(3), "{after:?}");
        started.worker.join();
    }

    #[test]
    fn a_failed_run_keeps_the_last_good_list() {
        let fake = Fake::new(vec![
            (Program::Checkupdates, exited(Some(0), ONE)),
            (Program::ParuQua, exited(Some(1), "")),
            (Program::Checkupdates, exited(Some(1), "")),
            (Program::ParuQua, exited(Some(1), "")),
        ]);
        let started = start(&fake, None, timing(1, ticking_wall));
        assert!(started.provider.request(Trigger::Retry));
        let good = snapshot(&started.events);
        assert_eq!(good.count(), 1);
        assert!(!good.has_error());
        assert!(started.provider.request(Trigger::Retry));
        let failed = snapshot(&started.events);
        assert_eq!(failed.packages, good.packages);
        assert_eq!(failed.checked_at_unix, good.checked_at_unix);
        assert!(failed.has_error());
        started.worker.join();
    }

    #[test]
    fn a_failed_check_is_tried_again_after_the_short_wait() {
        // 1000 times faster: the first check at 120 ms, its retry 15 minutes
        // (900 ms) later, not the six hours of a good check.
        let fake = Fake::new(vec![
            (Program::Checkupdates, exited(Some(1), "")),
            (Program::ParuQua, exited(Some(1), "")),
            (Program::Checkupdates, exited(Some(2), "")),
            (Program::ParuQua, exited(Some(1), "")),
        ]);
        let started = start(&fake, None, timing(1000, ticking_wall));
        assert!(fake.wait_calls(4, Duration::from_secs(8)));
        let calls = fake.calls();
        let gap = calls[2].1.duration_since(calls[0].1);
        assert!(gap >= Duration::from_millis(850), "{gap:?}");
        started.shutdown.store(true, Ordering::Release);
        started.worker.join();
    }

    #[test]
    fn missing_checkupdates_is_unavailable() {
        let fake = Fake::new(vec![(Program::Checkupdates, missing())]);
        let started = start(&fake, None, timing(1, ticking_wall));
        assert!(started.provider.request(Trigger::Retry));
        assert_eq!(
            next_event(&started.events, Duration::from_secs(5)),
            Some(UpdatesEvent::Unavailable)
        );
        // Still serving, never spawning again, never saying it twice.
        assert!(started.provider.request(Trigger::Retry));
        assert!(started.provider.request(Trigger::Resumed));
        assert!(next_event(&started.events, Duration::from_millis(300)).is_none());
        assert_eq!(fake.calls().len(), 1);
        started.worker.join();
    }

    const FLATPAK_ROWS: &str = "com.usebottles.bottles\tx86_64\tstable\t67.7\tBotellas\n";
    const FLATPAK_HAVE: &str = "com.usebottles.bottles\tx86_64\tstable\t67.6\n";

    fn programs(fake: &Fake) -> Vec<Program> {
        fake.all_calls().into_iter().map(|(p, _)| p).collect()
    }

    #[test]
    fn flatpak_argv_is_static_and_reads_only() {
        assert_eq!(
            Program::FlatpakUpdates.argv(),
            [
                "flatpak",
                "remote-ls",
                "--updates",
                "--columns=application,arch,branch,version,name"
            ]
        );
        assert_eq!(
            Program::FlatpakInstalled.argv(),
            [
                "flatpak",
                "list",
                "--columns=application,arch,branch,version"
            ]
        );
    }

    #[test]
    fn the_four_programs_run_in_order_and_the_flatpak_rows_are_counted() {
        let fake = Fake::new(vec![
            (Program::Checkupdates, exited(Some(2), "")),
            (Program::ParuQua, exited(Some(1), "")),
            (Program::FlatpakUpdates, exited(Some(0), FLATPAK_ROWS)),
            (Program::FlatpakInstalled, exited(Some(0), FLATPAK_HAVE)),
        ]);
        let started = start(&fake, None, timing(1, ticking_wall));
        assert!(started.provider.request(Trigger::Retry));
        let got = snapshot(&started.events);
        assert_eq!(
            programs(&fake),
            [
                Program::Checkupdates,
                Program::ParuQua,
                Program::FlatpakUpdates,
                Program::FlatpakInstalled
            ]
        );
        assert_eq!(got.split().flatpak, 1);
        assert_eq!(got.packages[0].from, "67.6");
        assert_eq!(got.packages[0].to, "67.7");
        started.worker.join();
    }

    #[test]
    fn flatpak_list_is_skipped_on_an_empty_answer() {
        let fake = Fake::new(vec![
            (Program::Checkupdates, exited(Some(0), ONE)),
            (Program::ParuQua, exited(Some(1), "")),
            (Program::FlatpakUpdates, exited(Some(0), "\n")),
        ]);
        let started = start(&fake, None, timing(1, ticking_wall));
        assert!(started.provider.request(Trigger::Retry));
        let got = snapshot(&started.events);
        assert_eq!(got.count(), 1);
        assert!(!programs(&fake).contains(&Program::FlatpakInstalled));
        started.worker.join();
    }

    #[test]
    fn missing_flatpak_counts_no_flatpak() {
        let fake = Fake::new(vec![
            (Program::Checkupdates, exited(Some(0), ONE)),
            (Program::ParuQua, exited(Some(1), "")),
            (Program::FlatpakUpdates, missing()),
        ]);
        let started = start(&fake, None, timing(1, ticking_wall));
        assert!(started.provider.request(Trigger::Retry));
        let got = snapshot(&started.events);
        assert_eq!(got.count(), 1);
        assert!(!got.has_error());
        assert_eq!(programs(&fake).len(), 3);
        started.worker.join();
    }

    #[test]
    fn a_failing_flatpak_list_only_empties_the_old_versions() {
        let fake = Fake::new(vec![
            (Program::Checkupdates, exited(Some(2), "")),
            (Program::ParuQua, exited(Some(1), "")),
            (Program::FlatpakUpdates, exited(Some(0), FLATPAK_ROWS)),
            (Program::FlatpakInstalled, exited(Some(1), "")),
        ]);
        let started = start(&fake, None, timing(1, ticking_wall));
        assert!(started.provider.request(Trigger::Retry));
        let got = snapshot(&started.events);
        assert!(!got.has_error());
        assert_eq!(got.packages[0].from, "");
        assert_eq!(got.packages[0].to, "67.7");
        started.worker.join();
    }

    #[test]
    fn a_failing_flatpak_remote_ls_keeps_the_last_flatpak_packages() {
        let fake = Fake::new(vec![
            (Program::Checkupdates, exited(Some(0), ONE)),
            (Program::ParuQua, exited(Some(1), "")),
            (Program::FlatpakUpdates, exited(Some(0), FLATPAK_ROWS)),
            (Program::FlatpakInstalled, exited(Some(0), FLATPAK_HAVE)),
            (Program::Checkupdates, exited(Some(2), "")),
            (Program::ParuQua, exited(Some(1), "")),
            (Program::FlatpakUpdates, exited(Some(1), "")),
        ]);
        let started = start(&fake, None, timing(1, ticking_wall));
        assert!(started.provider.request(Trigger::Retry));
        let good = snapshot(&started.events);
        assert_eq!(good.count(), 2);
        assert!(started.provider.request(Trigger::Retry));
        let after = snapshot(&started.events);
        let flatpak = |s: &Snapshot| s.split().flatpak;
        assert_eq!(flatpak(&after), flatpak(&good));
        assert_eq!(after.split().repo, 0, "the system list is the new one");
        assert!(!after.has_error());
        started.worker.join();
    }

    #[test]
    fn checking_is_published_around_a_check() {
        let fake = Fake::new(vec![
            (Program::Checkupdates, exited(Some(0), ONE)),
            (Program::ParuQua, exited(Some(1), "")),
        ]);
        let started = start(&fake, None, timing(1, ticking_wall));
        assert!(started.provider.request(Trigger::Retry));
        let wait = Duration::from_secs(5);
        assert_eq!(
            started.events.recv_timeout(wait),
            Ok(UpdatesEvent::Checking(true))
        );
        assert!(matches!(
            started.events.recv_timeout(wait),
            Ok(UpdatesEvent::Snapshot(_))
        ));
        assert_eq!(
            started.events.recv_timeout(wait),
            Ok(UpdatesEvent::Checking(false))
        );
        started.worker.join();
    }

    #[test]
    fn the_switch_variable_and_its_rule() {
        assert_eq!(UPDATES_ENABLED_VAR, "CELESTINA_UPDATES");
        assert!(!allowed_by(Some("0")));
        assert!(!allowed_by(Some("false")));
        assert!(allowed_by(None));
    }

    #[test]
    fn missing_paru_counts_the_repos_alone() {
        let fake = Fake::new(vec![
            (
                Program::Checkupdates,
                exited(Some(0), "a 1 -> 2\nb 1 -> 2\n"),
            ),
            (Program::ParuQua, missing()),
        ]);
        let started = start(&fake, None, timing(1, ticking_wall));
        assert!(started.provider.request(Trigger::Retry));
        let got = snapshot(&started.events);
        assert_eq!(got.split().repo, 2);
        assert_eq!(got.split().aur, 0);
        assert!(!got.has_error());
        // The loop is told once, after the snapshot.
        assert_eq!(
            next_event(&started.events, Duration::from_secs(5)),
            Some(UpdatesEvent::ParuMissing(true))
        );
        started.worker.join();
    }

    #[test]
    fn retry_runs_at_once() {
        // The real constants: the first check is two minutes away.
        let fake = Fake::new(vec![
            (Program::Checkupdates, exited(Some(2), "")),
            (Program::ParuQua, exited(Some(1), "")),
        ]);
        let started = start(&fake, None, timing(1, ticking_wall));
        assert!(started.provider.request(Trigger::Retry));
        assert!(fake.wait_calls(1, Duration::from_secs(1)));
        assert_eq!(snapshot(&started.events).count(), 0);
        started.worker.join();
    }

    #[test]
    fn a_snapshot_equal_to_the_last_is_not_published() {
        let fake = Fake::new(vec![
            (Program::Checkupdates, exited(Some(0), ONE)),
            (Program::ParuQua, exited(Some(1), "")),
            (Program::Checkupdates, exited(Some(0), ONE)),
            (Program::ParuQua, exited(Some(1), "")),
        ]);
        let started = start(&fake, None, timing(1, fixed_wall));
        assert!(started.provider.request(Trigger::Retry));
        let _ = snapshot(&started.events);
        assert!(started.provider.request(Trigger::Retry));
        assert!(fake.wait_calls(4, Duration::from_secs(5)));
        assert!(next_event(&started.events, Duration::from_millis(300)).is_none());
        started.worker.join();
    }

    #[test]
    fn shutdown_stops_the_worker_between_runs() {
        let fake = Fake::new(vec![
            (Program::Checkupdates, exited(Some(2), "")),
            (Program::ParuQua, exited(Some(1), "")),
        ]);
        let started = start(&fake, None, timing(1, ticking_wall));
        assert!(started.provider.request(Trigger::Retry));
        let _ = snapshot(&started.events);
        started.shutdown.store(true, Ordering::Release);
        let asked = Instant::now();
        assert!(started.worker.join_within(Duration::from_secs(2)));
        assert!(asked.elapsed() < Duration::from_secs(1));
        // A request to a stopped worker is refused, not queued forever.
        assert!(!started.provider.request(Trigger::Retry));
        assert_eq!(fake.calls().len(), 2);
    }

    #[test]
    fn a_change_in_the_pacman_dir_triggers_a_check_after_the_debounce() {
        let dir =
            std::env::temp_dir().join(format!("celestina-updates-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("the watched directory");
        let fake = Fake::new(Vec::new());
        // 1000 times faster: the first check at 120 ms, the next clock check
        // 21.6 s later, so a second check within the test is the watch's.
        let started = start(&fake, Some(dir.clone()), timing(1000, ticking_wall));
        assert!(fake.wait_calls(2, Duration::from_secs(5)));
        // Let the first check's own wake pass.
        thread::sleep(Duration::from_millis(200));
        assert_eq!(fake.calls().len(), 2);
        let written = Instant::now();
        std::fs::write(dir.join("pkg-1.0-1"), "desc").expect("a change");
        assert!(fake.wait_calls(3, Duration::from_secs(5)));
        let after = fake.calls()[2].1.duration_since(written);
        assert!(after >= Duration::from_millis(80), "{after:?}");
        started.worker.join();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
