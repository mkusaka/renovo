//! Standalone Kani target. Use the production queue and destructor.
#![forbid(unsafe_code)]

#[path = "../src/budget.rs"]
mod budget;

use budget::Scheduler;
use std::num::NonZeroU64;

/// Smaller independent harness for a full enqueue, dispatch and drop.
/// Keep the larger two-permit proof separate so its resource use cannot
/// mask the result of this one.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn single_permit_restoration() {
    let capacity: u64 = kani::any();
    kani::assume(capacity != 0);
    let mut queue = Scheduler::new(NonZeroU64::new(capacity).unwrap());
    let amount = u64::from(kani::any::<u16>());
    if let Some(size) = NonZeroU64::new(amount) {
        let accepted = queue.enqueue(0_u8, size).is_ok();
        assert_eq!(accepted, amount <= capacity);
        assert_eq!(queue.pending(), usize::from(accepted));
        assert_eq!(queue.available(), capacity);
        if accepted {
            let (_, permit) = queue.dispatch().unwrap();
            assert_eq!(queue.available(), capacity - amount);
            drop(permit);
        }
    }
    assert_eq!(queue.available(), capacity);
    assert_eq!(queue.pending(), 0);
}

// Partition the two-live-permit case from pending cancellation so the
// verifier does not encode the queue compaction loop on the success path.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn accepted_pair_restoration() {
    let capacity: u64 = kani::any();
    let a = u64::from(kani::any::<u16>());
    let b = u64::from(kani::any::<u16>());
    kani::assume(a != 0 && b != 0 && a + b <= capacity);
    let mut queue = Scheduler::new(NonZeroU64::new(capacity).unwrap());
    queue.enqueue(0_u8, NonZeroU64::new(a).unwrap()).unwrap();
    let (id, first) = queue.dispatch().unwrap();
    assert_eq!(id, 0);
    assert_eq!(queue.available(), capacity - a);
    queue.enqueue(1, NonZeroU64::new(b).unwrap()).unwrap();
    let (id, second) = queue.dispatch().unwrap();
    assert_eq!(id, 1);
    assert_eq!(queue.available(), capacity - a - b);
    if kani::any::<bool>() {
        drop(first);
        assert_eq!(queue.available(), capacity - b);
        drop(second);
    } else {
        drop(second);
        assert_eq!(queue.available(), capacity - a);
        drop(first);
    }
    assert_eq!(queue.available(), capacity);
    assert_eq!(queue.pending(), 0);
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn pending_cancellation() {
    let capacity: u64 = kani::any();
    let a = u64::from(kani::any::<u16>());
    let b = u64::from(kani::any::<u16>());
    kani::assume(a > 0 && a <= capacity && b > 0 && b <= capacity && a + b > capacity);
    let mut queue = Scheduler::new(NonZeroU64::new(capacity).unwrap());
    queue.enqueue(0_u8, NonZeroU64::new(a).unwrap()).unwrap();
    let (_, first) = queue.dispatch().unwrap();
    queue.enqueue(1, NonZeroU64::new(b).unwrap()).unwrap();
    assert!(queue.dispatch().is_none());
    assert_eq!(queue.pending(), 1);
    queue.cancel_pending(|id| *id == 1);
    assert_eq!(queue.pending(), 0);
    assert_eq!(queue.available(), capacity - a);
    drop(first);
    assert_eq!(queue.available(), capacity);
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn permit_restoration() {
    let capacity: u64 = kani::any();
    kani::assume(capacity != 0);
    check_restoration(capacity, kani::any(), kani::any(), kani::any());
}

// Share every assertion between the symbolic proof and the concrete test.
fn check_restoration(capacity: u64, amount: u64, second_amount: u64, release_first: bool) {
    let mut queue = Scheduler::new(NonZeroU64::new(capacity).unwrap());
    let Some(bytes) = NonZeroU64::new(amount) else {
        assert_eq!(queue.available(), capacity);
        assert_eq!(queue.pending(), 0);
        return;
    };
    let accepted = queue.enqueue(0_u8, bytes).is_ok();
    assert_eq!(accepted, amount <= capacity);
    assert_eq!(queue.available(), capacity);
    if accepted {
        let (id, first) = queue.dispatch().unwrap();
        assert_eq!(id, 0);
        assert_eq!(queue.available(), capacity - amount);
        if let Some(second_bytes) = NonZeroU64::new(second_amount) {
            let queued = queue.enqueue(1, second_bytes).is_ok();
            assert_eq!(queued, second_amount <= capacity);
            let second = queue.dispatch();
            assert_eq!(second.is_some(), second_amount <= capacity - amount);
            if let Some((id, permit)) = second {
                assert_eq!(id, 1);
                assert_eq!(queue.available(), capacity - amount - second_amount);
                if release_first {
                    drop(first);
                    assert_eq!(queue.available(), capacity - second_amount);
                    drop(permit);
                } else {
                    drop(permit);
                    assert_eq!(queue.available(), capacity - amount);
                    drop(first);
                }
                assert_eq!(queue.available(), capacity);
                assert_eq!(queue.pending(), 0);
                return;
            }
            assert_eq!(queue.pending(), usize::from(queued));
            queue.cancel_pending(|_| true);
            assert_eq!(queue.available(), capacity - amount);
        }
        drop(first);
    }
    assert_eq!(queue.available(), capacity);
    assert_eq!(queue.pending(), 0);
}

#[test]
fn concrete_permit_restoration() {
    // Include pairs whose mathematical sum exceeds u64::MAX. The
    // production test for admission only subtracts an accepted request.
    let high = 1_u64 << 63;
    let sizes = [
        0,
        1,
        2,
        3,
        4,
        5,
        6,
        7,
        8,
        9,
        10,
        11,
        12,
        13,
        14,
        15,
        16,
        32767,
        32768,
        65534,
        65535,
        65536,
        (1 << 32) - 1,
        1 << 32,
        high - 1,
        high,
        high + 1,
        u64::MAX - 1,
        u64::MAX,
    ];
    for capacity in (1..=16).chain([
        32767,
        32768,
        65534,
        65535,
        65536,
        131069,
        131070,
        (1 << 32) - 1,
        1 << 32,
        high - 1,
        high,
        high + 1,
        u64::MAX - 1,
        u64::MAX,
    ]) {
        for first in sizes {
            for second in sizes {
                for release_first in [true, false] {
                    check_restoration(capacity, first, second, release_first);
                }
            }
        }
    }
}
