//! Process-local admission control. Reservations count estimated bytes; the
//! sandbox runtime must independently enforce physical resource limits.
use std::collections::VecDeque;
use std::num::NonZeroU64;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Debug)]
pub struct Oversized<T>(pub T);

/// FIFO admission avoids starving expensive jobs behind smaller requests.
/// A single dispatcher owns the queue; running workers own their permits.
pub struct Scheduler<T> {
    capacity: u64,
    available: Arc<AtomicU64>,
    queue: VecDeque<(T, NonZeroU64)>,
}

/// Keep this value alive until the underlying worker has terminated. Dropping
/// the permit releases exactly its own allocation, including on cancellation.
#[must_use]
pub struct Permit {
    available: Arc<AtomicU64>,
    reserved: u64,
}

impl Drop for Permit {
    fn drop(&mut self) {
        self.available.fetch_add(self.reserved, Ordering::Release);
    }
}

impl<T> Scheduler<T> {
    pub fn new(capacity: NonZeroU64) -> Self {
        Self::with_pending_capacity(capacity, 0)
    }

    /// Reserve the already validated batch size once. This is an allocation
    /// hint only. It never changes the byte budget or FIFO admission policy.
    pub(crate) fn with_pending_capacity(capacity: NonZeroU64, pending: usize) -> Self {
        Self {
            capacity: capacity.get(),
            available: Arc::new(AtomicU64::new(capacity.get())),
            queue: VecDeque::with_capacity(pending),
        }
    }

    pub fn available(&self) -> u64 {
        self.available.load(Ordering::Acquire)
    }

    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    /// Reject an impossible job immediately so it cannot block the queue.
    pub fn enqueue(&mut self, job: T, bytes: NonZeroU64) -> Result<(), Oversized<T>> {
        if bytes.get() > self.capacity {
            return Err(Oversized(job));
        }
        self.queue.push_back((job, bytes));
        Ok(())
    }

    /// No other thread can admit jobs concurrently. Concurrent drops can
    /// only increase the remaining budget between the check and subtraction.
    pub fn dispatch(&mut self) -> Option<(T, Permit)> {
        self.dispatch_inner(|| {})
    }

    // The private hook exposes one interleaving to the verification harness.
    // It is an empty statically dispatched closure in the production path.
    #[inline]
    fn dispatch_inner(&mut self, after_check: impl FnOnce()) -> Option<(T, Permit)> {
        if self.queue.front()?.1.get() > self.available() {
            return None;
        }
        after_check();
        let (job, bytes) = self.queue.pop_front()?;
        self.available.fetch_sub(bytes.get(), Ordering::AcqRel);
        Some((
            job,
            Permit {
                available: Arc::clone(&self.available),
                reserved: bytes.get(),
            },
        ))
    }

    pub fn cancel_pending(&mut self, mut cancel: impl FnMut(&T) -> bool) {
        self.queue.retain(|(job, _)| !cancel(job));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(n: u64) -> NonZeroU64 {
        NonZeroU64::new(n).unwrap()
    }

    #[test]
    fn oversized_work_never_blocks_and_pending_cancellation_has_no_cost() {
        let mut s = Scheduler::new(size(10));
        assert!(s.enqueue("large", size(11)).is_err());
        s.enqueue("cancelled", size(10)).unwrap();
        s.enqueue("ready", size(1)).unwrap();
        s.cancel_pending(|name| *name == "cancelled");
        assert_eq!(s.pending(), 1);
        assert_eq!(s.available(), 10);
        let (name, permit) = s.dispatch().unwrap();
        assert_eq!(name, "ready");
        assert_eq!(s.available(), 9);
        std::thread::spawn(move || drop(permit)).join().unwrap();
        assert_eq!(s.available(), 10);
    }

    #[test]
    fn fifo_waits_for_the_oldest_job() {
        let mut s = Scheduler::new(size(5));
        for n in [4, 5, 1] {
            s.enqueue(n, size(n)).unwrap();
        }
        let (_, first) = s.dispatch().unwrap();
        assert!(s.dispatch().is_none());
        drop(first);
        let (job, second) = s.dispatch().unwrap();
        assert_eq!(job, 5);
        assert_eq!(s.available(), 0);
        drop(second);
        assert_eq!(s.dispatch().unwrap().0, 1);
    }

    #[test]
    fn full_width_reservations_survive_partial_cancellation_and_retry() {
        let mut scheduler = Scheduler::with_pending_capacity(size(u64::MAX), 2);
        for (job, amount) in [
            ("first", 1 << 63),
            ("second", (1 << 63) - 1),
            ("blocked", u64::MAX),
            ("cancel", 1),
            ("last", 1),
        ] {
            scheduler.enqueue(job, size(amount)).unwrap();
        }
        let (first, large) = scheduler.dispatch().unwrap();
        let (second, small) = scheduler.dispatch().unwrap();
        assert_eq!((first, second), ("first", "second"));
        assert_eq!(scheduler.available(), 0);
        scheduler.cancel_pending(|job| *job == "cancel");
        assert_eq!(scheduler.pending(), 2);
        drop(large);
        assert_eq!(scheduler.available(), 1 << 63);
        assert!(scheduler.dispatch().is_none());
        drop(small);
        assert_eq!(scheduler.available(), u64::MAX);
        let (head, full) = scheduler.dispatch().unwrap();
        assert_eq!(head, "blocked");
        assert_eq!(scheduler.available(), 0);
        assert!(scheduler.dispatch().is_none());
        drop(full);
        let (last, tail) = scheduler.dispatch().unwrap();
        assert_eq!(last, "last");
        assert_eq!(scheduler.available(), u64::MAX - 1);
        drop(tail);
        assert_eq!(scheduler.available(), u64::MAX);
        assert_eq!(scheduler.pending(), 0);
    }

    #[test]
    fn cancellation_visits_each_pending_id_once_and_preserves_fifo_after_wrap() {
        for offset in 0..8 {
            for mask in 0_u8..=u8::MAX {
                let mut scheduler = Scheduler::with_pending_capacity(size(16), 8);
                for id in 0..8 {
                    scheduler.enqueue(id, size(1)).unwrap();
                }
                let mut held = Vec::new();
                for id in 0..offset {
                    let (actual, permit) = scheduler.dispatch().unwrap();
                    assert_eq!(actual, id);
                    held.push(permit);
                    scheduler.enqueue(id + 8, size(1)).unwrap();
                }
                let mut visited = Vec::new();
                let cancelled = |id: u64| mask & (1 << (id - offset)) != 0;
                scheduler.cancel_pending(|&id| {
                    visited.push(id);
                    cancelled(id)
                });
                assert_eq!(visited, (offset..offset + 8).collect::<Vec<_>>());
                assert_eq!(scheduler.available(), 16 - offset);
                let survivors = visited.into_iter().filter(|&id| !cancelled(id));
                for expected in survivors {
                    let (actual, permit) = scheduler.dispatch().unwrap();
                    assert_eq!(actual, expected);
                    held.push(permit);
                }
                assert_eq!(scheduler.pending(), 0);
                let free = 8 - offset + u64::from(mask.count_ones());
                assert_eq!(scheduler.available(), free);
                drop(held);
                assert_eq!(scheduler.available(), 16);
            }
        }
    }

    #[test]
    fn small_state_space_conserves_budget_after_each_event() {
        // Enumerate every sequence of six events for capacities 1..=4.
        // Events: enqueue 1/2, dispatch, release oldest/newest, cancel queued.
        for capacity in 1..=4 {
            for mut events in 0..6_u32.pow(6) {
                let mut s = Scheduler::new(size(capacity));
                let mut active = VecDeque::new();
                for _ in 0..6 {
                    match events % 6 {
                        n @ 0..=1 => {
                            let bytes = u64::from(n) + 1;
                            assert_eq!(s.enqueue(bytes, size(bytes)).is_ok(), bytes <= capacity);
                        }
                        2 => {
                            if let Some(job) = s.dispatch() {
                                active.push_back(job);
                            }
                        }
                        3 => drop(active.pop_front()),
                        4 => drop(active.pop_back()),
                        _ => s.cancel_pending(|_| true),
                    }
                    events /= 6;
                    let reserved: u64 = active.iter().map(|(bytes, _)| *bytes).sum();
                    assert_eq!(reserved + s.available(), capacity);
                }
                drop(active);
                assert_eq!(s.available(), capacity);
            }
        }
    }
}
