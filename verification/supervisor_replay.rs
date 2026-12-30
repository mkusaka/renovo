// Compiled alongside the production dispatch budget by retry_replay.sh.
use std::num::NonZeroU64;
use std::sync::Barrier;
use std::sync::atomic::{AtomicU64, Ordering};

const CASES: [(u64, [u64; 3]); 6] = [
    (1, [1, 1, 1]),
    (384, [128, 256, 128]),
    (512, [128, 256, 128]),
    (1 << 32, [u32::MAX as u64, 1, 1 << 32]),
    (u64::MAX - 1, [u64::MAX, 1, u64::MAX - 2]),
    (u64::MAX, [1 << 63, 1 << 63, (1 << 63) - 1]),
];

fn positive(amount: u64) -> NonZeroU64 {
    NonZeroU64::new(amount).unwrap()
}

fn replay(capacity: u64, amounts: [u64; 3], events: [usize; 6]) {
    let budget = SupervisorBudget::new(positive(capacity));
    let mut pending = [true; 3];
    let mut permits = [None, None, None];
    let mut held = [0_u128; 3];
    for id in events {
        let amount = u128::from(amounts[id]);
        if pending[id] {
            pending[id] = false;
            let result = budget.reserve(positive(amounts[id]));
            if held.iter().sum::<u128>() + amount <= u128::from(capacity) {
                permits[id] = Some(result.unwrap());
                held[id] = amount;
            } else {
                assert_eq!(result.err(), Some(BUSY));
            }
        } else {
            drop(permits[id].take());
            held[id] = 0;
        }
        assert_eq!(
            held.iter().sum::<u128>() + u128::from(budget.available_mib()),
            u128::from(capacity)
        );
    }
    assert_eq!(budget.available_mib(), capacity);
}

// First occurrence reserves, second releases (no-op after a refusal).
fn histories(events: &mut [usize; 6], depth: usize) -> usize {
    if depth == events.len() {
        for (capacity, amounts) in CASES {
            replay(capacity, amounts, *events);
        }
        return 1;
    }
    let mut count = 0;
    for id in 0..3 {
        if events[..depth].iter().filter(|&&seen| seen == id).count() < 2 {
            events[depth] = id;
            count += histories(events, depth + 1);
        }
    }
    count
}

#[test]
fn all_three_batch_histories() {
    assert_eq!(histories(&mut [0; 6], 0), 90);
}

#[test]
fn overlapping_reservations_are_feasible_and_maximal() {
    for (capacity, amounts) in CASES {
        let budget = SupervisorBudget::new(positive(capacity));
        let ready = Barrier::new(3);
        // Return the actual permits to the parent so every successful
        // reservation stays charged until all three decisions are final.
        let results = std::thread::scope(|scope| {
            let jobs = amounts.map(|amount| {
                let (pool, start) = (&budget, &ready);
                scope.spawn(move || {
                    start.wait();
                    pool.reserve(positive(amount))
                })
            });
            jobs.map(|job| job.join().unwrap())
        });
        let remaining = budget.available_mib();
        let mut accounted = u128::from(remaining);
        for (amount, result) in amounts.into_iter().zip(&results) {
            match result {
                Ok(_) => accounted += u128::from(amount),
                Err(error) => {
                    assert_eq!(*error, BUSY);
                    assert!(amount > remaining);
                }
            }
        }
        assert_eq!(accounted, u128::from(capacity));
        drop(results);
        assert_eq!(budget.available_mib(), capacity);
    }
}
