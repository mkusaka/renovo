//! Direct full-width checks for the fixed finite composite bucket and max.
#![forbid(unsafe_code)]

#[path = "../src/planner/operations/composite/bucket.rs"]
mod bucket;

use bucket::{Core, Kind, ReviewBucket, prefer_candidate, review_bucket};

fn check_bucket(nonmajor: bool, kind: Kind) {
    let observed = review_bucket(nonmajor, kind);
    let expected = if nonmajor {
        if kind == Kind::Major {
            ReviewBucket::IndependentMajor
        } else {
            ReviewBucket::SharedNonMajor
        }
    } else if kind == Kind::Patch {
        ReviewBucket::PatchOnly
    } else {
        ReviewBucket::HeldOutsidePatch
    };
    assert_eq!(observed, expected);
    assert_eq!(
        observed == ReviewBucket::SharedNonMajor,
        nonmajor && kind != Kind::Major
    );
    assert_eq!(
        observed == ReviewBucket::IndependentMajor,
        nonmajor && kind == Kind::Major
    );
    assert_eq!(
        observed == ReviewBucket::HeldOutsidePatch,
        !nonmajor && kind != Kind::Patch
    );
    // The finite static strings are exhaustively checked by concrete
    // controls. Keep the symbolic proof on the decision itself rather
    // than a verifier-internal memcmp loop whose byte bound is unrelated.
    #[cfg(test)]
    {
        let label = match expected {
            ReviewBucket::SharedNonMajor => Some("non-major"),
            ReviewBucket::IndependentMajor => Some("major"),
            ReviewBucket::PatchOnly => Some("patch-only"),
            ReviewBucket::HeldOutsidePatch => None,
        };
        assert_eq!(observed.label(), label);
    }
}

// Independent component-wise comparison, not the production tuple comparator.
fn greater(left: Core, right: Core) -> bool {
    let (a, b, c) = left;
    let (x, y, z) = right;
    a > x || (a == x && (b > y || (b == y && c > z)))
}

fn equal(a: Core, b: Core) -> bool {
    a.0 == b.0 && a.1 == b.1 && a.2 == b.2
}

fn pick(old: Core, candidate: Core) -> Core {
    if prefer_candidate(Some(old), candidate) {
        candidate
    } else {
        old
    }
}

fn check_max(a: Core, b: Core, c: Core) {
    assert!(prefer_candidate(None, a));
    assert_eq!(prefer_candidate(Some(a), b), greater(b, a));
    assert_eq!(prefer_candidate(Some(b), a), greater(a, b));
    assert!(!prefer_candidate(Some(a), a));
    assert!(!prefer_candidate(Some(b), b));
    assert!(!prefer_candidate(Some(c), c));
    let result = pick(pick(a, b), c);
    // Three-item maximum value is an observed value and is independent of
    // order; no claim about registry coverage or raw-label evidence follows.
    assert!(equal(result, a) || equal(result, b) || equal(result, c));
    assert!(!greater(a, result));
    assert!(!greater(b, result));
    assert!(!greater(c, result));
    assert!(equal(result, pick(pick(c, b), a)));
    assert!(equal(result, pick(a, pick(b, c))));
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn composite_bucket_conditions() {
    let kind = match kani::any::<u8>() % 3 {
        0 => Kind::Patch,
        1 => Kind::Minor,
        _ => Kind::Major,
    };
    check_bucket(kani::any(), kind);
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn composite_bucket_max_conditions() {
    check_max(kani::any(), kani::any(), kani::any());
}

#[test]
fn concrete_composite_bucket_conditions() {
    for nonmajor in [false, true] {
        for kind in [Kind::Patch, Kind::Minor, Kind::Major] {
            check_bucket(nonmajor, kind);
        }
    }
    let values = [
        (0, 0, 0),
        (0, 0, u64::MAX),
        (0, 1, 0),
        (1, 0, 0),
        (1, 0, u64::MAX),
        (1, 1, 0),
        (u64::MAX, 0, 0),
        (u64::MAX, u64::MAX, u64::MAX),
    ];
    for a in values {
        for b in values {
            for c in values {
                check_max(a, b, c);
            }
        }
    }
}
