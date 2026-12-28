//! Siderita's file operations: every write goes through `siderita-ops` on a
//! worker (or, in tests, on an inline queue run one round per pump), reports
//! progress and its outcome as [`OpEvent`]s, and is kept in the job register
//! ([`jobs`]) while it runs. The app wires them in `app/writes.rs`.
//!
//! Archives (extract, compress, the password question) are in [`archive`].

pub mod archive;
pub mod clipboard;
pub mod disk;
pub mod drag;
pub mod jobs;
pub mod live;
pub mod paste;
pub mod undo;

use std::{
    borrow::Borrow,
    cell::Cell,
    collections::VecDeque,
    ffi::OsString,
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread::JoinHandle,
    time::{Duration, Instant},
};

use celestina_app::worker::Posts;
use celestina_core::CancellationToken;
use siderita_ops::{OpError, Progress};

use crate::{copy, display, message::Message};

use self::{
    jobs::{JobId, Jobs},
    paste::{PastePlan, PendingPaste},
    undo::UndoAction,
};

/// The byte read-out of a job changes at most this often.
pub(crate) const PROGRESS_EVERY: Duration = Duration::from_millis(60);

/// What a worker tells the window.
#[derive(Debug)]
pub enum OpEvent {
    /// Job `job` reached entry `done` (0-based) named `name`; `detail` is
    /// the byte read-out, empty when there is none.
    Reached {
        job: JobId,
        done: usize,
        /// Bytes written so far by the whole job (meaningful with `Sized`).
        bytes: u64,
        name: Option<String>,
        detail: String,
    },
    /// Job `job` will write `bytes` bytes in all: its percent counts bytes.
    Sized { job: JobId, bytes: u64 },
    /// A paste was sorted out before any write: free names, collisions.
    Planned {
        plan: PastePlan,
        dest: PathBuf,
        cut: bool,
    },
    /// A write ended; `job` is `None` for a quick one that had no job.
    Finished { job: Option<JobId>, done: Done },
    /// An archive of a batch is encrypted and the batch is parked on it;
    /// `retry` says a password was tried and refused.
    Password {
        batch: Box<archive::Batch>,
        retry: bool,
    },
    /// A button of job `job`'s live notice was pressed; `key` is one of
    /// [`celestina_core::live_hint`]'s.
    Action { job: JobId, key: String },
    /// The archive a password was tried on opened.
    Unlocked { job: JobId },
    /// The marks were saved and read again (live only).
    Marks(Box<siderita_model::sidedata::SideData>),
    /// A volume's mount, unmount, rename or format ended.
    Disk(Box<disk::DiskDone>),
    /// The Trash was read for listing `generation`.
    Trash(u64, Result<Vec<siderita_model::entry::Entry>, String>),
    /// The quick look's text sample of the entry shown under `generation`.
    Sample {
        generation: u64,
        sample: Option<String>,
    },
    /// A usage scan's running count, for the scan asked under `generation`.
    UsageProgress {
        generation: u64,
        entries: u64,
        bytes: u64,
    },
    /// A usage scan ended.
    Usage {
        generation: u64,
        result:
            Result<Box<hematita_core::usage::tree::Tree>, hematita_core::usage::walk::ScanError>,
    },
    /// Recientes was read for listing `generation`.
    Recent(u64, Vec<siderita_model::entry::Entry>),
    /// A search ended, finished or stopped, for listing `generation`.
    Searched(u64, Box<crate::search::SearchOutcome>),
}

/// One entry that could not be written: the Spanish line a person reads and
/// the English one the log keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    pub line: String,
    pub log: String,
}

impl Failure {
    pub fn op(path: &Path, error: &OpError) -> Failure {
        Failure {
            line: copy::op_error(error),
            log: format!("{}: {error}", path.display()),
        }
    }

    /// A copy across disks that left `count` entries where they were.
    pub fn left_behind(path: &Path, count: usize) -> Failure {
        Failure {
            line: display::left_behind_line(path, count),
            log: format!("{}: {count} entries left behind", path.display()),
        }
    }
}

/// What a finished write does to the undo slot.
#[derive(Debug, Default)]
pub enum UndoChange {
    #[default]
    Keep,
    Clear,
    Set(UndoAction),
}

/// How a cut paste settles the clipboard: what it consumed and what stayed.
#[derive(Debug)]
pub struct CutSettle {
    pub sources: Vec<PathBuf>,
    pub unmoved: Vec<PathBuf>,
}

/// The outcome of one write.
#[derive(Debug, Default)]
pub struct Done {
    pub total: usize,
    pub failures: Vec<Failure>,
    pub cancelled: bool,
    pub undo: UndoChange,
    pub cut: Option<CutSettle>,
    pub skipped: usize,
}

impl Done {
    pub fn new(total: usize) -> Done {
        Done {
            total,
            ..Done::default()
        }
    }
}

/// A write to run, given the way to report.
pub type Work = Box<dyn FnOnce(&dyn Fn(OpEvent)) + Send>;

/// The write workers still held and the tokens of their jobs, shared with
/// `main`: after the loop returns, [`Shutdown::wait`] cancels every job and
/// waits for each worker's rollback, so quitting mid-copy leaves no
/// truncated file under its final name (Qt `jobs::shutdown`).
#[derive(Clone, Debug, Default)]
pub struct Shutdown(Arc<Mutex<Held>>);

#[derive(Debug, Default)]
struct Held {
    workers: Vec<JoinHandle<()>>,
    tokens: Vec<CancellationToken>,
}

impl Shutdown {
    fn hold(&self, worker: JoinHandle<()>, token: Option<CancellationToken>) {
        let Ok(mut held) = self.0.lock() else {
            return;
        };
        // Finished workers go; their tokens with them once none runs.
        held.workers.retain(|w| !w.is_finished());
        if held.workers.is_empty() {
            held.tokens.clear();
        }
        held.workers.push(worker);
        held.tokens.extend(token);
    }

    /// Cancels every job and waits up to `patience` for the workers; one
    /// blocked past it (a mount that stopped answering) is left, and logged.
    pub fn wait(&self, patience: Duration) {
        let workers = {
            let Ok(mut held) = self.0.lock() else {
                return;
            };
            for token in &held.tokens {
                token.cancel();
            }
            held.tokens.clear();
            std::mem::take(&mut held.workers)
        };
        let deadline = Instant::now() + patience;
        let mut abandoned = 0usize;
        for worker in workers {
            while !worker.is_finished() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(20));
            }
            if worker.is_finished() {
                let _ = worker.join();
            } else {
                abandoned += 1;
            }
        }
        if abandoned > 0 {
            eprintln!("siderita: {abandoned} write worker(s) did not stop before quitting");
        }
    }
}

/// Where writes run.
pub enum Runner {
    /// One thread per write, reporting through the window's loop.
    Workers(Posts<Message>, Shutdown),
    /// Tests: queued until the app pumps a round.
    Inline(VecDeque<Work>),
}

impl std::fmt::Debug for Runner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Runner::Workers(..) => f.write_str("Runner::Workers"),
            Runner::Inline(queue) => write!(f, "Runner::Inline({})", queue.len()),
        }
    }
}

impl Runner {
    /// Starts `work`, whose job (if any) `token` cancels at quit; an error
    /// when no thread can take it.
    pub fn run(&mut self, work: Work, token: Option<CancellationToken>) -> io::Result<()> {
        match self {
            Runner::Inline(queue) => {
                queue.push_back(work);
                Ok(())
            }
            Runner::Workers(posts, shutdown) => {
                let delivery = posts
                    .delivery()
                    .ok_or_else(|| io::Error::other("the loop is not running"))?;
                let worker = std::thread::Builder::new()
                    .name("siderita-write".to_owned())
                    .spawn(move || {
                        // A loop that is gone has nobody to tell.
                        let emit = move |event: OpEvent| {
                            let _ = delivery(Message::Op(Box::new(event)));
                        };
                        work(&emit);
                    })?;
                shutdown.hold(worker, token);
                Ok(())
            }
        }
    }

    /// The writes queued inline, to run now (tests).
    pub fn take_inline(&mut self) -> Vec<Work> {
        match self {
            Runner::Inline(queue) => queue.drain(..).collect(),
            Runner::Workers(..) => Vec::new(),
        }
    }

    /// What `main` waits on after the loop; nothing to wait for inline.
    pub fn shutdown(&self) -> Shutdown {
        match self {
            Runner::Workers(_, shutdown) => shutdown.clone(),
            Runner::Inline(_) => Shutdown::default(),
        }
    }
}

/// The app's write state: where writes run, the jobs, the paste waiting on
/// its conflicts and the one undo record.
#[derive(Debug)]
pub struct Ops {
    pub runner: Runner,
    pub jobs: Jobs,
    pub pending_paste: Option<PendingPaste>,
    pub undo: Option<UndoAction>,
    /// The extraction waiting on a password.
    pub parked: Option<archive::Batch>,
    /// The jobs' live notices, from the first job of a real run on.
    live: Option<live::Publisher>,
}

impl Ops {
    pub fn workers(posts: Posts<Message>) -> Ops {
        Ops::on(Runner::Workers(posts, Shutdown::default()))
    }

    /// Brings the live notices up to the running jobs. Inline runs (tests)
    /// send none.
    pub fn publish(&mut self) {
        if let Runner::Workers(posts, _) = &self.runner {
            if self.live.is_none() && !self.jobs.jobs.is_empty() {
                self.live = posts.delivery().map(live::Publisher::spawn);
            }
        }
        if let Some(live) = &mut self.live {
            live.sync(self.jobs.faces(Instant::now()));
        }
    }

    pub fn inline() -> Ops {
        Ops::on(Runner::Inline(VecDeque::new()))
    }

    fn on(runner: Runner) -> Ops {
        Ops {
            runner,
            jobs: Jobs::default(),
            pending_paste: None,
            undo: None,
            parked: None,
            live: None,
        }
    }
}

/// Announces entry `index` of job `job` and answers the throttled byte
/// read-out for it.
pub fn entry_progress<'a>(
    emit: &'a dyn Fn(OpEvent),
    job: JobId,
    index: usize,
    path: &Path,
) -> impl FnMut(Progress) + 'a {
    entry_progress_in(emit, job, index, path, Cell::new(0))
}

/// [`entry_progress`] for a job whose entries add up: `tally` holds the bytes
/// written by the entries before, and by the end of this one the sum with it.
pub fn entry_progress_in<'a>(
    emit: &'a dyn Fn(OpEvent),
    job: JobId,
    index: usize,
    path: &Path,
    tally: impl Borrow<Cell<u64>> + 'a,
) -> impl FnMut(Progress) + 'a {
    let before = tally.borrow().get();
    emit(OpEvent::Reached {
        job,
        done: index,
        bytes: before,
        name: Some(display::display_name(path)),
        detail: String::new(),
    });
    let mut last = Instant::now();
    move |progress: Progress| {
        tally.borrow().set(before + progress.bytes);
        if last.elapsed() < PROGRESS_EVERY {
            return;
        }
        last = Instant::now();
        emit(OpEvent::Reached {
            job,
            done: index,
            bytes: tally.borrow().get(),
            name: None,
            detail: copy::copied(&crate::format::size(progress.bytes)),
        });
    }
}

/// The `.trashinfo` record of an entry listed in the Trash: a record is
/// itself, a body under `Trash/files/` maps to `Trash/info/<name>.trashinfo`.
pub fn trash_record(path: &Path) -> PathBuf {
    if path.extension().is_some_and(|e| e == "trashinfo") {
        return path.to_path_buf();
    }
    match (path.parent(), path.file_name()) {
        (Some(files), Some(name)) if files.file_name().is_some_and(|n| n == "files") => {
            let mut record = name.to_os_string();
            record.push(".trashinfo");
            files
                .parent()
                .map(|trash| trash.join("info").join(&record))
                .unwrap_or_else(|| path.to_path_buf())
        }
        _ => path.to_path_buf(),
    }
}

/// Sends `paths` to the Trash; the records it made are what undo restores.
pub fn trash(job: JobId, token: CancellationToken, paths: Vec<PathBuf>) -> Work {
    Box::new(move |emit| {
        let mut done = Done::new(paths.len());
        let mut infos = Vec::new();
        for (index, path) in paths.iter().enumerate() {
            if token.is_cancelled() {
                break;
            }
            let mut progress = entry_progress(emit, job, index, path);
            match siderita_ops::trash(path, &token, &mut progress) {
                Ok(trashed) => {
                    if !trashed.left_behind.is_empty() {
                        done.failures
                            .push(Failure::left_behind(path, trashed.left_behind.len()));
                    }
                    infos.push(trashed.info);
                }
                Err(error) => done.failures.push(Failure::op(path, &error)),
            }
        }
        done.cancelled = token.is_cancel_requested();
        if !infos.is_empty() {
            done.undo = UndoChange::Set(UndoAction::Trash { infos });
        }
        emit(OpEvent::Finished {
            job: Some(job),
            done,
        });
    })
}

/// Takes `paths` (listed in the Trash) back to where they were.
pub fn restore(job: JobId, token: CancellationToken, paths: Vec<PathBuf>) -> Work {
    Box::new(move |emit| {
        let mut done = Done::new(paths.len());
        for (index, path) in paths.iter().enumerate() {
            if token.is_cancelled() {
                break;
            }
            let _ = entry_progress(emit, job, index, path);
            match siderita_ops::restore_from_trash(&trash_record(path), &token) {
                Ok(restored) if !restored.left_behind.is_empty() => done.failures.push(
                    Failure::left_behind(&restored.to, restored.left_behind.len()),
                ),
                Ok(_) => done.undo = UndoChange::Clear,
                Err(error) => done.failures.push(Failure::op(path, &error)),
            }
        }
        done.cancelled = token.is_cancel_requested();
        emit(OpEvent::Finished {
            job: Some(job),
            done,
        });
    })
}

/// Deletes `paths` (listed in the Trash) for good; asked before, never undone.
pub fn purge(job: JobId, token: CancellationToken, paths: Vec<PathBuf>) -> Work {
    Box::new(move |emit| {
        let mut done = Done::new(paths.len());
        for (index, path) in paths.iter().enumerate() {
            if token.is_cancelled() {
                break;
            }
            let _ = entry_progress(emit, job, index, path);
            if let Err(error) = siderita_ops::purge_from_trash(&trash_record(path)) {
                done.failures.push(Failure::op(path, &error));
            }
        }
        done.cancelled = token.is_cancel_requested();
        emit(OpEvent::Finished {
            job: Some(job),
            done,
        });
    })
}

/// Creates folder or file `name` in `dir`. Not undoable: a success clears
/// the undo record.
pub fn create(dir: PathBuf, name: OsString, folder: bool) -> Work {
    Box::new(move |emit| {
        let token = CancellationToken::new();
        let made = if folder {
            siderita_ops::create_directory(&dir, &name, &token)
        } else {
            siderita_ops::create_file(&dir, &name, &token)
        };
        let mut done = Done::new(1);
        match made {
            Ok(_) => done.undo = UndoChange::Clear,
            Err(error) => done.failures.push(Failure::op(&dir.join(&name), &error)),
        }
        emit(OpEvent::Finished { job: None, done });
    })
}

/// Renames one entry; undo puts its old name back.
pub fn rename(path: PathBuf, name: OsString) -> Work {
    Box::new(move |emit| {
        let mut done = Done::new(1);
        match siderita_ops::rename(&path, &name, &CancellationToken::new()) {
            Ok(renamed) => {
                done.undo = match path.file_name() {
                    Some(old_name) => UndoChange::Set(UndoAction::Rename {
                        renamed: renamed.to,
                        old_name: old_name.to_os_string(),
                    }),
                    None => UndoChange::Clear,
                }
            }
            Err(error) => done.failures.push(Failure::op(&path, &error)),
        }
        emit(OpEvent::Finished { job: None, done });
    })
}

/// Renames each entry on its own: a clash fails alone. No undo: the one
/// slot can only honestly reverse one rename.
pub fn batch_rename(pairs: Vec<(PathBuf, OsString)>) -> Work {
    Box::new(move |emit| {
        let token = CancellationToken::new();
        let mut done = Done::new(pairs.len());
        done.undo = UndoChange::Clear;
        for (path, name) in &pairs {
            if let Err(error) = siderita_ops::rename(path, name, &token) {
                done.failures.push(Failure::op(path, &error));
            }
        }
        emit(OpEvent::Finished { job: None, done });
    })
}
