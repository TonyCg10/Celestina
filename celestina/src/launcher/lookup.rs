//! The launcher's side of one files search (CEL-I-031): when the worker is
//! started, which query it was last asked, which generation of its answers
//! the launcher keeps, and how long the answer has been pending.
//!
//! The worker is started on first entering the files mode and dropped with
//! the launcher, which ends its thread. It may publish an answer of a
//! generation the launcher no longer wants, and it never says that it died:
//! only the generation [`Lookup::ask`] last returned is accepted, and an
//! answer that has not come within [`GIVE_UP_AFTER`] is no longer waited for.

use std::{
    fmt,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use celestina_wayland::Sender;

use crate::message::Message;

use super::search::{
    files::{FileSearch, FilesNews, Limits},
    terms,
};
use super::state::FilesPhase;

/// How long an answer is pending before the launcher says it is searching.
pub const SEARCHING_AFTER: Duration = Duration::from_millis(150);

/// How long a query waits for its answer before the launcher stops showing
/// the searching state and shows the plain "no results" line.
pub const GIVE_UP_AFTER: Duration = Duration::from_secs(5);

/// How long the loader takes for one turn.
pub const TURN: Duration = Duration::from_millis(900);

/// The loader moves in steps of this many degrees: 24 a turn, one every
/// 37.5 ms, which the launcher's redraw deadline ([`AMBIENT_FRAME`]) keeps.
///
/// [`AMBIENT_FRAME`]: celestina_ui::AMBIENT_FRAME
pub const TURN_STEP: f32 = 15.0;

/// How far a loader has turned after `waited`, in degrees, in steps of
/// [`TURN_STEP`] (so a frame that falls in the same step builds nothing
/// new). Never wrapped to a turn: the tree turns a node on a spring toward
/// each new angle, and a drop from 345 to 0 would spin it back.
#[must_use]
pub fn turned(waited: Duration) -> f32 {
    let turned = 360.0 * waited.as_secs_f32() / TURN.as_secs_f32();
    (turned / TURN_STEP).floor() * TURN_STEP
}

/// Where the worker's answers go: the loop's message queue, from the worker's
/// thread, with the token of the search that gave them.
pub type Post = Box<dyn Fn(u64, FilesNews) + Send>;

/// The tokens handed out: each [`Lookup`] has its own, so an answer of an
/// earlier launcher's worker (each worker counts its generations from 1) is
/// never taken for the open launcher's.
static SEARCHES: AtomicU64 = AtomicU64::new(0);

/// The home directory the files mode walks: `$HOME` when it is an absolute
/// path (`celestina_core::xdg` keeps its own copy of this read private).
#[must_use]
pub fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

/// A [`Post`] that sends each answer to the loop as
/// [`Message::LauncherFiles`]. It holds one sender and nothing else, and
/// runs on the worker's thread; with no sender the answers are dropped.
#[must_use]
pub fn post_to(sender: Option<Sender<Message>>) -> Post {
    Box::new(move |search, news| {
        if let Some(sender) = &sender {
            if sender
                .send(Message::LauncherFiles { search, news })
                .is_err()
            {
                tracing::debug!("files: the loop is gone; the answer is dropped");
            }
        }
    })
}

type Starter = Box<dyn FnOnce() -> Option<FileSearch>>;

/// The files search of one open launcher.
pub struct Lookup {
    /// Starts the worker; taken on first use.
    starter: Option<Starter>,
    /// What marks this lookup's answers among those of other launchers'.
    token: u64,
    search: Option<FileSearch>,
    /// The text last asked in this visit to the mode, `None` outside it.
    asked: Option<String>,
    /// The generation the launcher keeps the answer of.
    generation: Option<u64>,
    /// When the pending query was asked; `None` when nothing is pending.
    since: Option<Instant>,
}

impl fmt::Debug for Lookup {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Lookup")
            .field("started", &self.search.is_some())
            .field("asked", &self.asked)
            .field("generation", &self.generation)
            .field("since", &self.since)
            .finish()
    }
}

impl Lookup {
    /// A lookup with no worker to start: the files mode says it is
    /// unavailable.
    #[must_use]
    pub fn none() -> Lookup {
        Lookup {
            starter: None,
            token: SEARCHES.fetch_add(1, Ordering::Relaxed) + 1,
            search: None,
            asked: None,
            generation: None,
            since: None,
        }
    }

    /// A lookup that walks `root` within `limits` when first asked, and
    /// delivers the answers to `post` with its token. Without a root the
    /// mode is unavailable.
    #[must_use]
    pub fn over(root: Option<PathBuf>, limits: Limits, post: Post) -> Lookup {
        let none = Lookup::none();
        let token = none.token;
        Lookup {
            starter: root.map(|root| {
                let notify = Box::new(move |news| post(token, news));
                Box::new(move || Some(FileSearch::start(root, limits, notify))) as Starter
            }),
            ..none
        }
    }

    /// The token its answers carry.
    #[must_use]
    pub fn token(&self) -> u64 {
        self.token
    }

    /// Whether the worker runs: false before it started, and once its thread
    /// has ended, for any reason.
    #[must_use]
    pub fn alive(&self) -> bool {
        self.search.as_ref().is_some_and(FileSearch::alive)
    }

    /// Whether the worker was started.
    #[must_use]
    pub fn started(&self) -> bool {
        self.search.is_some()
    }

    /// Whether the mode has no worker and cannot get one.
    #[must_use]
    pub fn unavailable(&self) -> bool {
        self.search.is_none() && self.starter.is_none()
    }

    /// The files mode shows `text`: the worker is started if it was not and
    /// asked for it, unless `text` has no term to look for. Returns whether
    /// anything changed; the same text again changes nothing.
    pub fn ask(&mut self, text: &str, now: Instant) -> bool {
        if self.asked.as_deref() == Some(text) {
            return false;
        }
        self.asked = Some(text.to_owned());
        self.generation = None;
        if self.search.is_none() {
            self.search = self.starter.take().and_then(|start| start());
        }
        if terms(text).is_empty() {
            self.since = None;
            return true;
        }
        if let Some(search) = &self.search {
            self.generation = Some(search.query(text));
            // The wait is the oldest question still unanswered: a key typed
            // meanwhile does not restart it.
            self.since.get_or_insert(now);
        }
        true
    }

    /// The mode is left: what was pending is forgotten and the worker stays
    /// for the next visit. Returns whether the mode had been asked.
    pub fn leave(&mut self) -> bool {
        self.generation = None;
        self.since = None;
        self.asked.take().is_some()
    }

    /// Whether an answer of `generation` from the search `token` is the one
    /// wanted.
    #[must_use]
    pub fn accepts(&self, token: u64, generation: u64) -> bool {
        token == self.token && self.generation == Some(generation)
    }

    /// The wanted answer came: nothing is pending.
    pub fn answered(&mut self) {
        self.since = None;
    }

    /// How long the pending answer has waited at `now`.
    fn waited(&self, now: Instant) -> Option<Duration> {
        self.since.map(|since| now.saturating_duration_since(since))
    }

    /// Where the answer is at `now`.
    #[must_use]
    pub fn phase(&self, now: Instant) -> FilesPhase {
        if self.asked.is_some() && self.unavailable() {
            return FilesPhase::Unavailable;
        }
        match self.waited(now) {
            None => FilesPhase::Idle,
            // The worker never says that it died: its thread is looked at.
            Some(waited) if waited >= GIVE_UP_AFTER && !self.alive() => FilesPhase::GaveUp,
            Some(waited) if waited >= SEARCHING_AFTER => FilesPhase::Searching,
            Some(_) => FilesPhase::Waiting,
        }
    }

    /// How far the loader has turned at `now`, in degrees ([`turned`]).
    #[must_use]
    pub fn angle(&self, now: Instant) -> f32 {
        turned(self.waited(now).unwrap_or_default())
    }

    /// How long until the phase changes, while a query is pending. A worker
    /// that is alive past [`GIVE_UP_AFTER`] is waited for with no deadline.
    #[must_use]
    pub fn next_change(&self, now: Instant) -> Option<Duration> {
        let waited = self.waited(now)?;
        [SEARCHING_AFTER, GIVE_UP_AFTER]
            .into_iter()
            .find(|limit| waited < *limit)
            .map(|limit| limit - waited)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    use super::*;

    fn quiet(root: Option<PathBuf>) -> Lookup {
        Lookup::over(root, Limits::DEFAULT, Box::new(|_, _| {}))
    }

    /// A lookup whose worker dies at its first answer, asked "a" and waited
    /// for until its thread has ended.
    fn dead(test: &str) -> (Lookup, Instant) {
        let root = std::env::temp_dir().join(format!("celestina-lookup-{test}"));
        let mut lookup = Lookup::over(
            Some(root),
            Limits::DEFAULT,
            Box::new(|_, _| panic!("the worker dies here, as a test asked")),
        );
        let t0 = Instant::now();
        lookup.ask("a", t0);
        let until = Instant::now() + Duration::from_secs(5);
        while lookup.alive() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!lookup.alive(), "the worker's thread ended");
        (lookup, t0)
    }

    #[test]
    fn nothing_is_started_before_the_mode_asks() {
        let started = Arc::new(AtomicUsize::new(0));
        let seen = Arc::clone(&started);
        let mut lookup = Lookup::none();
        lookup.starter = Some(Box::new(move || {
            seen.fetch_add(1, Ordering::SeqCst);
            None
        }));
        assert!(!lookup.started());
        assert_eq!(started.load(Ordering::SeqCst), 0);
        lookup.ask("a", Instant::now());
        assert_eq!(started.load(Ordering::SeqCst), 1);
        // A worker that did not start is not tried again.
        lookup.ask("ab", Instant::now());
        assert_eq!(started.load(Ordering::SeqCst), 1);
        assert_eq!(lookup.phase(Instant::now()), FilesPhase::Unavailable);
    }

    #[test]
    fn no_root_means_unavailable_once_asked() {
        let mut lookup = quiet(None);
        assert_eq!(lookup.phase(Instant::now()), FilesPhase::Idle);
        lookup.ask("a", Instant::now());
        assert_eq!(lookup.phase(Instant::now()), FilesPhase::Unavailable);
        assert!(!lookup.started());
    }

    #[test]
    fn a_query_waits_then_searches_and_a_live_worker_is_never_given_up() {
        let mut lookup = quiet(Some(std::env::temp_dir().join("celestina-lookup-phases")));
        let t0 = Instant::now();
        assert!(lookup.ask("report", t0));
        assert!(!lookup.ask("report", t0), "the same text asks nothing");
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        assert_eq!(lookup.phase(at(0)), FilesPhase::Waiting);
        assert_eq!(lookup.phase(at(149)), FilesPhase::Waiting);
        assert_eq!(lookup.phase(at(150)), FilesPhase::Searching);
        assert_eq!(lookup.phase(at(5_000)), FilesPhase::Searching);
        assert_eq!(lookup.phase(at(600_000)), FilesPhase::Searching);
        assert_eq!(lookup.next_change(at(0)), Some(SEARCHING_AFTER));
        assert_eq!(
            lookup.next_change(at(150)),
            Some(GIVE_UP_AFTER - SEARCHING_AFTER)
        );
        assert_eq!(lookup.next_change(at(5_000)), None);
        lookup.answered();
        assert_eq!(lookup.phase(at(200)), FilesPhase::Idle);
        assert_eq!(lookup.next_change(at(200)), None);
    }

    #[test]
    fn a_dead_worker_is_given_up_after_5_s() {
        let (lookup, t0) = dead("dead");
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        assert_eq!(lookup.phase(at(4_999)), FilesPhase::Searching);
        assert_eq!(lookup.phase(at(5_000)), FilesPhase::GaveUp);
    }

    #[test]
    fn a_key_typed_while_pending_keeps_the_oldest_wait() {
        let mut lookup = quiet(Some(std::env::temp_dir().join("celestina-lookup-keys")));
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        lookup.ask("r", t0);
        lookup.ask("re", at(100));
        lookup.ask("rep", at(200));
        assert_eq!(
            lookup.phase(at(200)),
            FilesPhase::Searching,
            "not restarted"
        );
        assert!((lookup.angle(at(450)) - 180.0).abs() < 0.01, "nor the turn");
        // The answer, a blank query or leaving ends the wait.
        lookup.answered();
        lookup.ask("repo", at(300));
        assert_eq!(lookup.phase(at(300)), FilesPhase::Waiting, "a new wait");
        lookup.ask("  ", at(310));
        assert_eq!(lookup.phase(at(320)), FilesPhase::Idle);
        lookup.ask("x", at(400));
        assert!(lookup.leave());
        assert_eq!(lookup.phase(at(500)), FilesPhase::Idle);
    }

    #[test]
    fn a_text_without_terms_asks_no_one() {
        let mut lookup = quiet(Some(std::env::temp_dir().join("celestina-lookup-blank")));
        lookup.ask("  ..  ", Instant::now());
        assert!(lookup.started(), "the walk starts on entering the mode");
        assert_eq!(lookup.phase(Instant::now()), FilesPhase::Idle);
        assert!(!lookup.accepts(lookup.token(), 1));
    }

    #[test]
    fn only_the_generation_asked_last_is_accepted() {
        let mut lookup = quiet(Some(
            std::env::temp_dir().join("celestina-lookup-generations"),
        ));
        let now = Instant::now();
        lookup.ask("a", now);
        let first = lookup.generation;
        lookup.ask("ab", now);
        let second = lookup.generation;
        assert_ne!(first, second);
        let (first, second) = (first.unwrap_or(0), second.unwrap_or(0));
        let token = lookup.token();
        assert!(!lookup.accepts(token, first));
        assert!(lookup.accepts(token, second));
        assert!(!lookup.accepts(token, second + 1));
        assert!(
            !lookup.accepts(token + 1, second),
            "another search's answer, the same generation"
        );
        assert!(lookup.leave());
        assert!(!lookup.accepts(token, second), "a left mode keeps nothing");
        assert!(!lookup.leave());
    }

    #[test]
    fn the_angle_only_grows_in_steps_and_turns_once_in_900_ms() {
        let mut lookup = quiet(Some(std::env::temp_dir().join("celestina-lookup-angle")));
        let t0 = Instant::now();
        lookup.ask("a", t0);
        let at = |ms: u64| lookup.angle(t0 + Duration::from_millis(ms));
        assert!(at(0).abs() < f32::EPSILON);
        assert!((at(450) - 180.0).abs() < 0.01);
        assert!((at(900) - 360.0).abs() < 0.01);
        assert!(at(1_800) > at(900));
        assert!((at(100) - at(101)).abs() < f32::EPSILON, "stepped");
    }
}
