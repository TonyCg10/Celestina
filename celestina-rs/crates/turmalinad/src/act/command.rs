//! Children the daemon starts: a binding's `Command` (argv, never a shell,
//! killed with its process group past its deadline) and opened apps (left
//! running). One reaper thread owns them all.

use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{kill_process_group, Pid, Signal};

use crate::log::log;

/// How long a binding's command may run.
pub(crate) const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);
/// Timed commands alive at once, so a binding pressed in a loop cannot fill
/// the table; opened apps do not count (they stay open for hours).
const MAX_CHILDREN: usize = 32;
/// Opened apps alive at once: high, but a binding repeated in a loop stops.
const MAX_APPS: usize = 256;
const REAP_EVERY: Duration = Duration::from_millis(100);

struct Running {
    child: Child,
    group: Option<Pid>,
    deadline: Option<Instant>,
}

pub(crate) struct Runner {
    tx: SyncSender<Running>,
    alive: Arc<AtomicUsize>,
    apps: Arc<AtomicUsize>,
    timeout: Duration,
}

impl Runner {
    pub(crate) fn new(timeout: Duration) -> Runner {
        let (tx, rx) = mpsc::sync_channel::<Running>(MAX_CHILDREN);
        let apps = Arc::new(AtomicUsize::new(0));
        let open = Arc::clone(&apps);
        let alive = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&alive);
        let spawned = thread::Builder::new()
            .name("turmalina-children".into())
            .spawn(move || {
                let mut children: Vec<Running> = Vec::new();
                loop {
                    match rx.recv_timeout(REAP_EVERY) {
                        Ok(r) => children.push(r),
                        Err(RecvTimeoutError::Timeout) => {}
                        // The daemon is stopping: its children are in their own groups
                        // and outlive it.
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                    let now = Instant::now();
                    children.retain_mut(|r| {
                        if !matches!(r.child.try_wait(), Ok(None)) {
                            if r.deadline.is_some() {
                                count.fetch_sub(1, Ordering::Relaxed);
                            } else {
                                open.fetch_sub(1, Ordering::Relaxed);
                            }
                            return false;
                        }
                        if r.deadline.is_some_and(|d| now >= d) {
                            if let Some(group) = r.group {
                                let _ = kill_process_group(group, Signal::KILL);
                            }
                            let _ = r.child.kill();
                            let _ = r.child.wait();
                            count.fetch_sub(1, Ordering::Relaxed);
                            return false;
                        }
                        true
                    });
                }
            });
        if let Err(e) = spawned {
            log("command", &format!("no reaper thread: {e}"));
        }
        Runner {
            tx,
            alive,
            apps,
            timeout,
        }
    }

    /// Timed commands not yet reaped.
    pub(crate) fn alive(&self) -> usize {
        self.alive.load(Ordering::Relaxed)
    }

    /// Starts a binding's command; it is killed after the runner's timeout.
    pub(crate) fn command(&self, argv: &[String]) -> Result<(), String> {
        let argv: Vec<OsString> = argv.iter().map(OsString::from).collect();
        self.start(&argv, None, Some(self.timeout))
    }

    /// Starts an application, left running.
    pub(crate) fn app(&self, argv: &[OsString], cwd: Option<PathBuf>) -> Result<(), String> {
        self.start(argv, cwd, None)
    }

    fn start(
        &self,
        argv: &[OsString],
        cwd: Option<PathBuf>,
        timeout: Option<Duration>,
    ) -> Result<(), String> {
        let (program, args) = argv.split_first().ok_or("empty command")?;
        let timed = timeout.is_some();
        if timed && self.alive() >= MAX_CHILDREN {
            return Err("too many commands still running".to_owned());
        }
        if !timed && self.apps.load(Ordering::Relaxed) >= MAX_APPS {
            return Err("too many applications opened".to_owned());
        }
        let mut command = Command::new(program);
        command
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .process_group(0);
        if let Some(dir) = cwd {
            command.current_dir(dir);
        }
        let child = command
            .spawn()
            .map_err(|e| format!("{}: {e}", program.to_string_lossy()))?;
        let group = Some(Pid::from_child(&child));
        let counter = if timed { &self.alive } else { &self.apps };
        counter.fetch_add(1, Ordering::Relaxed);
        let running = Running {
            child,
            group,
            deadline: timeout.map(|t| Instant::now() + t),
        };
        self.tx.try_send(running).map_err(|e| {
            counter.fetch_sub(1, Ordering::Relaxed);
            let (TrySendError::Full(mut r) | TrySendError::Disconnected(mut r)) = e;
            let _ = r.child.kill();
            let _ = r.child.wait();
            "too many commands still running".to_owned()
        })
    }
}
