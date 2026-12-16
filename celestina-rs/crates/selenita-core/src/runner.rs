//! Runs a tool as a child with a deadline: its output is drained on threads
//! of its own so a full pipe never stalls it, its input (when given) is
//! written on another, and a child still running at the deadline is killed.
//!
//! A tool that forks a server inheriting its output (`wl-copy` keeps the
//! clipboard that way) runs through [`run_quiet`], whose child has no output
//! pipes at all. For any other child that forks anyway, the runner waits for
//! the drains only briefly once the child has exited.
//!
//! A child that runs until told to stop (the recording's `gst-launch-1.0`)
//! is a [`Running`]: started with [`start`], polled, interrupted with SIGINT
//! and waited for with a deadline, after which it is killed.

use nix::errno::Errno;
use nix::spawn::{posix_spawnp, PosixSpawnAttr, PosixSpawnFileActions, PosixSpawnFlags};
use nix::sys::signal::{kill, SigSet, Signal};
use nix::sys::wait::{waitpid, WaitPidFlag, WaitStatus};
use nix::unistd::Pid;
use std::ffi::{CString, OsString};
use std::fmt;
use std::io::{Read, Write};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How long the drains may take after the child exited.
const DRAIN_GRACE: Duration = Duration::from_millis(250);

/// What a successful run printed.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Output {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Why a run failed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RunError {
    /// The argv was empty.
    NoProgram,
    /// The program is not installed (or not in the stub folder).
    Missing(String),
    /// The program could not be started for another reason.
    Spawn(String),
    /// Still running at the deadline; killed.
    Deadline(String),
    /// It ended unsuccessfully: its exit code (`None` for a signal) and the
    /// last line it wrote on stderr.
    Failed {
        program: String,
        code: Option<i32>,
        stderr: String,
    },
}

impl fmt::Display for RunError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoProgram => formatter.write_str("empty argv"),
            Self::Missing(program) => write!(formatter, "{program}: not installed"),
            Self::Spawn(detail) => write!(formatter, "cannot start: {detail}"),
            Self::Deadline(program) => write!(formatter, "{program}: killed at the deadline"),
            Self::Failed {
                program,
                code,
                stderr,
            } => match code {
                Some(code) => write!(formatter, "{program}: exit {code}: {stderr}"),
                None => write!(formatter, "{program}: killed by a signal: {stderr}"),
            },
        }
    }
}

impl std::error::Error for RunError {}

/// Runs `argv` (the program first), feeding `stdin` when given, and kills it
/// at `deadline`.
///
/// # Errors
///
/// [`RunError`] for a missing program, a failed start, the deadline or an
/// unsuccessful exit.
pub fn run(
    argv: &[OsString],
    stdin: Option<&[u8]>,
    deadline: Duration,
) -> Result<Output, RunError> {
    run_with(argv, stdin, deadline, true)
}

/// [`run`] for a child whose standard output and error go nowhere: a forked
/// server it leaves behind inherits no pipe of this process. A failure
/// carries no stderr line.
///
/// # Errors
///
/// As [`run`].
pub fn run_quiet(
    argv: &[OsString],
    stdin: Option<&[u8]>,
    deadline: Duration,
) -> Result<(), RunError> {
    run_with(argv, stdin, deadline, false).map(|_| ())
}

fn run_with(
    argv: &[OsString],
    stdin: Option<&[u8]>,
    deadline: Duration,
    piped: bool,
) -> Result<Output, RunError> {
    let (program, args) = argv.split_first().ok_or(RunError::NoProgram)?;
    let name = program.to_string_lossy().into_owned();
    let output = || if piped { Stdio::piped() } else { Stdio::null() };
    let mut child = Command::new(program)
        .args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(output())
        .stderr(output())
        .spawn()
        .map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => RunError::Missing(name.clone()),
            _ => RunError::Spawn(format!("{name}: {error}")),
        })?;

    if let (Some(bytes), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let bytes = bytes.to_vec();
        // A child that never reads must not hold this thread past the
        // deadline: the write ends when the child is killed.
        std::thread::spawn(move || {
            let _ = pipe.write_all(&bytes);
        });
    }
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());

    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() < deadline => {
                std::thread::sleep(Duration::from_millis(5));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(RunError::Deadline(name));
            }
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(RunError::Spawn(format!("{name}: {error}")));
            }
        }
    };
    let stdout = stdout.recv_timeout(DRAIN_GRACE).unwrap_or_default();
    let stderr = stderr.recv_timeout(DRAIN_GRACE).unwrap_or_default();
    if status.success() {
        return Ok(Output { stdout, stderr });
    }
    Err(RunError::Failed {
        program: name,
        code: status.code(),
        stderr: last_line(&stderr),
    })
}

/// A child that runs until it is told to stop. Its standard output goes
/// nowhere; its standard error is drained for the line a failure shows.
pub struct Running {
    name: String,
    pid: Pid,
    /// Set once the child is reaped: its pid may name another process from
    /// then on, so it is never signalled or waited for again.
    reaped: bool,
    stderr: mpsc::Receiver<Vec<u8>>,
}

/// How a [`Running`] child ended.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Exit {
    pub code: Option<i32>,
    /// The last line it wrote on stderr.
    pub stderr: String,
}

/// Starts `argv` (the program first, looked up in `PATH` unless it has a
/// slash) and keeps it running. `stdin` becomes the child's standard input
/// when given (how a file descriptor is handed to a child without leaking
/// it to any other); else nothing.
///
/// The child starts with an empty signal mask and SIGINT, SIGTERM and
/// SIGPIPE at their default, whatever the starting thread blocks or
/// ignores: a thread that blocks SIGINT and SIGTERM (the window's loop did,
/// for its signalfd, until the runtime took handlers instead) hands that to
/// every later thread, and a child holding it would never see the SIGINT
/// [`Running::interrupt`] sends. The standard library's `Command`
/// passes the mask on, so the child is made with `posix_spawn`.
///
/// # Errors
///
/// [`RunError`] for a missing program or a failed start.
pub fn start(argv: &[OsString], stdin: Option<OwnedFd>) -> Result<Running, RunError> {
    let program = argv.first().ok_or(RunError::NoProgram)?;
    let name = program.to_string_lossy().into_owned();
    let spawn_error =
        |what: &str, error: std::io::Error| RunError::Spawn(format!("{name}: {what}: {error}"));
    let words = argv
        .iter()
        .map(|word| c_string(word.as_bytes()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| spawn_error("argv", error))?;
    let environment = std::env::vars_os()
        .map(|(key, value)| {
            let mut pair = key.into_vec();
            pair.push(b'=');
            pair.extend_from_slice(value.as_bytes());
            c_string(&pair)
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| spawn_error("environment", error))?;
    // Every descriptor made here is close-on-exec, and so must be `stdin`
    // (the portal's is): the child keeps only the three it is given below.
    let null = std::fs::File::options()
        .read(true)
        .write(true)
        .open("/dev/null")
        .map_err(|error| spawn_error("/dev/null", error))?;
    let input = stdin.as_ref().map_or_else(|| null.as_fd(), AsFd::as_fd);
    let (reader, writer) = std::io::pipe().map_err(|error| spawn_error("pipe", error))?;
    let pid =
        spawn(&words, &environment, [input, null.as_fd(), writer.as_fd()]).map_err(|errno| {
            match errno {
                Errno::ENOENT => RunError::Missing(name.clone()),
                errno => spawn_error("posix_spawn", errno.into()),
            }
        })?;
    drop(writer);
    Ok(Running {
        name,
        pid,
        reaped: false,
        stderr: drain(Some(reader)),
    })
}

fn c_string(bytes: &[u8]) -> Result<CString, std::io::Error> {
    CString::new(bytes)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidInput, error))
}

/// `posix_spawnp` with `std` as the child's descriptors 0, 1 and 2, an empty
/// signal mask and SIGINT, SIGTERM and SIGPIPE at their default.
fn spawn(argv: &[CString], environment: &[CString], std: [BorrowedFd<'_>; 3]) -> nix::Result<Pid> {
    let mut actions = PosixSpawnFileActions::init()?;
    for (target, fd) in (0..).zip(std) {
        actions.add_dup2(fd.as_raw_fd(), target)?;
    }
    let mut attributes = PosixSpawnAttr::init()?;
    attributes.set_sigmask(&SigSet::empty())?;
    let mut defaults = SigSet::empty();
    for signal in [Signal::SIGINT, Signal::SIGTERM, Signal::SIGPIPE] {
        defaults.add(signal);
    }
    attributes.set_sigdefault(&defaults)?;
    attributes.set_flags(
        PosixSpawnFlags::POSIX_SPAWN_SETSIGMASK | PosixSpawnFlags::POSIX_SPAWN_SETSIGDEF,
    )?;
    let program = argv.first().ok_or(Errno::EINVAL)?;
    posix_spawnp(program, &actions, &attributes, argv, environment)
}

impl Running {
    /// The program, as started.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// `Some` once the child has exited, without waiting.
    pub fn poll(&mut self) -> Option<Exit> {
        if self.reaped {
            return Some(self.exit(None));
        }
        match waitpid(self.pid, Some(WaitPidFlag::WNOHANG)) {
            Ok(WaitStatus::Exited(_, code)) => Some(self.reaped(Some(code))),
            Ok(WaitStatus::Signaled(..)) | Err(_) => Some(self.reaped(None)),
            Ok(_) => None,
        }
    }

    /// Sends SIGINT: `gst-launch-1.0 -e` finishes its file on it.
    ///
    /// # Errors
    ///
    /// The signal could not be sent (the child is gone).
    pub fn interrupt(&mut self) -> Result<(), RunError> {
        if self.reaped {
            return Err(RunError::Spawn(format!(
                "{}: SIGINT: already exited",
                self.name
            )));
        }
        kill(self.pid, Signal::SIGINT)
            .map_err(|error| RunError::Spawn(format!("{}: SIGINT: {error}", self.name)))
    }

    /// Waits for the exit up to `deadline`, then kills the child; whether it
    /// exited on its own.
    pub fn wait_until(&mut self, deadline: Duration) -> (bool, Exit) {
        let started = Instant::now();
        loop {
            if let Some(exit) = self.poll() {
                return (true, exit);
            }
            if started.elapsed() >= deadline {
                return (false, self.kill());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Kills the child and reaps it.
    pub fn kill(&mut self) -> Exit {
        if self.reaped {
            return self.exit(None);
        }
        let _ = kill(self.pid, Signal::SIGKILL);
        let code = loop {
            match waitpid(self.pid, None) {
                Err(nix::errno::Errno::EINTR) => {}
                Ok(WaitStatus::Exited(_, code)) => break Some(code),
                _ => break None,
            }
        };
        self.reaped(code)
    }

    fn reaped(&mut self, code: Option<i32>) -> Exit {
        self.reaped = true;
        self.exit(code)
    }

    fn exit(&mut self, code: Option<i32>) -> Exit {
        let stderr = self.stderr.recv_timeout(DRAIN_GRACE).unwrap_or_default();
        Exit {
            code,
            stderr: last_line(&stderr),
        }
    }
}

fn last_line(stderr: &[u8]) -> String {
    String::from_utf8_lossy(stderr)
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn drain<R: Read + Send + 'static>(pipe: Option<R>) -> mpsc::Receiver<Vec<u8>> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        let _ = sender.send(bytes);
    });
    receiver
}
