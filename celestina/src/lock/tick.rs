//! The policy's one-second timer (CEL-2-H design §4.4: "`Tick` is a
//! one-second timer that exists only while the state is not `Idle` or
//! `Unavailable`, or an intent is pending").
//!
//! A thread that blocks in `recv` while the policy does not want the timer
//! (no wake-up at rest) and sleeps one second at a time while it does. It
//! does nothing but post the tick; the policy decides what a tick means.
//!
//! The same thread is the veil's one-shot alarm (CEL-D-040): armed for an
//! instant, it posts [`Event::VeilDue`] then, whether or not the tick runs.
#![forbid(unsafe_code)]

use std::io;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use celestina_shell::lock::Event;

use crate::providers::Worker;

/// The period of the timer.
pub const PERIOD: Duration = Duration::from_secs(1);
/// How long stopping the thread waits for it.
pub const JOIN_WAIT: Duration = Duration::from_secs(2);

/// What the loop tells the timer thread.
#[derive(Debug)]
enum Command {
    /// Run (`true`) or park the one-second tick.
    Tick(bool),
    /// Post [`Event::VeilDue`] at this instant, replacing the alarm before.
    Alarm(Instant),
}

/// A running timer thread.
#[derive(Debug)]
pub struct Ticker {
    switch: Sender<Command>,
    worker: Worker,
}

impl Ticker {
    /// Starts the thread, parked. `publish` returns `false` once the loop is
    /// gone.
    ///
    /// # Errors
    ///
    /// The failure to start the thread.
    pub fn start(
        period: Duration,
        publish: impl Fn(Event) -> bool + Send + 'static,
    ) -> io::Result<Self> {
        let (switch, commands) = mpsc::channel::<Command>();
        let stop = Arc::new(AtomicBool::new(false));
        let worker = Worker::spawn("lock-tick", &stop, move || {
            // The next tick while the tick runs, and the alarm while armed.
            let mut tick: Option<Instant> = None;
            let mut alarm: Option<Instant> = None;
            loop {
                let wake = match (tick, alarm) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
                let command = match wake {
                    None => match commands.recv() {
                        Ok(command) => Some(command),
                        Err(_) => return,
                    },
                    Some(at) => {
                        match commands.recv_timeout(at.saturating_duration_since(Instant::now())) {
                            Ok(command) => Some(command),
                            Err(RecvTimeoutError::Timeout) => None,
                            Err(RecvTimeoutError::Disconnected) => return,
                        }
                    }
                };
                match command {
                    Some(Command::Tick(on)) => tick = on.then(|| Instant::now() + period),
                    Some(Command::Alarm(at)) => alarm = Some(at),
                    None => {
                        let now = Instant::now();
                        if alarm.is_some_and(|at| now >= at) {
                            alarm = None;
                            if !publish(Event::VeilDue) {
                                return;
                            }
                        }
                        if tick.is_some_and(|at| now >= at) {
                            tick = Some(now + period);
                            if !publish(Event::Tick) {
                                return;
                            }
                        }
                    }
                }
            }
        })?;
        Ok(Self { switch, worker })
    }

    /// Runs the timer (`true`) or parks it.
    pub fn set(&self, on: bool) {
        // A gone thread has nothing to switch.
        let _ = self.switch.send(Command::Tick(on));
    }

    /// Posts [`Event::VeilDue`] at `at`; an alarm armed before is replaced.
    pub fn alarm(&self, at: Instant) {
        // A gone thread posts nothing; the loop that would read it is gone.
        let _ = self.switch.send(Command::Alarm(at));
    }

    /// Stops the thread and waits for it, at most [`JOIN_WAIT`].
    pub fn stop(self) {
        let Ticker { switch, worker } = self;
        // Dropping the sender ends a parked thread at once and a running one
        // at its next wake-up.
        drop(switch);
        worker.join_within(JOIN_WAIT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;
    use std::time::Instant;

    #[test]
    fn the_timer_is_parked_until_asked_and_stops_when_parked_again() {
        let (sent, ticks) = channel();
        let ticker = Ticker::start(Duration::from_millis(20), move |event| {
            sent.send(event).is_ok()
        })
        .expect("starts");
        assert!(
            ticks.recv_timeout(Duration::from_millis(120)).is_err(),
            "a parked timer ticks never"
        );
        ticker.set(true);
        assert_eq!(ticks.recv_timeout(Duration::from_secs(2)), Ok(Event::Tick));
        ticker.set(false);
        // Anything in flight arrives; then silence.
        std::thread::sleep(Duration::from_millis(80));
        while ticks.try_recv().is_ok() {}
        assert!(ticks.recv_timeout(Duration::from_millis(120)).is_err());
        let started = Instant::now();
        ticker.stop();
        assert!(started.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn the_alarm_fires_once_at_its_instant_with_the_tick_parked() {
        let (sent, events) = channel();
        let ticker = Ticker::start(Duration::from_secs(60), move |event| {
            sent.send(event).is_ok()
        })
        .expect("starts");
        let armed = Instant::now();
        ticker.alarm(armed + Duration::from_secs(5));
        // Replaced by an earlier one: only that one fires.
        ticker.alarm(armed + Duration::from_millis(40));
        assert_eq!(
            events.recv_timeout(Duration::from_secs(2)),
            Ok(Event::VeilDue)
        );
        assert!(armed.elapsed() >= Duration::from_millis(40));
        assert!(events.recv_timeout(Duration::from_millis(150)).is_err());
        ticker.stop();
    }

    #[test]
    fn a_running_timer_stops_within_a_period_when_the_loop_is_gone() {
        let (sent, ticks) = channel();
        let ticker = Ticker::start(Duration::from_millis(10), move |event| {
            sent.send(event).is_ok()
        })
        .expect("starts");
        ticker.set(true);
        drop(ticks);
        let started = Instant::now();
        ticker.stop();
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}
