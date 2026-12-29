//! Standalone bound for two simultaneously held, unequal permits.
#![forbid(unsafe_code)]

#[path = "../src/budget.rs"]
mod budget;
use budget::Scheduler;
use std::num::NonZeroU64;

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn small_pair_restoration() {
    check(kani::any(), kani::any());
}

fn check(larger_first: bool, release_first: bool) {
    let mut queue = Scheduler::new(NonZeroU64::new(5).unwrap());
    let a = if larger_first { 3 } else { 2 };
    let b = 5 - a;
    assert!(queue.enqueue((), NonZeroU64::new(a).unwrap()).is_ok());
    assert!(queue.enqueue((), NonZeroU64::new(b).unwrap()).is_ok());
    assert_eq!(queue.pending(), 2);
    assert_eq!(queue.available(), 5);
    let (_, first) = queue.dispatch().unwrap();
    assert_eq!(queue.available(), 5 - a);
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
fn check_all_orders() {
    for larger_first in [false, true] {
        for release_first in [false, true] {
            check(larger_first, release_first);
        }
    }
}
