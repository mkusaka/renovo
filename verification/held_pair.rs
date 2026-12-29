// This fragment is appended to the unmodified production budget module in
// a temporary crate. Start from a reachable state after the first dispatch.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn held_pair_restoration() {
    check_held_pair(kani::any(), kani::any());
}

fn check_held_pair(larger_first: bool, release_first: bool) {
    let a = if larger_first { 3 } else { 2 };
    let b = 5 - a;
    let mut queue = Scheduler::new(NonZeroU64::new(5).unwrap());
    queue.available.store(b, Ordering::Relaxed);
    let first = Permit {
        available: Arc::clone(&queue.available),
        reserved: a,
    };
    assert!(queue.enqueue((), NonZeroU64::new(b).unwrap()).is_ok());
    assert_eq!(queue.pending(), 1);
    assert_eq!(queue.available(), b);
    let (_, second) = queue.dispatch().unwrap();
    assert_eq!(queue.pending(), 0);
    assert_eq!(queue.available(), 0);
    let (early, late, refund) = if release_first {
        (first, second, a)
    } else {
        (second, first, b)
    };
    drop(early);
    assert_eq!(queue.available(), refund);
    drop(late);
    assert_eq!(queue.available(), 5);
}

#[test]
fn all_held_orders() {
    for larger_first in [false, true] {
        for release_first in [false, true] {
            check_held_pair(larger_first, release_first);
        }
    }
}
