//! The worker side of an operation: the shared control the window uses to answer and cancel,
//! and the loop that runs a job's steps and reports through messages.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{channel, Receiver, RecvTimeoutError, Sender},
    Arc, Mutex, MutexGuard,
};
use std::time::Duration;

use malaquita_core::run::RunEvent;
use malaquita_proto::{Answer, Event, Outcome};

use crate::{
    jobs::{Job, Step},
    source::Source,
};

/// What the person decided at a review stop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// The review is approved: paru runs again in the same session.
    Resume,
    /// The installation ends cancelled.
    Cancel,
}

/// What a worker tells the window about its job.
#[derive(Debug)]
pub enum RunMsg {
    /// Step `n` (0-based) starts.
    Step(usize),
    /// Step `n` failed and the job went on without it.
    Failed(usize),
    Event(RunEvent),
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Shared between the window and the worker of one job.
///
/// The window keeps the way to answer the helper alive for as long as the helper runs:
/// dropping it closes the helper's stdin, which cancels the operation before its commit.
pub struct Control {
    cancelled: AtomicBool,
    flags: Mutex<Vec<Arc<AtomicBool>>>,
    answers: Mutex<Option<Sender<Answer>>>,
    decide: Sender<Decision>,
    decisions: Mutex<Receiver<Decision>>,
}

impl std::fmt::Debug for Control {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Control")
            .field("cancelled", &self.is_cancelled())
            .finish_non_exhaustive()
    }
}

impl Default for Control {
    fn default() -> Self {
        let (decide, decisions) = channel();
        Control {
            cancelled: AtomicBool::new(false),
            flags: Mutex::new(Vec::new()),
            answers: Mutex::new(None),
            decide,
            decisions: Mutex::new(decisions),
        }
    }
}

impl Control {
    pub fn new() -> Arc<Control> {
        Arc::new(Control::default())
    }

    /// Cancels: kills the running children and closes the helper's stdin.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
        for flag in lock(&self.flags).iter() {
            flag.store(true, Ordering::Relaxed);
        }
        lock(&self.answers).take();
        // A worker waiting on a review stop wakes on its own poll.
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }

    /// A flag a child runner watches; already set when the job was cancelled.
    pub fn flag(&self) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(self.is_cancelled()));
        lock(&self.flags).push(Arc::clone(&flag));
        flag
    }

    /// A fresh way to answer the helper of the step that starts; `None` once cancelled.
    pub fn open_answers(&self) -> Option<Receiver<Answer>> {
        if self.is_cancelled() {
            return None;
        }
        let (tx, rx) = channel();
        *lock(&self.answers) = Some(tx);
        Some(rx)
    }

    /// The helper of the step is gone: nothing to answer any more.
    pub fn close_answers(&self) {
        lock(&self.answers).take();
    }

    /// The person's answer; false when nobody is listening.
    pub fn answer(&self, answer: Answer) -> bool {
        lock(&self.answers)
            .as_ref()
            .is_some_and(|tx| tx.send(answer).is_ok())
    }

    /// The person's decision at a review stop.
    pub fn decide(&self, decision: Decision) -> bool {
        self.decide.send(decision).is_ok()
    }

    /// Blocks the worker until the person decides; a cancel counts as `Cancel`.
    pub fn wait_decision(&self) -> Decision {
        self.wait_decision_ticking(|| {})
    }

    /// [`Control::wait_decision`], calling `tick` about every 200 ms while it waits: the AUR
    /// session probes its helper there so the helper's idle timeout does not end the review.
    pub fn wait_decision_ticking(&self, mut tick: impl FnMut()) -> Decision {
        let receiver = lock(&self.decisions);
        loop {
            if self.is_cancelled() {
                return Decision::Cancel;
            }
            match receiver.recv_timeout(Duration::from_millis(200)) {
                Ok(decision) => return decision,
                Err(RecvTimeoutError::Timeout) => tick(),
                Err(RecvTimeoutError::Disconnected) => return Decision::Cancel,
            }
        }
    }
}

/// Runs the steps of `job` in order through `source`, stopping at the first that does not end
/// `Done`, and finishes with one `Result` event carrying how the job ended.
pub fn run_job(
    source: &dyn Source,
    calisto: &dyn calisto_client::Source,
    job: &Job,
    control: &Control,
    post: &mut dyn FnMut(RunMsg),
) -> Outcome {
    let mut outcome = Outcome::Done;
    // An `AppImage` that fails or needs review does not hold the steps after it.
    let mut skipped: Vec<String> = Vec::new();
    for (at, step) in job.steps.iter().enumerate() {
        if control.is_cancelled() {
            outcome = Outcome::Cancelled;
            break;
        }
        post(RunMsg::Step(at));
        let mut sink = |event| post(RunMsg::Event(event));
        outcome = match step {
            Step::Appimage(action) => {
                crate::appimage::run::run(calisto, action, control, &mut sink, &mut |pause| {
                    std::thread::sleep(pause)
                })
            }
            _ => source.run_step(step, control, &mut sink),
        };
        if let (Step::Appimage(action), Outcome::Failed { message }) = (step, &outcome) {
            skipped.push(match action.appimage_name() {
                Some(name) if job.steps.len() > 1 => format!("{name}: {message}"),
                _ => message.clone(),
            });
            post(RunMsg::Failed(at));
            outcome = Outcome::Done;
        }
        if outcome != Outcome::Done {
            break;
        }
    }
    if outcome == Outcome::Done && !skipped.is_empty() {
        outcome = Outcome::Failed {
            message: skipped.join(" "),
        };
    }
    post(RunMsg::Event(RunEvent::Event(Event::Result {
        outcome: outcome.clone(),
    })));
    outcome
}
