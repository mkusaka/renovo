//! Direct production checks for Gradle channel and full-width age boundaries.
#![forbid(unsafe_code)]

#[path = "../src/registry/gradle/condition.rs"]
mod condition;

use std::convert::TryFrom;

use condition::{
    Flags, Projection, ReleaseAge, classify, deprecated_target, effective_age, release_age,
    response_fresh,
};

fn check_flags(flags: Flags, ignore: bool, current: Option<bool>, target: bool) {
    let expected = match (flags.snapshot, flags.nightly, flags.broken) {
        (false, false, false) => Projection::Eligible,
        (false, false, true) => Projection::RequiresDeprecationContext,
        _ => Projection::Excluded,
    };
    assert_eq!(classify(flags), expected);
    assert_eq!(
        deprecated_target(ignore, current, target),
        matches!((ignore, current, target), (true, Some(false), true))
    );
}

fn check_response(now: u64, observed: u64, limit: u64, later: u64) {
    let fresh = response_fresh(now, observed, limit);
    assert_eq!(
        fresh,
        observed <= now && u128::from(now) <= u128::from(observed) + u128::from(limit)
    );
    if observed <= now && now <= later {
        assert!(!response_fresh(later, observed, limit) || fresh);
    }
}

fn check_effective(minimum: u64, buffer: u64) {
    let expected = if minimum == 0 {
        Some(0)
    } else {
        u64::try_from(u128::from(minimum) + u128::from(buffer)).ok()
    };
    assert_eq!(effective_age(minimum, buffer), expected);
}

fn check_release(now: u64, published: Option<u64>, minimum: u64, required: bool, later: u64) {
    let actual = release_age(now, published, minimum, required);
    let expected = match (published, required, minimum) {
        (None, true, 1..) => ReleaseAge::Missing,
        (None, _, _) => ReleaseAge::Ready,
        (Some(date), _, _) if date > now => ReleaseAge::Future,
        (Some(date), _, _) if u128::from(now) < u128::from(date) + u128::from(minimum) => {
            ReleaseAge::Pending
        }
        (Some(_), _, _) => ReleaseAge::Ready,
    };
    assert_eq!(actual, expected);
    if now <= later {
        let next = release_age(later, published, minimum, required);
        assert!(actual != ReleaseAge::Ready || next == ReleaseAge::Ready);
        assert!(next != ReleaseAge::Future || actual == ReleaseAge::Future);
        assert_eq!(actual == ReleaseAge::Missing, next == ReleaseAge::Missing);
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn gradle_projection_conditions() {
    check_flags(
        Flags {
            snapshot: kani::any(),
            nightly: kani::any(),
            broken: kani::any(),
        },
        kani::any(),
        kani::any::<bool>().then_some(kani::any()),
        kani::any(),
    );
    check_response(kani::any(), kani::any(), kani::any(), kani::any());
    check_effective(kani::any(), kani::any());
    check_release(
        kani::any(),
        kani::any::<bool>().then_some(kani::any()),
        kani::any(),
        kani::any(),
        kani::any(),
    );
}

#[test]
fn concrete_gradle_projection_conditions() {
    for bits in 0..8u8 {
        for ignore in [false, true] {
            for current in [None, Some(false), Some(true)] {
                for target in [false, true] {
                    check_flags(
                        Flags {
                            snapshot: bits & 1 != 0,
                            nightly: bits & 2 != 0,
                            broken: bits & 4 != 0,
                        },
                        ignore,
                        current,
                        target,
                    );
                }
            }
        }
    }
    let values = [0, 1, 2, 60, 86_400, u64::MAX - 1, u64::MAX];
    let dates: Vec<_> = std::iter::once(None)
        .chain(values.into_iter().map(Some))
        .collect();
    for now in values {
        for date in values {
            for limit in values {
                for later in values {
                    check_response(now, date, limit, later);
                }
            }
        }
        for buffer in values {
            check_effective(now, buffer);
        }
        for published in &dates {
            for minimum in values {
                for required in [false, true] {
                    for later in values {
                        check_release(now, *published, minimum, required, later);
                    }
                }
            }
        }
    }
}
