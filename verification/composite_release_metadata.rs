//! Draft direct proof of the fixed release metadata review predicates.
//! Register only harnesses independently observed successful.
#![forbid(unsafe_code)]
#[path = "../src/planner/operations/composite/release_metadata/condition.rs"]
mod condition;
use condition::{Facts, Filter, Strategy, current, filter, freshness};

fn check_freshness(now: u64, observed: u64, maximum: u64) {
    let expected = if observed > now {
        None
    } else {
        let age = u128::from(now) - u128::from(observed);
        Some((age as u64, u128::from(observed) + u128::from(maximum) >= u128::from(now)))
    };
    assert_eq!(freshness(now, observed, maximum), expected);
}
fn check_filter(f: Facts) {
    // Independent ordered rejection predicates. Major arithmetic is widened,
    // so older major values cannot masquerade as a positive advance.
    let major_excess = f.max_major_increment != 0
        && u128::from(f.candidate_major)
            > u128::from(f.current_major) + u128::from(f.max_major_increment);
    let unstable_ok = f.candidate_stable
        || ((!f.current_present || !f.current_stable)
            && f.current_major == f.candidate_major
            && (f.allow_unstable_same_major || f.same_minor_patch));
    let predicates = [
        (!f.target_newer, Filter::CurrentOrOlder),
        (
            f.current_present && !f.current_deprecated && f.candidate_deprecated,
            Filter::DeprecatedFromCleanCurrent,
        ),
        (major_excess, Filter::MaximumMajorIncrement),
        (
            f.latest_cap_applies && f.candidate_above_latest,
            Filter::AboveLatest,
        ),
        (!unstable_ok, Filter::Unstable),
    ];
    let selected = predicates
        .iter()
        .find_map(|(reject, outcome)| reject.then_some(*outcome))
        .unwrap_or(Filter::Admitted);
    let actual = filter(f);
    assert_eq!(actual, selected);
    assert_eq!(
        actual == Filter::Admitted,
        predicates.iter().all(|(reject, _)| !reject)
    );
}
type Row = (u64, bool, bool);
// Finite independent two-record truth-table selection. No iterator-based
// minimum/maximum. Match visibility and cap are deliberately separate.
fn stage(
    locked: u64,
    exact: bool,
    strategy: Strategy,
    cap: Option<u64>,
    ranks: [u64; 2],
    visible: [bool; 2],
) -> Option<u64> {
    if visible[0] != visible[1] {
        return Some(if visible[0] { ranks[0] } else { ranks[1] });
    }
    if strategy == Strategy::Pin {
        return Some(locked);
    }
    let admitted = [
        visible[0] && cap.is_none_or(|v| ranks[0] <= v),
        visible[1] && cap.is_none_or(|v| ranks[1] <= v),
    ];
    match admitted {
        [true, false] => Some(ranks[0]),
        [false, true] => Some(ranks[1]),
        [true, true] => {
            let choose_first = if strategy == Strategy::Bump {
                ranks[0] <= ranks[1]
            } else {
                ranks[0] >= ranks[1]
            };
            Some(if choose_first { ranks[0] } else { ranks[1] })
        }
        [false, false] if exact && strategy == Strategy::Replace => Some(locked),
        [false, false] => None,
    }
}
fn check_current(locked: u64, exact: bool, strategy: Strategy, cap: Option<u64>, rows: [Row; 2], len: usize) {
    let exists = len > 0 && rows[0].0 == locked || len > 1 && rows[1].0 == locked;
    let ranks = [rows[0].0, rows[1].0];
    let all = [len > 0 && rows[0].1, len > 1 && rows[1].1];
    let preferred = [all[0] && !rows[0].2, all[1] && !rows[1].2];
    let expected = if strategy == Strategy::UpdateLockfile || exact && exists {
        Some(locked)
    } else {
        stage(locked, exact, strategy, cap, ranks, preferred)
            .or_else(|| stage(locked, exact, strategy, cap, ranks, all))
    };
    assert_eq!(
        current(&locked, exact, strategy, cap.as_ref(), &rows[..len]),
        expected,
    );
}
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn composite_release_metadata_freshness() {
    check_freshness(kani::any(), kani::any(), kani::any());
}
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn composite_release_metadata_filter() {
    let f = Facts {
        target_newer: kani::any(),
        current_present: kani::any(),
        current_deprecated: kani::any(),
        candidate_deprecated: kani::any(),
        current_major: kani::any(),
        candidate_major: kani::any(),
        max_major_increment: kani::any(),
        latest_cap_applies: kani::any(),
        candidate_above_latest: kani::any(),
        current_stable: kani::any(),
        candidate_stable: kani::any(),
        same_minor_patch: kani::any(),
        allow_unstable_same_major: kani::any(),
    };
    check_filter(f);
}
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn composite_release_metadata_two_rows() {
    let strategy = match kani::any::<u8>() % 4 {
        0 => Strategy::Pin,
        1 => Strategy::Bump,
        2 => Strategy::Replace,
        _ => Strategy::UpdateLockfile,
    };
    check_current(
        kani::any(),
        kani::any(),
        strategy,
        kani::any(),
        kani::any(),
        usize::from(kani::any::<u8>() % 3),
    );
}
#[test]
fn concrete_composite_release_metadata_conditions() {
    let numbers = [0, 1, 10, u64::MAX];
    for now in numbers {
        for observed in numbers {
            for maximum in numbers {
                check_freshness(now, observed, maximum);
                for flags in 0..1024u16 {
                    let bit = |i: u32| flags & (1u16 << i) != 0;
                    check_filter(Facts {
                        target_newer: bit(0),
                        current_present: bit(1),
                        current_deprecated: bit(2),
                        candidate_deprecated: bit(3),
                        current_major: now,
                        candidate_major: observed,
                        max_major_increment: maximum,
                        latest_cap_applies: bit(4),
                        candidate_above_latest: bit(5),
                        current_stable: bit(6),
                        candidate_stable: bit(7),
                        same_minor_patch: bit(8),
                        allow_unstable_same_major: bit(9),
                    });
                }
            }
        }
    }
    for locked in numbers {
        for r0 in numbers {
            for r1 in numbers {
                for cap in [None, Some(0), Some(10), Some(u64::MAX)] {
                    for f in 0..16u8 {
                        let rows = [
                            (r0, f & 1 != 0, f & 2 != 0),
                            (r1, f & 4 != 0, f & 8 != 0),
                        ];
                        for len in 0..=2 {
                            for exact in [false, true] {
                                for strategy in [
                                    Strategy::Pin,
                                    Strategy::Bump,
                                    Strategy::Replace,
                                    Strategy::UpdateLockfile,
                                ] {
                                    check_current(locked, exact, strategy, cap, rows, len);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
