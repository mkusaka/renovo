//! Independent Loom pressure checks for imported production CAS loops.
#![forbid(unsafe_code)]
mod output;
mod supervisor;

use loom::{
    model::Builder,
    sync::{
        Arc as LoomArc,
        atomic::{AtomicUsize as LoomUsize, Ordering as LoomOrdering},
        mpsc,
    },
    thread,
};
use std::{
    num::NonZeroU64,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};
use supervisor::SupervisorBudget;

fn model(
    label: &str,
    allowed_outcomes: usize,
    exercise: impl Fn() -> usize + Sync + Send + 'static,
) {
    let histories = Arc::new(AtomicUsize::new(0));
    let outputs = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&histories);
    let seen = Arc::clone(&outputs);
    let mut builder = Builder::new();
    builder.max_threads = 3;
    builder.max_branches = 1_000;
    builder.max_permutations = None;
    builder.max_duration = None;
    builder.preemption_bound = None;
    builder.check(move || {
        let outcome = exercise();
        assert!(outcome < 4);
        seen.fetch_or(1 << outcome, Ordering::Relaxed);
        count.fetch_add(1, Ordering::Relaxed);
    });
    let total = histories.load(Ordering::Relaxed);
    let actual = outputs.load(Ordering::Relaxed);
    assert!(total > 1);
    assert_eq!(actual, allowed_outcomes);
    println!("{label}: {total} explored histories, outcomes {actual:#06b}");
}

fn supervisor_case(capacity: u64, first: u64, second: u64) -> usize {
    let budget = LoomArc::new(SupervisorBudget::new(NonZeroU64::new(capacity).unwrap()));
    let mut threads = Vec::new();
    let mut controls = Vec::new();
    let mut reports = Vec::new();

    for amount in [first, second] {
        let budget = LoomArc::clone(&budget);
        let (report, observe) = mpsc::channel();
        let (release, hold) = mpsc::channel();
        controls.push(release);
        reports.push(observe);
        threads.push(thread::spawn(move || {
            let permit = budget.reserve(NonZeroU64::new(amount).unwrap());
            report.send(permit.is_ok()).unwrap();
            // Keep actual permits alive until both reservations have been
            // observed. No diagnostic counter can undercount a live amount.
            hold.recv().unwrap();
            drop(permit);
        }));
    }
    let accepted = [reports[0].recv().unwrap(), reports[1].recv().unwrap()];
    let used: u128 = [first, second]
        .into_iter()
        .zip(accepted)
        .filter_map(|(size, taken)| taken.then_some(u128::from(size)))
        .sum();
    assert!(used <= u128::from(capacity));
    assert_eq!(
        u128::from(budget.available_mib()) + used,
        u128::from(capacity)
    );
    for (size, taken) in [first, second].into_iter().zip(accepted) {
        assert!(!taken || size <= capacity);
    }
    // Both worker releases race through the real imported Drop implementation.
    for release in controls {
        release.send(()).unwrap();
    }
    for worker in threads {
        worker.join().unwrap();
    }
    assert_eq!(budget.available_mib(), capacity);
    usize::from(accepted[0]) | (usize::from(accepted[1]) << 1)
}

fn stream_case(capacity: usize, first: usize, second: usize) -> usize {
    let remaining = LoomArc::new(LoomUsize::new(capacity));
    let (a, b) = {
        let counter = LoomArc::clone(&remaining);
        let first_worker = thread::spawn(move || output::claim(&counter, first));
        let counter = LoomArc::clone(&remaining);
        (
            first_worker,
            thread::spawn(move || output::claim(&counter, second)),
        )
    };
    let accepted = [a.join().unwrap(), b.join().unwrap()];
    let used: u128 = [first, second]
        .into_iter()
        .zip(accepted)
        .filter_map(|(size, taken)| taken.then_some(size as u128))
        .sum();
    assert!(used <= capacity as u128);
    assert_eq!(
        remaining.load(LoomOrdering::Relaxed) as u128 + used,
        capacity as u128
    );
    for (size, taken) in [first, second].into_iter().zip(accepted) {
        assert!(!taken || size <= capacity);
    }
    usize::from(accepted[0]) | (usize::from(accepted[1]) << 1)
}

fn main() {
    // The model's outcome bitmask records neither/first/second/both.
    // A too-small shared ceiling permits either independent grant, never
    // both held simultaneously. Full-width balances must still be exact.
    model("supervisor contended admits either", 0b0110, || {
        supervisor_case(5, 3, 4)
    });
    model("supervisor full-width both", 0b1000, || {
        supervisor_case(u64::MAX, 1 << 63, (1 << 63) - 1)
    });
    model("supervisor oversized grant", 0b0100, || {
        supervisor_case(5, 6, 5)
    });
    model("output contended admits either", 0b0110, || {
        stream_case(5, 3, 4)
    });
    model("output full-width both", 0b1000, || {
        stream_case(usize::MAX, usize::MAX / 2 + 1, usize::MAX / 2)
    });
    model("output zero and oversized", 0b0010, || stream_case(0, 0, 1));
}
