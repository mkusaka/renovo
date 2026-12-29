// First transition. Admission is valid but dispatch must wait. Establish
// the blocked queue and reservation invariants used by retry_release.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn retry_first() {
    let capacity: u64 = kani::any();
    let held: u64 = kani::any();
    let refund: u64 = kani::any();
    let request: u64 = kani::any();
    kani::assume(capacity < u64::MAX && held > 0 && held < capacity);
    kani::assume(refund > 0 && refund <= capacity - held);
    kani::assume(request > capacity - held - refund && request <= capacity - held);
    check_start(capacity, held, refund, request);
}

fn check_start(capacity: u64, held: u64, refund: u64, request: u64) {
    let size = |n| NonZeroU64::new(n).unwrap();
    let mut queue = Scheduler::new(size(capacity));
    let free = capacity - held - refund;
    queue.available.store(free, Ordering::Relaxed);
    let retained = Permit {
        available: Arc::clone(&queue.available),
        reserved: held,
    };
    let released = Permit {
        available: Arc::clone(&queue.available),
        reserved: refund,
    };

    queue.enqueue((), size(request)).unwrap();
    assert!(queue.dispatch().is_none());
    assert_eq!(queue.pending(), 1);
    assert_eq!(queue.available(), free);
    assert_eq!(queue.capacity, capacity);
    assert_eq!(released.reserved, refund);
    assert!(Arc::ptr_eq(&released.available, &queue.available));
    assert_eq!(queue.queue.front(), Some(&((), size(request))));
    assert_eq!(retained.reserved, held);
    assert!(Arc::ptr_eq(&retained.available, &queue.available));
    assert!(request > queue.available() && request <= capacity - held);
}

#[test]
fn start_boundaries() {
    check_start(2, 1, 1, 1);
    check_start(8, 2, 4, 3);
    check_start(8, 2, 4, 6);
    check_start(u64::MAX - 1, 1, u64::MAX - 2, u64::MAX - 2);
}
