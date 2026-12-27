//! Which Bottles bottle an environment came from: the programs they share, by
//! the ids an import keeps.

use crate::ProgramId;

/// How many of `ids` the candidate's programs have.
pub fn shared(ids: &[ProgramId], candidate: &[ProgramId]) -> usize {
    ids.iter().filter(|id| candidate.contains(id)).count()
}
