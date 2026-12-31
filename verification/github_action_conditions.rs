//! Direct proof of the production GitHub Actions tag decision boundaries.
#![forbid(unsafe_code)]

#[path = "../src/planner/action_tags.rs"]
mod action_tags;

use action_tags::{advances, observed, prefers, safe_components};
use std::cmp::Ordering;

fn check_observed(original: usize, flags: [bool; 3]) {
    let mut calls = [0; 3];
    let mut used = 0;
    let selected = observed(original, |level| {
        assert!((1..=3).contains(&level));
        assert!(used < calls.len());
        calls[used] = level;
        used += 1;
        flags[level - 1].then_some(level)
    });
    // Independent explicit first-observation truth table, including the
    // invalid precision boundary. Compare callback order and termination.
    let (expected, count) = match original {
        1 if flags[0] => (Some(1), 1),
        1 if flags[1] => (Some(2), 2),
        1 if flags[2] => (Some(3), 3),
        1 => (None, 3),
        2 if flags[1] => (Some(2), 1),
        2 if flags[2] => (Some(3), 2),
        2 => (None, 2),
        3 if flags[2] => (Some(3), 1),
        3 => (None, 1),
        _ => (None, 0),
    };
    assert_eq!(selected, expected);
    assert_eq!(used, count);
    for (index, call) in calls.iter().copied().enumerate() {
        if index < count {
            assert_eq!(call, original + index);
        } else {
            assert_eq!(call, 0);
        }
    }
    if let Some(level) = selected {
        assert!(level >= original && flags[level - 1]);
    }
}

fn check_bounds(major: u64, minor: u64, patch: u64) {
    const MAX: u128 = 9_007_199_254_740_991;
    assert_eq!(
        safe_components(major, minor, patch),
        u128::from(major.max(minor).max(patch)) <= MAX
    );
}

fn check_advances(p: usize, old_major: u64, old_minor: u64, new_major: u64, new_minor: u64) {
    let expected = match p {
        1 => new_major.cmp(&old_major) == Ordering::Greater,
        2 => (new_major, new_minor) > (old_major, old_minor),
        _ => false,
    };
    assert_eq!(
        advances(p, old_major, old_minor, new_major, new_minor),
        expected
    );
}

fn check_prefers(order: Ordering, candidate: usize, previous: usize) {
    let expected = match order {
        Ordering::Greater => true,
        Ordering::Equal => candidate.cmp(&previous) == Ordering::Greater,
        Ordering::Less => false,
    };
    assert_eq!(prefers(order, candidate, previous), expected);
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(4)]
fn github_action_tag_conditions() {
    check_observed(kani::any(), [kani::any(), kani::any(), kani::any()]);
    check_bounds(kani::any(), kani::any(), kani::any());
    check_advances(
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
    );
    check_prefers(
        match kani::any::<u8>() % 3 {
            0 => Ordering::Less,
            1 => Ordering::Equal,
            _ => Ordering::Greater,
        },
        kani::any(),
        kani::any(),
    );
}

#[test]
fn concrete_github_action_tag_conditions() {
    let values = [0, 1, 2, (1 << 53) - 1, 1 << 53, u64::MAX];
    for precision in [0, 1, 2, 3, 4, usize::MAX] {
        for flags in 0..8u8 {
            check_observed(precision, [flags & 1 != 0, flags & 2 != 0, flags & 4 != 0]);
        }
        for a in values {
            for b in values {
                for c in values {
                    check_bounds(a, b, c);
                    for d in values {
                        check_advances(precision, a, b, c, d);
                    }
                }
            }
        }
    }
    for ordering in [Ordering::Less, Ordering::Equal, Ordering::Greater] {
        for a in [0, 1, 16, usize::MAX] {
            for b in [0, 1, 16, usize::MAX] {
                check_prefers(ordering, a, b);
            }
        }
    }
}
