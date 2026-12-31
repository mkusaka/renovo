//! Direct full-width source-stage raw pin math and bounded candidate choice.
#![forbid(unsafe_code)]

#[path = "../src/planner/operations/composite/raw_pin/condition.rs"]
mod condition;

use condition::{Core, Kind, kind, lookup_current, replacement_floor, select_bucket};

fn equal(a: Core, b: Core) -> bool {
    a.0 == b.0 && a.1 == b.1 && a.2 == b.2
}

fn check_floor(old: Core, new: Core) {
    let (a, b, c) = old;
    let (x, y, z) = new;
    // Independent closed form of the first joint nonzero component rule.
    // No version integer arithmetic and therefore no narrower range premise.
    let expected = if x > a {
        (x, 0, 0)
    } else if a == 0 && x == 0 && y > b {
        (0, y, 0)
    } else if a == 0 && x == 0 && b == 0 && y == 0 && z > c {
        (0, 0, z)
    } else if x < a || y < b || z < c {
        new
    } else {
        old
    };
    assert!(equal(replacement_floor(old, new), expected));
    let expected_kind = if a != x {
        Kind::Major
    } else if b != y {
        Kind::Minor
    } else {
        Kind::Patch
    };
    let observed = kind(old, new);
    assert_eq!(observed, expected_kind);
    assert_eq!(observed == Kind::Major, a != x);
    assert_eq!(observed == Kind::Minor, a == x && b != y);
    assert_eq!(observed == Kind::Patch, a == x && b == y);
    assert_eq!(kind(old, new), kind(new, old));
    // The finite static strings are exhaustively checked by concrete
    // controls. Keep the symbolic proof on the decision itself rather
    // than a verifier-internal memcmp loop whose byte bound is unrelated.
    #[cfg(test)]
    {
        let label = match expected_kind {
            Kind::Patch => "patch",
            Kind::Minor => "minor",
            Kind::Major => "major",
        };
        assert_eq!(observed.label(), label);
    }
}

fn check_lookup(locked: Core, versions: [Core; 4], length: usize) {
    let expected = if length == 1 { versions[0] } else { locked };
    assert!(equal(
        lookup_current(locked, versions[..length].iter().copied()),
        expected
    ));
}

fn check_selection(versions: [Core; 4], pending: [bool; 4], length: usize) {
    let pairs = [
        (versions[0], pending[0]),
        (versions[1], pending[1]),
        (versions[2], pending[2]),
        (versions[3], pending[3]),
    ];
    // Independent forward index witness. Sorted input is a caller premise
    // for greatest version value; this verifies the actual index contract
    // for arbitrary order, including all pending and an empty bucket.
    let mut expected = None;
    for (index, &flag) in pending[..length].iter().enumerate() {
        if !flag {
            expected = Some((index, false));
        }
    }
    if expected.is_none() && length != 0 {
        expected = Some((length - 1, true));
    }
    let observed = select_bucket(&pairs[..length]);
    assert!(match (observed, expected) {
        (None, None) => true,
        (Some((i, p)), Some((j, q))) => i == j && p == q,
        _ => false,
    });
    match observed {
        None => assert_eq!(length, 0),
        Some((index, flag)) => {
            assert!(index < length);
            assert_eq!(flag, pending[index]);
            if flag {
                for value in &pending[..length] {
                    assert!(*value);
                }
                assert_eq!(index, length - 1);
            } else {
                for value in &pending[index + 1..length] {
                    assert!(*value);
                }
            }
        }
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn composite_raw_pin_floor_conditions() {
    check_floor(kani::any(), kani::any());
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn composite_raw_pin_lookup_conditions() {
    check_lookup(kani::any(), kani::any(), usize::from(kani::any::<u8>() % 5));
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn composite_raw_pin_selection_conditions() {
    check_selection(kani::any(), kani::any(), usize::from(kani::any::<u8>() % 5));
}

#[test]
fn concrete_composite_raw_pin_conditions() {
    let values = [
        (0, 0, 0),
        (0, 0, 1),
        (0, 0, u64::MAX),
        (0, 1, 0),
        (0, 2, 3),
        (1, 0, 0),
        (1, 2, 3),
        (2, 3, 4),
        (u64::MAX, u64::MAX, u64::MAX),
    ];
    for old in values {
        for new in values {
            check_floor(old, new);
        }
        for mask in 0..16u8 {
            let pending = std::array::from_fn(|index| mask & (1u8 << index) != 0u8);
            for length in 0..=4 {
                let versions = [values[0], values[3], values[6], values[8]];
                check_lookup(old, versions, length);
                check_selection(versions, pending, length);
            }
        }
    }
}
