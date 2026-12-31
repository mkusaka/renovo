//! Pure source replacement-proposal and flatten visibility boundaries.
//! The caller establishes exact literal policy and sibling identity evidence.
pub(super) fn lookup_proposes(same_package: bool, same_value: bool) -> bool {
    !same_package || !same_value
}

pub(super) fn visible_after_destination_check(proposed: bool, occupied: bool) -> bool {
    proposed && !occupied
}

pub(super) fn shared_destination(proposed_count: usize) -> bool {
    proposed_count > 1
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rename_is_not_noop_and_sibling_check_does_not_decide_ordinary_update() {
        assert!(!lookup_proposes(true, true));
        assert!(lookup_proposes(false, true));
        assert!(lookup_proposes(true, false));
        assert!(visible_after_destination_check(true, false));
        assert!(!visible_after_destination_check(true, true));
        assert!(!visible_after_destination_check(false, false));
        assert!(!shared_destination(1));
        assert!(shared_destination(usize::MAX));
    }
}
