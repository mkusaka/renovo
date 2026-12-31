//! Pure intersection of already reviewed root policy and trusted limits.

pub(crate) fn remaining(limit: usize, used: usize) -> usize {
    if limit == 0 {
        usize::MAX
    } else {
        limit.saturating_sub(used)
    }
}

// A zero limit denotes unlimited, not zero slots. Neither independent
// profile may lift a positive bound in the other.
pub(super) fn intersect(left: usize, right: usize) -> usize {
    match (left, right) {
        (0, _) => right,
        (_, 0) => left,
        _ => left.min(right),
    }
}

pub(super) fn restrict_dashboard(
    trusted_display: bool,
    trusted_approval: bool,
    trusted_major: bool,
    repository_display: bool,
    repository_approval: bool,
) -> Option<(bool, bool)> {
    let display = trusted_display && repository_display;
    let approval = trusted_approval || repository_approval;
    if (approval || trusted_major) && !display {
        // A missing dashboard cannot erase an independently required approval.
        None
    } else {
        Some((display, approval))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_is_unlimited_and_intersection_never_increases_capacity() {
        for left in [0, 1, 2, 7, usize::MAX] {
            for right in [0, 1, 2, 7, usize::MAX] {
                let combined = intersect(left, right);
                assert_eq!(combined == 0, left == 0 && right == 0);
                assert_eq!(combined, intersect(right, left));
                for used in [0, 1, 2, 7, usize::MAX] {
                    assert_eq!(
                        remaining(combined, used),
                        remaining(left, used).min(remaining(right, used))
                    );
                }
            }
        }
    }

    #[test]
    fn neither_profile_grants_display_or_removes_approval() {
        for flags in 0..32u8 {
            let flag = |bit: u32| flags & (1u8 << bit) != 0;
            let trusted_display = flag(0);
            let trusted_approval = flag(1);
            let trusted_major = flag(2);
            let repository_display = flag(3);
            let repository_approval = flag(4);
            let need_approval = trusted_approval || trusted_major || repository_approval;
            let visible = trusted_display && repository_display;
            let result = restrict_dashboard(
                trusted_display,
                trusted_approval,
                trusted_major,
                repository_display,
                repository_approval,
            );
            assert_eq!(result.is_none(), need_approval && !visible);
            if let Some((display, approval)) = result {
                assert_eq!(display, visible);
                assert_eq!(approval, trusted_approval || repository_approval);
                assert!(!display || (trusted_display && repository_display));
                assert!(!(trusted_approval || repository_approval) || approval);
            }
        }
    }
}
