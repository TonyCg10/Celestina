//! How the workers reach the loop, and the loop's one timer.
//!
//! The workers (greetd's socket, logind, the clock, the timer) are started
//! before the Wayland loop exists, because what logind can do is part of the
//! machine's configuration. [`Outbox`] is where they post: it keeps what
//! arrives early and hands everything, in order, to the loop's sender once
//! the loop opens it.
//!
//! [`Timer`] carries out the machine's `WakeAt`: one deadline, replaced by
//! the next one asked for, and a call when it is reached. It is a thread and
//! not a redraw timer of a surface because the machine's deadlines (the
//! dimming that wipes the field, greetd's 30 s) must fire with no output at
//! all.
#![forbid(unsafe_code)]

use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Instant;

/// The most messages kept while the loop is not open yet. The workers post a
/// handful at start; more than this means the loop never opened.
const EARLY_MAX: usize = 64;

enum State<M> {
    /// The loop is not there yet: what arrived so far, oldest first.
    Early(Vec<M>),
    Open(Box<dyn Fn(M) + Send>),
}

/// Where the workers post their messages for the loop. Clones share it.
pub struct Outbox<M> {
    state: Arc<Mutex<State<M>>>,
}

impl<M> Clone for Outbox<M> {
    fn clone(&self) -> Self {
        Outbox {
            state: Arc::clone(&self.state),
        }
    }
}

impl<M> Default for Outbox<M> {
    fn default() -> Self {
        Outbox {
            state: Arc::new(Mutex::new(State::Early(Vec::new()))),
        }
    }
}

impl<M> std::fmt::Debug for Outbox<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Outbox")
    }
}

impl<M> Outbox<M> {
    /// An outbox whose loop is not open yet.
    #[must_use]
    pub fn new() -> Self {
        Outbox::default()
    }

    /// Posts `message`: delivered at once when the loop is open, kept for it
    /// otherwise (up to [`EARLY_MAX`]; one more is dropped and logged).
    pub fn post(&self, message: M) {
        // A poisoned lock only means a poster panicked mid-call: the state
        // is a list or a callback, valid either way.
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        match &mut *state {
            State::Open(deliver) => deliver(message),
            State::Early(kept) if kept.len() < EARLY_MAX => kept.push(message),
            State::Early(_) => {
                tracing::warn!("a message for the loop was dropped: the loop never opened");
            }
        }
    }

    /// The loop is there: `deliver` gets what was kept, oldest first, and
    /// every message from now on. It runs on the poster's thread and must
    /// only hand the message over.
    pub fn open(&self, deliver: impl Fn(M) + Send + 'static) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let State::Early(kept) = &mut *state {
            for message in kept.drain(..) {
                deliver(message);
            }
        }
        *state = State::Open(Box::new(deliver));
    }
}

/// The loop's one timer; dropping it ends its thread.
#[derive(Debug)]
pub struct Timer {
    deadlines: Sender<Instant>,
}

impl Timer {
    /// Starts the timer's thread: `fire` is called on it each time the
    /// deadline last asked for is reached, and must only post to the loop.
    ///
    /// # Errors
    ///
    /// The failure to start the thread. Without the timer nothing dims and no
    /// deadline is acted on, so the caller must not go on.
    pub fn spawn(fire: impl Fn() + Send + 'static) -> std::io::Result<Timer> {
        let (deadlines, asked) = mpsc::channel::<Instant>();
        thread::Builder::new()
            .name("timer".to_owned())
            .spawn(move || {
                let mut due: Option<Instant> = None;
                loop {
                    let next = match due {
                        None => asked.recv().map_err(|_| RecvTimeoutError::Disconnected),
                        Some(at) => {
                            asked.recv_timeout(at.saturating_duration_since(Instant::now()))
                        }
                    };
                    match next {
                        // The new deadline replaces the old one, fired or not.
                        Ok(at) => due = Some(at),
                        Err(RecvTimeoutError::Timeout) => {
                            due = None;
                            fire();
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
            })?;
        Ok(Timer { deadlines })
    }

    /// Asks for one call at `when`, in place of the deadline asked for
    /// before. A moment already past fires at once.
    pub fn at(&self, when: Instant) {
        if self.deadlines.send(when).is_err() {
            tracing::error!("the timer is gone; nothing will dim and no deadline will fire");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use super::*;

    #[test]
    fn what_is_posted_before_the_loop_opens_arrives_first_and_in_order() {
        let outbox = Outbox::new();
        let worker = outbox.clone();
        worker.post(1);
        outbox.post(2);
        let (tx, rx) = channel();
        outbox.open(move |message| {
            let _ = tx.send(message);
        });
        worker.post(3);
        assert_eq!(rx.try_iter().collect::<Vec<i32>>(), [1, 2, 3]);
    }

    #[test]
    fn an_outbox_never_opened_keeps_a_bounded_number_of_messages() {
        let outbox = Outbox::new();
        for message in 0..EARLY_MAX + 10 {
            outbox.post(message);
        }
        let (tx, rx) = channel();
        outbox.open(move |message| {
            let _ = tx.send(message);
        });
        let kept: Vec<usize> = rx.try_iter().collect();
        assert_eq!(kept, (0..EARLY_MAX).collect::<Vec<_>>());
    }

    #[test]
    fn a_new_deadline_replaces_the_one_before_and_fires_once() {
        let (tx, rx) = channel();
        let timer = Timer::spawn(move || {
            let _ = tx.send(Instant::now());
        })
        .unwrap();
        let start = Instant::now();
        // An early one, replaced by a later one: only the later fires.
        timer.at(start + Duration::from_millis(40));
        timer.at(start + Duration::from_millis(200));
        let fired = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(
            fired >= start + Duration::from_millis(200),
            "the replaced deadline did not fire"
        );
        assert!(
            rx.recv_timeout(Duration::from_millis(150)).is_err(),
            "one deadline, one call"
        );
        // A late one replaced by an earlier one fires at the earlier.
        let again = Instant::now();
        timer.at(again + Duration::from_secs(60));
        timer.at(again + Duration::from_millis(30));
        let fired = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(fired < again + Duration::from_secs(30));
        // A moment already past fires at once.
        timer.at(again);
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_ok());
    }

    #[test]
    fn dropping_the_timer_ends_its_thread_without_firing() {
        let (tx, rx) = channel::<()>();
        let timer = Timer::spawn(move || {
            let _ = tx.send(());
        })
        .unwrap();
        timer.at(Instant::now() + Duration::from_secs(60));
        drop(timer);
        // The thread held the only sender: its end closes the channel.
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(5)),
            Err(RecvTimeoutError::Disconnected)
        );
    }
}
