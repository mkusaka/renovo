//! Default-allocation scheduler with one arbitrary full-width request.
#![forbid(unsafe_code)]

#[path = "../src/budget.rs"]
mod budget;

use budget::Scheduler;
use std::num::NonZeroU64;

fn check_single(capacity: u64, request: u64, identity: u8) {
    let mut scheduler = Scheduler::new(NonZeroU64::new(capacity).unwrap());
    assert_eq!(scheduler.available(), capacity);
    assert_eq!(scheduler.pending(), 0);
    let Some(amount) = NonZeroU64::new(request) else {
        assert!(scheduler.dispatch().is_none());
        return;
    };
    match scheduler.enqueue(identity, amount) {
        Err(returned) => {
            assert!(request > capacity);
            assert_eq!(returned.0, identity);
            assert_eq!(scheduler.pending(), 0);
            assert_eq!(scheduler.available(), capacity);
            assert!(scheduler.dispatch().is_none());
        }
        Ok(()) => {
            assert!(request <= capacity);
            assert_eq!(scheduler.pending(), 1);
            assert_eq!(scheduler.available(), capacity);
            let (scheduled, permit) = scheduler.dispatch().unwrap();
            assert_eq!(scheduled, identity);
            assert_eq!(scheduler.pending(), 0);
            assert_eq!(scheduler.available(), capacity - request);
            assert!(scheduler.dispatch().is_none());
            drop(permit);
            assert_eq!(scheduler.available(), capacity);
            assert!(scheduler.dispatch().is_none());
        }
    }
    assert_eq!(scheduler.pending(), 0);
    assert_eq!(scheduler.available(), capacity);
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn full_width_single_restoration() {
    let capacity: u64 = kani::any();
    kani::assume(capacity != 0);
    check_single(capacity, kani::any(), kani::any());
}

#[test]
fn concrete_full_width_single_restoration() {
    let boundary = [
        0,
        1,
        2,
        3,
        u16::MAX.into(),
        u64::from(u16::MAX) + 1,
        u64::from(u32::MAX),
        u64::from(u32::MAX) + 1,
        (1_u64 << 63) - 1,
        1_u64 << 63,
        (1_u64 << 63) + 1,
        u64::MAX - 1,
        u64::MAX,
    ];
    for capacity in boundary.into_iter().filter(|&n| n > 0) {
        for request in boundary {
            for identity in [0, 127, u8::MAX] {
                check_single(capacity, request, identity);
            }
        }
    }
}
