//! Direct pure rule partition and age-intent checks, not worker enforcement.
#![forbid(unsafe_code)]

#[path = "../src/planner/operations/composite/maintenance_branch/condition.rs"]
mod condition;

use condition::{RuleClass, rule_class, synchronized_age};

fn check_rule(missing: bool, other: bool, distinct: bool) {
    // Independent disjoint truth table, precedence explicit.
    let expected = match (missing, other, distinct) {
        (true, _, _) => RuleClass::MissingIdentity,
        (false, true, _) => RuleClass::OtherLiteralManager,
        (false, false, true) => RuleClass::DistinctLockfileUpdate,
        (false, false, false) => RuleClass::Unresolved,
    };
    let result = rule_class(missing, other, distinct);
    assert_eq!(result, expected);
    assert_eq!(
        result == RuleClass::Unresolved,
        !(missing || other || distinct)
    );
    if missing {
        assert_eq!(result, RuleClass::MissingIdentity);
    }
    if !missing && other {
        assert_eq!(result, RuleClass::OtherLiteralManager);
    }
    if !missing && !other && distinct {
        assert_eq!(result, RuleClass::DistinctLockfileUpdate);
    }
}

fn check_age(sync: bool, configured: u64, floor: u64, another: u64) {
    let answer = synchronized_age(sync, configured, floor);
    assert_eq!(answer.is_some(), sync);
    let expected = if configured >= floor {
        configured
    } else {
        floor
    };
    if sync {
        assert_eq!(answer, Some(expected));
        assert!(expected >= configured && expected >= floor);
        assert!(expected == configured || expected == floor);
        assert_eq!(answer, synchronized_age(true, floor, configured));
        if configured <= another {
            assert!(synchronized_age(true, another, floor).unwrap() >= expected);
        }
        if floor <= another {
            assert!(synchronized_age(true, configured, another).unwrap() >= expected);
        }
    } else {
        assert!(answer.is_none()); // disabled intent is not Some(0)
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn composite_maintenance_conditions() {
    check_rule(kani::any(), kani::any(), kani::any());
    check_age(kani::any(), kani::any(), kani::any(), kani::any());
}

#[test]
fn concrete_composite_maintenance_conditions() {
    for missing in [false, true] {
        for other in [false, true] {
            for distinct in [false, true] {
                check_rule(missing, other, distinct);
            }
        }
    }
    let values = [0, 1, 7, u64::MAX - 1, u64::MAX];
    for sync in [false, true] {
        for a in values {
            for b in values {
                for c in values {
                    check_age(sync, a, b, c);
                }
            }
        }
    }
}
