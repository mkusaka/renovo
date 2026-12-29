//! Atomic byte reservations shared by overlapping artifact reads.
use std::sync::atomic::{AtomicUsize, Ordering};

pub(super) fn claim(remaining: &AtomicUsize, bytes: usize) -> bool {
    remaining
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |free| {
            free.checked_sub(bytes)
        })
        .is_ok()
}
