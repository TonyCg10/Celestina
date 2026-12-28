//! The running write operations (P2): a register of jobs, each with its own
//! cancellation token (a pause rides on it), and the rows the info panel, the
//! capsule ring and the callout draw. Several run at once; each is paused or
//! cancelled alone (Qt `controller/jobs.rs`).

use std::{
    path::Path,
    time::{Duration, Instant},
};

use celestina_core::CancellationToken;

use crate::{copy, display};

pub type JobId = u64;

/// What a job does, as a token: the icon comes from this, never from words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobKind {
    Copy,
    Move,
    Trash,
    Restore,
    Purge,
    Undo,
    Extract,
    Compress,
}

impl JobKind {
    pub fn icon(self) -> &'static str {
        match self {
            JobKind::Copy => "copy",
            JobKind::Move => "scissors",
            JobKind::Trash => "user-trash",
            JobKind::Restore => "rotate-ccw",
            JobKind::Purge => "eraser",
            JobKind::Undo => "undo",
            JobKind::Extract => "archive-extract",
            JobKind::Compress => "archive-compress",
        }
    }
}

#[derive(Debug)]
pub(super) struct Job {
    pub(super) id: JobId,
    pub(super) kind: JobKind,
    /// `Copiando…`, or the undo label.
    pub(super) label: String,
    /// The entry it reached.
    pub(super) name: String,
    /// The throttled byte read-out.
    detail: String,
    pub(super) done: usize,
    pub(super) total: usize,
    /// Bytes the job will write in all, when its worker could add them up.
    pub(super) bytes_total: Option<u64>,
    pub(super) bytes_done: u64,
    pub(super) token: CancellationToken,
    /// The folder written into, as a person reads it.
    pub(super) destination: Option<String>,
    started: Instant,
    /// Time spent paused before the pause `held_since` marks.
    held: Duration,
    held_since: Option<Instant>,
}

impl Job {
    /// How long it has worked until `now`, pauses left out.
    pub(super) fn running(&self, now: Instant) -> Duration {
        let pause = self.held_since.map(|at| now.saturating_duration_since(at));
        now.saturating_duration_since(self.started)
            .saturating_sub(self.held + pause.unwrap_or_default())
    }

    /// How far the job is: by bytes when its total is known, else by entries
    /// (a lone entry has no fraction then).
    pub(super) fn share(&self) -> Option<f32> {
        match self.bytes_total {
            Some(total) if total > 0 => Some(self.bytes_done.min(total) as f32 / total as f32),
            _ => (self.total > 1).then(|| self.done.min(self.total) as f32 / self.total as f32),
        }
    }

    fn row(&self) -> JobRow {
        JobRow {
            id: self.id,
            icon: self.kind.icon(),
            verb: self.label.clone(),
            name: self.name.clone(),
            detail: if self.detail.is_empty() && self.total > 1 {
                copy::of_count(self.done, self.total)
            } else {
                self.detail.clone()
            },
            share: self.share(),
            paused: self.token.is_paused(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Jobs {
    pub(super) jobs: Vec<Job>,
    next: JobId,
}

impl Jobs {
    /// Registers a job of `total` entries starting at `name`; its worker
    /// takes the token.
    pub fn start(
        &mut self,
        kind: JobKind,
        label: &str,
        name: String,
        total: usize,
    ) -> (JobId, CancellationToken) {
        self.next += 1;
        let token = CancellationToken::new();
        self.jobs.push(Job {
            id: self.next,
            kind,
            label: label.to_owned(),
            name,
            detail: String::new(),
            done: 0,
            total,
            bytes_total: None,
            bytes_done: 0,
            token: token.clone(),
            destination: None,
            started: Instant::now(),
            held: Duration::ZERO,
            held_since: None,
        });
        (self.next, token)
    }

    /// Names the folder job `id` writes into.
    pub fn into_folder(&mut self, id: JobId, folder: &Path) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
            job.destination = Some(display::display_name(folder));
        }
    }

    /// How far job `id` got; a late report of an ended job is ignored.
    pub fn reached(
        &mut self,
        id: JobId,
        done: usize,
        bytes: u64,
        name: Option<String>,
        detail: String,
    ) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
            job.done = done;
            job.bytes_done = bytes;
            if let Some(name) = name {
                job.name = name;
            }
            job.detail = detail;
        }
    }

    /// Says job `id` writes `bytes` in all, so its percent counts bytes.
    pub fn sized(&mut self, id: JobId, bytes: u64) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
            job.bytes_total = Some(bytes);
        }
    }

    pub fn end(&mut self, id: JobId) {
        self.jobs.retain(|j| j.id != id);
    }

    /// Holds job `id` or lets it carry on: one button, two faces.
    pub fn toggle_pause(&mut self, id: JobId) {
        if let Some(job) = self.jobs.iter_mut().find(|j| j.id == id) {
            if job.token.is_paused() {
                job.token.resume();
                if let Some(at) = job.held_since.take() {
                    job.held += at.elapsed();
                }
            } else {
                job.token.pause();
                job.held_since = Some(Instant::now());
            }
        }
    }

    /// The token of a running job, for a worker that carries on its work.
    pub fn token(&self, id: JobId) -> Option<CancellationToken> {
        self.jobs
            .iter()
            .find(|j| j.id == id)
            .map(|j| j.token.clone())
    }

    pub fn is_paused(&self, id: JobId) -> bool {
        self.jobs.iter().any(|j| j.id == id && j.token.is_paused())
    }

    /// Cancels job `id` alone; its worker rolls back at its next check.
    pub fn cancel(&mut self, id: JobId) {
        if let Some(job) = self.jobs.iter().find(|j| j.id == id) {
            job.token.cancel();
        }
    }

    pub fn rows(&self) -> Vec<JobRow> {
        self.jobs.iter().map(Job::row).collect()
    }
}

/// One running job as the P2 row, the capsule ring and the callout show it.
#[derive(Clone, Debug, PartialEq)]
pub struct JobRow {
    pub id: u64,
    /// The job kind's icon.
    pub icon: &'static str,
    /// `Copiando…`, or the undo label.
    pub verb: String,
    /// The entry it reached.
    pub name: String,
    /// `12.4 MiB copiados`, `3 de 12`, or empty.
    pub detail: String,
    /// How full the ring is; `None` when no fraction is known.
    pub share: Option<f32>,
    pub paused: bool,
}
