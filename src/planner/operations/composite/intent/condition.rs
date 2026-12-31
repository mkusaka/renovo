//! A finite group review cannot be complete from a partial scope or a
//! singleton: single-update branch rendering is outside the reviewed slice.
pub(super) fn complete_for_review(scope_complete: bool, members: usize) -> bool {
    scope_complete && members >= 2
}

/// A complete finite member set is independent of operation coverage.
/// Positive operation intent needs both and never confers execution authority.
pub(super) fn operation_preview(
    scope_complete: bool,
    members: usize,
    operations_checked: bool,
) -> bool {
    complete_for_review(scope_complete, members) && operations_checked
}

#[cfg(test)]
mod tests {
    use super::{complete_for_review, operation_preview};

    #[test]
    fn completeness_never_crosses_incomplete_or_single_member_scope() {
        for members in [0, 1, 2, 3, usize::MAX] {
            assert!(!complete_for_review(false, members));
            assert_eq!(complete_for_review(true, members), members >= 2);
            assert!(!operation_preview(true, members, false));
            assert!(!operation_preview(false, members, true));
            assert_eq!(operation_preview(true, members, true), members >= 2);
        }
    }
}
