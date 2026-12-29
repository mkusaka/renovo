// Appended to the production scheduler module in a disposable crate.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn held_admission() {
    let capacity: u64 = kani::any();
    let held: u64 = kani::any();
    let requested: u64 = kani::any();
    kani::assume(held > 0 && held <= capacity && requested > 0 && requested <= capacity);
    check_admission(capacity, held, requested);
}

fn check_admission(capacity: u64, held: u64, requested: u64) {
    let mut queue = Scheduler::new(NonZeroU64::new(capacity).unwrap());
    let remaining = capacity - held;
    queue.available.store(remaining, Ordering::Relaxed);
    let first = Permit {
        available: Arc::clone(&queue.available),
        reserved: held,
    };
    queue
        .enqueue((), NonZeroU64::new(requested).unwrap())
        .unwrap();
    let next = queue.dispatch();
    assert_eq!(next.is_some(), requested <= remaining);
    assert_eq!(queue.pending(), usize::from(requested > remaining));
    if let Some((_, second)) = next {
        assert_eq!(queue.available(), remaining - requested);
        drop(second);
    }
    assert_eq!(queue.available(), remaining);
    drop(first);
    assert_eq!(queue.available(), capacity);
}

#[test]
fn held_admission_edges() {
    for (capacity, held, requested) in [
        (1, 1, 1),
        (u64::MAX, 1, u64::MAX - 1),
        (u64::MAX, 1, u64::MAX),
        (u64::MAX, u64::MAX, u64::MAX),
        (u64::MAX, 1, 1),
    ] {
        check_admission(capacity, held, requested);
    }
}
