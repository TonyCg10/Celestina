//! The AUR operation: one `aur-session` helper (one password), the bridge
//! socket, and paru as the user with `paru-sudo` as its sudo. A review stop
//! keeps the session open while the person reviews in Barita.

use std::io::BufReader;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use malaquita_proto::paru::SessionOp;
use malaquita_proto::{Answer, Event, Name, Outcome, Request, QUESTION_DEADLINE_SECS};

use super::helper::{collect_stderr, exit_outcome, next_event, spawn, write_line, HelperPaths};
use super::{pipe_readers, GroupStop, RunEvent};
use crate::bridge::{proc_parent, serve, Bridge, Peer, SessionLink};

/// Where the AUR run finds its programs and directories.
#[derive(Debug, Clone)]
pub struct AurConfig {
    pub helper: HelperPaths,
    pub paru: PathBuf,
    /// `~/.local/libexec/malaquita/paru-sudo`.
    pub paru_sudo: PathBuf,
    pub runtime_dir: PathBuf,
    pub proc_root: PathBuf,
}

/// What paru is asked to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParuMode {
    Install(Vec<Name>),
    /// `-Sua`: every AUR update.
    UpdateAll,
}

/// How a paru run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParuEnd {
    Done,
    /// Calisto stopped the build: the person reviews, then `run_paru` again.
    ReviewStop {
        pkgbase: String,
    },
    Failed {
        status: Option<i32>,
    },
    Cancelled,
}

/// Calisto's pending reviews as `(pkgbase, created)`, read through its
/// client; a fake in tests.
pub trait PendingReviews {
    fn pending(&self) -> Vec<(String, String)>;
}

/// The session helper's pipes: [`SessionLink`] over JSON lines.
pub struct SessionHelper {
    child: Child,
    stdin: Option<ChildStdin>,
    reader: BufReader<ChildStdout>,
    stderr: Option<JoinHandle<String>>,
    answers: Receiver<Answer>,
}

impl SessionHelper {
    fn start(
        paths: &HelperPaths,
        names: &[Name],
        answers: Receiver<Answer>,
    ) -> std::io::Result<Self> {
        let mut child = spawn(
            paths,
            &Request::AurSession {
                names: names.to_vec(),
            }
            .to_argv(),
        )?;
        let stderr = collect_stderr(&mut child);
        let stdin = child.stdin.take();
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| std::io::Error::other("no stdout"))?;
        Ok(Self {
            child,
            stdin,
            reader: BufReader::new(stdout),
            stderr,
            answers,
        })
    }

    fn ended(&mut self) -> Outcome {
        self.stdin = None;
        let status = self.child.wait().ok().and_then(|s| s.code());
        let stderr = self
            .stderr
            .take()
            .and_then(|h| h.join().ok())
            .unwrap_or_default();
        exit_outcome(status, &stderr)
    }

    /// Closes the session: the helper exits when its stdin closes.
    fn close(mut self) {
        self.stdin = None;
        let _ = self.child.wait();
    }
}

impl SessionLink for SessionHelper {
    fn perform(&mut self, op: &SessionOp, on_event: &mut dyn FnMut(&Event)) -> Outcome {
        let Some(stdin) = self.stdin.as_mut() else {
            return self.ended();
        };
        if write_line(stdin, op).is_err() {
            return self.ended();
        }
        loop {
            match next_event(&mut self.reader) {
                None => return self.ended(),
                Some(Event::Result { outcome }) => return outcome,
                Some(event @ Event::Question { .. }) => {
                    on_event(&event);
                    let reply = self
                        .answers
                        .recv_timeout(Duration::from_secs(QUESTION_DEADLINE_SECS));
                    let sent = match (reply, self.stdin.as_mut()) {
                        (Ok(answer), Some(stdin)) => write_line(stdin, &answer).is_ok(),
                        _ => false,
                    };
                    // No answer in time, or the window dropped the sender:
                    // closing stdin cancels the transaction.
                    if !sent {
                        self.stdin = None;
                    }
                }
                Some(event) => on_event(&event),
            }
        }
    }
}

/// One AUR operation's session.
pub struct AurSession {
    cfg: AurConfig,
    helper: SessionHelper,
    cancel: std::sync::Arc<AtomicBool>,
    last_probe: Instant,
    probe_every: Duration,
}

/// The session helper exits after 30 minutes without an operation; a probe
/// this often keeps it for a long build or review.
const PROBE_EVERY: Duration = Duration::from_secs(300);

impl AurSession {
    /// Starts the session helper (the one password) and checks it answers.
    ///
    /// # Errors
    /// The outcome that stopped it: `NoAgent`, `Denied`, `Failed`…
    pub fn start(
        cfg: AurConfig,
        names: &[Name],
        answers: Receiver<Answer>,
    ) -> Result<Self, Outcome> {
        let mut helper =
            SessionHelper::start(&cfg.helper, names, answers).map_err(|error| Outcome::Failed {
                message: error.to_string(),
            })?;
        match helper.perform(&SessionOp::Probe, &mut |_| {}) {
            Outcome::Done => Ok(Self {
                cfg,
                helper,
                cancel: std::sync::Arc::new(AtomicBool::new(false)),
                last_probe: Instant::now(),
                probe_every: PROBE_EVERY,
            }),
            other => {
                helper.close();
                Err(other)
            }
        }
    }

    /// Probes the helper when it has been quiet for a while, so its idle
    /// timeout never ends a session that is still in use. `run_paru` calls it
    /// while paru runs; the caller calls it while the person reviews.
    pub fn keep_alive(&mut self) {
        if self.last_probe.elapsed() >= self.probe_every {
            self.last_probe = Instant::now();
            let _ = self.helper.perform(&SessionOp::Probe, &mut |_| {});
        }
    }

    /// Setting it kills the running paru.
    #[must_use]
    pub fn cancel_flag(&self) -> std::sync::Arc<AtomicBool> {
        self.cancel.clone()
    }

    /// Runs paru once; the session stays open for another run.
    pub fn run_paru(
        &mut self,
        mode: &ParuMode,
        reviews: &dyn PendingReviews,
        sink: &mut dyn FnMut(RunEvent),
    ) -> ParuEnd {
        let before = reviews.pending();
        let bridge = match Bridge::open(&self.cfg.runtime_dir) {
            Ok(bridge) => bridge,
            Err(error) => {
                sink(RunEvent::Event(Event::Log {
                    line: format!("bridge: {error}"),
                }));
                return ParuEnd::Failed { status: None };
            }
        };
        let mut command = Command::new(&self.cfg.paru);
        command.arg(match mode {
            ParuMode::Install(_) => "-S",
            ParuMode::UpdateAll => "-Sua",
        });
        command.args([
            "--noconfirm",
            "--skipreview",
            "--batchinstall",
            "--nopgpfetch",
            "--sudo",
        ]);
        command.arg(&self.cfg.paru_sudo);
        if let ParuMode::Install(names) = mode {
            command.arg("--").args(names.iter().map(Name::as_str));
        }
        command.env("MALAQUITA_BRIDGE", bridge.path());
        command
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                sink(RunEvent::Event(Event::Log {
                    line: format!("paru: {error}"),
                }));
                return ParuEnd::Failed { status: None };
            }
        };
        let mut group = GroupStop::new(&child);
        let (tx, lines) = mpsc::channel::<String>();
        let readers = pipe_readers(&mut child, &tx);
        drop(tx);
        let root = child.id();
        let proc_root = self.cfg.proc_root.clone();
        let parent_of = move |pid: u32| proc_parent(&proc_root, pid);
        let status = loop {
            for line in lines.try_iter() {
                sink(RunEvent::Event(Event::Log { line }));
            }
            self.keep_alive();
            if self.cancel.load(Ordering::Relaxed) {
                group.stop();
            }
            if let Ok(Some(status)) = child.try_wait() {
                break status.code();
            }
            match bridge.accept_nonblocking(root, &parent_of) {
                Ok(Some(Peer::Allowed(stream))) => {
                    let _ = serve(stream, &mut self.helper, &mut |event| {
                        sink(RunEvent::Event(event.clone()))
                    });
                }
                Ok(Some(Peer::Refused { pid, reason })) => {
                    sink(RunEvent::Event(Event::Log {
                        line: format!("bridge refused pid {pid}: {reason}"),
                    }));
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(20)),
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        };
        // Descendants that outlive paru would hold the pipes open.
        group.reap();
        for reader in readers {
            let _ = reader.join();
        }
        for line in lines.try_iter() {
            sink(RunEvent::Event(Event::Log { line }));
        }
        self.last_probe = Instant::now();
        if self.cancel.load(Ordering::Relaxed) {
            return ParuEnd::Cancelled;
        }
        if status == Some(0) {
            return ParuEnd::Done;
        }
        let stopped = reviews
            .pending()
            .into_iter()
            .find(|entry| !before.contains(entry));
        match stopped {
            Some((pkgbase, _)) => ParuEnd::ReviewStop { pkgbase },
            None => ParuEnd::Failed { status },
        }
    }

    /// Ends the session: its helper exits.
    pub fn close(self) {
        self.helper.close();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::run::helper::run_helper;
    use crate::run::testing::{dir, script};

    struct Reviews(RefCell<Vec<Vec<(String, String)>>>);
    impl PendingReviews for Reviews {
        fn pending(&self) -> Vec<(String, String)> {
            let mut calls = self.0.borrow_mut();
            if calls.len() > 1 {
                calls.remove(0)
            } else {
                calls[0].clone()
            }
        }
    }

    fn cfg(d: &std::path::Path, paru_body: &str) -> AurConfig {
        let pkexec = script(
            d,
            "pkexec",
            "echo started >> \"$(dirname \"$0\")/pkexec.log\"\nwhile read line; do echo '{\"event\":\"result\",\"outcome\":{\"kind\":\"done\"}}'; done",
        );
        let runtime = d.join("run");
        std::fs::create_dir_all(&runtime).expect("runtime");
        std::fs::set_permissions(
            &runtime,
            std::os::unix::fs::PermissionsExt::from_mode(0o700),
        )
        .expect("mode");
        AurConfig {
            helper: HelperPaths {
                pkexec,
                helper: PathBuf::from("/helper"),
            },
            paru: script(d, "paru", paru_body),
            paru_sudo: PathBuf::from("/shim"),
            runtime_dir: runtime,
            proc_root: PathBuf::from("/proc"),
        }
    }

    fn names() -> Vec<Name> {
        vec![Name::parse("xdg-ninja").expect("name")]
    }

    #[test]
    fn aur_review_stop_then_rerun() {
        let _guard = crate::run::testing::lock();
        let d = dir("paru");
        // Fails the first time, succeeds once the "approval" marker exists.
        let body = format!("[ -e {0}/approved ] && exit 0\nexit 1", d.display());
        let mut session =
            AurSession::start(cfg(&d, &body), &names(), mpsc::channel().1).expect("session");
        let reviews = Reviews(RefCell::new(vec![
            vec![],
            vec![("xdg-ninja".into(), "t1".into())],
        ]));
        let mut events = Vec::new();
        let first = session.run_paru(&ParuMode::Install(names()), &reviews, &mut |e| {
            events.push(e)
        });
        assert_eq!(
            first,
            ParuEnd::ReviewStop {
                pkgbase: "xdg-ninja".into()
            }
        );
        std::fs::write(d.join("approved"), "").expect("marker");
        let same = Reviews(RefCell::new(vec![vec![("xdg-ninja".into(), "t1".into())]]));
        assert_eq!(
            session.run_paru(&ParuMode::Install(names()), &same, &mut |_| {}),
            ParuEnd::Done
        );
        session.close();
        assert_eq!(
            std::fs::read_to_string(d.join("pkexec.log"))
                .expect("log")
                .lines()
                .count(),
            1,
            "one password"
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_failed_paru_without_a_new_review_is_a_failure() {
        let _guard = crate::run::testing::lock();
        let d = dir("paru");
        let mut session = AurSession::start(
            cfg(&d, "echo boom >&2; exit 4"),
            &names(),
            mpsc::channel().1,
        )
        .expect("session");
        let mut logs = Vec::new();
        let end = session.run_paru(
            &ParuMode::UpdateAll,
            &Reviews(RefCell::new(vec![vec![]])),
            &mut |e| logs.push(e),
        );
        assert_eq!(end, ParuEnd::Failed { status: Some(4) });
        assert!(logs.contains(&RunEvent::Event(Event::Log {
            line: "boom".into()
        })));
        session.close();
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_session_start_reports_a_denied_password() {
        let _guard = crate::run::testing::lock();
        let d = dir("paru");
        let mut c = cfg(&d, "exit 0");
        c.helper.pkexec = script(&d, "deny", "exit 126");
        assert_eq!(
            AurSession::start(c, &names(), mpsc::channel().1).err(),
            Some(Outcome::Denied)
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn upgrade_then_aur_is_two_sessions() {
        let _guard = crate::run::testing::lock();
        let d = dir("paru");
        let c = cfg(&d, "exit 0");
        let (tx, rx) = mpsc::channel();
        drop(tx); // the fake helper only ends when its stdin closes
        let events: Vec<_> = run_helper(&c.helper, &Request::Upgrade { install: vec![] }, rx)
            .expect("spawn")
            .collect();
        assert!(matches!(events.last(), Some(Event::Result { .. })));
        let session = AurSession::start(c, &names(), mpsc::channel().1).expect("session");
        session.close();
        assert_eq!(
            std::fs::read_to_string(d.join("pkexec.log"))
                .expect("log")
                .lines()
                .count(),
            2,
            "two passwords"
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_quiet_session_is_probed() {
        let _guard = crate::run::testing::lock();
        let d = dir("paru");
        let mut c = cfg(&d, "exit 0");
        c.helper.pkexec = script(
            &d,
            "pkexec2",
            "while read line; do echo \"$line\" >> \"$(dirname \"$0\")/ops.log\"; echo '{\"event\":\"result\",\"outcome\":{\"kind\":\"done\"}}'; done",
        );
        let mut session = AurSession::start(c, &names(), mpsc::channel().1).expect("session");
        session.keep_alive();
        let ops = || {
            std::fs::read_to_string(d.join("ops.log"))
                .expect("log")
                .lines()
                .count()
        };
        assert_eq!(ops(), 1, "only the start probe");
        session.probe_every = Duration::ZERO;
        session.keep_alive();
        assert_eq!(ops(), 2);
        session.close();
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn cancel_kills_the_whole_group() {
        let _guard = crate::run::testing::lock();
        let d = dir("paru");
        // The grandchild keeps both pipes open after paru itself is gone.
        let body = "sleep 30 &\nwait";
        let mut session =
            AurSession::start(cfg(&d, body), &names(), mpsc::channel().1).expect("session");
        let flag = session.cancel_flag();
        let started = Instant::now();
        let end = std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                flag.store(true, Ordering::Relaxed);
            });
            session.run_paru(
                &ParuMode::UpdateAll,
                &Reviews(RefCell::new(vec![vec![]])),
                &mut |_| {},
            )
        });
        assert_eq!(end, ParuEnd::Cancelled);
        assert!(started.elapsed() < Duration::from_secs(10));
        session.close();
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn cancel_kills_paru() {
        let _guard = crate::run::testing::lock();
        let d = dir("paru");
        let mut session =
            AurSession::start(cfg(&d, "sleep 30"), &names(), mpsc::channel().1).expect("session");
        session.cancel_flag().store(true, Ordering::Relaxed);
        let end = session.run_paru(
            &ParuMode::UpdateAll,
            &Reviews(RefCell::new(vec![vec![]])),
            &mut |_| {},
        );
        assert_eq!(end, ParuEnd::Cancelled);
        session.close();
        let _ = std::fs::remove_dir_all(d);
    }
}
