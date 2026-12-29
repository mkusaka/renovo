// Start with two valid live reservations and no queued job. The blocked
// request fits after one specific release. The second worker stays active.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn blocked_retry() {
    // Free capacity starts at two. The refund permits both a partial
    // fit and exact exhaustion, in either subsequent release order.
    let request = if kani::any() { 3 } else { 6 };
    check_retry(8, 2, 4, request, kani::any());
}

fn check_retry(capacity: u64, held: u64, refund: u64, request: u64, new_first: bool) {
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
    assert!(queue.enqueue((), size(u64::MAX)).is_err());
    assert_eq!(queue.pending(), 1);
    assert_eq!(queue.available(), free);

    drop(released);
    assert_eq!(queue.available(), capacity - held);
    assert_eq!(queue.pending(), 1);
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
fn blocked_retry_edges() {
    for new_first in [false, true] {
        for capacity in 2..=12 {
            for held in 1..capacity {
                for refund in 1..=capacity - held {
                    for request in capacity - held - refund + 1..=capacity - held {
                        check_retry(capacity, held, refund, request, new_first);
                    }
                }
            }
        }
        let cap = u64::MAX - 1;
        check_retry(cap, 1, cap - 1, cap - 1, new_first);
        check_retry(cap, cap - 1, 1, 1, new_first);
        check_retry(cap, 1, 1, cap - 1, new_first);
        check_retry(cap, 1, cap - 1, 1, new_first);
    }
}
