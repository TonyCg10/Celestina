//! The jobs as live notices on the shell's Island (copy progress, pause,
//! cancel): what each says, and which to show and which to close.

use std::time::{Duration, Instant};

use celestina_app::worker::Delivery;
use celestina_core::{
    activation::SIDERITA,
    live_hint::{CANCEL, PAUSE, RESUME},
    live_notice::{Face, LiveNotice},
};

use crate::{copy, message::Message};

use super::{
    jobs::{Job, JobId, JobKind, Jobs},
    OpEvent,
};

/// The least work a time left is guessed from.
const ENOUGH: Duration = Duration::from_secs(5);

impl Jobs {
    /// What each running job's notice says at `now`.
    pub(super) fn faces(&self, now: Instant) -> Vec<(JobId, Face)> {
        self.jobs.iter().map(|j| (j.id, face(j, now))).collect()
    }

    /// A press on job `id`'s notice. It does what the button said, so a
    /// second press that arrives before the notice changed undoes nothing.
    pub fn act(&mut self, id: JobId, key: &str) {
        match key {
            CANCEL => self.cancel(id),
            PAUSE if !self.is_paused(id) => self.toggle_pause(id),
            RESUME if self.is_paused(id) => self.toggle_pause(id),
            _ => {}
        }
    }
}

fn face(job: &Job, now: Instant) -> Face {
    let paused = job.token.is_paused();
    let summary = match job.kind {
        JobKind::Trash => copy::live_trash(job.total),
        // The label already says what is undone.
        JobKind::Undo => job.label.clone(),
        _ => copy::live_summary(&job.label, job.total, job.destination.as_deref()),
    };
    let body = match time_left(job, now) {
        Some(left) if !paused => copy::live_left(&job.name, left),
        _ => job.name.clone(),
    };
    let (key, label) = if paused {
        (RESUME, copy::JOB_RESUME)
    } else {
        (PAUSE, copy::JOB_PAUSE)
    };
    Face {
        summary,
        body,
        percent: job.share().map(|f| (f * 100.0) as u8),
        actions: vec![
            (key.to_owned(), label.to_owned()),
            (CANCEL.to_owned(), copy::JOB_CANCEL.to_owned()),
        ],
    }
}

/// An approximation: what is left at the pace of what is done, by bytes when
/// the job knows its total, else by entries as if all weighed the same.
fn time_left(job: &Job, now: Instant) -> Option<Duration> {
    let running = job.running(now);
    if running < ENOUGH {
        return None;
    }
    let (done, total) = match job.bytes_total {
        Some(total) if total > 0 => (job.bytes_done, total),
        _ => (job.done as u64, job.total as u64),
    };
    if total <= 1 || done == 0 || done >= total {
        return None;
    }
    Some(running.mul_f64((total - done) as f64 / done as f64))
}

/// Where the notices go.
pub(super) trait Sink {
    fn show(&self, tag: JobId, face: Face);
    fn end(&self, tag: JobId);
}

impl Sink for LiveNotice {
    fn show(&self, tag: JobId, face: Face) {
        LiveNotice::show(self, tag, face);
    }

    fn end(&self, tag: JobId) {
        LiveNotice::end(self, tag);
    }
}

/// The notices on screen: a job that is gone has its notice closed, which
/// nothing else does, not even reaching 100 %.
pub(super) struct Publisher<S = LiveNotice> {
    sink: S,
    shown: Vec<JobId>,
}

impl<S> std::fmt::Debug for Publisher<S> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Publisher({:?})", self.shown)
    }
}

impl Publisher {
    /// The bus client, whose button presses come back to the window's loop.
    pub(super) fn spawn(delivery: Delivery<Message>) -> Publisher {
        let pressed = move |job, key: &str| {
            let key = key.to_owned();
            // A loop that is gone has nobody to tell.
            let _ = delivery(Message::Op(Box::new(OpEvent::Action { job, key })));
        };
        Publisher::on(LiveNotice::spawn(
            copy::APP_NAME,
            SIDERITA.0,
            Box::new(pressed),
        ))
    }
}

impl<S: Sink> Publisher<S> {
    fn on(sink: S) -> Publisher<S> {
        Publisher {
            sink,
            shown: Vec::new(),
        }
    }

    pub(super) fn sync(&mut self, faces: Vec<(JobId, Face)>) {
        for &gone in &self.shown {
            if !faces.iter().any(|(id, _)| *id == gone) {
                self.sink.end(gone);
            }
        }
        self.shown = faces.iter().map(|(id, _)| *id).collect();
        for (id, face) in faces {
            self.sink.show(id, face);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    fn started(total: usize) -> (Jobs, JobId) {
        let mut jobs = Jobs::default();
        let (id, _) = jobs.start(JobKind::Copy, copy::JOB_COPY, "a.raw".to_owned(), total);
        (jobs, id)
    }

    fn only(jobs: &Jobs, after: Duration) -> Face {
        jobs.faces(Instant::now() + after).remove(0).1
    }

    fn keys(face: &Face) -> Vec<&str> {
        face.actions.iter().map(|(key, _)| key.as_str()).collect()
    }

    #[test]
    fn a_paused_job_offers_resume() {
        let (mut jobs, id) = started(3);
        assert_eq!(keys(&only(&jobs, Duration::ZERO)), [PAUSE, CANCEL]);
        jobs.act(id, PAUSE);
        jobs.act(id, PAUSE);
        assert_eq!(keys(&only(&jobs, Duration::ZERO)), [RESUME, CANCEL]);
        jobs.act(id, RESUME);
        assert!(!jobs.is_paused(id));
    }

    #[test]
    fn several_entries_have_a_time_left_after_enough_work() {
        let (mut jobs, id) = started(4);
        jobs.reached(id, 1, 0, None, String::new());
        jobs.into_folder(id, std::path::Path::new("/media/USB"));
        assert_eq!(only(&jobs, Duration::ZERO).body, "a.raw");
        let face = only(&jobs, Duration::from_secs(40));
        assert_eq!(
            face.body,
            copy::live_left("a.raw", Duration::from_secs(120))
        );
        assert_eq!(
            face.summary,
            copy::live_summary(copy::JOB_COPY, 4, Some("USB"))
        );
        assert_eq!(face.percent, Some(25));
    }

    #[test]
    fn one_entry_has_no_time_left() {
        let (jobs, _) = started(1);
        let face = only(&jobs, Duration::from_secs(60));
        assert_eq!((face.body.as_str(), face.percent), ("a.raw", None));
    }

    #[test]
    fn one_file_has_a_percent_by_bytes() {
        let (mut jobs, id) = started(1);
        jobs.sized(id, 400);
        jobs.reached(id, 0, 100, None, String::new());
        assert_eq!(only(&jobs, Duration::ZERO).percent, Some(25));
    }

    #[test]
    fn bytes_add_up_across_entries() {
        let (mut jobs, id) = started(2);
        jobs.sized(id, 1000);
        jobs.reached(id, 1, 750, None, String::new());
        jobs.into_folder(id, std::path::Path::new("/media/USB"));
        let face = only(&jobs, Duration::from_secs(30));
        assert_eq!(face.percent, Some(75));
        assert_eq!(face.body, copy::live_left("a.raw", Duration::from_secs(10)));
    }

    #[test]
    fn no_total_falls_back_to_entries() {
        let (mut jobs, id) = started(4);
        jobs.reached(id, 1, 900, None, String::new());
        assert_eq!(only(&jobs, Duration::ZERO).percent, Some(25));
        let (mut lone, id) = started(1);
        lone.reached(id, 0, 900, None, String::new());
        assert_eq!(only(&lone, Duration::ZERO).percent, None);
    }

    #[derive(Default)]
    struct Heard(RefCell<Vec<(&'static str, JobId)>>);

    impl Sink for Heard {
        fn show(&self, tag: JobId, _: Face) {
            self.0.borrow_mut().push(("show", tag));
        }

        fn end(&self, tag: JobId) {
            self.0.borrow_mut().push(("end", tag));
        }
    }

    #[test]
    fn an_ended_job_closes_its_notice() {
        let (mut jobs, id) = started(2);
        let mut publisher = Publisher::on(Heard::default());
        publisher.sync(jobs.faces(Instant::now()));
        jobs.end(id);
        publisher.sync(jobs.faces(Instant::now()));
        publisher.sync(jobs.faces(Instant::now()));
        assert_eq!(*publisher.sink.0.borrow(), [("show", id), ("end", id)]);
    }
}
