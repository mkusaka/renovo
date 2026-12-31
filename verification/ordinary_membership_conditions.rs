//! Standalone direct ordinary branch membership proof draft. Register only
//! individually executed symbolic harnesses on exact native-fixed source.
#![forbid(unsafe_code)]
#[path = "../src/planner/operations/composite/ordinary_source_branch/membership.rs"]
mod membership;
use membership::{DropReason, Member, retain_pending_member, review};

fn check_pending(all_pending: bool, pending: bool) {
    let kept = retain_pending_member(all_pending, pending);
    assert_eq!(kept, !pending || all_pending);
    if !all_pending && pending { assert!(!kept); }
    if !pending || all_pending { assert!(kept); }
}

fn check_two(
    duplicate_key: bool, matching_dev_type: bool, initial_pin: bool,
    later_patch_or_minor: bool, distinct_value: bool,
    group_present: bool, same_group: bool, slug_present: bool, same_slug: bool,
    initial_pending: bool, later_pending: bool,
) {
    let initial = Member {
        file: "package.json", dep_type: "devDependencies", name: "a",
        current: "^1.0.0", value: "1.0.0",
        kind: if initial_pin { "pin" } else { "patch" },
        group: group_present.then_some("g"), slug: slug_present.then_some("slug"),
        pending: initial_pending,
    };
    let later = Member {
        file: "package.json",
        dep_type: if matching_dev_type { "devDependencies" } else { "dependencies" },
        name: if duplicate_key { "a" } else { "b" },
        current: "^1.0.0",
        value: if distinct_value { "^1.0.1" } else { "1.0.0" },
        kind: if later_patch_or_minor { "minor" } else { "pin" },
        group: if same_group { initial.group } else { Some("other") },
        slug: if same_slug { initial.slug } else { Some("other") },
        pending: later_pending,
    };
    let result = review(&[initial, later]);
    if duplicate_key {
        // Later duplicate is eliminated before branch readiness; first
        // occurrence never disappears based solely on the later member.
        let supported = matching_dev_type && initial_pin && later_patch_or_minor
            && distinct_value && group_present && same_group && slug_present && same_slug;
        assert_eq!(result.complete, supported);
        assert_eq!(result.retained.as_slice(), &[0]);
        assert_eq!(result.dropped.len(), 1);
        assert_eq!(result.dropped[0].winner, Some(0));
        assert_eq!(result.dropped[0].discard, 1);
        assert_eq!(result.dropped[0].reason, if supported {
            DropReason::FirstDeclarationValueCollision
        } else {
            DropReason::UnsupportedIdentityCollision
        });
    } else {
        // Distinct canonical key pair: group/slug completeness tested before
        // pending pruning; the later ready row cannot authorize incomplete group.
        assert_eq!(result.complete, group_present && same_group && slug_present && same_slug);
        if initial_pending == later_pending {
            assert_eq!(result.retained.as_slice(), &[0, 1]);
            assert!(result.dropped.is_empty());
        } else {
            let (kept, discarded) = if initial_pending { (1,0) } else { (0,1) };
            assert_eq!(result.retained.as_slice(), &[kept]);
            assert_eq!(result.dropped.len(), 1);
            assert_eq!(result.dropped[0].winner, None);
            assert_eq!(result.dropped[0].discard, discarded);
            assert_eq!(result.dropped[0].reason, DropReason::PendingMemberInReadyBranch);
        }
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn ordinary_pending_member_boolean() {
    check_pending(kani::any(), kani::any());
}

// This more ambitious bounded collection/string harness is unregistered
// until actual Kani success; symbolic maps may require additional time.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn ordinary_membership_two_fixed_labels() {
    let flags: [bool;11] = kani::any();
    check_two(flags[0],flags[1],flags[2],flags[3],flags[4],flags[5],
        flags[6],flags[7],flags[8],flags[9],flags[10]);
}

#[test]
fn independent_two_member_truth_table() {
    for all_pending in [false,true] {
        for pending in [false,true] { check_pending(all_pending,pending); }
    }
    for flags in 0u16..(1<<11) {
        let bit = |i:u16| flags & (1u16<<i) != 0;
        check_two(bit(0),bit(1),bit(2),bit(3),bit(4),bit(5),bit(6),bit(7),bit(8),bit(9),bit(10));
    }
}
