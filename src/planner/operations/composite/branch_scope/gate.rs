//! Pure scope and branch review gates. Inputs are the equality observations
//! from the actual selected candidate branch identities, never an approval.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Membership {
    Empty,
    CrossIdentity,
    LabelCollision,
    SanitizerCollision,
    Known,
}
impl Membership {
    pub(super) fn reason(self) -> Option<&'static str> {
        match self {
            Self::Empty => Some("empty_branch_membership"),
            Self::CrossIdentity => Some("cross_bucket_or_branch_identity_mismatch"),
            Self::LabelCollision => Some("candidate_group_label_collision"),
            Self::SanitizerCollision => Some("ungrouped_sanitizer_collision"),
            Self::Known => None,
        }
    }
}

pub(super) fn admitted(major_only: bool, major_bucket: bool) -> bool {
    !major_only || major_bucket
}

pub(super) fn membership(
    members: usize,
    same_identity: bool,
    same_labels: bool,
    grouped: bool,
) -> Membership {
    if members == 0 {
        Membership::Empty
    } else if !same_identity {
        Membership::CrossIdentity
    } else if !same_labels {
        Membership::LabelCollision
    } else if members > 1 && !grouped {
        Membership::SanitizerCollision
    } else {
        Membership::Known
    }
}

pub(super) fn finite_membership_complete(
    scope_complete: bool,
    identity_checked: bool,
    members: usize,
) -> bool {
    scope_complete && identity_checked && members > 0
}

pub(super) fn operation_preview(
    scope_complete: bool,
    identity_checked: bool,
    members: usize,
    operations_checked: bool,
) -> bool {
    finite_membership_complete(scope_complete, identity_checked, members) && operations_checked
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incomplete_or_colliding_members_cannot_supply_operation_preview() {
        for members in [0, 1, 2, usize::MAX] {
            for bits in 0..8u8 {
                let identity = bits & 1 != 0;
                let labels = bits & 2 != 0;
                let grouped = bits & 4 != 0;
                let known = membership(members, identity, labels, grouped) == Membership::Known;
                assert_eq!(
                    known,
                    members > 0 && identity && labels && (members == 1 || grouped)
                );
                assert_eq!(operation_preview(true, known, members, true), known);
                assert!(!operation_preview(false, known, members, true));
                assert!(!operation_preview(true, known, members, false));
            }
        }
    }
}
