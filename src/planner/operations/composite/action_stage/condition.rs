//! Pure finite action stage selection. Numeric stable tag order is supplied
//! by the caller; this is candidate/branch review only, never permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MemberChoice {
    Ordinary,
    Digest,
}

/// An ordinary proposal has priority over the digest of the same action,
/// even when it is pending. Group filtering occurs after this choice.
pub(super) fn member_choice(ordinary: bool, digest: bool) -> Option<MemberChoice> {
    if ordinary {
        Some(MemberChoice::Ordinary)
    } else if digest {
        Some(MemberChoice::Digest)
    } else {
        None
    }
}

/// The inputs are ascending versions. Prefer the highest ready candidate;
/// if all are pending, retain the latest pending candidate for reporting.
pub(super) fn select_bucket(pending: &[bool]) -> Option<(usize, bool)> {
    if let Some(index) = pending.iter().rposition(|value| !value) {
        Some((index, false))
    } else {
        pending.len().checked_sub(1).map(|index| (index, true))
    }
}

pub(super) fn pending_alternative(
    selected_index: usize,
    selected_pending: bool,
    index: usize,
    pending: bool,
) -> bool {
    !selected_pending && index > selected_index && pending
}

/// If at least one selected member is ready, remove pending selected
/// members. This must not re-run `member_choice` or pick a backup digest.
pub(super) fn keep_selected_member(any_ready: bool, pending: bool) -> bool {
    !any_ready || !pending
}

pub(super) fn presentation_group(grouped: bool, final_members: usize) -> bool {
    grouped && final_members > 1
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_candidate_priority_and_pending_branch_filter_are_distinct() {
        assert_eq!(member_choice(true, true), Some(MemberChoice::Ordinary));
        assert_eq!(member_choice(false, true), Some(MemberChoice::Digest));
        assert_eq!(member_choice(false, false), None);
        assert_eq!(select_bucket(&[]), None);
        assert_eq!(select_bucket(&[false, true]), Some((0, false)));
        assert_eq!(select_bucket(&[true, true]), Some((1, true)));
        assert_eq!(select_bucket(&[false, true, false, true]), Some((2, false)));
        assert!(pending_alternative(2, false, 3, true));
        assert!(!pending_alternative(2, true, 3, true));
        assert!(keep_selected_member(false, true));
        assert!(!keep_selected_member(true, true));
        assert!(keep_selected_member(true, false));
        assert!(!presentation_group(true, 1));
        assert!(presentation_group(true, 2));
    }
}
