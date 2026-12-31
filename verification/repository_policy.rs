//! Standalone proof over the production root-policy restriction functions.
#![forbid(unsafe_code)]

#[path = "../src/reconcile/lifecycle/repository_policy/condition.rs"]
mod condition;

use condition::{intersect, remaining, restrict_dashboard};

fn check_quota(left: usize, right: usize, third: usize, used: usize) {
    let both = intersect(left, right);
    let combined = intersect(both, third);
    assert_eq!(both == 0, left == 0 && right == 0);
    assert_eq!(intersect(left, 0), left);
    assert_eq!(intersect(0, right), right);
    assert_eq!(both, intersect(right, left));
    assert_eq!(combined, intersect(left, intersect(right, third)));
    let expected = remaining(left, used).min(remaining(right, used));
    assert_eq!(remaining(both, used), expected);
    assert_eq!(
        remaining(combined, used),
        expected.min(remaining(third, used))
    );
    assert!(remaining(both, used) <= remaining(left, used));
    assert!(remaining(both, used) <= remaining(right, used));
}

fn check_dashboard(
    trusted_display: bool,
    trusted_approval: bool,
    trusted_major: bool,
    repository_display: bool,
    repository_approval: bool,
) {
    let result = restrict_dashboard(
        trusted_display,
        trusted_approval,
        trusted_major,
        repository_display,
        repository_approval,
    );
    let visible = trusted_display && repository_display;
    let required = trusted_approval || repository_approval || trusted_major;
    assert_eq!(result.is_none(), required && !visible);
    if let Some((display, approval)) = result {
        assert_eq!(display, visible);
        assert_eq!(approval, trusted_approval || repository_approval);
        assert!(!display || trusted_display && repository_display);
        assert!(!trusted_approval || approval);
        assert!(!repository_approval || approval);
        assert!(!(approval || trusted_major) || display);
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn lifecycle_policy_restriction() {
    check_quota(kani::any(), kani::any(), kani::any(), kani::any());
    check_dashboard(
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
    );
}

#[test]
fn concrete_lifecycle_policy_restriction() {
    let values = [0, 1, 2, 7, usize::MAX - 1, usize::MAX];
    for left in values {
        for right in values {
            for third in values {
                for used in values {
                    check_quota(left, right, third, used);
                }
            }
        }
    }
    for flags in 0..32u8 {
        let bit = |i: u32| flags & (1u8 << i) != 0;
        check_dashboard(bit(0), bit(1), bit(2), bit(3), bit(4));
    }
}
