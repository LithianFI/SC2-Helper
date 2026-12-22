//! Locks on state that stays usable after a panic elsewhere (settings, status, windows): a poisoned
//! lock is taken anyway rather than taking the app down with it.

use std::sync::{Mutex, MutexGuard};

pub fn lock_recovering<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
