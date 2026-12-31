//! Finite Loom exploration over the scheduler, with only Arc and AtomicU64
//! instrumented. The runner imports every other line from src/budget.rs.
#![forbid(unsafe_code)]
mod budget;

use budget::Scheduler;
use loom::{model::Builder, thread};
use std::num::NonZeroU64;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

fn size(amount: u64) -> NonZeroU64 {
    NonZeroU64::new(amount).unwrap()
}

fn schedule(capacity: u64, first: u64, second: u64, head: u64) -> bool {
    let mut dispatcher = Scheduler::new(size(capacity));
    for (job, amount) in [(0, first), (1, second), (2, head), (3, 1)] {
        dispatcher.enqueue(job, size(amount)).unwrap();
    }
    let (job_a, held_a) = dispatcher.dispatch().unwrap();
    let (job_b, held_b) = dispatcher.dispatch().unwrap();
    assert_eq!((job_a, job_b), (0, 1));
    assert_eq!(dispatcher.available(), capacity - first - second);

    // One dispatcher, two actual independent worker drops. Loom schedules
    // atomic loads, debits, refunds and permit references, including a refund
    // between the dispatcher's availability observation and subtraction.
    let worker_a = thread::spawn(move || drop(held_a));
    let worker_b = thread::spawn(move || drop(held_b));
    let admitted = dispatcher.dispatch();
    let admitted_before_joins = admitted.is_some();
    if let Some((job, _)) = &admitted {
        assert_eq!(*job, 2);
    } else {
        assert!(capacity - first - second < head);
    }
    assert!(dispatcher.available() <= capacity);
    assert_eq!(dispatcher.pending(), if admitted.is_some() { 1 } else { 2 });

    // Cancelling the tail while workers refund must neither free capacity
    // nor remove the oldest retained request.
    dispatcher.cancel_pending(|job| *job == 3);
    assert_eq!(dispatcher.pending(), if admitted.is_some() { 0 } else { 1 });
    worker_a.join().unwrap();
    worker_b.join().unwrap();

    let (job, permit) = match admitted {
        Some(permit) => permit,
        None => {
            assert_eq!(dispatcher.available(), capacity);
            dispatcher.dispatch().unwrap()
        }
    };
    assert_eq!(job, 2);
    assert_eq!(dispatcher.pending(), 0);
    assert_eq!(dispatcher.available(), capacity - head);
    drop(permit);
    assert_eq!(dispatcher.available(), capacity);
    assert!(dispatcher.dispatch().is_none());
    admitted_before_joins
}

fn explore(label: &str, capacity: u64, first: u64, second: u64, head: u64) {
    let histories = Arc::new(AtomicUsize::new(0));
    let admissions = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&histories);
    let accepted = Arc::clone(&admissions);
    let mut builder = Builder::new();
    builder.max_threads = 3;
    builder.max_branches = 1_000;
    builder.max_permutations = None;
    builder.max_duration = None;
    builder.preemption_bound = None;
    builder.check(move || {
        // This separate diagnostic counter is not an input to the scheduler.
        count.fetch_add(1, Ordering::Relaxed);
        if schedule(capacity, first, second, head) {
            accepted.fetch_add(1, Ordering::Relaxed);
        }
    });
    let total = histories.load(Ordering::Relaxed);
    let took = admissions.load(Ordering::Relaxed);
    assert!(total > 1 && took > 0);
    if capacity - first - second < head {
        assert!(took < total, "the model must exercise a blocked dispatch");
    } else {
        assert_eq!(took, total);
    }
    println!(
        "{label}: {total} explored histories ({took} admitted, {} blocked)",
        total - took
    );
}

fn main() {
    // The oldest request fits after either release, only after both releases,
    // or before either release. Include actual full-width reserve/refund.
    explore("either refund", 10, 4, 3, 5);
    explore(
        "both refunds at full width",
        u64::MAX,
        1 << 63,
        (1 << 63) - 1,
        u64::MAX,
    );
    explore("already admissible", 10, 3, 2, 1);
}
