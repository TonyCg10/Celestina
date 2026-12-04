//! The window-shot worker: one thread that captures windows for two askers,
//! one window after the other, and publishes each picture as a [`Reply`].
//!
//! - **Two askers, two lanes.** The mini mission control asks with
//!   `ShotWish`es for one opening at a time ([`ShotsHandle::shoot`],
//!   [`ShotsHandle::end`]); the shelf of minimized windows asks with
//!   `ShelfWish`es for one generation at a time ([`ShotsHandle::shelf`],
//!   [`ShotsHandle::end_shelf`]). Each lane has its own queue, its own
//!   [`Shooter::Link`] and its own cancel. Ending an asker drops its lane's
//!   queue and link, stops its shot in flight and publishes nothing more for
//!   it; it never touches the other lane.
//! - **One thread**, so at most one window capture runs in the process. Each
//!   turn serves the menu's next wish, else the shelf's. A turn is not
//!   interrupted by the other asker: a menu opening that arrives during a
//!   shelf turn waits for that turn, which is the shelf link's opening when
//!   it has none (bounded by the [`Shooter`]), one shot ([`SHOT_TIMEOUT`])
//!   and its bake.
//!   The worker looks at both askers every [`POLL`] and around every shot.
//! - **The menu's lane.** One opening is current at a time: `shoot` makes its
//!   opening current and queues its wishes behind that opening's earlier
//!   ones; a wish queue of an older opening is dropped. At most [`MAX_SHOTS`]
//!   windows are captured per opening. The lane holds its link while its
//!   opening is current and pumps it whenever the turn is not the menu's, so
//!   the compositor's events do not pile up. A link that dies is reopened
//!   once per opening; a second loss ends the opening's pictures.
//! - **The shelf's lane.** One generation is current at a time: `shelf` makes
//!   it current and queues its wishes behind the earlier ones. A wish whose
//!   box has a zero side, or whose window already waits, is skipped, and at
//!   most [`MAX_SHELF_PENDING`] wishes wait. The lane holds its link only
//!   while wishes wait: an empty queue drops it, and the next batch starts
//!   afresh. A link lost twice with wishes still waiting drops them.
//! - **Failures.** A window that fails is one `debug` line; the next wish
//!   runs. An error of the connection itself ([`ShotError::ends_link`], or an
//!   idle pump that finds it dead) drops the link. A [`Shooter`] without the
//!   protocol, or one that cannot connect, drops what the lane has waiting
//!   (one `debug` line): the menu's next opening, or the shelf's next batch,
//!   tries again. An open given up because its asker ended logs nothing.
//! - **Where the picture is made.** A [`Shooter`] returns the frame as the
//!   compositor gave it ([`RawShot`]); the worker shrinks it for the menu
//!   (`crop_scale` to the side that covers the tile) or bakes it for the shelf
//!   (`bake` into the wish's box), on its own thread. A frame the filter
//!   refuses is one failed window.
//! - What a [`Shooter`] does with the compositor is its own business (the
//!   Wayland one lives beside this file); the rules here are tested with a
//!   stand-in. Nothing here logs a pixel or a title; every `Debug` prints
//!   sizes only.

use std::collections::VecDeque;
use std::fmt;
use std::io;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use celestina_shell::thumbnail::{
    bake, cover_side, crop_scale, BakeStyle, Baked, Frame, Rect, Thumb, ThumbError,
};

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
/// How many shelf wishes may wait; more are dropped.
pub const MAX_SHELF_PENDING: usize = 64;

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
    /// The picture; its `Debug` prints sizes only. `None`: the window gave
    /// none (refused, gone, timed out), so no older picture may stand for it.
    pub picture: Option<Thumb>,
}

/// What the shelf wants of one window: its id, the box its picture must fit
/// in device pixels, and how the picture is finished.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShelfWish {
    /// The compositor's window id.
    pub window: u64,
    /// The box the picture fits in, in device pixels.
    pub within: (u32, u32),
    /// The backing colour, the hairline and the corner radius.
    pub style: BakeStyle,
}

/// One baked window picture for the shelf, tagged with the generation that asked.
#[derive(Clone, Debug, PartialEq)]
pub struct ShelfReply {
    /// The generation that asked.
    pub generation: u64,
    /// The window it shows.
    pub window: u64,
    /// The picture; its `Debug` prints sizes only.
    pub picture: Baked,
}

/// What the worker publishes: which asker it is for, and the picture.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    /// For the mini mission control.
    Menu(ShotReply),
    /// For the shelf of minimized windows.
    Shelf(ShelfReply),
}

/// One window's frame as the compositor gave it: checked geometry and the
/// bytes read back. `Debug` prints the geometry and the length only.
pub struct RawShot {
    /// The geometry the storage was sized with.
    pub spec: BufferSpec,
    /// The bytes read back; a filter checks them against `spec` before it
    /// reads one.
    pub bytes: Vec<u8>,
}

impl RawShot {
    /// The frame, borrowed for a filter.
    #[must_use]
    pub fn frame(&self) -> Frame<'_> {
        Frame {
            width: self.spec.width,
            height: self.spec.height,
            stride: self.spec.stride,
            format: self.spec.format,
            data: &self.bytes,
        }
    }
}

impl fmt::Debug for RawShot {
    /// Geometry and length only: a window's pixels never reach a log line.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RawShot")
            .field("spec", &self.spec)
            .field("bytes", &self.bytes.len())
            .finish()
    }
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
    /// The asker ended or the shell is stopping.
    #[error("the capture was stopped")]
    Stopped,
    /// The compositor took longer than the deadline.
    #[error("the capture timed out")]
    TimedOut,
    /// The compositor refused the capture.
    #[error("the compositor refused the capture")]
    Refused,
    /// The capture failed, or its frame could not be made a picture.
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

/// Why no connection was opened for an asker.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum OpenError {
    /// The compositor lacks a global the capture needs.
    #[error("window capture is unavailable")]
    Unavailable,
    /// The asker ended or the shell is stopping meanwhile.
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

/// What takes one window's frame: the compositor, or a test's stand-in.
pub trait Shooter: Send + 'static {
    /// The connection of one asker, dropped when the asker ends.
    type Link;

    /// A connection for one asker. Gives up early when `stop` says so.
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

    /// Captures `window` over `link`: the raw frame, with nothing shrunk.
    /// Gives up at `deadline` or when `stop` says so. Does not log the
    /// failure; the worker does.
    ///
    /// # Errors
    ///
    /// Why the window produced no frame.
    fn shoot(
        &mut self,
        link: &mut Self::Link,
        window: u64,
        deadline: Instant,
        stop: &dyn Fn() -> bool,
    ) -> Result<RawShot, ShotError>;
}

enum Command {
    Shoot {
        opening: u64,
        wishes: Vec<ShotWish>,
    },
    Shelf {
        generation: u64,
        wishes: Vec<ShelfWish>,
    },
}

/// The loop's side of the window-shot worker.
#[derive(Clone, Debug)]
pub struct ShotsHandle {
    commands: Sender<Command>,
    /// The menu's opening in force; 0 is none.
    current: Arc<AtomicU64>,
    /// The shelf's generation in force; 0 is none.
    shelf: Arc<AtomicU64>,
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

    /// Makes `generation` the shelf's current one and queues `wishes` behind
    /// its earlier ones. Generation 0 is "none" and is ignored.
    ///
    /// # Errors
    ///
    /// [`Gone`] when the worker has stopped.
    pub fn shelf(&self, generation: u64, wishes: Vec<ShelfWish>) -> Result<(), Gone> {
        if generation == 0 {
            return Ok(());
        }
        self.shelf.store(generation, Ordering::Release);
        self.commands
            .send(Command::Shelf { generation, wishes })
            .map_err(|_| Gone)
    }

    /// Ends the shelf's `generation` if it is still current.
    pub fn end_shelf(&self, generation: u64) {
        let _ = self
            .shelf
            .compare_exchange(generation, 0, Ordering::AcqRel, Ordering::Acquire);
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
    publish: impl FnMut(Reply) -> bool + Send + 'static,
    shutdown: &Arc<AtomicBool>,
) -> io::Result<(ShotsHandle, Worker)> {
    let (commands, queue) = mpsc::channel();
    let handle = ShotsHandle {
        commands,
        current: Arc::new(AtomicU64::new(0)),
        shelf: Arc::new(AtomicU64::new(0)),
    };
    let worker_shutdown = Arc::clone(shutdown);
    let current = Arc::clone(&handle.current);
    let shelf = Arc::clone(&handle.shelf);
    let worker = Worker::spawn("window-shots", shutdown, move || {
        run(shooter, &queue, publish, &worker_shutdown, &current, &shelf);
        drop(queue);
    })?;
    Ok((handle, worker))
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
    /// Replies are sent to `sender`: the menu's as [`Message::WindowShot`],
    /// the shelf's as [`Message::ShelfShot`].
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
            move |reply| {
                let message = match reply {
                    Reply::Menu(reply) => Message::WindowShot(reply),
                    Reply::Shelf(reply) => Message::ShelfShot(reply),
                };
                sender.send(message).is_ok()
            },
            shutdown,
        )
    }
}

/// What the two lanes' wishes share: the window to shoot, how its frame
/// becomes the asker's reply, and the words a log line has for the asker.
trait Wish {
    /// Who loses pictures when the connection fails, in a log line, before
    /// the lane's tag: `opening 3`.
    const ASKER: &'static str;
    /// What a log line calls one of the asker's windows: `window 10`.
    const WINDOW: &'static str;

    /// The compositor's window id.
    fn window(&self) -> u64;

    /// The reply for `raw`, tagged with `tag`: the picture is made here, on
    /// the worker's thread.
    fn finish(&self, tag: u64, raw: &RawShot) -> Result<Reply, ThumbError>;

    /// What the asker hears when the window gave no picture; nothing by
    /// default.
    fn failed(&self, _tag: u64) -> Option<Reply> {
        None
    }
}

impl Wish for ShotWish {
    const ASKER: &'static str = "opening";
    const WINDOW: &'static str = "window";

    fn window(&self) -> u64 {
        self.window
    }

    /// The whole window, shrunk just enough to cover the tile.
    fn finish(&self, opening: u64, raw: &RawShot) -> Result<Reply, ThumbError> {
        let (width, height) = (raw.spec.width, raw.spec.height);
        let whole = Rect::new(0, 0, width, height);
        let side = cover_side((width, height), self.tile);
        let picture = crop_scale(&raw.frame(), whole, side)?;
        Ok(Reply::Menu(ShotReply {
            opening,
            window: self.window,
            picture: Some(picture),
        }))
    }

    /// The menu may show a picture kept from an earlier opening: it hears
    /// that this window gave none, so that picture goes (ADR 0030).
    fn failed(&self, opening: u64) -> Option<Reply> {
        Some(Reply::Menu(ShotReply {
            opening,
            window: self.window,
            picture: None,
        }))
    }
}

impl Wish for ShelfWish {
    // A failed connection costs the shelf what waits, not the generation.
    const ASKER: &'static str = "the waiting wishes of shelf generation";
    const WINDOW: &'static str = "shelf window";

    fn window(&self) -> u64 {
        self.window
    }

    /// The whole window, fitted in the box and finished in the wish's style.
    fn finish(&self, generation: u64, raw: &RawShot) -> Result<Reply, ThumbError> {
        let picture = bake(&raw.frame(), self.within, &self.style)?;
        Ok(Reply::Shelf(ShelfReply {
            generation,
            window: self.window,
            picture,
        }))
    }
}

/// The worker's view of one asker: what it serves, over which link.
struct Lane<L, W> {
    /// The menu's opening or the shelf's generation being served; 0 is none.
    tag: u64,
    link: Option<L>,
    queue: VecDeque<W>,
    /// The wishes taken for this tag (the menu's bound).
    taken: usize,
    /// The protocol was missing, the connection could not be made or was
    /// lost twice; no retry until the lane is reset (or, the shelf's, rests).
    dead: bool,
    /// The connection was lost once and reopened.
    relinked: bool,
}

impl<L, W: Wish> Lane<L, W> {
    fn new() -> Self {
        Self {
            tag: 0,
            link: None,
            queue: VecDeque::new(),
            taken: 0,
            dead: false,
            relinked: false,
        }
    }

    fn reset(&mut self, tag: u64) {
        self.tag = tag;
        self.link = None;
        self.queue.clear();
        self.taken = 0;
        self.dead = false;
        self.relinked = false;
    }

    /// The asker ended, or moved on to a tag whose command has not come
    /// yet: link and queue go.
    fn follow(&mut self, live: &AtomicU64) {
        if live.load(Ordering::Acquire) != self.tag {
            self.reset(0);
        }
    }

    /// Gives up what waits: link and queue go.
    fn give_up(&mut self) {
        self.link = None;
        self.queue.clear();
        self.dead = true;
    }

    /// The link is dead: dropped. The next wish opens another, once; a
    /// second loss gives up what waits.
    fn lose_link(&mut self) {
        if self.relinked {
            tracing::debug!(
                "window shots: the connection was lost again; no more pictures for {} {}",
                W::ASKER,
                self.tag
            );
            self.give_up();
            return;
        }
        self.link = None;
        self.relinked = true;
    }
}

impl<L> Lane<L, ShotWish> {
    /// At most [`MAX_SHOTS`] wishes per opening, and none for a dead one.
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

impl<L> Lane<L, ShelfWish> {
    /// Wishes join the queue while fewer than [`MAX_SHELF_PENDING`] wait;
    /// one with an empty box, or for a window that already waits, is
    /// skipped.
    fn accept(&mut self, wishes: Vec<ShelfWish>) {
        for wish in wishes {
            if self.queue.len() >= MAX_SHELF_PENDING {
                return;
            }
            let empty = wish.within.0 == 0 || wish.within.1 == 0;
            let waits = self.queue.iter().any(|other| other.window == wish.window);
            if !empty && !waits {
                self.queue.push_back(wish);
            }
        }
    }

    /// Nothing waits: the link goes, and the next batch starts afresh.
    fn rest(&mut self) {
        if self.queue.is_empty() {
            self.link = None;
            self.dead = false;
            self.relinked = false;
        }
    }
}

/// One wish of `lane`: its link is opened if it has none, the window is shot
/// and its frame finished. The reply to publish; `None` when the window
/// failed (one `debug` line) or the lane's asker ended meanwhile (nothing).
fn serve<S: Shooter, W: Wish>(
    shooter: &mut S,
    lane: &mut Lane<S::Link, W>,
    wish: &W,
    shutdown: &AtomicBool,
    live: &AtomicU64,
) -> Option<Reply> {
    let tag = lane.tag;
    let asker = W::ASKER;
    let stop = || shutdown.load(Ordering::Acquire) || live.load(Ordering::Acquire) != tag;
    if lane.link.is_none() {
        match shooter.open(&stop) {
            Ok(link) => lane.link = Some(link),
            // The asker ended meanwhile: the next turn drops the lane.
            Err(OpenError::Stopped) => return None,
            Err(OpenError::Unavailable) => {
                tracing::debug!("window shots: no window capture for {asker} {tag}");
                lane.give_up();
                return None;
            }
            Err(error @ OpenError::Lost) => {
                tracing::debug!("window shots: {error}; no pictures for {asker} {tag}");
                lane.give_up();
                return None;
            }
        }
    }
    let link = lane.link.as_mut()?;
    let deadline = Instant::now() + SHOT_TIMEOUT;
    let shot = shooter.shoot(link, wish.window(), deadline, &stop);
    let result = shot.and_then(|raw| wish.finish(tag, &raw).map_err(|_| ShotError::Failed));
    // The asker ended meanwhile: nothing is published and nothing logged.
    if stop() {
        return None;
    }
    match result {
        Ok(reply) => Some(reply),
        Err(error) => {
            tracing::debug!(
                "window shots: {} {} failed: {error}",
                W::WINDOW,
                wish.window()
            );
            if error.ends_link() {
                lane.lose_link();
            }
            wish.failed(tag)
        }
    }
}

fn run<S: Shooter>(
    mut shooter: S,
    commands: &Receiver<Command>,
    mut publish: impl FnMut(Reply) -> bool,
    shutdown: &AtomicBool,
    current: &AtomicU64,
    shelf_now: &AtomicU64,
) {
    let mut menu: Lane<S::Link, ShotWish> = Lane::new();
    let mut shelf: Lane<S::Link, ShelfWish> = Lane::new();
    loop {
        if shutdown.load(Ordering::Acquire) {
            return;
        }
        // The shelf holds a link only while it has wishes.
        shelf.rest();
        // Take what waits; block for a command only when there is no work.
        let idle = menu.queue.is_empty() && shelf.queue.is_empty();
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
        // A command of an opening or a generation that is no longer current
        // is stale.
        while let Some(command) = next {
            match command {
                Command::Shoot { opening, wishes } => {
                    if current.load(Ordering::Acquire) == opening {
                        if menu.tag != opening {
                            menu.reset(opening);
                        }
                        menu.accept(wishes);
                    }
                }
                Command::Shelf { generation, wishes } => {
                    if shelf_now.load(Ordering::Acquire) == generation {
                        if shelf.tag != generation {
                            shelf.reset(generation);
                        }
                        shelf.accept(wishes);
                    }
                }
            }
            next = commands.try_recv().ok();
        }
        menu.follow(current);
        shelf.follow(shelf_now);
        // The menu goes first.
        let reply = if let Some(wish) = menu.queue.pop_front() {
            serve(&mut shooter, &mut menu, &wish, shutdown, current)
        } else {
            // The turn is not the menu's: read what the compositor sent
            // over its link (titles, windows coming and going) so it does
            // not pile up.
            if let Some(link) = menu.link.as_mut() {
                if !shooter.idle(link) {
                    menu.lose_link();
                }
            }
            shelf
                .queue
                .pop_front()
                .and_then(|wish| serve(&mut shooter, &mut shelf, &wish, shutdown, shelf_now))
        };
        if let Some(reply) = reply {
            if !publish(reply) {
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::sync::Mutex;

    use celestina_shell::thumbnail::PixelFormat;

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
        /// Windows the compositor does not list.
        unlisted: Mutex<Vec<u64>>,
        /// Windows whose frame announces more than it carries.
        short: Mutex<Vec<u64>>,
        /// Shots running now, and the most that ever ran at once.
        in_flight: AtomicUsize,
        max_in_flight: AtomicUsize,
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
            window: u64,
            _deadline: Instant,
            _stop: &dyn Fn() -> bool,
        ) -> Result<RawShot, ShotError> {
            let running = self.shared.in_flight.fetch_add(1, Ordering::AcqRel) + 1;
            self.shared
                .max_in_flight
                .fetch_max(running, Ordering::AcqRel);
            self.shared.shots.lock().unwrap().push((link.id, window));
            if let Some((gated, started, release)) = &self.gate {
                if *gated == window {
                    let _ = started.send(());
                    let _ = release.recv_timeout(WAIT);
                }
            }
            self.shared.in_flight.fetch_sub(1, Ordering::AcqRel);
            if self.shared.failing.lock().unwrap().contains(&window) {
                return Err(ShotError::Failed);
            }
            if self.shared.losing.lock().unwrap().contains(&window) {
                return Err(ShotError::Lost);
            }
            if self.shared.unlisted.lock().unwrap().contains(&window) {
                return Err(ShotError::NotListed);
            }
            if self.shared.short.lock().unwrap().contains(&window) {
                return Ok(RawShot {
                    spec: spec(4, 4),
                    bytes: vec![0; 3],
                });
            }
            Ok(raw(window))
        }
    }

    fn spec(width: u32, height: u32) -> BufferSpec {
        BufferSpec {
            format: PixelFormat::Argb8888,
            width,
            height,
            stride: width * 4,
        }
    }

    /// One opaque pixel that names its window: the menu's picture of it is
    /// [`picture`]'s.
    fn raw(window: u64) -> RawShot {
        RawShot {
            spec: spec(1, 1),
            bytes: vec![252, 251, (window % 200) as u8, 255],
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

    fn shelf_wish(window: u64) -> ShelfWish {
        ShelfWish {
            window,
            within: (170, 115),
            style: BakeStyle {
                backing: [11, 12, 16],
                hairline: [255, 255, 255, 36],
                radius: 8,
            },
        }
    }

    fn shelf_wishes(windows: impl IntoIterator<Item = u64>) -> Vec<ShelfWish> {
        windows.into_iter().map(shelf_wish).collect()
    }

    struct Rig {
        shared: Arc<Shared>,
        handle: ShotsHandle,
        worker: Worker,
        /// The worker's own flag, to raise in the middle of a shot.
        shutdown: Arc<AtomicBool>,
        replies: Receiver<Reply>,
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
            shutdown,
            replies,
            dropped,
            started,
            release,
        }
    }

    fn menu_reply(rig: &Rig) -> ShotReply {
        match rig.replies.recv_timeout(WAIT).unwrap() {
            Reply::Menu(reply) => reply,
            Reply::Shelf(reply) => panic!("a shelf reply, not the menu's: {reply:?}"),
        }
    }

    fn shelf_reply(rig: &Rig) -> ShelfReply {
        match rig.replies.recv_timeout(WAIT).unwrap() {
            Reply::Shelf(reply) => reply,
            Reply::Menu(reply) => panic!("a menu reply, not the shelf's: {reply:?}"),
        }
    }

    fn windows_of(rig: &Rig, count: usize) -> Vec<u64> {
        (0..count).map(|_| menu_reply(rig).window).collect()
    }

    /// The next `count` menu replies: each window, and whether it came with
    /// a picture.
    fn pictured(rig: &Rig, count: usize) -> Vec<(u64, bool)> {
        (0..count)
            .map(|_| menu_reply(rig))
            .map(|reply| (reply.window, reply.picture.is_some()))
            .collect()
    }

    fn shelf_windows_of(rig: &Rig, count: usize) -> Vec<u64> {
        (0..count).map(|_| shelf_reply(rig).window).collect()
    }

    /// The windows shot so far, in order.
    fn shot_windows(rig: &Rig) -> Vec<u64> {
        let shots = rig.shared.shots.lock().unwrap();
        shots.iter().map(|&(_, window)| window).collect()
    }

    #[test]
    fn wishes_are_captured_in_order_and_published_one_by_one() {
        let rig = rig(None);
        rig.handle
            .shoot(1, vec![wish(10), wish(11), wish(12)])
            .unwrap();
        let first = menu_reply(&rig);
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
        let reply = menu_reply(&rig);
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
        // The failed window is reported without a picture (ADR 0030).
        assert_eq!(pictured(&rig, 3), [(10, true), (11, false), (12, true)]);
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
        let expected = [(10, true), (11, false), (12, true), (13, false)];
        assert_eq!(pictured(&rig, 4), expected);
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
        let reply = menu_reply(&rig);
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
            picture: Some(picture(3)),
        };
        let text = format!("{reply:?}");
        assert!(text.contains("width") && text.contains("bytes"));
        assert!(!text.contains("251") && !text.contains("252"));
    }

    #[test]
    fn a_menu_wish_is_shrunk_on_the_worker_and_tagged_with_its_opening() {
        let rig = rig(None);
        rig.handle.shoot(3, vec![wish(10)]).unwrap();
        let expected = ShotReply {
            opening: 3,
            window: 10,
            picture: Some(picture(10)),
        };
        assert_eq!(menu_reply(&rig), expected);
        rig.worker.join();
    }

    #[test]
    fn a_shelf_wish_is_baked_on_the_worker_and_tagged_with_its_generation() {
        let rig = rig(None);
        rig.handle.shelf(7, vec![shelf_wish(30)]).unwrap();
        let reply = shelf_reply(&rig);
        assert_eq!((reply.generation, reply.window), (7, 30));
        assert_eq!((reply.picture.width, reply.picture.height), (5, 5));
        assert_eq!(reply.picture.content(), (1, 1));
        rig.worker.join();
    }

    #[test]
    fn menu_wishes_go_before_shelf_wishes() {
        let rig = rig(Some(30));
        rig.handle.shelf(1, shelf_wishes([30, 31, 32])).unwrap();
        rig.started.recv_timeout(WAIT).unwrap();
        rig.handle.shoot(1, vec![wish(10), wish(11)]).unwrap();
        rig.release.send(()).unwrap();
        assert_eq!(shelf_windows_of(&rig, 1), vec![30]);
        assert_eq!(windows_of(&rig, 2), vec![10, 11]);
        assert_eq!(shelf_windows_of(&rig, 2), vec![31, 32]);
        assert_eq!(shot_windows(&rig), vec![30, 10, 11, 31, 32]);
        rig.worker.join();
    }

    #[test]
    fn a_menu_opening_and_its_end_leave_the_shelf_queue_alone() {
        let rig = rig(Some(30));
        rig.handle.shelf(1, shelf_wishes([30, 31])).unwrap();
        rig.started.recv_timeout(WAIT).unwrap();
        rig.handle.shoot(1, vec![wish(10)]).unwrap();
        rig.handle.end(1);
        rig.handle.shoot(2, vec![wish(20)]).unwrap();
        rig.release.send(()).unwrap();
        assert_eq!(shelf_windows_of(&rig, 1), vec![30]);
        let reply = menu_reply(&rig);
        assert_eq!((reply.opening, reply.window), (2, 20));
        assert_eq!(shelf_windows_of(&rig, 1), vec![31]);
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        assert_eq!(shot_windows(&rig), vec![30, 20, 31]);
        rig.worker.join();
    }

    #[test]
    fn ending_the_shelf_generation_leaves_the_menu_alone() {
        let rig = rig(Some(10));
        rig.handle.shoot(1, vec![wish(10), wish(11)]).unwrap();
        rig.started.recv_timeout(WAIT).unwrap();
        rig.handle.shelf(1, vec![shelf_wish(30)]).unwrap();
        rig.handle.end_shelf(1);
        rig.release.send(()).unwrap();
        assert_eq!(windows_of(&rig, 2), vec![10, 11]);
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        assert_eq!(shot_windows(&rig), vec![10, 11]);
        // The menu's link was not touched.
        assert_eq!(*rig.shared.opens.lock().unwrap(), 1);
        assert!(rig.dropped.try_recv().is_err());
        rig.worker.join();
    }

    #[test]
    fn a_shelf_shot_in_flight_is_not_published_after_its_generation_ends() {
        let rig = rig(Some(30));
        rig.handle.shelf(1, shelf_wishes([30, 31])).unwrap();
        rig.started.recv_timeout(WAIT).unwrap();
        rig.handle.end_shelf(1);
        rig.release.send(()).unwrap();
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        assert_eq!(rig.dropped.recv_timeout(WAIT).unwrap(), 1);
        assert_eq!(rig.shared.shots.lock().unwrap().len(), 1);
        rig.worker.join();
    }

    #[test]
    fn the_askers_have_their_own_links_and_never_shoot_at_once() {
        let rig = rig(None);
        rig.handle.shoot(1, vec![wish(10)]).unwrap();
        rig.handle.shelf(1, vec![shelf_wish(30)]).unwrap();
        assert_eq!(windows_of(&rig, 1), vec![10]);
        assert_eq!(shelf_windows_of(&rig, 1), vec![30]);
        assert_eq!(*rig.shared.opens.lock().unwrap(), 2);
        let shots = rig.shared.shots.lock().unwrap().clone();
        assert_eq!(shots, vec![(1, 10), (2, 30)]);
        assert_eq!(rig.shared.max_in_flight.load(Ordering::Acquire), 1);
        rig.worker.join();
    }

    #[test]
    fn the_shelf_link_goes_when_its_queue_is_empty() {
        let rig = rig(None);
        rig.handle.shelf(1, vec![shelf_wish(30)]).unwrap();
        assert_eq!(shelf_windows_of(&rig, 1), vec![30]);
        assert_eq!(rig.dropped.recv_timeout(WAIT).unwrap(), 1);
        rig.handle.shelf(1, vec![shelf_wish(31)]).unwrap();
        assert_eq!(shelf_windows_of(&rig, 1), vec![31]);
        assert_eq!(*rig.shared.opens.lock().unwrap(), 2);
        rig.worker.join();
    }

    #[test]
    fn at_most_sixty_four_shelf_wishes_wait() {
        let rig = rig(Some(0));
        rig.handle.shelf(1, shelf_wishes(0..100)).unwrap();
        rig.started.recv_timeout(WAIT).unwrap();
        rig.release.send(()).unwrap();
        assert_eq!(
            shelf_windows_of(&rig, MAX_SHELF_PENDING),
            (0..64).collect::<Vec<u64>>()
        );
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        assert_eq!(rig.shared.shots.lock().unwrap().len(), MAX_SHELF_PENDING);
        // The bound is on what waits, not on the generation.
        rig.handle.shelf(1, vec![shelf_wish(500)]).unwrap();
        assert_eq!(shelf_windows_of(&rig, 1), vec![500]);
        rig.worker.join();
    }

    #[test]
    fn a_window_already_waiting_is_not_queued_twice() {
        let rig = rig(Some(30));
        rig.handle.shelf(1, shelf_wishes([30, 31, 31])).unwrap();
        rig.started.recv_timeout(WAIT).unwrap();
        rig.handle.shelf(1, shelf_wishes([31, 32])).unwrap();
        rig.release.send(()).unwrap();
        assert_eq!(shelf_windows_of(&rig, 3), vec![30, 31, 32]);
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        assert_eq!(shot_windows(&rig), vec![30, 31, 32]);
        rig.worker.join();
    }

    #[test]
    fn a_shelf_wish_with_an_empty_box_is_refused() {
        let rig = rig(None);
        let mut flat = shelf_wish(30);
        flat.within = (0, 115);
        let mut thin = shelf_wish(31);
        thin.within = (170, 0);
        rig.handle
            .shelf(1, vec![flat, thin, shelf_wish(32)])
            .unwrap();
        assert_eq!(shelf_windows_of(&rig, 1), vec![32]);
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        assert_eq!(shot_windows(&rig), vec![32]);
        rig.worker.join();
    }

    #[test]
    fn a_shelf_window_that_closed_is_skipped_and_the_next_runs() {
        let rig = rig(None);
        rig.shared.unlisted.lock().unwrap().push(30);
        rig.handle.shelf(1, shelf_wishes([30, 31])).unwrap();
        assert_eq!(shelf_windows_of(&rig, 1), vec![31]);
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        // One window's failure keeps the connection while wishes wait.
        let shots = rig.shared.shots.lock().unwrap().clone();
        assert_eq!(shots, vec![(1, 30), (1, 31)]);
        rig.worker.join();
    }

    #[test]
    fn a_hostile_frame_is_one_failed_window_in_either_lane() {
        let rig = rig(None);
        rig.shared.short.lock().unwrap().extend([10, 30]);
        rig.handle.shoot(1, vec![wish(10), wish(11)]).unwrap();
        assert_eq!(pictured(&rig, 2), [(10, false), (11, true)]);
        rig.handle.shelf(1, shelf_wishes([30, 31])).unwrap();
        assert_eq!(shelf_windows_of(&rig, 1), vec![31]);
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        // Neither failure cost its lane the connection.
        let shots = rig.shared.shots.lock().unwrap().clone();
        assert_eq!(shots, vec![(1, 10), (1, 11), (2, 30), (2, 31)]);
        rig.worker.join();
    }

    #[test]
    fn a_shelf_batch_without_the_protocol_is_dropped_and_the_next_tries_again() {
        let rig = rig(None);
        *rig.shared.protocol.lock().unwrap() = false;
        rig.handle.shelf(1, shelf_wishes([30, 31])).unwrap();
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        assert!(rig.shared.shots.lock().unwrap().is_empty());
        // The same generation tries again with its next batch.
        *rig.shared.protocol.lock().unwrap() = true;
        rig.handle.shelf(1, vec![shelf_wish(32)]).unwrap();
        let reply = shelf_reply(&rig);
        assert_eq!((reply.generation, reply.window), (1, 32));
        // A connection that cannot be made drops its batch the same way.
        rig.shared
            .refusals
            .lock()
            .unwrap()
            .push_back(OpenError::Lost);
        rig.handle.shelf(1, shelf_wishes([33, 34])).unwrap();
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        rig.handle.shelf(1, vec![shelf_wish(35)]).unwrap();
        assert_eq!(shelf_windows_of(&rig, 1), vec![35]);
        assert_eq!(shot_windows(&rig), vec![32, 35]);
        rig.worker.join();
    }

    #[test]
    fn a_shelf_connection_lost_twice_drops_what_waits() {
        let rig = rig(None);
        rig.shared.losing.lock().unwrap().extend([31, 33]);
        rig.handle
            .shelf(1, shelf_wishes([30, 31, 32, 33, 34]))
            .unwrap();
        assert_eq!(shelf_windows_of(&rig, 2), vec![30, 32]);
        assert!(rig.replies.recv_timeout(QUIET).is_err());
        assert_eq!(rig.dropped.recv_timeout(WAIT).unwrap(), 1);
        assert_eq!(rig.dropped.recv_timeout(WAIT).unwrap(), 2);
        let shots = rig.shared.shots.lock().unwrap().clone();
        assert_eq!(shots, vec![(1, 30), (1, 31), (2, 32), (2, 33)]);
        // The next batch of the same generation starts afresh.
        rig.handle.shelf(1, vec![shelf_wish(35)]).unwrap();
        assert_eq!(shelf_windows_of(&rig, 1), vec![35]);
        assert_eq!(*rig.shared.opens.lock().unwrap(), 3);
        rig.worker.join();
    }

    #[test]
    fn shutdown_in_the_middle_of_a_shelf_shot_stops_the_worker() {
        let rig = rig(Some(30));
        rig.handle.shelf(1, shelf_wishes([30, 31])).unwrap();
        rig.started.recv_timeout(WAIT).unwrap();
        rig.shutdown.store(true, Ordering::Release);
        rig.release.send(()).unwrap();
        let (done, finished) = mpsc::channel();
        let worker = rig.worker;
        std::thread::spawn(move || {
            worker.join();
            let _ = done.send(());
        });
        finished.recv_timeout(WAIT).unwrap();
        assert!(rig.replies.try_recv().is_err(), "nothing is published");
        assert_eq!(rig.shared.shots.lock().unwrap().len(), 1);
        assert_eq!(rig.handle.shelf(1, vec![shelf_wish(32)]), Err(Gone));
    }

    #[test]
    fn a_shelf_reply_and_a_raw_shot_print_sizes_not_pixels() {
        let shot = raw(3);
        let picture = bake(&shot.frame(), (170, 115), &shelf_wish(3).style).unwrap();
        let reply = ShelfReply {
            generation: 1,
            window: 2,
            picture,
        };
        for text in [format!("{reply:?}"), format!("{shot:?}")] {
            assert!(text.contains("width") && text.contains("bytes"), "{text}");
            assert!(!text.contains("251") && !text.contains("252"), "{text}");
        }
    }
}
