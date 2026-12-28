//! Extract and compress through `siderita-archive` on a worker: a batch that
//! parks on an encrypted archive and resumes with the password, and the
//! sniff the menu's «Extraer» follows.

use std::{
    path::{Path, PathBuf},
    time::Instant,
};

use celestina_core::CancellationToken;
use siderita_archive::{ArchiveError, ExtractOptions, Format, Skipped};
use siderita_ops::Progress;

use super::{jobs::JobId, Done, Failure, OpEvent, UndoChange, Work, PROGRESS_EVERY};
use crate::{copy, display, localzone::LocalZone};

/// An extraction batch that is not finished: what is left, where, and what
/// is already reported. A worker that meets an encrypted archive ends and
/// hands this to the window; answering starts a new worker from it.
#[derive(Debug)]
pub struct Batch {
    pub job: JobId,
    /// Still to extract; the first is the one a question is about.
    pub archives: Vec<PathBuf>,
    pub into: PathBuf,
    failures: Vec<Failure>,
    skipped: Vec<Skipped>,
    done: usize,
    total: usize,
}

impl Batch {
    pub fn new(job: JobId, archives: Vec<PathBuf>, into: PathBuf) -> Batch {
        let total = archives.len();
        Batch {
            job,
            archives,
            into,
            failures: Vec::new(),
            skipped: Vec::new(),
            done: 0,
            total,
        }
    }

    /// Gives up on the archive that asked: reported, and the rest goes on.
    pub fn skip_first(&mut self) {
        if self.archives.is_empty() {
            return;
        }
        let archive = self.archives.remove(0);
        self.failures.push(Failure {
            line: copy::password_skipped(&display::display_name(&archive)),
            log: format!("{}: skipped, password needed", archive.display()),
        });
        self.done += 1;
    }
}

/// A password's bytes, wiped when the worker lets go of them.
struct Carried(Vec<u8>);

impl Carried {
    fn text(&self) -> Option<&str> {
        std::str::from_utf8(&self.0).ok()
    }
}

impl Drop for Carried {
    fn drop(&mut self) {
        self.0.fill(0);
        std::hint::black_box(&self.0);
    }
}

/// Whether the entry at `path` is an archive this machine can extract,
/// decided by its bytes and never its name; a RAR or 7z only when its tool
/// is installed.
pub fn is_archive(path: &Path) -> bool {
    siderita_archive::sniff(path).is_some_and(siderita_archive::can_read)
}

/// The throttled byte read-out of one archive entry.
fn throttled<'a>(
    emit: &'a dyn Fn(OpEvent),
    job: JobId,
    index: usize,
    detail: impl Fn(u64) -> String + 'a,
    mut watch_unlock: bool,
) -> impl FnMut(Progress) + 'a {
    let mut last = Instant::now();
    move |progress: Progress| {
        // The first byte moved means the archive opened: the password
        // dialog, if it is still up, goes.
        if std::mem::take(&mut watch_unlock) {
            emit(OpEvent::Unlocked { job });
        }
        if last.elapsed() < PROGRESS_EVERY {
            return;
        }
        last = Instant::now();
        emit(OpEvent::Reached {
            job,
            done: index,
            bytes: 0,
            name: None,
            detail: detail(progress.bytes),
        });
    }
}

/// One extraction of one archive, weighed first so the ring can fill.
fn attempt(
    emit: &dyn Fn(OpEvent),
    batch: &Batch,
    archive: &Path,
    password: Option<&str>,
    token: &CancellationToken,
) -> Result<siderita_archive::Extracted, ArchiveError> {
    let zone = LocalZone;
    let mut options = ExtractOptions::new(&zone, copy::EXTRACT_MARKER);
    if let Some(secret) = password {
        options = options.with_password(secret);
    }
    let expected = siderita_archive::measure(archive, &options, token).unwrap_or(0);
    let mut progress = throttled(
        emit,
        batch.job,
        batch.done,
        move |moved| {
            let total = crate::format::size(expected);
            copy::extracted(
                &crate::format::size(moved),
                (expected > 0).then_some(total.as_str()),
            )
        },
        password.is_some(),
    );
    siderita_archive::extract(archive, &batch.into, &options, token, &mut progress)
}

fn failure(path: &Path, error: &ArchiveError) -> Failure {
    Failure {
        line: copy::archive_line(&display::display_name(path), &copy::archive_error(error)),
        log: format!("{}: {error}", path.display()),
    }
}

/// Extracts what `batch` still holds. `password` answers the question that
/// stopped it: it opens the first archive, and from there it is only a
/// second attempt for an archive that says it needs one, so an archive that
/// is not encrypted never sees it.
pub fn extract(mut batch: Batch, token: CancellationToken, password: Option<Vec<u8>>) -> Work {
    Box::new(move |emit| {
        let carried = password.map(Carried);
        let mut answered = carried.is_some();
        let archives = std::mem::take(&mut batch.archives);
        for (index, archive) in archives.iter().enumerate() {
            if token.is_cancelled() {
                break;
            }
            emit(OpEvent::Reached {
                job: batch.job,
                done: batch.done,
                bytes: 0,
                name: Some(display::display_name(archive)),
                detail: String::new(),
            });
            let first = if answered {
                carried.as_ref().and_then(Carried::text)
            } else {
                None
            };
            answered = false;
            // Only a password the person typed for this archive makes the
            // next question a retry; one carried over from an earlier archive
            // that fails here is just the first question for this one.
            let typed_for_this = first.is_some();
            let mut outcome = attempt(emit, &batch, archive, first, &token);
            if !typed_for_this && outcome.as_ref().is_err_and(ArchiveError::needs_password) {
                if let Some(secret) = carried.as_ref().and_then(Carried::text) {
                    outcome = attempt(emit, &batch, archive, Some(secret), &token);
                }
            }
            match outcome {
                Ok(extracted) => batch.skipped.extend(extracted.skipped),
                Err(error) if error.is_cancelled() => break,
                Err(error) if error.needs_password() => {
                    batch.archives = archives[index..].to_vec();
                    emit(OpEvent::Password {
                        batch: Box::new(batch),
                        retry: typed_for_this,
                    });
                    return;
                }
                Err(error) => batch.failures.push(failure(archive, &error)),
            }
            batch.done += 1;
        }
        let mut failures = std::mem::take(&mut batch.failures);
        if !batch.skipped.is_empty() {
            let lines: Vec<String> = batch
                .skipped
                .iter()
                .map(|s| copy::left_out(&s.name, s.reason))
                .collect();
            failures.push(Failure {
                line: copy::members_left_out(&lines),
                log: format!("{} members left out", lines.len()),
            });
        }
        let mut done = Done::new(batch.total.max(failures.len()));
        done.cancelled = token.is_cancel_requested();
        if failures.is_empty() {
            done.undo = UndoChange::Clear;
        }
        done.failures = failures;
        emit(OpEvent::Finished {
            job: Some(batch.job),
            done,
        });
    })
}

/// Compresses `sources` into `destination` in the container `format`.
pub fn compress(
    job: JobId,
    token: CancellationToken,
    sources: Vec<PathBuf>,
    destination: PathBuf,
    format: Format,
) -> Work {
    Box::new(move |emit| {
        emit(OpEvent::Reached {
            job,
            done: 0,
            bytes: 0,
            name: Some(display::display_name(&destination)),
            detail: String::new(),
        });
        let mut progress = throttled(
            emit,
            job,
            0,
            |moved| copy::compressed(&crate::format::size(moved)),
            false,
        );
        let made = siderita_archive::create(
            &sources,
            &destination,
            format,
            &LocalZone,
            &token,
            &mut progress,
        );
        let mut done = Done::new(sources.len());
        match made {
            Ok(()) => done.undo = UndoChange::Clear,
            Err(error) if error.is_cancelled() => {}
            Err(error) => done.failures.push(failure(&destination, &error)),
        }
        done.cancelled = token.is_cancel_requested();
        emit(OpEvent::Finished {
            job: Some(job),
            done,
        });
    })
}
