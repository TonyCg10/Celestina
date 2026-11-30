//! The shell's hold on the window-shot worker (CEL-D-023): started by the
//! first asker that needs it, dropped when the shell exits. It has two
//! askers, the mini mission control and the shelf of minimized windows
//! (CEL-D-030).
//!
//! - **The menu** speaks in [`ShotOrder`]s ([`ShotsLink::carry_out`]); its
//!   openings are the Islands' and it ends them itself.
//! - **The shelf** asks with [`ShotsLink::ask_shelf`] and is cancelled by a
//!   generation this link owns: [`ShotsLink::drop_shelf`] (a lock, or the
//!   shelf going away) drops what waits in the worker, stops the shot in
//!   flight and makes every reply of the old generation refusable
//!   ([`ShotsLink::takes_shelf`]). Neither asker's end touches the other.
//! - A failed [`ShotsHandle::shoot`] or [`ShotsHandle::shelf`] means the
//!   worker has stopped: the handle is dropped, so the next asker starts a
//!   new one.
//! - A worker that cannot start is one `warn` line; the opening or the
//!   generation that asked gets no pictures and is not retried, the next
//!   one tries again.
//!
//! Nothing here logs a pixel or a title.

use std::io;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use super::{ShelfReply, ShelfWish, ShotsHandle, Spawner};
use crate::island::mission_shots::ShotOrder;
use crate::providers::Worker;

/// A running worker and its queue. Dropping it stops and joins the worker.
#[derive(Debug)]
struct Running {
    handle: ShotsHandle,
    _worker: Worker,
}

/// The window-shot worker, if one is running.
#[derive(Debug)]
pub struct ShotsLink {
    running: Option<Running>,
    /// The opening a failed start gave up.
    given_up: Option<u64>,
    /// The shelf's generation in force; never 0, which the worker reads as
    /// "none".
    shelf_generation: u64,
    /// The shelf's generation a failed start gave up.
    shelf_given_up: Option<u64>,
}

impl Default for ShotsLink {
    fn default() -> Self {
        Self {
            running: None,
            given_up: None,
            shelf_generation: 1,
            shelf_given_up: None,
        }
    }
}

impl ShotsLink {
    /// Whether a worker is running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Starts the worker through `spawner` when none runs.
    fn start(&mut self, spawner: &dyn Spawner) -> io::Result<()> {
        if self.running.is_none() {
            let shutdown = Arc::new(AtomicBool::new(false));
            let (handle, worker) = spawner.spawn(&shutdown)?;
            self.running = Some(Running {
                handle,
                _worker: worker,
            });
        }
        Ok(())
    }

    /// Carries out `orders` in order, starting the worker through `spawner`
    /// when a [`ShotOrder::Shoot`] needs it.
    pub fn carry_out(&mut self, orders: Vec<ShotOrder>, spawner: &dyn Spawner) {
        for order in orders {
            match order {
                ShotOrder::Shoot { opening, wishes } => {
                    if self.given_up == Some(opening) {
                        continue;
                    }
                    if let Err(err) = self.start(spawner) {
                        tracing::warn!(
                            %err,
                            "capture: the window-shot worker could not start; the menu keeps its icons"
                        );
                        self.given_up = Some(opening);
                        continue;
                    }
                    let gone = self
                        .running
                        .as_ref()
                        .is_some_and(|running| running.handle.shoot(opening, wishes).is_err());
                    if gone {
                        self.running = None;
                    }
                }
                ShotOrder::End { opening } => {
                    if self.given_up == Some(opening) {
                        self.given_up = None;
                    }
                    if let Some(running) = &self.running {
                        running.handle.end(opening);
                    }
                }
            }
        }
    }

    /// Asks the worker for the shelf's pictures, starting it when none runs.
    /// The generation the replies will carry.
    pub fn ask_shelf(&mut self, wishes: Vec<ShelfWish>, spawner: &dyn Spawner) -> u64 {
        let generation = self.shelf_generation;
        if self.shelf_given_up == Some(generation) {
            return generation;
        }
        if let Err(err) = self.start(spawner) {
            tracing::warn!(
                %err,
                "capture: the window-shot worker could not start; the shelf keeps its boxes"
            );
            self.shelf_given_up = Some(generation);
            return generation;
        }
        let gone = self
            .running
            .as_ref()
            .is_some_and(|running| running.handle.shelf(generation, wishes).is_err());
        if gone {
            self.running = None;
        }
        generation
    }

    /// A lock, or the shelf going away: what waits is dropped, the shot in
    /// flight stops and every reply of the old generation is refused.
    pub fn drop_shelf(&mut self) {
        if let Some(running) = &self.running {
            running.handle.end_shelf(self.shelf_generation);
        }
        // Never 0: the worker reads it as "none".
        self.shelf_generation = self.shelf_generation.wrapping_add(1).max(1);
    }

    /// Whether `reply` is of the generation in force.
    #[must_use]
    pub fn takes_shelf(&self, reply: &ShelfReply) -> bool {
        reply.generation == self.shelf_generation
    }
}

/// Stand-ins for the tests of the link and of whoever holds one: a worker
/// that never reaches a compositor, and a spawner that counts its starts.
#[cfg(test)]
pub(crate) mod testing {
    use std::cell::{Cell, RefCell};
    use std::io;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;
    use std::time::Instant;

    use super::super::{spawn, OpenError, RawShot, Shooter, ShotError, ShotsHandle, Spawner};
    use crate::providers::Worker;

    struct Idle;

    impl Shooter for Idle {
        type Link = ();

        fn open(&mut self, _stop: &dyn Fn() -> bool) -> Result<(), OpenError> {
            Err(OpenError::Unavailable)
        }

        fn shoot(
            &mut self,
            _link: &mut (),
            _window: u64,
            _deadline: Instant,
            _stop: &dyn Fn() -> bool,
        ) -> Result<RawShot, ShotError> {
            Err(ShotError::Unavailable)
        }
    }

    /// Counts its starts; fails them all when `fail` is set. The shutdown
    /// flag of the last worker is kept, to stop it from the test.
    pub(crate) struct Counting {
        pub(crate) starts: Cell<usize>,
        fail: bool,
        pub(crate) last: RefCell<Option<Arc<AtomicBool>>>,
    }

    impl Counting {
        pub(crate) fn new(fail: bool) -> Self {
            Self {
                starts: Cell::new(0),
                fail,
                last: RefCell::new(None),
            }
        }
    }

    impl Spawner for Counting {
        fn spawn(&self, shutdown: &Arc<AtomicBool>) -> io::Result<(ShotsHandle, Worker)> {
            self.starts.set(self.starts.get() + 1);
            if self.fail {
                return Err(io::Error::other("no thread"));
            }
            *self.last.borrow_mut() = Some(Arc::clone(shutdown));
            spawn(Idle, |_| true, shutdown)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use celestina_shell::thumbnail::{BakeStyle, Baked};

    use super::super::ShotWish;
    use super::testing::Counting;
    use super::*;

    fn shoot(opening: u64) -> ShotOrder {
        ShotOrder::Shoot {
            opening,
            wishes: vec![ShotWish {
                window: 1,
                tile: (10, 10),
            }],
        }
    }

    fn shelf_wishes() -> Vec<ShelfWish> {
        vec![ShelfWish {
            window: 1,
            within: (170, 115),
            style: BakeStyle {
                backing: [11, 12, 16],
                hairline: [255, 255, 255, 36],
                radius: 8,
            },
        }]
    }

    fn shelf_reply(generation: u64) -> ShelfReply {
        ShelfReply {
            generation,
            window: 1,
            picture: Baked {
                width: 5,
                height: 5,
                rgba: vec![0; 100],
            },
        }
    }

    #[test]
    fn a_worker_that_cannot_start_gives_its_opening_no_pictures_and_is_tried_again_next_opening() {
        let spawner = Counting::new(true);
        let mut link = ShotsLink::default();
        link.carry_out(vec![shoot(1), shoot(1)], &spawner);
        assert_eq!(spawner.starts.get(), 1, "one try per opening");
        assert!(!link.is_running());
        link.carry_out(vec![ShotOrder::End { opening: 1 }, shoot(2)], &spawner);
        assert_eq!(spawner.starts.get(), 2);
    }

    #[test]
    fn a_stopped_worker_is_started_again_by_the_next_shoot() {
        let spawner = Counting::new(false);
        let mut link = ShotsLink::default();
        link.carry_out(vec![shoot(1)], &spawner);
        assert!(link.is_running());
        assert_eq!(spawner.starts.get(), 1);
        let Some(flag) = spawner.last.borrow().clone() else {
            panic!("no worker started");
        };
        flag.store(true, std::sync::atomic::Ordering::Release);
        // The worker leaves its queue at a bounded interval; the first
        // `shoot` after that finds it gone and drops the handle.
        let end = Instant::now() + Duration::from_secs(5);
        while link.is_running() && Instant::now() < end {
            link.carry_out(vec![shoot(1)], &spawner);
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!link.is_running(), "the stopped worker was kept");
        link.carry_out(vec![shoot(2)], &spawner);
        assert!(link.is_running());
        assert_eq!(spawner.starts.get(), 2);
    }

    #[test]
    fn asking_the_shelf_starts_the_worker_and_returns_the_generation() {
        let spawner = Counting::new(false);
        let mut link = ShotsLink::default();
        assert!(!link.is_running());
        assert_eq!(link.ask_shelf(shelf_wishes(), &spawner), 1);
        assert!(link.is_running());
        assert_eq!(link.ask_shelf(shelf_wishes(), &spawner), 1);
        assert_eq!(spawner.starts.get(), 1, "a second ask starts no worker");
    }

    #[test]
    fn dropping_the_shelf_changes_the_generation_and_refuses_old_replies() {
        let spawner = Counting::new(false);
        let mut link = ShotsLink::default();
        assert_eq!(link.ask_shelf(shelf_wishes(), &spawner), 1);
        assert!(link.takes_shelf(&shelf_reply(1)));
        link.drop_shelf();
        assert!(!link.takes_shelf(&shelf_reply(1)));
        assert_eq!(link.ask_shelf(shelf_wishes(), &spawner), 2);
        assert!(link.takes_shelf(&shelf_reply(2)));
        assert_eq!(spawner.starts.get(), 1, "the worker outlives a generation");
        // With no worker running, dropping starts none.
        let mut idle = ShotsLink::default();
        idle.drop_shelf();
        assert!(!idle.is_running());
        assert!(!idle.takes_shelf(&shelf_reply(1)));
    }

    #[test]
    fn a_worker_that_cannot_start_leaves_the_shelf_without_pictures_once_per_generation() {
        let spawner = Counting::new(true);
        let mut link = ShotsLink::default();
        let first = link.ask_shelf(shelf_wishes(), &spawner);
        assert_eq!(link.ask_shelf(shelf_wishes(), &spawner), first);
        assert_eq!(spawner.starts.get(), 1, "one try per generation");
        assert!(!link.is_running());
        link.drop_shelf();
        assert_eq!(link.ask_shelf(shelf_wishes(), &spawner), first + 1);
        assert_eq!(spawner.starts.get(), 2);
    }
}
