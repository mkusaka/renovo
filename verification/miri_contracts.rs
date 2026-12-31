//! Temporarily compiled with exact copies of the production pure modules.
#![forbid(unsafe_code)]
#[path = "budget.rs"]
mod budget;
#[path = "merge_condition.rs"]
mod merge_condition;
#[path = "repository_condition.rs"]
mod repository_condition;

#[cfg(test)]
mod tests {
    use super::{
        budget::Scheduler,
        merge_condition::{Flags, Summary, summarize},
        repository_condition,
    };
    use std::{num::NonZeroU64, thread};

    fn count(value: u64) -> NonZeroU64 {
        NonZeroU64::new(value).unwrap()
    }

    #[test]
    fn miri_concurrent_full_width_refunds_and_dispatch() {
        for (capacity, first, second) in [(10, 4, 6), (u64::MAX, u64::MAX - 3, 3)] {
            let mut scheduler = Scheduler::with_pending_capacity(count(capacity), 3);
            scheduler.enqueue(1, count(first)).unwrap();
            scheduler.enqueue(2, count(second)).unwrap();
            scheduler.enqueue(3, count(capacity)).unwrap();
            let (one, first) = scheduler.dispatch().unwrap();
            let (two, second) = scheduler.dispatch().unwrap();
            assert_eq!((one, two, scheduler.available()), (1, 2, 0));
            assert!(scheduler.dispatch().is_none());
            let observed = thread::scope(|scope| {
                let left = scope.spawn(move || drop(first));
                let right = scope.spawn(move || drop(second));
                let mut admitted = None;
                for _ in 0..4 {
                    if let Some(job) = scheduler.dispatch() {
                        admitted = Some(job);
                        break;
                    }
                    thread::yield_now();
                }
                left.join().unwrap();
                right.join().unwrap();
                admitted.or_else(|| scheduler.dispatch()).unwrap()
            });
            assert_eq!(observed.0, 3);
            assert_eq!(scheduler.available(), 0);
            assert_eq!(scheduler.pending(), 0);
            drop(observed.1);
            assert_eq!(scheduler.available(), capacity);
        }
    }

    #[test]
    fn miri_permits_outlive_the_scheduler_and_independent_refunds() {
        let mut scheduler = Scheduler::new(count(10));
        scheduler.enqueue(1, count(5)).unwrap();
        scheduler.enqueue(2, count(5)).unwrap();
        let (_, left) = scheduler.dispatch().unwrap();
        let (_, right) = scheduler.dispatch().unwrap();
        drop(scheduler);
        thread::scope(|scope| {
            let left = scope.spawn(move || drop(left));
            let right = scope.spawn(move || drop(right));
            left.join().unwrap();
            right.join().unwrap();
        });
    }

    #[test]
    fn miri_scoped_policy_intersection_preserves_restrictions() {
        for bits in 0..64_u8 {
            let flags = |shift: u32| Flags {
                automerge: bits & (1_u8 << shift) != 0_u8,
                platform: bits & (2_u8 << shift) != 0_u8,
                pr: bits & (4_u8 << shift) != 0_u8,
            };
            let left = flags(0);
            let right = flags(3);
            for trusted in [false, true] {
                let result = summarize([left, right], trusted).unwrap();
                assert_eq!(result, summarize([right, left], trusted).unwrap());
                if matches!(result, Summary::Requested { .. }) {
                    assert!(
                        trusted
                            && left.automerge
                            && right.automerge
                            && left.pr
                            && right.pr
                            && left.platform == right.platform
                    );
                }
            }
        }
        for left in [0, 1, 2, usize::MAX] {
            for right in [0, 1, 2, usize::MAX] {
                let both = repository_condition::intersect(left, right);
                for used in [0, 1, 2, usize::MAX] {
                    assert_eq!(
                        repository_condition::remaining(both, used),
                        repository_condition::remaining(left, used)
                            .min(repository_condition::remaining(right, used))
                    );
                }
            }
        }
    }
}
