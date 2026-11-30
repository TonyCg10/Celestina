//! The shell's hold on the window-shot worker (CEL-D-023): started at the
//! first order that needs it, dropped when the shell exits.
//!
//! - A failed [`ShotsHandle::shoot`] means the worker has stopped: the
//!   handle is dropped, so the next [`ShotOrder::Shoot`] starts a new one.
//! - A worker that cannot start is one `warn` line; its opening gets no
//!   pictures and is not retried, the next opening tries again.
//!
//! Nothing here logs a pixel or a title.

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use super::{ShotsHandle, Spawner};
use crate::island::mission_shots::ShotOrder;
use crate::providers::Worker;

/// A running worker and its queue. Dropping it stops and joins the worker.
#[derive(Debug)]
struct Running {
    handle: ShotsHandle,
    _worker: Worker,
}

/// The window-shot worker, if one is running.
#[derive(Debug, Default)]
pub struct ShotsLink {
    running: Option<Running>,
    /// The opening a failed start gave up.
    given_up: Option<u64>,
}

impl ShotsLink {
    /// Whether a worker is running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.running.is_some()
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
                    if self.running.is_none() {
                        let shutdown = Arc::new(AtomicBool::new(false));
                        match spawner.spawn(&shutdown) {
                            Ok((handle, worker)) => {
                                self.running = Some(Running {
                                    handle,
                                    _worker: worker,
                                });
                            }
                            Err(err) => {
                                tracing::warn!(
                                    %err,
                                    "capture: the window-shot worker could not start; the menu keeps its icons"
                                );
                                self.given_up = Some(opening);
                                continue;
                            }
                        }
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
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io;
    use std::time::{Duration, Instant};

    use celestina_shell::thumbnail::Thumb;

    use super::super::{spawn, OpenError, Shooter, ShotError, ShotWish};
    use super::*;

    struct Idle;

    impl Shooter for Idle {
        type Link = ();

        fn open(&mut self, _stop: &dyn Fn() -> bool) -> Result<(), OpenError> {
            Err(OpenError::Unavailable)
        }

        fn shoot(
            &mut self,
            _link: &mut (),
            _wish: &ShotWish,
            _deadline: Instant,
            _stop: &dyn Fn() -> bool,
        ) -> Result<Thumb, ShotError> {
            Err(ShotError::Unavailable)
        }
    }

    /// Counts its starts; fails them all when `fail` is set. The shutdown
    /// flag of the last worker is kept, to stop it from the test.
    struct Counting {
        starts: Cell<usize>,
        fail: bool,
        last: std::cell::RefCell<Option<Arc<AtomicBool>>>,
    }

    impl Counting {
        fn new(fail: bool) -> Self {
            Self {
                starts: Cell::new(0),
                fail,
                last: std::cell::RefCell::new(None),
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

    fn shoot(opening: u64) -> ShotOrder {
        ShotOrder::Shoot {
            opening,
            wishes: vec![ShotWish {
                window: 1,
                tile: (10, 10),
            }],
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
}
