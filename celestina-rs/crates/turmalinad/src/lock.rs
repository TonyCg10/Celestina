//! A lock that survives a poisoned mutex: every guarded value here is
//! rewritten wholesale by its next update, so a panicked holder must not
//! wedge the daemon.

use std::sync::{Mutex, MutexGuard, PoisonError};

pub(crate) trait LockOk<T> {
    fn lock_ok(&self) -> MutexGuard<'_, T>;
}

impl<T> LockOk<T> for Mutex<T> {
    fn lock_ok(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
