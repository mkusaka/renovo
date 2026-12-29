// Production scheduler fragment. One three-unit permit is already held.
// The head needs three units but only its two-unit successor fits.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(3)]
fn blocked_cancellation() {
    check_blocked_cancellation(kani::any());
}

fn check_blocked_cancellation(cancel_head: bool) {
    let size = |n| NonZeroU64::new(n).unwrap();
    let mut queue = Scheduler::new(size(5));
    queue.available.store(2, Ordering::Relaxed);
    let running = Permit {
        available: Arc::clone(&queue.available),
        reserved: 3,
    };
    // Model a reachable two-job prefix without a second allocator path.
    queue.queue = VecDeque::from([(true, size(3)), (false, size(2))]);
    assert!(queue.dispatch().is_none());
    assert_eq!(queue.pending(), 2);
    queue.cancel_pending(|is_head| *is_head == cancel_head);
    assert_eq!(queue.available(), 2);
    assert_eq!(queue.pending(), 1);
    let next = queue.dispatch();
    assert_eq!(next.is_some(), cancel_head);
    if let Some((is_head, ready)) = next {
        assert!(!is_head);
        assert_eq!(queue.pending(), 0);
        assert_eq!(queue.available(), 0);
        drop(ready);
    } else {
        assert_eq!(queue.pending(), 1);
        assert_eq!(queue.queue.front(), Some(&(true, size(3))));
    }
    assert_eq!(queue.available(), 2);
    drop(running);
    assert_eq!(queue.available(), 5);
}

#[test]
fn cancellation_retains_only_the_surviving_job() {
    check_blocked_cancellation(false);
    check_blocked_cancellation(true);
}
