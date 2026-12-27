//! One watcher at a time answers the gamepad's Guide button: the one that
//! holds `$XDG_RUNTIME_DIR/pirita/guide.lock`. What a press does, and the
//! mark that sends a Guide pause to console mode instead of the strip.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use melibea_client::{ActionResult, ActionStatus, BlockedCode, BlockedReason, Request};
use rustix::fs::{flock, FlockOperation};

/// Holds the lock until dropped (the descriptor closes with it).
#[derive(Debug)]
pub struct Lock {
    _file: File,
}

fn open(runtime_dir: &Path) -> io::Result<File> {
    let dir = runtime_dir.join("pirita");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(dir.join("guide.lock"))
}

impl Lock {
    /// Waits until this process owns the lock; run it on a thread of its own.
    pub fn acquire(runtime_dir: &Path) -> io::Result<Self> {
        let file = open(runtime_dir)?;
        flock(&file, FlockOperation::LockExclusive)?;
        Ok(Self { _file: file })
    }

    /// The lock now, or `None` when another watcher holds it.
    pub fn try_acquire(runtime_dir: &Path) -> io::Result<Option<Self>> {
        let file = open(runtime_dir)?;
        match flock(&file, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => Ok(Some(Self { _file: file })),
            Err(rustix::io::Errno::WOULDBLOCK) => Ok(None),
            Err(errno) => Err(errno.into()),
        }
    }
}

/// What the strip's "Seguir" asks Melibea: resume the game this watcher saw
/// paused, else toggle the focused window.
pub fn on_press(last_paused: Option<u64>) -> Request {
    match last_paused {
        Some(id) => Request::Resume {
            window_id: Some(id),
        },
        None => Request::ToggleSuspend { window_id: None },
    }
}

/// How long after a press paused something the next press is ignored: the
/// console takes that long to appear, and a repeat would resume.
pub const REPEAT: Duration = Duration::from_secs(1);
/// How long a pause asked by Guide may take to be seen frozen.
pub const CONSOLE_EXPIRY: Duration = Duration::from_secs(5);

/// What the caller still has to do after a press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Nothing,
    /// The focused window is no game: resume the game paused last.
    ResumeLast,
}

/// The Guide presses of the watcher that holds the lock.
#[derive(Debug, Default)]
pub struct Presses {
    paused_at: Option<Instant>,
}

impl Presses {
    /// Asks to suspend the focused window. The console mark is left before
    /// asking, as the freeze may be seen before the reply arrives. `send`
    /// answers `None` when Melibea did not. It blocks, so `clock` is read
    /// again for when the pause was made.
    pub fn press(
        &mut self,
        runtime_dir: Option<&Path>,
        mut clock: impl FnMut() -> Instant,
        mut send: impl FnMut(Request) -> Option<ActionResult>,
    ) -> Answer {
        let now = clock();
        if self
            .paused_at
            .is_some_and(|at| now.saturating_duration_since(at) < REPEAT)
        {
            return Answer::Nothing;
        }
        if let Some(runtime) = runtime_dir {
            if let Err(error) = mark_console(runtime) {
                eprintln!("pirita: Guide: {error}");
            }
        }
        // No answer keeps the mark: the pause may still happen.
        let Some(reply) = send(Request::Suspend { window_id: None }) else {
            self.paused_at = Some(clock());
            return Answer::Nothing;
        };
        if reply.status == ActionStatus::Applied {
            self.paused_at = Some(clock());
            return Answer::Nothing;
        }
        if let Some(runtime) = runtime_dir {
            unmark_console(runtime);
        }
        match reply.status {
            // Already frozen: Guide toggles it back.
            ActionStatus::AlreadyInRequestedState => {
                send(Request::Resume {
                    window_id: reply.window_id,
                });
                Answer::Nothing
            }
            ActionStatus::WindowNotFound => Answer::ResumeLast,
            ActionStatus::Blocked
                if reply.reason.as_deref().is_some_and(|reason| {
                    BlockedReason::parse(reason).code == BlockedCode::NotAGame
                }) =>
            {
                Answer::ResumeLast
            }
            _ => Answer::Nothing,
        }
    }
}

fn mark_path(runtime_dir: &Path) -> PathBuf {
    runtime_dir.join("pirita").join("guide-pause")
}

/// Says that the next pause was asked by Guide, for whichever watcher sees it.
pub fn mark_console(runtime_dir: &Path) -> io::Result<()> {
    let path = mark_path(runtime_dir);
    if let Some(dir) = path.parent() {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
    }
    let temporary = path.with_extension(format!("new-{}", std::process::id()));
    fs::write(&temporary, b"")?;
    fs::rename(&temporary, &path)
}

/// Takes the mark back: nothing was paused.
pub fn unmark_console(runtime_dir: &Path) {
    let _ = fs::remove_file(mark_path(runtime_dir));
}

/// Whether this watcher's pause is Guide's: only one caller gets `true` for a
/// mark, and a mark older than [`CONSOLE_EXPIRY`] counts for none.
pub fn claim_console(runtime_dir: &Path, now: SystemTime) -> bool {
    let path = mark_path(runtime_dir);
    let Ok(written) = fs::metadata(&path).and_then(|meta| meta.modified()) else {
        return false;
    };
    let fresh = now
        .duration_since(written)
        .is_ok_and(|age| age <= CONSOLE_EXPIRY)
        // A file written after `now` was read is fresh too.
        || written > now;
    fs::remove_file(&path).is_ok() && fresh
}

#[cfg(test)]
mod tests {
    use melibea_client::Operation;

    use super::*;

    fn runtime(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("pirita-guide-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        path
    }

    fn reply(status: ActionStatus, reason: Option<&str>) -> ActionResult {
        ActionResult {
            operation: Operation::Suspend,
            requested_id: None,
            window_id: Some(7),
            status,
            reason: reason.map(str::to_owned),
        }
    }

    /// One press against a Melibea that answers `answer`; what was asked.
    fn press(
        presses: &mut Presses,
        runtime: &Path,
        now: Instant,
        answer: ActionResult,
    ) -> (Answer, Vec<Request>) {
        let mut sent = Vec::new();
        let got = presses.press(
            Some(runtime),
            || now,
            |request| {
                sent.push(request);
                Some(answer.clone())
            },
        );
        (got, sent)
    }

    const SUSPEND: Request = Request::Suspend { window_id: None };

    #[test]
    fn guide_over_a_second_game_pauses_it() {
        let dir = runtime("second");
        let mut presses = Presses::default();
        let applied = reply(ActionStatus::Applied, None);
        let (got, sent) = press(&mut presses, &dir, Instant::now(), applied);
        assert_eq!((got, sent), (Answer::Nothing, vec![SUSPEND]));
        // The mark stays for whichever watcher owns that game, once.
        assert!(claim_console(&dir, SystemTime::now()));
        assert!(!claim_console(&dir, SystemTime::now()));
    }

    #[test]
    fn guide_over_no_game_resumes_the_last_one_and_leaves_no_mark() {
        let dir = runtime("nogame");
        for answer in [
            reply(ActionStatus::Blocked, Some("not_a_game: no rule")),
            reply(ActionStatus::WindowNotFound, None),
        ] {
            let (got, _) = press(&mut Presses::default(), &dir, Instant::now(), answer);
            assert_eq!(got, Answer::ResumeLast);
            assert!(!claim_console(&dir, SystemTime::now()));
        }
        let other = reply(ActionStatus::Blocked, Some("protected_process: no"));
        let (got, _) = press(&mut Presses::default(), &dir, Instant::now(), other);
        assert_eq!(got, Answer::Nothing);
    }

    #[test]
    fn a_quick_second_press_does_not_resume() {
        let dir = runtime("twice");
        let mut presses = Presses::default();
        let start = Instant::now();
        press(
            &mut presses,
            &dir,
            start,
            reply(ActionStatus::Applied, None),
        );
        let frozen = reply(ActionStatus::AlreadyInRequestedState, None);
        let (got, sent) = press(&mut presses, &dir, start + REPEAT / 2, frozen.clone());
        assert_eq!((got, sent), (Answer::Nothing, Vec::new()));
        // Later, the same press toggles the paused window back.
        let (_, sent) = press(&mut presses, &dir, start + REPEAT, frozen);
        assert_eq!(sent, vec![SUSPEND, Request::Resume { window_id: Some(7) }]);
        assert!(!claim_console(&dir, SystemTime::now()));
    }

    #[test]
    fn an_old_mark_claims_nothing_and_an_unanswered_press_keeps_it() {
        let dir = runtime("stale");
        Presses::default().press(Some(&dir), Instant::now, |_| None);
        let later = SystemTime::now() + CONSOLE_EXPIRY + Duration::from_secs(1);
        assert!(!claim_console(&dir, later));
        Presses::default().press(Some(&dir), Instant::now, |_| None);
        assert!(claim_console(&dir, SystemTime::now()));
    }

    #[test]
    fn a_slow_or_missing_reply_still_ignores_the_next_press() {
        let dir = runtime("slow");
        for answer in [Some(reply(ActionStatus::Applied, None)), None] {
            let mut presses = Presses::default();
            let start = Instant::now();
            let replied = start + 2 * REPEAT;
            let mut at = start;
            presses.press(
                Some(&dir),
                || std::mem::replace(&mut at, replied),
                |_| answer.clone(),
            );
            let mut sent = 0;
            presses.press(
                Some(&dir),
                || replied + REPEAT / 2,
                |_| {
                    sent += 1;
                    None
                },
            );
            assert_eq!(sent, 0);
        }
    }
}
