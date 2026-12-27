//! Running things: the operation state machine the panel shows, a bounded
//! line reader for child output, and the runners for the helper, paru,
//! Flatpak and curl.

use std::collections::VecDeque;
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use calisto_client::appimages::JobPhase;
use malaquita_proto::{Event, Outcome, QuestionKind, Stage};

pub mod curl;
pub mod flatpak;
pub mod helper;
pub mod paru;

/// The longest child-output line kept, in bytes.
pub const MAX_LINE: usize = 4096;

/// How many log lines an operation keeps for "Ver registro".
pub const MAX_LOG_LINES: usize = 2000;

/// Everything an operation reports to the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunEvent {
    Event(Event),
    /// Calisto stopped a build for review: the panel offers "Revisar".
    ReviewStop {
        pkgbase: String,
    },
    /// Where Calisto's `AppImage` job stands; `total` is `None` when unknown.
    Appimage {
        phase: JobPhase,
        done: u64,
        total: Option<u64>,
    },
}

/// A pending libalpm question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub id: u32,
    pub kind: QuestionKind,
    pub subjects: Vec<String>,
    pub choices: Vec<String>,
}

/// Where an operation stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Running,
    Asking,
    InReview { pkgbase: String },
    Finished(Outcome),
}

/// The state the bottom panel draws, fed one [`RunEvent`] at a time.
#[derive(Debug, Clone)]
pub struct Operation {
    pub phase: Phase,
    pub stage: Option<Stage>,
    pub package: String,
    pub done: u32,
    pub total: u32,
    pub bytes: u64,
    pub log: VecDeque<String>,
    pub question: Option<Question>,
    /// The last `AppImage` phase heard, with its own byte counts.
    pub appimage: Option<(JobPhase, u64, Option<u64>)>,
}

impl Default for Operation {
    fn default() -> Self {
        Self {
            phase: Phase::Running,
            stage: None,
            package: String::new(),
            done: 0,
            total: 0,
            bytes: 0,
            log: VecDeque::new(),
            question: None,
            appimage: None,
        }
    }
}

impl Operation {
    pub fn apply(&mut self, event: RunEvent) {
        if matches!(self.phase, Phase::Finished(_)) {
            return;
        }
        match event {
            RunEvent::Event(Event::Progress {
                stage,
                package,
                done,
                total,
                bytes,
            }) => {
                self.stage = Some(stage);
                self.package = package;
                self.done = done;
                self.total = total;
                self.bytes = bytes;
            }
            RunEvent::Event(Event::Log { line }) => self.push_log(line),
            RunEvent::Event(Event::Question {
                id,
                kind,
                subjects,
                choices,
            }) => {
                self.question = Some(Question {
                    id,
                    kind,
                    subjects,
                    choices,
                });
                self.phase = Phase::Asking;
            }
            RunEvent::Event(Event::Result { outcome }) => self.phase = Phase::Finished(outcome),
            RunEvent::ReviewStop { pkgbase } => self.phase = Phase::InReview { pkgbase },
            RunEvent::Appimage { phase, done, total } => self.appimage(phase, done, total),
        }
    }

    /// Keeps the phase for its words and turns it into a place on the bar: a download fills
    /// most of it, the later phases the rest.
    fn appimage(&mut self, phase: JobPhase, done: u64, total: Option<u64>) {
        const DOWNLOAD_SHARE: u64 = 60;
        let (stage, percent) = match phase {
            JobPhase::Download => {
                let fraction = total
                    .filter(|t| *t > 0)
                    .map_or(0, |t| done.min(t).saturating_mul(DOWNLOAD_SHARE) / t);
                (Stage::Download, fraction)
            }
            JobPhase::Verify => (Stage::Verify, 65),
            JobPhase::Extract => (Stage::Install, 70),
            JobPhase::Scan => (Stage::Install, 85),
            _ => (Stage::Install, 95),
        };
        self.stage = Some(stage);
        self.done = u32::try_from(percent).unwrap_or(100);
        self.total = 100;
        self.appimage = Some((phase, done, total));
    }

    /// The person answered the open question.
    pub fn answered(&mut self) {
        self.question = None;
        if self.phase == Phase::Asking {
            self.phase = Phase::Running;
        }
    }

    /// The review was approved and paru runs again.
    pub fn resumed(&mut self) {
        if matches!(self.phase, Phase::InReview { .. }) {
            self.phase = Phase::Running;
        }
    }

    pub fn push_log(&mut self, line: String) {
        if self.log.len() == MAX_LOG_LINES {
            self.log.pop_front();
        }
        self.log.push_back(line);
    }

    #[must_use]
    pub fn outcome(&self) -> Option<&Outcome> {
        match &self.phase {
            Phase::Finished(outcome) => Some(outcome),
            _ => None,
        }
    }
}

/// Reads `reader` into lines split at `\n` or `\r` (Flatpak redraws its
/// progress with `\r`), each cut at [`MAX_LINE`]; empty lines are dropped.
pub fn read_lines(mut reader: impl Read, mut on_line: impl FnMut(String)) {
    let mut chunk = [0_u8; 4096];
    let mut line: Vec<u8> = Vec::new();
    let flush = |line: &mut Vec<u8>, on_line: &mut dyn FnMut(String)| {
        if !line.is_empty() {
            on_line(String::from_utf8_lossy(line).into_owned());
            line.clear();
        }
    };
    while let Ok(read) = reader.read(&mut chunk) {
        if read == 0 {
            break;
        }
        for &byte in &chunk[..read] {
            if byte == b'\n' || byte == b'\r' {
                flush(&mut line, &mut on_line);
            } else if line.len() < MAX_LINE {
                line.push(byte);
            }
        }
    }
    flush(&mut line, &mut on_line);
}

/// Runs `command` to the end, handing each stdout and stderr line to
/// `on_line` on the calling thread. `cancel` kills the child. Returns the
/// exit code (`None` when a signal ended it).
///
/// # Errors
/// The command could not be spawned or waited for.
pub fn run_lines(
    command: &mut Command,
    cancel: &AtomicBool,
    mut on_line: impl FnMut(String),
) -> io::Result<Option<i32>> {
    command.process_group(0);
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut group = GroupStop::new(&child);
    let (tx, rx) = mpsc::channel::<String>();
    let readers = pipe_readers(&mut child, &tx);
    drop(tx);
    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(line) => on_line(line),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        if cancel.load(Ordering::Relaxed) {
            group.stop();
        }
        // A grandchild holding the pipes open must not keep the run alive
        // once the child itself is gone.
        if matches!(child.try_wait(), Ok(Some(_))) {
            group.reap();
            break;
        }
    }
    for reader in readers {
        let _ = reader.join();
    }
    for line in rx.try_iter() {
        on_line(line);
    }
    Ok(child.wait()?.code())
}

/// Signals a child's whole process group: the child leads its own group
/// ([`CommandExt::process_group`]), so its descendants (makepkg, compilers,
/// git) die with it instead of holding the pipes open.
pub(crate) struct GroupStop {
    group: Option<rustix::process::Pid>,
    termed: Option<Instant>,
}

/// How long the group gets after SIGTERM before SIGKILL.
const GROUP_GRACE: Duration = Duration::from_secs(2);

impl GroupStop {
    pub(crate) fn new(child: &Child) -> Self {
        let group = i32::try_from(child.id())
            .ok()
            .and_then(rustix::process::Pid::from_raw);
        Self {
            group,
            termed: None,
        }
    }

    /// SIGTERM on the first call, SIGKILL once the grace has passed.
    pub(crate) fn stop(&mut self) {
        let Some(group) = self.group else { return };
        match self.termed {
            None => {
                let _ = rustix::process::kill_process_group(group, rustix::process::Signal::TERM);
                self.termed = Some(Instant::now());
            }
            Some(at) if at.elapsed() >= GROUP_GRACE => self.reap(),
            Some(_) => {}
        }
    }

    /// SIGKILL to whatever is left of the group.
    pub(crate) fn reap(&self) {
        if let Some(group) = self.group {
            let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
        }
    }
}

pub(crate) fn pipe_readers(
    child: &mut Child,
    tx: &mpsc::Sender<String>,
) -> Vec<thread::JoinHandle<()>> {
    let mut handles = Vec::new();
    if let Some(out) = child.stdout.take() {
        let tx = tx.clone();
        handles.push(thread::spawn(move || read_lines(out, |l| drop(tx.send(l)))));
    }
    if let Some(err) = child.stderr.take() {
        let tx = tx.clone();
        handles.push(thread::spawn(move || read_lines(err, |l| drop(tx.send(l)))));
    }
    handles
}

#[cfg(test)]
pub(crate) mod testing {
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};

    static N: AtomicU32 = AtomicU32::new(0);
    static SPAWNS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Tests that write a script and run it hold this: a fork on another
    /// thread would inherit the open script and exec would fail with
    /// "Text file busy".
    pub fn lock() -> std::sync::MutexGuard<'static, ()> {
        SPAWNS
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A fresh directory under the system temp dir.
    pub fn dir(tag: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "mal-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("temp dir");
        path
    }

    /// An executable shell script.
    pub fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("script");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("mode");
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operation_follows_events() {
        let mut op = Operation::default();
        op.apply(RunEvent::Event(Event::Progress {
            stage: Stage::Download,
            package: "gtk3".into(),
            done: 1,
            total: 3,
            bytes: 10,
        }));
        assert_eq!((op.done, op.total), (1, 3));
        op.apply(RunEvent::Event(Event::Question {
            id: 4,
            kind: QuestionKind::ReplacePackage,
            subjects: vec![],
            choices: vec![],
        }));
        assert_eq!(op.phase, Phase::Asking);
        op.answered();
        assert_eq!(op.phase, Phase::Running);
        op.apply(RunEvent::ReviewStop {
            pkgbase: "xdg-ninja".into(),
        });
        op.resumed();
        assert_eq!(op.phase, Phase::Running);
        op.apply(RunEvent::Event(Event::Result {
            outcome: Outcome::Done,
        }));
        op.apply(RunEvent::Event(Event::Log {
            line: "late".into(),
        }));
        assert_eq!(op.outcome(), Some(&Outcome::Done));
        assert!(op.log.is_empty());
    }

    #[test]
    fn log_is_bounded() {
        let mut op = Operation::default();
        for n in 0..MAX_LOG_LINES + 10 {
            op.push_log(n.to_string());
        }
        assert_eq!(op.log.len(), MAX_LOG_LINES);
        assert_eq!(op.log.front().map(String::as_str), Some("10"));
    }

    #[test]
    fn lines_split_on_carriage_returns_and_are_cut() {
        let long = "x".repeat(MAX_LINE * 2);
        let text = format!("a\rb\r\n\nc\n{long}\n");
        let mut lines = Vec::new();
        read_lines(text.as_bytes(), |l| lines.push(l));
        assert_eq!(&lines[..3], ["a", "b", "c"]);
        assert_eq!(lines[3].len(), MAX_LINE);
    }

    #[test]
    fn cancel_ends_a_grandchild_holding_the_pipes() {
        let _guard = testing::lock();
        let stop = AtomicBool::new(false);
        let started = Instant::now();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                stop.store(true, Ordering::Relaxed);
            });
            let mut command = Command::new("sh");
            command.args(["-c", "sleep 30 & wait"]);
            run_lines(&mut command, &stop, |_| {}).expect("run");
        });
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn run_lines_returns_when_the_child_exits_leaving_a_grandchild() {
        let _guard = testing::lock();
        let stop = AtomicBool::new(false);
        let started = Instant::now();
        let mut command = Command::new("sh");
        command.args(["-c", "sleep 30 & echo hi"]);
        let mut lines = Vec::new();
        let code = run_lines(&mut command, &stop, |l| lines.push(l)).expect("run");
        assert_eq!((code, lines), (Some(0), vec!["hi".to_owned()]));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn run_lines_reports_status_and_can_be_cancelled() {
        let _guard = testing::lock();
        let cancel = AtomicBool::new(false);
        let mut seen = Vec::new();
        let code = run_lines(
            Command::new("sh").args(["-c", "echo one; echo two >&2; exit 3"]),
            &cancel,
            |l| seen.push(l),
        )
        .expect("run");
        assert_eq!(code, Some(3));
        seen.sort();
        assert_eq!(seen, ["one", "two"]);
        let stop = AtomicBool::new(true);
        let code = run_lines(Command::new("sleep").arg("30"), &stop, |_| {}).expect("run");
        assert_eq!(code, None);
    }
}
