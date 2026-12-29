// Handoff after the designated refund. The sole remaining permit and
// the pending job may have any positive sizes that fit together.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn retry_finish() {
    let capacity: u64 = kani::any();
    let held: u64 = kani::any();
    let request: u64 = kani::any();
    kani::assume(held > 0 && held < capacity);
    kani::assume(request > 0 && request <= capacity - held);
    check_finish(capacity, held, request, kani::any());
}

fn check_finish(capacity: u64, held: u64, request: u64, new_first: bool) {
    let size = |n| NonZeroU64::new(n).unwrap();
    let mut queue = Scheduler::new(size(capacity));
    queue.available.store(capacity - held, Ordering::Relaxed);
    let retained = Permit {
        available: Arc::clone(&queue.available),
        reserved: held,
    };
    queue.enqueue((), size(request)).unwrap();
    assert_eq!(queue.pending(), 1);
    assert_eq!(queue.available(), capacity - held);
    assert_eq!(queue.queue.front(), Some(&((), size(request))));

    let (_, admitted) = queue.dispatch().unwrap();
    assert_eq!(queue.pending(), 0);
    assert_eq!(queue.available(), capacity - held - request);
    let (early, late, remaining) = if new_first {
        (admitted, retained, held)
    } else {
        (retained, admitted, request)
    };
    drop(early);
    assert_eq!(queue.available(), capacity - remaining);
    drop(late);
    assert_eq!(queue.available(), capacity);
}

#[test]
fn finish_boundaries() {
    for new_first in [false, true] {
        check_finish(2, 1, 1, new_first);
        check_finish(8, 2, 3, new_first);
        check_finish(8, 2, 6, new_first);
        check_finish(u64::MAX, 1, u64::MAX - 1, new_first);
        check_finish(u64::MAX, u64::MAX - 1, 1, new_first);
    }
}
