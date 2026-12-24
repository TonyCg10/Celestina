//! The external message pump (cefclient's pattern): CEF asks for work after a
//! delay through `OnScheduleMessagePumpWork`; Berilo's loop runs
//! `CefDoMessageLoopWork` then, and again 1/30 s after any work when nothing
//! else is scheduled, or off-screen frames starve (the spike's Figma stall).

use std::time::{Duration, Instant};

/// The longest wait between two pump runs, and the fallback after a run.
pub const FALLBACK: Duration = Duration::from_millis(33);

/// When the pump runs next, and whether it is running now.
#[derive(Debug, Default)]
pub struct Pump {
    deadline: Option<Instant>,
    running: bool,
}

impl Pump {
    /// CEF asked for work in `delay_ms` (negative or zero: now); capped at
    /// [`FALLBACK`]. An earlier deadline already set stays.
    pub fn schedule(&mut self, now: Instant, delay_ms: i64) {
        let delay = Duration::from_millis(u64::try_from(delay_ms.max(0)).unwrap_or(0));
        let at = now + delay.min(FALLBACK);
        self.deadline = Some(self.deadline.map_or(at, |current| current.min(at)));
    }

    /// When the loop must wake for the pump; `None` when nothing is due.
    pub fn deadline(&self) -> Option<Instant> {
        self.deadline
    }

    /// Runs `work` if a run is due at `now` and none is running (CEF may ask
    /// for work from inside work); arms the fallback afterwards when `work`
    /// scheduled nothing. `true` when `work` ran.
    pub fn run_if_due(&mut self, now: Instant, work: impl FnOnce()) -> bool {
        if self.running || !self.deadline.is_some_and(|at| at <= now) {
            return false;
        }
        self.deadline = None;
        self.running = true;
        work();
        self.running = false;
        if self.deadline.is_none() {
            self.deadline = Some(now + FALLBACK);
        }
        true
    }

    /// Marks a run in progress, for work scheduled from inside `run_if_due`'s
    /// closure through another path.
    pub fn is_running(&self) -> bool {
        self.running
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_is_capped_at_the_fallback() {
        let now = Instant::now();
        let mut pump = Pump::default();
        pump.schedule(now, 5_000);
        assert_eq!(pump.deadline(), Some(now + FALLBACK));
        pump.schedule(now, 0);
        assert_eq!(pump.deadline(), Some(now));
    }

    #[test]
    fn pump_survives_idle_then_load() {
        // Idle: CEF schedules nothing, yet the fallback keeps the pump alive,
        // so a navigation five seconds later still gets its work run.
        let start = Instant::now();
        let mut pump = Pump::default();
        pump.schedule(start, 0);
        let mut runs = 0;
        let mut now = start;
        while now < start + Duration::from_secs(5) {
            if pump.run_if_due(now, || {}) {
                runs += 1;
            }
            now = pump.deadline().unwrap_or(now + FALLBACK);
        }
        assert!(runs >= 150, "the fallback ran {runs} times in 5 s");
        assert!(pump.deadline().is_some(), "still armed after the idle");
    }

    #[test]
    fn work_inside_work_does_not_reenter() {
        let now = Instant::now();
        let mut pump = Pump::default();
        pump.schedule(now, 0);
        let mut inner = false;
        let ran = pump.run_if_due(now, || inner = true);
        assert!(ran && inner);
        assert!(!pump.is_running());
    }
}
