//! Deciding and performing one paste (Qt `controller/paste.rs`, moved): which
//! sources survive, which collisions the person still has to answer, which
//! "collision" is an entry meeting itself, and the write of each source with
//! the strategy decided for it.

use std::{
    cell::Cell,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
};

use celestina_core::CancellationToken;
use siderita_ops::{OpError, Progress};

use super::{entry_progress_in, jobs::JobId, CutSettle, Done, Failure, OpEvent, UndoChange, Work};
use crate::{copy, dialogs::Resolution};

/// How a collision is settled.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConflictStrategy {
    /// Leave the existing entry; the source is not pasted.
    Skip,
    /// The pasted entry takes the existing one's place; the old one goes to
    /// the Trash only once the new one is ready.
    Replace,
    /// Paste beside it under a freed `(copia)` name.
    KeepBoth,
}

impl ConflictStrategy {
    /// The dialog's answer; `None` for Cancel, which drops the whole paste.
    pub fn from_resolution(resolution: Resolution) -> Option<ConflictStrategy> {
        match resolution {
            Resolution::Skip => Some(ConflictStrategy::Skip),
            Resolution::Replace => Some(ConflictStrategy::Replace),
            Resolution::KeepBoth => Some(ConflictStrategy::KeepBoth),
            Resolution::Cancel => None,
        }
    }
}

/// A paste held back until every collision is answered. `decisions[i]` is
/// for `sources[i]`; `cursor` is the collision being asked.
#[derive(Debug)]
pub struct PendingPaste {
    pub sources: Vec<PathBuf>,
    pub destination: PathBuf,
    pub cut: bool,
    pub decisions: Vec<Option<ConflictStrategy>>,
    pub colliding: Vec<usize>,
    pub cursor: usize,
}

impl PendingPaste {
    pub fn new(plan: PastePlan, destination: PathBuf, cut: bool) -> PendingPaste {
        PendingPaste {
            sources: plan.sources,
            destination,
            cut,
            decisions: plan.decisions,
            colliding: plan.colliding,
            cursor: 0,
        }
    }

    /// The collision asked now and how many are left, it included.
    pub fn asking(&self) -> Option<(String, usize)> {
        let index = *self.colliding.get(self.cursor)?;
        let name = crate::display::display_name(self.sources.get(index)?);
        Some((name, self.colliding.len() - self.cursor))
    }

    /// Applies `strategy` to the collision asked, or to every one left.
    /// Answers whether nothing is left to ask.
    pub fn decide(&mut self, strategy: ConflictStrategy, all: bool) -> bool {
        let end = if all {
            self.colliding.len()
        } else {
            (self.cursor + 1).min(self.colliding.len())
        };
        for position in self.cursor..end {
            if let Some(decision) = self.decisions.get_mut(self.colliding[position]) {
                *decision = Some(strategy);
            }
        }
        self.cursor = end;
        self.cursor >= self.colliding.len()
    }

    /// One strategy per source; a source with no collision never uses its.
    pub fn strategies(&self) -> Vec<ConflictStrategy> {
        strategies(&self.decisions)
    }
}

pub fn strategies(decisions: &[Option<ConflictStrategy>]) -> Vec<ConflictStrategy> {
    decisions
        .iter()
        .map(|choice| choice.unwrap_or(ConflictStrategy::Skip))
        .collect()
}

/// What one paste will do, decided before any write.
#[derive(Debug)]
pub struct PastePlan {
    pub sources: Vec<PathBuf>,
    pub decisions: Vec<Option<ConflictStrategy>>,
    pub colliding: Vec<usize>,
    /// Cut entries dropped because they already live in the destination.
    pub same_folder_cuts: Vec<PathBuf>,
}

/// Looks at every source against the name it would take in `destination`:
/// a free name needs no decision; a name held by another entry is a
/// collision; a name held by the source itself is a duplicate for a copy
/// (kept both, never asked: replacing would trash the source) and nothing
/// for a cut. Identity is device and inode, never the spelling.
pub fn plan_paste(sources: Vec<PathBuf>, destination: &Path, cut: bool) -> PastePlan {
    let mut kept = Vec::with_capacity(sources.len());
    let mut decisions = Vec::with_capacity(sources.len());
    let mut colliding = Vec::new();
    let mut same_folder_cuts = Vec::new();
    for source in sources {
        let Some(target) = source.file_name().map(|name| destination.join(name)) else {
            kept.push(source);
            decisions.push(None);
            continue;
        };
        if std::fs::symlink_metadata(&target).is_err() {
            kept.push(source);
            decisions.push(None);
            continue;
        }
        if is_same_entry(&source, &target) {
            if cut {
                same_folder_cuts.push(source);
            } else {
                kept.push(source);
                decisions.push(Some(ConflictStrategy::KeepBoth));
            }
            continue;
        }
        colliding.push(kept.len());
        kept.push(source);
        decisions.push(None);
    }
    PastePlan {
        sources: kept,
        decisions,
        colliding,
        same_folder_cuts,
    }
}

/// Whether two paths are one entry, by the links' own device and inode.
fn is_same_entry(left: &Path, right: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let (Ok(left), Ok(right)) = (
        std::fs::symlink_metadata(left),
        std::fs::symlink_metadata(right),
    ) else {
        return false;
    };
    left.dev() == right.dev() && left.ino() == right.ino()
}

/// Plans a paste off the loop: an `lstat` of every name may sit on a mount
/// that stopped answering.
pub fn plan(sources: Vec<PathBuf>, dest: PathBuf, cut: bool) -> Work {
    Box::new(move |emit| {
        let plan = plan_paste(sources, &dest, cut);
        emit(OpEvent::Planned { plan, dest, cut });
    })
}

/// What a pasted batch did, on the worker.
#[derive(Debug, Default)]
struct Outcome {
    failures: Vec<Failure>,
    /// Cut sources that stayed, kept on the clipboard for a retry.
    unmoved: Vec<PathBuf>,
    /// Plain moves, for undo.
    undo_moves: Vec<(PathBuf, PathBuf)>,
    skipped: usize,
    /// Replace or keep-both touched the batch: too tangled for one undo.
    conflict_touched: bool,
}

impl Outcome {
    fn fail(&mut self, source: &Path, error: &OpError, unmoved: bool) {
        self.failures.push(Failure::op(source, error));
        if unmoved {
            self.unmoved.push(source.to_path_buf());
        }
    }

    /// A move's leftovers: a line, and for a cut the source stays held.
    fn left_behind(&mut self, source: &Path, left: &[PathBuf], cut: bool) -> bool {
        if left.is_empty() {
            return false;
        }
        self.failures.push(Failure::left_behind(source, left.len()));
        if cut {
            self.unmoved.push(source.to_path_buf());
        }
        true
    }
}

/// Pastes `sources` into `dest` as job `job`, each with its strategy.
pub fn run(
    job: JobId,
    token: CancellationToken,
    sources: Vec<PathBuf>,
    dest: PathBuf,
    cut: bool,
    strategies: Vec<ConflictStrategy>,
) -> Work {
    Box::new(move |emit| {
        let mut outcome = Outcome::default();
        if let Some(bytes) = bytes_to_write(&sources, &dest, cut, &strategies, &token) {
            emit(OpEvent::Sized { job, bytes });
        }
        let written = Cell::new(0);
        for (index, source) in sources.iter().enumerate() {
            if token.is_cancelled() {
                break;
            }
            let mut progress = entry_progress_in(emit, job, index, source, &written);
            let strategy = strategies
                .get(index)
                .copied()
                .unwrap_or(ConflictStrategy::Skip);
            paste_one(
                source,
                &dest,
                cut,
                strategy,
                &token,
                &mut progress,
                &mut outcome,
            );
        }
        let mut done = Done::new(sources.len());
        done.cancelled = token.is_cancel_requested();
        done.skipped = outcome.skipped;
        done.undo = if cut {
            if !outcome.conflict_touched && !outcome.undo_moves.is_empty() {
                UndoChange::Set(super::undo::UndoAction::Move {
                    entries: outcome.undo_moves,
                })
            } else {
                UndoChange::Clear
            }
        } else if outcome.failures.len() < sources.len() {
            UndoChange::Clear
        } else {
            UndoChange::Keep
        };
        if cut {
            done.cut = Some(CutSettle {
                sources: sources.clone(),
                unmoved: outcome.unmoved,
            });
        }
        done.failures = outcome.failures;
        emit(OpEvent::Finished {
            job: Some(job),
            done,
        });
    })
}

/// The bytes a paste will write, so its percent counts bytes: the content of
/// every source it copies (a move inside one volume is a rename and writes
/// none; a source it skips is left out). Folders are walked without following
/// links. `None` when any entry cannot be read, or the paste is cancelled while
/// it adds up: the percent then counts entries.
fn bytes_to_write(
    sources: &[PathBuf],
    dest: &Path,
    cut: bool,
    strategies: &[ConflictStrategy],
    token: &CancellationToken,
) -> Option<u64> {
    let volume = std::fs::metadata(dest).ok()?.dev();
    let mut total = 0;
    for (index, source) in sources.iter().enumerate() {
        let meta = std::fs::symlink_metadata(source).ok()?;
        let skipped = strategies.get(index).copied() == Some(ConflictStrategy::Skip)
            && source
                .file_name()
                .is_some_and(|name| std::fs::symlink_metadata(dest.join(name)).is_ok());
        if skipped || (cut && meta.dev() == volume) {
            continue;
        }
        total += tree_bytes(source, &meta, token)?;
    }
    Some(total)
}

fn tree_bytes(path: &Path, meta: &std::fs::Metadata, token: &CancellationToken) -> Option<u64> {
    if token.is_cancelled() {
        return None;
    }
    if meta.is_dir() {
        let mut sum = 0;
        for entry in std::fs::read_dir(path).ok()? {
            let child = entry.ok()?.path();
            sum += tree_bytes(&child, &std::fs::symlink_metadata(&child).ok()?, token)?;
        }
        Some(sum)
    } else if meta.is_file() {
        Some(meta.len())
    } else {
        Some(0)
    }
}

/// Pastes one source into `dir`, applying `strategy` when its name is taken.
fn paste_one(
    source: &Path,
    dir: &Path,
    cut: bool,
    strategy: ConflictStrategy,
    token: &CancellationToken,
    progress: &mut dyn FnMut(Progress),
    outcome: &mut Outcome,
) {
    let Some(name) = source.file_name() else {
        outcome.fail(
            source,
            &OpError::SourceMissing {
                path: source.to_path_buf(),
            },
            cut,
        );
        return;
    };
    let target = dir.join(name);
    if std::fs::symlink_metadata(&target).is_err() {
        place_into(source, dir, cut, token, progress, outcome);
        return;
    }
    outcome.conflict_touched = true;
    match strategy {
        ConflictStrategy::Skip => outcome.skipped += 1,
        ConflictStrategy::Replace => {
            // The new entry is placed under a hidden name first; only then
            // does the old one go to the Trash and the new one take its name.
            let replaced = if cut {
                siderita_ops::replace_with_move(source, &target, token, progress)
            } else {
                siderita_ops::replace_with_copy(source, &target, token, progress)
            };
            match replaced {
                Ok(replaced) => {
                    outcome.left_behind(source, &replaced.left_behind, cut);
                }
                // A failed replacement moves a cut source back; only if it is
                // really there does the clipboard keep it.
                Err(error) => {
                    let still = cut && std::fs::symlink_metadata(source).is_ok();
                    outcome.fail(source, &error, still);
                }
            }
        }
        ConflictStrategy::KeepBoth => {
            let shape = if source.is_dir() {
                siderita_ops::NameShape::Directory
            } else {
                siderita_ops::NameShape::File
            };
            let freed = siderita_ops::next_available(dir, name, copy::KEEP_BOTH_MARKER, shape);
            let result = if cut {
                siderita_ops::move_as(source, &freed, token, progress)
                    .map(|moved| outcome.left_behind(source, &moved.left_behind, cut))
                    .map(drop)
            } else {
                siderita_ops::copy_as(source, &freed, token, progress)
            };
            if let Err(error) = result {
                outcome.fail(source, &error, cut);
            }
        }
    }
}

/// A source whose name is free in `dir`: copied or moved under its name.
fn place_into(
    source: &Path,
    dir: &Path,
    cut: bool,
    token: &CancellationToken,
    progress: &mut dyn FnMut(Progress),
    outcome: &mut Outcome,
) {
    if !cut {
        if let Err(error) = siderita_ops::copy(source, dir, token, progress) {
            outcome.fail(source, &error, false);
        }
        return;
    }
    match siderita_ops::move_entry(source, dir, token, progress) {
        // A move split in two places is not offered for undo.
        Ok(moved) => {
            if !outcome.left_behind(source, &moved.left_behind, cut) {
                if let Some(parent) = moved.from.parent() {
                    outcome.undo_moves.push((moved.to, parent.to_path_buf()));
                }
            }
        }
        Err(error) => outcome.fail(source, &error, true),
    }
}

#[cfg(test)]
mod tests;
