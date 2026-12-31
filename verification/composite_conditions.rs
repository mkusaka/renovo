//! Direct full-width production checks for finite composite review and age.
#![forbid(unsafe_code)]

#[path = "../src/planner/operations/composite/condition.rs"]
mod age;
#[path = "../src/planner/operations/composite/intent/condition.rs"]
mod intent;

use age::age_pending;
use intent::{complete_for_review, operation_preview};

fn check_age(now: u64, published: Option<u64>, required: u64, later: u64, larger: u64) {
    // Independent widened deadline: threshold+publication cannot overflow u128.
    let expected = match (required, published) {
        (0, _) => false,
        (_, None) => true,
        (threshold, Some(time)) => u128::from(now) < u128::from(time) + u128::from(threshold),
    };
    let pending = age_pending(now, published, required);
    assert_eq!(pending, expected);
    if let Some(time) = published {
        if required != 0 && now < time {
            assert!(pending);
        }
        if u128::from(now) == u128::from(time) + u128::from(required) {
            assert!(!pending);
        }
    }
    if required == 0 {
        assert!(!pending);
    } else if published.is_none() {
        assert!(pending);
    }
    if now <= later {
        assert!(!age_pending(later, published, required) || pending);
    }
    if required <= larger {
        assert!(!pending || age_pending(now, published, larger));
    }
}

fn check_intent(scope: bool, members: usize, operations: bool, more: usize) {
    // State outcome independently on the finite control partition.
    let complete = match (members, scope) {
        (0 | 1, _) | (_, false) => false,
        (_, true) => true,
    };
    let expected = match (complete, operations) {
        (true, true) => true,
        _ => false,
    };
    assert_eq!(complete_for_review(scope, members), complete);
    let preview = operation_preview(scope, members, operations);
    assert_eq!(preview, expected);
    if preview {
        assert!(scope && operations && members >= 2);
    }
    assert!(!operation_preview(scope, members, false));
    assert!(!operation_preview(false, members, operations));
    if members <= more {
        assert!(!preview || operation_preview(scope, more, operations));
        assert!(!complete || complete_for_review(scope, more));
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn composite_review_conditions() {
    let published = kani::any::<bool>().then_some(kani::any());
    check_age(
        kani::any(),
        published,
        kani::any(),
        kani::any(),
        kani::any(),
    );
    check_intent(kani::any(), kani::any(), kani::any(), kani::any());
}

#[test]
fn concrete_composite_review_conditions() {
    let values = [0, 1, 2, 86_400, u64::MAX - 1, u64::MAX];
    let times = std::iter::once(None).chain(values.iter().copied().map(Some));
    for time in times {
        for &now in &values {
            for &required in &values {
                for &later in &values {
                    for &larger in &values {
                        check_age(now, time, required, later, larger);
                    }
                }
            }
        }
    }
    for scope in [false, true] {
        for operations in [false, true] {
            for members in [0, 1, 2, 3, usize::MAX] {
                for more in [0, 1, 2, 3, usize::MAX] {
                    check_intent(scope, members, operations, more);
                }
            }
        }
    }
}
