//! The window-shot worker: one thread that takes `ShotWish`es for one
//! opening of the mini mission control at a time, one window after the other, and publishes
//! each picture as a `ShotReply`.
//!
//! - One opening is current at a time: [`ShotsHandle::shoot`] makes its
//!   opening current and queues its wishes behind that opening's earlier
//!   ones; a wish queue of an older opening is dropped. [`ShotsHandle::end`]
//!   ends the opening if it is still current.
//! - One thread, so at most one window capture runs in the process. The
//!   worker holds a [`Shooter::Link`] only while its opening is current and
//!   looks at that every [`POLL`] and around every shot, so an ended or
//!   superseded opening drops its link and publishes nothing more.
//! - At most [`MAX_SHOTS`] windows are captured per opening.
//! - A window that fails is one `debug` line; the next wish runs. An error
//!   of the connection itself ([`ShotError::ends_link`], or an idle pump that
//!   finds it dead) drops the link; the next wish opens another, once per
//!   opening, and a second loss ends the opening's pictures. While its queue
//!   is empty the worker pumps the link without waiting, so the compositor's
//!   events do not pile up.
//! - A [`Shooter`] without the protocol, or one that cannot connect, makes
//!   the opening produce nothing (one `debug` line); the next opening tries
//!   again. An open given up because the opening ended logs nothing.
//! - What a [`Shooter`] does with the compositor is its own business (the
//!   Wayland one lives beside this file); the rules here are tested with a
//!   stand-in. Nothing here logs a pixel or a title; every `Debug` prints
//!   sizes only.

use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use celestina_shell::thumbnail::Thumb;

use super::{check_buffer, fits_budget, BufferSpec};
use crate::energy::wire::POLL;
use crate::message::Message;
use crate::providers::Worker;

pub mod link;
mod wayland;

/// How long one window's capture may take before it is given up.
pub const SHOT_TIMEOUT: Duration = Duration::from_millis(400);
/// How many windows are captured per opening.
pub const MAX_SHOTS: usize = 64;

/// What the mini mission control wants of one window: its id and the tile it fills, in
/// device pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShotWish {
    /// The compositor's window id.
    pub window: u64,
    /// The tile's size in device pixels.
    pub tile: (u32, u32),
}

/// One window's picture, tagged with the opening that asked for it.
#[derive(Clone, Debug, PartialEq)]
pub struct ShotReply {
    /// The opening that asked.
    pub opening: u64,
    /// The window it shows.
    pub window: u64,
    /// The picture; its `Debug` prints sizes only.
    pub picture: Thumb,
}

/// Why one window produced no picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ShotError {
    /// The compositor offers no way to capture a window.
    #[error("window capture is unavailable")]
    Unavailable,
    /// The compositor does not list the window.
    #[error("the window is not listed")]
    NotListed,
    /// The opening ended or the shell is stopping.
    #[error("the capture was stopped")]
    Stopped,
    /// The compositor took longer than the deadline.
    #[error("the capture timed out")]
    TimedOut,
    /// The compositor refused the capture.
    #[error("the compositor refused the capture")]
    Refused,
    /// The capture failed.
    #[error("the capture failed")]
    Failed,
    /// The connection itself is gone or cannot be trusted (it broke, or the
    /// compositor flooded it).
    #[error("the connection to the compositor was lost")]
    Lost,
}

impl ShotError {
    /// Whether the error is the connection's, not one window's: the link
    /// that gave it is dropped.
    #[must_use]
    pub fn ends_link(self) -> bool {
        matches!(self, Self::Unavailable | Self::Lost)
    }
}

/// Why no connection was opened for an opening.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OpenError {
    /// The compositor lacks a global the capture needs.
    #[error("window capture is unavailable")]
    Unavailable,
    /// The opening ended or the shell is stopping meanwhile.
    #[error("the opening was stopped")]
    Stopped,
    /// The connection could not be made or did not answer.
    #[error("no connection to the compositor")]
    Lost,
}

/// The storage of one window's frame: Argb8888 rows of `width * 4` bytes,
/// when the frame passes [`check_buffer`] and it and its read-back copy fit
/// the budget ([`fits_budget`]); `None` otherwise, before anything is
/// allocated.
#[must_use]
pub fn check_window_buffer(width: u32, height: u32) -> Option<BufferSpec> {
    let stride = width.checked_mul(4)?;
    let spec = check_buffer(0, width, height, stride).ok()?;
    fits_budget(&[], spec.bytes()).then_some(spec)
}

/// The worker has stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("the window-shot worker has stopped")]
pub struct Gone;

/// What takes one window's picture: the compositor, or a test's stand-in.
pub trait Shooter: Send + 'static {
    /// The connection of one opening, dropped when the opening ends.
    type Link;

    /// A connection for one opening. Gives up early when `stop` says so.
    /// Does not log; the worker does.
    ///
    /// # Errors
    ///
    /// Why there is no connection: no protocol, a stop, or a failure to
    /// connect.
    fn open(&mut self, stop: &dyn Fn() -> bool) -> Result<Self::Link, OpenError>;

    /// Reads what the compositor sent over an idle `link`, without waiting;
    /// `false` when the link is dead.
    fn idle(&mut self, _link: &mut Self::Link) -> bool {
        true
    }

    /// Captures `wish` over `link`, giving up at `deadline` or when `stop`
    /// says so. Does not log the failure; the worker does.
    ///
    /// # Errors
    ///
    /// Why the window produced no picture.
    fn shoot(
        &mut self,
        link: &mut Self::Link,
        wish: &ShotWish,
        deadline: Instant,
        stop: &dyn Fn() -> bool,
    ) -> Result<Thumb, ShotError>;
}

enum Command {
    Shoot { opening: u64, wishes: Vec<ShotWish> },
}

/// The loop's side of the window-shot worker.
#[derive(Clone, Debug)]
pub struct ShotsHandle {
    commands: Sender<Command>,
    current: Arc<AtomicU64>,
}

impl ShotsHandle {
    /// Makes `opening` the current one and queues `wishes` behind its
    /// earlier ones. Opening 0 is "none" and is ignored.
    ///
    /// # Errors
    ///
    /// [`Gone`] when the worker has stopped.
    pub fn shoot(&self, opening: u64, wishes: Vec<ShotWish>) -> Result<(), Gone> {
        if opening == 0 {
            return Ok(());
        }
        self.current.store(opening, Ordering::Release);
        self.commands
            .send(Command::Shoot { opening, wishes })
            .map_err(|_| Gone)
    }

    /// Ends `opening` if it is still current.
    pub fn end(&self, opening: u64) {
        let _ = self
            .current
            .compare_exchange(opening, 0, Ordering::AcqRel, Ordering::Acquire);
    }
}

/// Starts the window-shot worker over `shooter`.
///
/// `publish` receives every reply and returns whether the loop still
/// listens; once it returns `false` the worker stops. The worker also stops
/// when `shutdown` is raised or every handle is dropped.
///
/// # Errors
///
/// The failure to start the thread.
pub fn spawn(
    shooter: impl Shooter,
    publish: impl FnMut(ShotReply) -> bool + Send + 'static,
    shutdown: &Arc<AtomicBool>,
) -> io::Result<(ShotsHandle, Worker)> {
    let (commands, queue) = mpsc::channel();
    let current = Arc::new(AtomicU64::new(0));
    let worker_shutdown = Arc::clone(shutdown);
    let worker_current = Arc::clone(&current);
    let worker = Worker::spawn("window-shots", shutdown, move || {
        run(shooter, &queue, publish, &worker_shutdown, &worker_current);
        drop(queue);
    })?;
    Ok((ShotsHandle { commands, current }, worker))
}

/// How the shell's windows are captured: the seam between the rules and the
/// compositor.
pub trait Spawner {
    /// Starts a window-shot worker. `shutdown` must be a flag of the
    /// worker's own: [`Worker`] raises it when joined.
    ///
    /// # Errors
    ///
    /// The failure to start the thread.
    fn spawn(&self, shutdown: &Arc<AtomicBool>) -> io::Result<(ShotsHandle, Worker)>;
}

/// The real spawner: the session's compositor, replies into the loop.
#[derive(Clone)]
pub struct Live {
    sender: celestina_wayland::Sender<Message>,
}

impl Live {
    /// Replies are sent to `sender` as [`Message::WindowShot`].
    #[must_use]
    pub fn new(sender: celestina_wayland::Sender<Message>) -> Self {
        Self { sender }
    }
}

impl Spawner for Live {
    fn spawn(&self, shutdown: &Arc<AtomicBool>) -> io::Result<(ShotsHandle, Worker)> {
        let sender = self.sender.clone();
        spawn(
            wayland::WaylandShooter,
            move |reply| sender.send(Message::WindowShot(reply)).is_ok(),
            shutdown,
        )
    }
}

/// The worker's view of the opening it is serving.
struct State<L> {
    opening: u64,
    link: Option<L>,
    queue: VecDeque<ShotWish>,
    taken: usize,
    /// The protocol was missing, the connection could not be made or was
    /// lost twice for this opening; no retry until the next.
    dead: bool,
    /// The connection was lost once and reopened.
    relinked: bool,
}

impl<L> State<L> {
    fn new() -> Self {
        Self {
            opening: 0,
            link: None,
            queue: VecDeque::new(),
            taken: 0,
            dead: false,
            relinked: false,
        }
    }

    fn reset(&mut self, opening: u64) {
        self.opening = opening;
        self.link = None;
        self.queue.clear();
        self.taken = 0;
        self.dead = false;
        self.relinked = false;
    }

    /// Gives up the opening: no more wishes until the next.
    fn give_up(&mut self) {
        self.link = None;
        self.queue.clear();
        self.dead = true;
    }

    /// The link is dead: dropped; the next wish opens another, once per
    /// opening. Whether the opening is given up.
    fn lose_link(&mut self) -> bool {
        if self.relinked {
            self.give_up();
            return true;
        }
        self.link = None;
        self.relinked = true;
        false
    }

    fn accept(&mut self, wishes: Vec<ShotWish>) {
        if self.dead {
            return;
        }
        let room = MAX_SHOTS.saturating_sub(self.taken);
        for wish in wishes.into_iter().take(room) {
            self.queue.push_back(wish);
            self.taken += 1;
        }
    }
}

fn run<S: Shooter>(
    mut shooter: S,
    commands: &Receiver<Command>,
    mut publish: impl FnMut(ShotReply) -> bool,
    shutdown: &AtomicBool,
    current: &AtomicU64,
) {
    let mut state: State<S::Link> = State::new();
    loop {
        if shutdown.load(Ordering::Acquire) {
            return;
        }
        // Take what waits; block for a command only when there is no work.
        let idle = state.queue.is_empty();
        let mut next = if idle {
            match commands.recv_timeout(POLL) {
                Ok(command) => Some(command),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match commands.try_recv() {
                Ok(command) => Some(command),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        };
        while let Some(Command::Shoot { opening, wishes }) = next {
            // A command of an opening that is no longer current is stale.
            if current.load(Ordering::Acquire) == opening {
                if state.opening != opening {
                    state.reset(opening);
                }
                state.accept(wishes);
            }
            next = commands.try_recv().ok();
        }
        // The opening ended or was superseded: drop link and queue.
        let live = current.load(Ordering::Acquire);
        if live != state.opening {
            state.reset(0);
        }
        if state.opening == 0 {
            continue;
        }
        let opening = state.opening;
        let stop =
            || shutdown.load(Ordering::Acquire) || current.load(Ordering::Acquire) != opening;
        let Some(wish) = state.queue.pop_front() else {
            // Idle with a link: read what the compositor sent (titles,
            // windows coming and going) so it does not pile up.
            if let Some(link) = state.link.as_mut() {
                if !shooter.idle(link) && state.lose_link() {
                    tracing::debug!(
                        "window shots: the connection was lost again; no more pictures for opening {opening}"
                    );
                }
            }
            continue;
        };
        if state.link.is_none() {
            match shooter.open(&stop) {
                Ok(link) => state.link = Some(link),
                // The opening ended meanwhile: the next loop drops it.
                Err(OpenError::Stopped) => continue,
                Err(OpenError::Unavailable) => {
                    tracing::debug!("window shots: no window capture for opening {opening}");
                    state.give_up();
                    continue;
                }
                Err(error @ OpenError::Lost) => {
                    tracing::debug!("window shots: {error}; no pictures for opening {opening}");
                    state.give_up();
                    continue;
                }
            }
        }
        let Some(link) = state.link.as_mut() else {
            continue;
        };
        let deadline = Instant::now() + SHOT_TIMEOUT;
        let result = shooter.shoot(link, &wish, deadline, &stop);
        if stop() {
            continue;
        }
        match result {
            Ok(picture) => {
                let reply = ShotReply {
                    opening,
                    window: wish.window,
                    picture,
                };
                if !publish(reply) {
                    return;
                }
            }
            Err(error) => {
                tracing::debug!("window shots: window {} failed: {error}", wish.window);
                if error.ends_link() && state.lose_link() {
                    tracing::debug!(
                        "window shots: the connection was lost again; no more pictures for opening {opening}"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    const WAIT: Duration = Duration::from_secs(2);
    const QUIET: Duration = Duration::from_millis(200);

    #[derive(Default)]
    struct Shared {
        opens: Mutex<usize>,
        /// (link id, window) per shot, in order.
        shots: Mutex<Vec<(usize, u64)>>,
        failing: Mutex<Vec<u64>>,
        /// Windows whose shot finds the connection lost.
        losing: Mutex<Vec<u64>>,
        protocol: Mutex<bool>,
        /// What the next opens answer before the protocol is looked at.
        refusals: Mutex<VecDeque<OpenError>>,
        /// Idle pumps, per link id.
        idles: Mutex<Vec<usize>>,
        /// The idle pump finds the link dead.
        idle_dead: Mutex<bool>,
    }

    struct FakeLink {
        id: usize,
        dropped: Sender<usize>,
    }

    impl Drop for FakeLink {
        fn drop(&mut self) {
            let _ = self.dropped.send(self.id);
        }
    }

    struct Fake {
        shared: Arc<Shared>,
        dropped: Sender<usize>,
        /// Window whose shot waits for a release; `started` says it began.
        gate: Option<(u64, Sender<()>, Receiver<()>)>,
    }

    impl Shooter for Fake {
        type Link = FakeLink;

        fn open(&mut self, _stop: &dyn Fn() -> bool) -> Result<FakeLink, OpenError> {
            if let Some(refusal) = self.shared.refusals.lock().unwrap().pop_front() {
                return Err(refusal);
            }
            if !*self.shared.protocol.lock().unwrap() {
                return Err(OpenError::Unavailable);
            }
            let mut opens = self.shared.opens.lock().unwrap();
            *opens += 1;
            Ok(FakeLink {
                id: *opens,
                dropped: self.dropped.clone(),
            })
        }

        fn idle(&mut self, link: &mut FakeLink) -> bool {
            self.shared.idles.lock().unwrap().push(link.id);
            !*self.shared.idle_dead.lock().unwrap()
        }

        fn shoot(
            &mut self,
            link: &mut FakeLink,
            wish: &ShotWish,
            _deadline: Instant,
            _stop: &dyn Fn() -> bool,
        ) -> Result<Thumb, ShotError> {
            self.shared
                .shots
                .lock()
                .unwrap()
                .push((link.id, wish.window));
            if let Some((window, started, release)) = &self.gate {
                if *window == wish.window {
                    let _ = started.send(());
                    let _ = release.recv_timeout(WAIT);
                }
            }
            if self.shared.failing.lock().unwrap().contains(&wish.window) {
                return Err(ShotError::Failed);
            }
            if self.shared.losing.lock().unwrap().contains(&wish.window) {
                return Err(ShotError::Lost);
            }
            Ok(picture(wish.window))
        }
    }

    fn picture(window: u64) -> Thumb {
        Thumb {
            width: 1,
            height: 1,
            rgba: vec![(window % 200) as u8, 251, 252, 255],
        }
    }

    fn wish(window: u64) -> ShotWish {
        ShotWish {
            window,
            tile: (96, 96),
        }
    }

    struct Rig {
        shared: Arc<Shared>,
        handle: ShotsHandle,
        worker: Worker,
        replies: Receiver<ShotReply>,
        dropped: Receiver<usize>,
        started: Receiver<()>,
        release: Sender<()>,
    }

    fn rig(gate: Option<u64>) -> Rig {
        let shared = Arc::new(Shared::default());
        *shared.protocol.lock().unwrap() = true;
        let (dropped_tx, dropped) = mpsc::channel();
        let (started_tx, started) = mpsc::channel();
        let (release, release_rx) = mpsc::channel();
        let fake = Fake {
            shared: Arc::clone(&shared),
            dropped: dropped_tx,
            gate: gate.map(|window| (window, started_tx, release_rx)),
        };
        let (tx, replies) = mpsc::channel();
        let shutdown = Arc::new(AtomicBool::new(false));
        let (handle, worker) = spawn(fake, move |reply| tx.send(reply).is_ok(), &shutdown).unwrap();
        Rig {
            shared,
            handle,
            worker,
            replies,
            dropped,
            started,
            release,
        }
    }

    fn windows_of(rig: &Rig, count: usize) -> Vec<u64> {
        (0..count)
            .map(|_| rig.replies.recv_timeout(WAIT).unwrap().window)
            .collect()
    }

    #[test]
    fn wishes_are_captured_in_order_and_published_one_by_one() {
        let rig = rig(None);
        rig.handle
            .shoot(1, vec![wish(10), wish(11), wish(12)])
            .unwrap();
        let first = rig.replies.recv_timeout(WAIT).unwrap();
        assert_eq!((first.opening, first.window), (1, 10));
        assert_eq!(windows_of(&rig, 2), vec![11, 12]);
        rig.worker.join();
    }

    #[test]
    fn a_later_batch_of_the_same_opening_follows_on_the_same_link() {
        let rig = rig(None);
        rig.handle.shoot(1, vec![wish(10)]).unwrap();
        assert_eq!(windows_of(&rig, 1), vec![10]);
        rig.handle.shoot(1, vec![wish(11)]).unwrap();
        assert_eq!(windows_of(&rig, 1), vec![11]);
        assert_eq!(*rig.shared.opens.lock().unwrap(), 1);
        rig.worker.join();
    }

    #[test]
    fn a_new_opening_drops_the_old_queue_and_opens_a_new_link() {
        let rig = rig(Some(10));
        rig.handle
            .shoot(1, vec![wish(10), wish(11), wish(12)])
            .unwrap();
        rig.started.recv_timeout(WAIT).unwrap();
        rig.handle.shoot(2, vec![wish(20)]).unwrap();
        rig.release.send(()).unwrap();
        let reply = rig.replies.recv_timeout(WAIT).unwrap();
        assert_eq!((reply.opening, reply.window), (2, 20));
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        assert_eq!(*rig.shared.opens.lock().unwrap(), 2);
        assert_eq!(rig.dropped.recv_timeout(WAIT).unwrap(), 1);
        let shots = rig.shared.shots.lock().unwrap().clone();
        assert_eq!(shots, vec![(1, 10), (2, 20)]);
        rig.worker.join();
    }

    #[test]
    fn ending_the_opening_publishes_nothing_more_and_drops_the_link() {
        let rig = rig(Some(10));
        rig.handle.shoot(1, vec![wish(10), wish(11)]).unwrap();
        rig.started.recv_timeout(WAIT).unwrap();
        rig.handle.end(1);
        rig.release.send(()).unwrap();
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        assert_eq!(rig.dropped.recv_timeout(WAIT).unwrap(), 1);
        assert_eq!(rig.shared.shots.lock().unwrap().len(), 1);
        rig.worker.join();
    }

    #[test]
    fn ending_an_old_opening_leaves_the_current_one_alone() {
        let rig = rig(None);
        rig.handle.shoot(1, vec![wish(10)]).unwrap();
        assert_eq!(windows_of(&rig, 1), vec![10]);
        rig.handle.shoot(2, vec![wish(20)]).unwrap();
        rig.handle.end(1);
        assert_eq!(windows_of(&rig, 1), vec![20]);
        rig.worker.join();
    }

    #[test]
    fn a_failed_window_does_not_stop_the_next() {
        let rig = rig(None);
        rig.shared.failing.lock().unwrap().push(11);
        rig.handle
            .shoot(1, vec![wish(10), wish(11), wish(12)])
            .unwrap();
        assert_eq!(windows_of(&rig, 2), vec![10, 12]);
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        // One window's failure keeps the connection.
        assert_eq!(*rig.shared.opens.lock().unwrap(), 1);
        assert!(rig.dropped.try_recv().is_err());
        rig.worker.join();
    }

    #[test]
    fn a_lost_connection_is_reopened_once_then_the_opening_is_dead() {
        let rig = rig(None);
        rig.shared.losing.lock().unwrap().extend([11, 13]);
        rig.handle
            .shoot(1, vec![wish(10), wish(11), wish(12), wish(13), wish(14)])
            .unwrap();
        assert_eq!(windows_of(&rig, 2), vec![10, 12]);
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        assert_eq!(rig.dropped.recv_timeout(WAIT).unwrap(), 1);
        assert_eq!(rig.dropped.recv_timeout(WAIT).unwrap(), 2);
        let shots = rig.shared.shots.lock().unwrap().clone();
        assert_eq!(shots, vec![(1, 10), (1, 11), (2, 12), (2, 13)]);
        // The next opening starts afresh.
        rig.handle.shoot(2, vec![wish(20)]).unwrap();
        assert_eq!(windows_of(&rig, 1), vec![20]);
        assert_eq!(*rig.shared.opens.lock().unwrap(), 3);
        rig.worker.join();
    }

    #[test]
    fn an_idle_link_is_pumped_and_dropped_once_it_is_dead() {
        let rig = rig(None);
        rig.handle.shoot(1, vec![wish(10)]).unwrap();
        assert_eq!(windows_of(&rig, 1), vec![10]);
        let end = Instant::now() + WAIT;
        while rig.shared.idles.lock().unwrap().len() < 2 && Instant::now() < end {
            std::thread::sleep(POLL);
        }
        assert!(rig.shared.idles.lock().unwrap().iter().all(|&id| id == 1));
        assert!(rig.dropped.try_recv().is_err(), "a live link is kept");
        *rig.shared.idle_dead.lock().unwrap() = true;
        assert_eq!(rig.dropped.recv_timeout(WAIT).unwrap(), 1);
        // The next wish of the same opening opens a new one.
        *rig.shared.idle_dead.lock().unwrap() = false;
        rig.handle.shoot(1, vec![wish(11)]).unwrap();
        assert_eq!(windows_of(&rig, 1), vec![11]);
        assert_eq!(*rig.shared.opens.lock().unwrap(), 2);
        rig.worker.join();
    }

    #[test]
    fn an_open_given_up_because_of_a_stop_leaves_the_opening_alive() {
        let rig = rig(None);
        rig.shared
            .refusals
            .lock()
            .unwrap()
            .push_back(OpenError::Stopped);
        rig.handle.shoot(1, vec![wish(10), wish(11)]).unwrap();
        // The wish the stopped open was for is gone; the next one opens.
        assert_eq!(windows_of(&rig, 1), vec![11]);
        rig.worker.join();
    }

    #[test]
    fn a_connection_that_cannot_open_makes_the_opening_dead() {
        let rig = rig(None);
        rig.shared
            .refusals
            .lock()
            .unwrap()
            .push_back(OpenError::Lost);
        rig.handle.shoot(1, vec![wish(10), wish(11)]).unwrap();
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        rig.handle.shoot(1, vec![wish(12)]).unwrap();
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        assert_eq!(*rig.shared.opens.lock().unwrap(), 0);
        rig.handle.shoot(2, vec![wish(20)]).unwrap();
        assert_eq!(windows_of(&rig, 1), vec![20]);
        rig.worker.join();
    }

    #[test]
    fn without_the_protocol_nothing_is_published_and_the_next_opening_tries_again() {
        let rig = rig(None);
        *rig.shared.protocol.lock().unwrap() = false;
        rig.handle.shoot(1, vec![wish(10), wish(11)]).unwrap();
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        assert!(rig.shared.shots.lock().unwrap().is_empty());
        *rig.shared.protocol.lock().unwrap() = true;
        rig.handle.shoot(2, vec![wish(20)]).unwrap();
        let reply = rig.replies.recv_timeout(WAIT).unwrap();
        assert_eq!((reply.opening, reply.window), (2, 20));
        rig.worker.join();
    }

    #[test]
    fn at_most_sixty_four_windows_are_captured_per_opening() {
        let rig = rig(None);
        let wishes = (0..100).map(wish).collect();
        rig.handle.shoot(1, wishes).unwrap();
        assert_eq!(windows_of(&rig, MAX_SHOTS), (0..64).collect::<Vec<u64>>());
        rig.handle.shoot(1, vec![wish(500)]).unwrap();
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        rig.worker.join();
    }

    #[test]
    fn shutdown_stops_the_worker_and_join_returns() {
        let rig = rig(None);
        let (done, finished) = mpsc::channel();
        let worker = rig.worker;
        std::thread::spawn(move || {
            worker.join();
            let _ = done.send(());
        });
        finished.recv_timeout(WAIT).unwrap();
        assert_eq!(rig.handle.shoot(1, vec![wish(1)]), Err(Gone));
    }

    #[test]
    fn a_window_buffer_must_fit_the_budget() {
        for (w, h) in [(3840, 2160), (5120, 2880)] {
            let spec = check_window_buffer(w, h);
            assert_eq!(
                spec,
                Some(BufferSpec {
                    format: celestina_shell::thumbnail::PixelFormat::Argb8888,
                    width: w,
                    height: h,
                    stride: w * 4,
                }),
                "{w}x{h}"
            );
        }
        for (w, h) in [(7680, 4320), (0, 10), (8193, 10), (u32::MAX, 1)] {
            assert_eq!(check_window_buffer(w, h), None, "{w}x{h}");
        }
    }

    #[test]
    fn a_reply_prints_sizes_not_pixels() {
        let reply = ShotReply {
            opening: 1,
            window: 2,
            picture: picture(3),
        };
        let text = format!("{reply:?}");
        assert!(text.contains("width") && text.contains("bytes"));
        assert!(!text.contains("251") && !text.contains("252"));
    }
}
