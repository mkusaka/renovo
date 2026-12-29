// Append to a disposable copy of the production scheduler. A running worker
// refunds its permit while the dispatcher removes a blocked FIFO head.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(3)]
fn refund_during_cancellation() {
    let capacity: u64 = kani::any();
    let held: u64 = kani::any();
    let refund: u64 = kani::any();
    let request: u64 = kani::any();
    kani::assume(held < capacity && refund > 0 && refund <= capacity - held);
    kani::assume(request > 0 && request <= capacity);
    check_cancel_refund(capacity, held, refund, request);
}

fn check_cancel_refund(capacity: u64, held: u64, refund: u64, request: u64) {
    let size = |n| NonZeroU64::new(n).unwrap();
    let mut queue = Scheduler::new(size(capacity));
    let remaining = capacity - held;
    queue.available.store(remaining - refund, Ordering::Relaxed);
    let mut running = Some(Permit {
        available: Arc::clone(&queue.available),
        reserved: refund,
    });
    queue.queue = VecDeque::from([(true, size(capacity)), (false, size(request))]);
    assert!(queue.queue.front().unwrap().1.get() > queue.available());
    // The predicate has rejected the first element. The second is still
    // being visited and has not yet been moved into the vacated slot.
    queue.cancel_pending(|&head| {
        if !head {
            drop(running.take().unwrap());
        }
        head
    });
    assert!(running.is_none());
    assert_eq!(queue.available(), remaining);
    assert_eq!(queue.pending(), 1);
    assert_eq!(queue.queue.front(), Some(&(false, size(request))));

    let result = queue.dispatch();
    assert_eq!(result.is_some(), request <= remaining);
    if let Some((head, permit)) = result {
        assert!(!head);
        assert_eq!(queue.pending(), 0);
        assert_eq!(queue.available(), remaining - request);
        assert_eq!(permit.reserved, request);
        assert!(Arc::ptr_eq(&permit.available, &queue.available));
        drop(permit);
    } else {
        assert_eq!(queue.pending(), 1);
        assert_eq!(queue.queue.front(), Some(&(false, size(request))));
    }
    assert_eq!(queue.available(), remaining);
}

#[test]
fn cancellation_refund_boundary_replay() {
    for capacity in 1..=12 {
        for held in 0..capacity {
            for refund in 1..=capacity - held {
                for request in 1..=capacity {
                    check_cancel_refund(capacity, held, refund, request);
                }
            }
        }
    }
    check_cancel_refund(u64::MAX, 0, u64::MAX, u64::MAX);
    check_cancel_refund(u64::MAX, u64::MAX - 1, 1, 1);
    check_cancel_refund(u64::MAX, u64::MAX - 1, 1, 2);
}
