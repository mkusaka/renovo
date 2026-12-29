// Appended to the production scheduler module in a disposable crate.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn refund_accounting() {
    let capacity: u64 = kani::any();
    let a: u64 = kani::any();
    let b: u64 = kani::any();
    kani::assume(a != 0 && a <= capacity);
    kani::assume(b != 0 && b <= capacity - a);
    check_refund(capacity, a, b, kani::any());
}

// Start with two live permits, including states with unreserved capacity.
// Use the production destructor and check the exact intermediate balance.
fn check_refund(capacity: u64, a: u64, b: u64, release_first: bool) {
    let available = Arc::new(AtomicU64::new(capacity - a - b));
    let make = |reserved| Permit {
        available: Arc::clone(&available),
        reserved,
    };
    let first = make(a);
    let second = make(b);
    let (early, late, remaining) = if release_first {
        (first, second, b)
    } else {
        (second, first, a)
    };
    drop(early);
    assert_eq!(available.load(Ordering::Acquire), capacity - remaining);
    drop(late);
    assert_eq!(available.load(Ordering::Acquire), capacity);
}

#[test]
fn refund_extremes() {
    for (capacity, first, second) in [
        (2, 1, 1),
        (u64::MAX, 1, u64::MAX - 1),
        (u64::MAX, u64::MAX - 2, 1),
        (u64::MAX, 1, 1),
    ] {
        for release_first in [false, true] {
            check_refund(capacity, first, second, release_first);
        }
    }
}
