//! Pure boundaries for the reviewed GitHub Actions numeric-tag profile.
use std::cmp::Ordering;

/// JavaScript's exact integer range for the pinned upstream SemVer reader.
pub(super) fn safe_components(major: u64, minor: u64, patch: u64) -> bool {
    const LIMIT: u64 = 1 << 53;
    major < LIMIT && minor < LIMIT && patch < LIMIT
}

/// Floating major/minor tags move to a new release line, not a patch
/// inside the already floating line. Full pins use ordinary version order.
pub(super) fn advances(
    precision: usize,
    current_major: u64,
    current_minor: u64,
    next_major: u64,
    next_minor: u64,
) -> bool {
    matches!(precision, 1 | 2)
        && (next_major > current_major
            || (precision == 2 && next_major == current_major && next_minor > current_minor))
}

/// Numeric version precedence wins. A canonically spelled equivalent
/// observed label wins a tie only if it is more precise (longer).
pub(super) fn prefers(version: Ordering, label_len: usize, previous_len: usize) -> bool {
    version.is_gt() || (version.is_eq() && label_len > previous_len)
}

/// Query only original-or-higher precision and return the first existing
/// reviewed label; no missing tag can be synthesized by the planner.
pub(super) fn observed<T>(original: usize, lookup: impl FnMut(usize) -> Option<T>) -> Option<T> {
    if !(1..=3).contains(&original) {
        return None;
    }
    (original..=3).find_map(lookup)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn observed_label_cannot_reduce_precision_or_invent_a_release() {
        assert_eq!(
            observed(1, |level| (level == 2).then_some("v2.0")),
            Some("v2.0")
        );
        assert_eq!(observed(3, |level| (level == 2).then_some("v2.0")), None);
        assert_eq!(
            observed(2, |level| (level == 3).then_some("v2.0.0")),
            Some("v2.0.0")
        );
        assert_eq!(observed(4, |_| Some("unexpected")), None);
    }

    #[test]
    fn float_lines_and_exact_component_boundary() {
        assert!(!advances(1, 1, 0, 1, 9));
        assert!(advances(1, 1, 9, 2, 0));
        assert!(advances(2, 1, 0, 1, 1));
        assert!(!advances(2, 2, 0, 1, u64::MAX));
        assert!(!advances(3, 0, 0, 1, 0));
        assert!(safe_components(0, (1 << 53) - 1, 1));
        assert!(!safe_components(0, 1 << 53, 0));
        assert!(!safe_components(u64::MAX, 0, 0));
        assert!(prefers(Ordering::Greater, 1, 10));
        assert!(prefers(Ordering::Equal, 10, 1));
        assert!(!prefers(Ordering::Less, 10, 1));
        assert!(!prefers(Ordering::Equal, 1, 1));
    }
}
