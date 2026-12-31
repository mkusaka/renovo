//! Direct finite branch-membership and read-only operation-preview gates.
#![forbid(unsafe_code)]

#[path = "../src/planner/operations/composite/branch_scope/gate.rs"]
mod gate;

use gate::{Membership, admitted, finite_membership_complete, membership, operation_preview};

fn check(
    members: usize,
    same_identity: bool,
    same_labels: bool,
    grouped: bool,
    scope: bool,
    independently_checked: bool,
    operations: bool,
    only_major: bool,
    major: bool,
) {
    // Independent ordered disjoint control partition.
    let expected = match (members, same_identity, same_labels, grouped) {
        (0, _, _, _) => Membership::Empty,
        (_, false, _, _) => Membership::CrossIdentity,
        (_, true, false, _) => Membership::LabelCollision,
        (1, true, true, _) => Membership::Known,
        (_, true, true, true) => Membership::Known,
        _ => Membership::SanitizerCollision,
    };
    let observed = membership(members, same_identity, same_labels, grouped);
    assert_eq!(observed, expected);
    let known = observed == Membership::Known;
    assert_eq!(
        known,
        members > 0 && same_identity && same_labels && (members == 1 || grouped)
    );
    // The finite static strings are exhaustively checked by concrete
    // controls. Keep the symbolic proof on the decision itself rather
    // than a verifier-internal memcmp loop whose byte bound is unrelated.
    #[cfg(test)]
    {
        let reason = match expected {
            Membership::Empty => Some("empty_branch_membership"),
            Membership::CrossIdentity => Some("cross_bucket_or_branch_identity_mismatch"),
            Membership::LabelCollision => Some("candidate_group_label_collision"),
            Membership::SanitizerCollision => Some("ungrouped_sanitizer_collision"),
            Membership::Known => None,
        };
        assert_eq!(observed.reason(), reason);
    }
    assert_eq!(observed.reason().is_none(), known);
    let complete = finite_membership_complete(scope, independently_checked, members);
    assert_eq!(complete, scope && independently_checked && members != 0);
    let preview = operation_preview(scope, independently_checked, members, operations);
    assert_eq!(preview, complete && operations);
    assert_eq!(
        operation_preview(scope, known, members, operations),
        scope && known && operations
    );
    assert!(!operation_preview(false, known, members, operations));
    assert!(!operation_preview(scope, known, members, false));
    assert_eq!(admitted(only_major, major), !only_major || major);
    if only_major && !major {
        assert!(!admitted(only_major, major));
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(4)]
fn composite_branch_membership_conditions() {
    check(
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
        kani::any(),
    );
}

#[test]
fn concrete_composite_branch_membership_conditions() {
    for members in [0, 1, 2, 3, usize::MAX] {
        for flags in 0..=255u8 {
            let bit = |index: u32| flags & (1u8 << index) != 0u8;
            check(
                members,
                bit(0),
                bit(1),
                bit(2),
                bit(3),
                bit(4),
                bit(5),
                bit(6),
                bit(7),
            );
        }
    }
}
