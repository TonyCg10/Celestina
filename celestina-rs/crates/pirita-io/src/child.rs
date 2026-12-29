//! Runs a host tool as a child in its own process group, with a deadline, an
//! output cap and a cancel token; the whole group is killed when it overruns.

use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use celestina_core::CancellationToken;
use rustix::process::{kill_process_group, Pid, Signal};

/// How often a running child is polled.
const POLL: Duration = Duration::from_millis(50);
/// How long the output drains may take once the child exited: a grandchild
/// (a `wineserver`) can keep the pipes open long after.
const DRAIN_GRACE: Duration = Duration::from_millis(250);
/// `ETXTBSY`: a freshly written executable still open for writing in a
/// concurrently forked child. Retried a few times.
const TEXT_BUSY: i32 = 26;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub timeout: Duration,
    /// Bytes kept of each of stdout and stderr; the rest is read and dropped.
    pub max_output: usize,
}

#[derive(Debug)]
pub struct Output {
    pub status: ExitStatus,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Output {
    /// The last line of stderr, for an error message.
    pub fn stderr_tail(&self) -> String {
        let text = String::from_utf8_lossy(&self.stderr);
        text.trim_end()
            .lines()
            .last()
            .unwrap_or_default()
            .chars()
            .take(200)
            .collect()
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ChildError {
    #[error("cannot start {program}: {source}")]
    Spawn { program: PathBuf, source: io::Error },
    #[error("{program} ran past {after:?} and was stopped")]
    TimedOut { program: PathBuf, after: Duration },
    #[error("cancelled")]
    Cancelled,
    /// The caller's poll asked to stop it.
    #[error("stopped")]
    Stopped,
    #[error("waiting for {program}: {source}")]
    Wait { program: PathBuf, source: io::Error },
}

/// Runs `command` to its end. `while_running` is called at every poll (a
/// download reads its file size there); returning `false` stops the child.
pub fn run(
    mut command: Command,
    limits: Limits,
    cancel: Option<&CancellationToken>,
    while_running: &mut dyn FnMut() -> bool,
) -> Result<Output, ChildError> {
    let program = PathBuf::from(command.get_program());
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let mut child = spawn(&mut command, &program)?;
    let stdout = drain(child.stdout.take(), limits.max_output);
    let stderr = drain(child.stderr.take(), limits.max_output);
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {}
            Err(source) => {
                stop(&mut child);
                return Err(ChildError::Wait { program, source });
            }
        }
        if cancel.is_some_and(CancellationToken::is_cancel_requested) {
            stop(&mut child);
            return Err(ChildError::Cancelled);
        }
        if start.elapsed() >= limits.timeout {
            stop(&mut child);
            return Err(ChildError::TimedOut {
                program,
                after: limits.timeout,
            });
        }
        if !while_running() {
            stop(&mut child);
            return Err(ChildError::Stopped);
        }
        thread::sleep(POLL);
    };
    Ok(Output {
        status,
        stdout: collect(stdout),
        stderr: collect(stderr),
    })
}

pub(crate) fn spawn(command: &mut Command, program: &Path) -> Result<Child, ChildError> {
    let mut tries = 0;
    loop {
        match command.spawn() {
            Err(error) if error.raw_os_error() == Some(TEXT_BUSY) && tries < 5 => {
                tries += 1;
                thread::sleep(Duration::from_millis(20));
            }
            result => {
                return result.map_err(|source| ChildError::Spawn {
                    program: program.to_path_buf(),
                    source,
                })
            }
        }
    }
}

/// Kills the child's whole group, then reaps the child.
pub(crate) fn stop(child: &mut Child) {
    let group = i32::try_from(child.id()).ok().and_then(Pid::from_raw);
    if let Some(group) = group {
        // Best effort: the group may already be gone.
        let _ = kill_process_group(group, Signal::KILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// What a reader thread has read so far, and whether the pipe reached EOF.
type Drained = Arc<(Mutex<(Vec<u8>, bool)>, Condvar)>;

fn drain(pipe: Option<impl Read + Send + 'static>, cap: usize) -> Drained {
    let shared: Drained = Arc::default();
    match pipe {
        Some(mut pipe) => {
            let writer = Arc::clone(&shared);
            thread::spawn(move || {
                let mut buffer = [0u8; 8192];
                let (lock, done) = &*writer;
                loop {
                    let read = pipe.read(&mut buffer).unwrap_or(0);
                    let Ok(mut held) = lock.lock() else { return };
                    let room = cap.saturating_sub(held.0.len()).min(read);
                    held.0.extend_from_slice(&buffer[..room]);
                    if read == 0 {
                        held.1 = true;
                        done.notify_all();
                        return;
                    }
                }
            });
        }
        None => {
            if let Ok(mut held) = shared.0.lock() {
                held.1 = true;
            }
        }
    }
    shared
}

/// The output read so far: all of it at EOF, or what arrived within
/// [`DRAIN_GRACE`] when a grandchild (a `wineserver`) keeps the pipe open.
fn collect(shared: Drained) -> Vec<u8> {
    let (lock, done) = &*shared;
    let Ok(held) = lock.lock() else {
        return Vec::new();
    };
    match done.wait_timeout_while(held, DRAIN_GRACE, |held| !held.1) {
        Ok((held, _)) => held.0.clone(),
        Err(_) => Vec::new(),
    }
}
