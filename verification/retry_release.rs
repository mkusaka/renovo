// Second transition. An oversized request cannot disturb a blocked job.
// Refunding one permit must establish the retry_finish preconditions.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn retry_release() {
    let capacity: u64 = kani::any();
    let held: u64 = kani::any();
    let refund: u64 = kani::any();
    let request: u64 = kani::any();
    kani::assume(capacity < u64::MAX && held > 0 && held < capacity);
    kani::assume(refund > 0 && refund <= capacity - held);
    kani::assume(request > capacity - held - refund && request <= capacity - held);
    check_release(capacity, held, refund, request);
}

fn check_release(capacity: u64, held: u64, refund: u64, request: u64) {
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

    queue.queue = VecDeque::from([((), size(request))]);
    assert!(queue.enqueue((), size(u64::MAX)).is_err());
    assert_eq!(queue.pending(), 1);
    assert_eq!(queue.available(), free);
    drop(released);
    assert_eq!(queue.capacity, capacity);
    assert_eq!(queue.available(), capacity - held);
    assert_eq!(queue.pending(), 1);
    assert_eq!(queue.queue.front(), Some(&((), size(request))));
    assert_eq!(retained.reserved, held);
    assert!(Arc::ptr_eq(&retained.available, &queue.available));
    assert!(request > 0 && request <= queue.available());
}

#[test]
fn release_boundaries() {
    check_release(2, 1, 1, 1);
    check_release(8, 2, 4, 3);
    check_release(8, 2, 4, 6);
    check_release(u64::MAX - 1, 1, u64::MAX - 2, u64::MAX - 2);
}
