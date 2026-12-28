//! The force-close worker: one thread that ends one process at a time
//! through its pidfd, after [`judge`] allowed it.

use std::fs::File;
use std::io::{self, Read};
use std::os::fd::OwnedFd;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use celestina_shell::unresponsive::{
    is_satellite, judge, status_uids, ForceOutcome, HungKey, ProcFacts, SelfFacts,
};
use celestina_wayland::Sender;
use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::io::Errno;
use rustix::process::{
    getpid, getppid, getsid, getuid, pidfd_open, pidfd_send_signal, Pid, PidfdFlags, Signal,
};

use crate::message::Message;
use crate::providers::Worker;

/// How long a process has to obey `SIGTERM` before `SIGKILL`.
pub const GRACE: Duration = Duration::from_secs(3);
/// How long after the process ended the outcome is reported (D5).
pub const SETTLE: Duration = Duration::from_secs(3);
/// How long the process has to vanish after `SIGKILL`.
pub const KILL_WAIT: Duration = Duration::from_secs(1);
/// Force requests waiting for the worker; one more is refused.
pub const FORCE_QUEUE: usize = 4;

/// The longest single wait: how often every wait looks at the shutdown flag.
const SLICE: Duration = Duration::from_millis(250);
/// The most of `/proc/<pid>/status` that is read; the `Uid:` line is near
/// the top.
const STATUS_LIMIT: u64 = 4096;

/// The three waits of [`force_with`].
#[derive(Clone, Copy, Debug)]
struct Timings {
    grace: Duration,
    settle: Duration,
    kill_wait: Duration,
}

const TIMINGS: Timings = Timings {
    grace: GRACE,
    settle: SETTLE,
    kill_wait: KILL_WAIT,
};

/// The shell's own facts for [`judge`]. The compositor is the peer of a
/// fresh connection to `niri_socket`, `None` without a socket or on any
/// error (D4), and also when the shell's own session cannot be read, so a
/// fact the shell does not know refuses every pid.
#[must_use]
pub fn self_facts(niri_socket: Option<&Path>) -> SelfFacts {
    let shell = getpid().as_raw_pid();
    let own_session = getsid(None).map(Pid::as_raw_pid).ok();
    SelfFacts {
        uid: getuid().as_raw(),
        shell,
        parent: getppid().map(Pid::as_raw_pid),
        compositor: own_session.and(niri_socket.and_then(compositor_pid)),
        own_session: own_session.unwrap_or(shell),
    }
}

fn compositor_pid(socket: &Path) -> Option<i32> {
    let stream = UnixStream::connect(socket).ok()?;
    rustix::net::sockopt::socket_peercred(&stream)
        .ok()
        .map(|cred| cred.pid.as_raw_pid())
}

/// Ends `pid` if [`judge`] allows it: `SIGTERM`, [`GRACE`], `SIGKILL`,
/// [`KILL_WAIT`], then [`SETTLE`] before [`ForceOutcome::Ended`].
#[must_use]
pub fn force(pid: i32, me: &SelfFacts, shutdown: &AtomicBool) -> ForceOutcome {
    force_with(pid, me, TIMINGS, shutdown)
}

/// [`force`] with its waits given. The order is the guard against a reused
/// pid: the pidfd is opened before anything is read, and a pidfd that is
/// readable after the reads means the facts may describe another process.
fn force_with(pid: i32, me: &SelfFacts, timings: Timings, shutdown: &AtomicBool) -> ForceOutcome {
    let Some(raw) = Pid::from_raw(pid).filter(|_| pid > 0) else {
        return ForceOutcome::Refused(celestina_shell::unresponsive::Refusal::NotAProcess);
    };
    let Ok(pidfd) = pidfd_open(raw, PidfdFlags::empty()) else {
        return ForceOutcome::Failed;
    };
    let Some(facts) = proc_facts(raw) else {
        return ForceOutcome::Failed;
    };
    if let Err(refusal) = judge(pid, &facts, me) {
        return ForceOutcome::Refused(refusal);
    }
    match wait_exit(&pidfd, Duration::ZERO, shutdown) {
        Wait::Alive => {}
        Wait::Exited | Wait::Shutdown | Wait::Broken => return ForceOutcome::Failed,
    }
    if pidfd_send_signal(&pidfd, Signal::TERM).is_err() {
        return ForceOutcome::Failed;
    }
    match wait_exit(&pidfd, timings.grace, shutdown) {
        Wait::Exited => {}
        Wait::Alive => {
            match pidfd_send_signal(&pidfd, Signal::KILL) {
                // `ESRCH`: it exited between the wait and the signal.
                Ok(()) | Err(Errno::SRCH) => {}
                Err(_) => return ForceOutcome::Failed,
            }
            match wait_exit(&pidfd, timings.kill_wait, shutdown) {
                Wait::Exited => {}
                Wait::Alive | Wait::Shutdown | Wait::Broken => return ForceOutcome::Failed,
            }
        }
        Wait::Shutdown | Wait::Broken => return ForceOutcome::Failed,
    }
    if sleep_sliced(timings.settle, shutdown) {
        ForceOutcome::Ended
    } else {
        ForceOutcome::Failed
    }
}

/// The name of `pid`; `comm` holds 15 bytes and a newline.
pub(super) fn read_comm(pid: i32) -> Option<String> {
    std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()
}

/// The wait of a window the compositor was asked to close: nothing is
/// signalled.
fn settle(total: Duration, shutdown: &AtomicBool) -> ForceOutcome {
    if sleep_sliced(total, shutdown) {
        ForceOutcome::Ended
    } else {
        ForceOutcome::Failed
    }
}

/// The uids and session of `pid`, read after its pidfd was opened.
fn proc_facts(pid: Pid) -> Option<ProcFacts> {
    let mut status = String::new();
    File::open(format!("/proc/{}/status", pid.as_raw_pid()))
        .ok()?
        .take(STATUS_LIMIT)
        .read_to_string(&mut status)
        .ok()?;
    Some(ProcFacts {
        uids: status_uids(&status)?,
        sid: getsid(Some(pid)).ok()?.as_raw_pid(),
        // Unreadable reads as `None`: a process that may be the satellite is
        // not signalled.
        satellite: is_satellite(&read_comm(pid.as_raw_pid())?),
    })
}

/// How a wait on a pidfd ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wait {
    /// The pidfd is readable: the process exited.
    Exited,
    /// The budget ran out with the process still running.
    Alive,
    /// The shutdown flag was raised.
    Shutdown,
    /// `poll` failed.
    Broken,
}

/// Waits up to `budget` for the process behind `pidfd` to exit, in slices of
/// [`SLICE`], looking at `shutdown` before each. A zero budget only looks.
fn wait_exit(pidfd: &OwnedFd, budget: Duration, shutdown: &AtomicBool) -> Wait {
    let start = Instant::now();
    loop {
        if shutdown.load(Ordering::Acquire) {
            return Wait::Shutdown;
        }
        let left = budget.saturating_sub(start.elapsed());
        let Ok(timeout) = Timespec::try_from(left.min(SLICE)) else {
            return Wait::Broken;
        };
        let mut fds = [PollFd::new(pidfd, PollFlags::IN)];
        match poll(&mut fds, Some(&timeout)) {
            Ok(_) if fds[0].revents().contains(PollFlags::IN) => return Wait::Exited,
            Ok(_) | Err(Errno::INTR) => {}
            Err(_) => return Wait::Broken,
        }
        if left.is_zero() {
            return Wait::Alive;
        }
    }
}

/// Sleeps `total` in slices of [`SLICE`]; `false` if `shutdown` rose.
fn sleep_sliced(total: Duration, shutdown: &AtomicBool) -> bool {
    let start = Instant::now();
    loop {
        if shutdown.load(Ordering::Acquire) {
            return false;
        }
        let left = total.saturating_sub(start.elapsed());
        if left.is_zero() {
            return true;
        }
        thread::sleep(left.min(SLICE));
    }
}

/// The handle of the force-close worker: requests go in through a queue of
/// [`FORCE_QUEUE`]; each answer reaches the loop as
/// [`Message::ForceClosed`].
#[derive(Debug)]
pub struct ForceCloser {
    requests: SyncSender<(HungKey, Option<i32>)>,
}

impl ForceCloser {
    /// Starts the worker.
    ///
    /// # Errors
    ///
    /// The failure to start the thread.
    pub fn spawn(
        shutdown: &Arc<AtomicBool>,
        sender: Sender<Message>,
    ) -> io::Result<(Self, Worker)> {
        let (requests, queue) = mpsc::sync_channel(FORCE_QUEUE);
        let flag = Arc::clone(shutdown);
        let worker = Worker::spawn("force-close", shutdown, move || {
            serve(&queue, &flag, |key, outcome| {
                sender.send(Message::ForceClosed { key, outcome }).is_ok()
            });
        })?;
        Ok((Self { requests }, worker))
    }

    /// Asks the worker to end `pid` for `key`, or with no pid only to answer
    /// after [`SETTLE`]; `false` when the queue is full or the worker stopped
    /// (the loop then answers the key as failed).
    #[must_use]
    pub fn request(&self, key: HungKey, pid: Option<i32>) -> bool {
        self.requests.try_send((key, pid)).is_ok()
    }
}

/// The worker's body: one request at a time until shutdown, until every
/// handle is gone, or until the loop stops listening.
fn serve(
    queue: &Receiver<(HungKey, Option<i32>)>,
    shutdown: &AtomicBool,
    mut publish: impl FnMut(HungKey, ForceOutcome) -> bool,
) {
    while !shutdown.load(Ordering::Acquire) {
        match queue.recv_timeout(SLICE) {
            Ok((key, pid)) => {
                let outcome = match pid {
                    Some(pid) => {
                        let socket = std::env::var_os("NIRI_SOCKET");
                        let me = self_facts(socket.as_deref().map(Path::new));
                        force(pid, &me, shutdown)
                    }
                    None => settle(SETTLE, shutdown),
                };
                if !publish(key, outcome) {
                    return;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;
    use std::process::{Child, Command};

    const FAST: Timings = Timings {
        grace: Duration::from_millis(300),
        settle: Duration::from_millis(50),
        kill_wait: Duration::from_millis(500),
    };

    fn me() -> SelfFacts {
        SelfFacts {
            uid: getuid().as_raw(),
            shell: getpid().as_raw_pid(),
            parent: getppid().map(Pid::as_raw_pid),
            compositor: Some(i32::MAX),
            own_session: getsid(None).map(Pid::as_raw_pid).unwrap_or(0),
        }
    }

    fn pid_of(child: &Child) -> i32 {
        i32::try_from(child.id()).unwrap_or(0)
    }

    fn sleeper() -> Child {
        Command::new("sleep").arg("30").spawn().unwrap()
    }

    /// A child that ignores `TERM`, returned once `sleep` runs (it inherits
    /// the ignored disposition through `exec`).
    fn stubborn() -> Child {
        let child = Command::new("sh")
            .args(["-c", "trap '' TERM; exec sleep 30"])
            .spawn()
            .unwrap();
        let comm = format!("/proc/{}/comm", child.id());
        let start = Instant::now();
        while std::fs::read_to_string(&comm).unwrap_or_default().trim() != "sleep" {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "sh never ran sleep"
            );
            thread::sleep(Duration::from_millis(5));
        }
        child
    }

    #[test]
    fn term_ends_a_process_that_obeys() {
        let mut child = sleeper();
        let outcome = force_with(pid_of(&child), &me(), FAST, &AtomicBool::new(false));
        let status = child.wait().unwrap();
        assert_eq!(outcome, ForceOutcome::Ended);
        assert_eq!(status.signal(), Some(Signal::TERM.as_raw()));
    }

    #[test]
    fn kill_follows_when_term_is_ignored() {
        let mut child = stubborn();
        let start = Instant::now();
        let outcome = force_with(pid_of(&child), &me(), FAST, &AtomicBool::new(false));
        let status = child.wait().unwrap();
        assert_eq!(outcome, ForceOutcome::Ended);
        assert_eq!(status.signal(), Some(Signal::KILL.as_raw()));
        assert!(start.elapsed() >= FAST.grace);
    }

    /// The child exited but is not reaped yet, so its pid cannot be reused
    /// and the test signals nothing it did not start; its pidfd is readable,
    /// as for any process that exited.
    #[test]
    fn exited_process_is_not_signalled() {
        let mut child = Command::new("sh").args(["-c", "exit 7"]).spawn().unwrap();
        let stat = format!("/proc/{}/stat", child.id());
        let start = Instant::now();
        while !std::fs::read_to_string(&stat)
            .unwrap_or_default()
            .rsplit(')')
            .next()
            .is_some_and(|rest| rest.trim_start().starts_with('Z'))
        {
            assert!(start.elapsed() < Duration::from_secs(5), "sh never exited");
            thread::sleep(Duration::from_millis(5));
        }
        let pid = Pid::from_raw(pid_of(&child)).unwrap();
        let pidfd = pidfd_open(pid, PidfdFlags::empty()).unwrap();
        let still = AtomicBool::new(false);
        // The facts still read and the judge allows it: only the readable
        // pidfd stops the force.
        assert!(proc_facts(pid).is_some_and(|facts| judge(pid.as_raw_pid(), &facts, &me()).is_ok()));
        assert_eq!(wait_exit(&pidfd, Duration::ZERO, &still), Wait::Exited);
        let outcome = force_with(pid.as_raw_pid(), &me(), FAST, &still);
        let status = child.wait().unwrap();
        assert_eq!(outcome, ForceOutcome::Failed);
        assert_eq!(status.code(), Some(7));
    }

    #[test]
    fn judge_refusal_sends_nothing() {
        let mut child = sleeper();
        let pid = pid_of(&child);
        let me = SelfFacts {
            compositor: Some(pid),
            ..me()
        };
        let outcome = force_with(pid, &me, FAST, &AtomicBool::new(false));
        let alive = child.try_wait().unwrap().is_none();
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(
            outcome,
            ForceOutcome::Refused(celestina_shell::unresponsive::Refusal::Compositor)
        );
        assert!(alive);
    }

    #[test]
    fn shutdown_aborts_the_wait() {
        let mut child = stubborn();
        let shutdown = Arc::new(AtomicBool::new(false));
        let raise = {
            let shutdown = Arc::clone(&shutdown);
            thread::spawn(move || {
                thread::sleep(Duration::from_millis(100));
                shutdown.store(true, Ordering::Release);
            })
        };
        let slow = Timings {
            grace: Duration::from_secs(20),
            ..FAST
        };
        let start = Instant::now();
        let outcome = force_with(pid_of(&child), &me(), slow, &shutdown);
        let took = start.elapsed();
        raise.join().unwrap();
        let alive = child.try_wait().unwrap().is_none();
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(outcome, ForceOutcome::Failed);
        assert!(took < Duration::from_secs(2), "took {took:?}");
        assert!(alive, "TERM is ignored and KILL never came");
    }

    #[test]
    fn self_facts_without_socket_has_no_compositor() {
        let facts = self_facts(None);
        assert_eq!(facts.compositor, None);
        assert_eq!(facts.uid, getuid().as_raw());
        assert_eq!(facts.shell, getpid().as_raw_pid());
        let missing = self_facts(Some(Path::new("/nonexistent/celestina-niri.sock")));
        assert_eq!(missing.compositor, None);
    }
}
