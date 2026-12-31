//! Direct source replacement proposal/occupancy/combined-destination predicates.
#![forbid(unsafe_code)]

#[path = "../src/planner/operations/composite/replacement_stage/condition.rs"]
mod condition;

use condition::{lookup_proposes, shared_destination, visible_after_destination_check};

fn check(same_name: bool, same_value: bool, occupied: bool, count: usize) {
    let proposes = lookup_proposes(same_name, same_value);
    assert_eq!(proposes, !(same_name && same_value));
    assert_eq!(proposes, (!same_name || !same_value));
    assert!(!lookup_proposes(true, true));
    assert!(lookup_proposes(false, true));
    assert!(lookup_proposes(true, false));
    let visible = visible_after_destination_check(proposes, occupied);
    assert_eq!(visible, !(same_name && same_value) && !occupied);
    if occupied || (same_name && same_value) {
        assert!(!visible);
    }
    assert_eq!(shared_destination(count), count >= 2);
    assert!(!shared_destination(0));
    assert!(!shared_destination(1));
    assert!(shared_destination(usize::MAX));
    // Visibility is only a source proposal projection. Actual ordinary
    // update eligibility and authorization are deliberately not asserted.
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn composite_replacement_conditions() {
    check(kani::any(), kani::any(), kani::any(), kani::any());
}

#[test]
fn concrete_composite_replacement_conditions() {
    for same_name in [false, true] {
        for same_value in [false, true] {
            for occupied in [false, true] {
                for count in [0, 1, 2, 3, usize::MAX] {
                    check(same_name, same_value, occupied, count);
                }
            }
        }
    }
}
