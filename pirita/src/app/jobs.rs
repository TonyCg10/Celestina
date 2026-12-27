//! The folders a worker is copying, moving or deleting. While one is held the
//! window does not start, edit or act on what is in it.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

/// The held folders, shared with the claims the workers carry.
#[derive(Clone, Debug, Default)]
pub struct Jobs(Arc<Mutex<BTreeSet<PathBuf>>>);

/// Folders held until this is dropped.
#[derive(Debug)]
pub struct Claim {
    jobs: Jobs,
    folders: Vec<PathBuf>,
}

impl Jobs {
    fn held(&self) -> MutexGuard<'_, BTreeSet<PathBuf>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn holds(&self, folder: &Path) -> bool {
        self.held().contains(folder)
    }

    /// Holds every folder of `folders`, or none when one is already held.
    pub fn claim(&self, folders: &[PathBuf]) -> Option<Claim> {
        let mut held = self.held();
        if folders.iter().any(|folder| held.contains(folder)) {
            return None;
        }
        held.extend(folders.iter().cloned());
        Some(Claim {
            jobs: self.clone(),
            folders: folders.to_vec(),
        })
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        let mut held = self.jobs.held();
        for folder in &self.folders {
            held.remove(folder);
        }
    }
}
