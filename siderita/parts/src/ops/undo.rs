//! What can be reversed, and reversing it on a worker (Qt
//! `controller/actions.rs`, `fileops.rs` `reverse`). One level: a rename, a
//! clean cut paste or a send to the Trash; creating and copying are not
//! recorded, since undoing them would delete data nobody asked to lose.

use std::{ffi::OsString, path::PathBuf};

use celestina_core::CancellationToken;

use super::{entry_progress, jobs::JobId, Done, Failure, OpEvent, Work};
use crate::copy;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UndoAction {
    /// The entry now at `renamed` gets `old_name` back.
    Rename {
        renamed: PathBuf,
        old_name: OsString,
    },
    /// Each entry moves from where it landed back into the folder it left.
    Move { entries: Vec<(PathBuf, PathBuf)> },
    /// Each `.trashinfo` record is restored.
    Trash { infos: Vec<PathBuf> },
}

impl UndoAction {
    /// What the menu's undo row and the job say.
    pub fn label(&self) -> &'static str {
        match self {
            UndoAction::Rename { .. } => copy::UNDO_RENAME,
            UndoAction::Move { .. } => copy::UNDO_MOVE,
            UndoAction::Trash { .. } => copy::UNDO_TRASH,
        }
    }

    pub fn len(&self) -> usize {
        match self {
            UndoAction::Rename { .. } => 1,
            UndoAction::Move { entries } => entries.len(),
            UndoAction::Trash { infos } => infos.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Reverses `action` as job `job`, one entry at a time.
pub fn reverse(job: JobId, token: CancellationToken, action: UndoAction) -> Work {
    Box::new(move |emit| {
        let mut done = Done::new(action.len());
        match &action {
            UndoAction::Rename { renamed, old_name } => {
                let _ = entry_progress(emit, job, 0, renamed);
                if let Err(error) = siderita_ops::rename(renamed, old_name, &token) {
                    done.failures.push(Failure::op(renamed, &error));
                }
            }
            UndoAction::Move { entries } => {
                for (index, (moved_to, parent)) in entries.iter().enumerate() {
                    if token.is_cancelled() {
                        break;
                    }
                    let mut progress = entry_progress(emit, job, index, moved_to);
                    if let Err(error) =
                        siderita_ops::move_entry(moved_to, parent, &token, &mut progress)
                    {
                        done.failures.push(Failure::op(moved_to, &error));
                    }
                }
            }
            UndoAction::Trash { infos } => {
                for (index, info) in infos.iter().enumerate() {
                    if token.is_cancelled() {
                        break;
                    }
                    let _ = entry_progress(emit, job, index, info);
                    match siderita_ops::restore_from_trash(info, &token) {
                        Ok(restored) if !restored.left_behind.is_empty() => done.failures.push(
                            Failure::left_behind(&restored.to, restored.left_behind.len()),
                        ),
                        Ok(_) => {}
                        Err(error) => done.failures.push(Failure::op(info, &error)),
                    }
                }
            }
        }
        done.cancelled = token.is_cancel_requested();
        emit(OpEvent::Finished {
            job: Some(job),
            done,
        });
    })
}
