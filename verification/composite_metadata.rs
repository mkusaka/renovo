//! Direct source metadata timestamp and bounded highest-version fold checks.
#![forbid(unsafe_code)]
#[path = "../src/planner/operations/composite/metadata_stage/condition.rs"]
mod condition;
use condition::{DAY_MS, MILLENNIUM_MS, Skip, derive, valid_timestamp};

type Row = (Option<u64>, Option<u64>, bool);
fn independent_timestamp(now: u64, ts: u64) -> bool {
    ts > MILLENNIUM_MS && (ts <= now || u128::from(ts) - u128::from(now) < u128::from(DAY_MS))
}
fn check_timestamp(now: u64, ts: u64) {
    assert_eq!(valid_timestamp(now, ts), independent_timestamp(now, ts));
    assert!(!valid_timestamp(now, MILLENNIUM_MS));
    if let Some(upper) = now.checked_add(DAY_MS) {
        assert!(!valid_timestamp(now, upper));
    }
    if now == u64::MAX {
        assert!(valid_timestamp(now, u64::MAX));
    }
}
fn check_fold(now: u64, provided: Option<u64>, input: [Row; 4], len: usize) {
    let rows = &input[..len];
    let observed = derive(now, provided, rows.iter().copied());
    // Independent first-maximum definition: the observed winner is a valid
    // rank no smaller than any other; ties preserve the first source index.
    let mut expected_highest = None;
    for (i, (rank, _, _)) in rows.iter().enumerate() {
        if let Some(rank) = rank {
            let maximum = rows
                .iter()
                .all(|(other, _, _)| other.is_none_or(|other| other <= *rank));
            let first = rows[..i].iter().all(|(other, _, _)| *other != Some(*rank));
            if maximum && first {
                assert!(expected_highest.is_none());
                expected_highest = Some(i);
            }
        }
    }
    assert_eq!(observed.highest_index, expected_highest);
    // Greatest valid raw timestamp includes every record, even one with
    // no version rank or a deprecated label. Check upper bound + witness.
    let valid_times = rows
        .iter()
        .filter_map(|(_, t, _)| t.filter(|t| independent_timestamp(now, *t)));
    let expected_greatest = valid_times.clone().max();
    assert_eq!(observed.greatest_raw_timestamp_ms, expected_greatest);
    if let Some(highest) = expected_highest {
        let (_, timestamp, deprecated) = rows[highest];
        let valid = timestamp.filter(|t| independent_timestamp(now, *t));
        let expected = if deprecated {
            (Some(Skip::HighestDeprecated), provided)
        } else if let Some(t) = valid {
            if valid_times.clone().any(|other| other > t) {
                (Some(Skip::AnotherRawTimestampNewer), provided)
            } else {
                (None, Some(t))
            }
        } else {
            (Some(Skip::HighestTimestampInvalidOrMissing), provided)
        };
        assert_eq!((observed.skipped, observed.result_ms), expected);
    } else {
        assert_eq!(
            (observed.skipped, observed.result_ms),
            (Some(Skip::NoValidHighestVersion), provided)
        );
    }
    if observed.skipped.is_some() {
        assert_eq!(observed.result_ms, provided);
    }
}
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn composite_metadata_timestamp() {
    check_timestamp(kani::any(), kani::any());
}
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn composite_metadata_bounded_fold() {
    check_fold(
        kani::any(),
        kani::any(),
        kani::any(),
        usize::from(kani::any::<u8>() % 5),
    );
}
#[test]
fn concrete_composite_metadata_conditions() {
    let ranks = [None, Some(0), Some(1), Some(u64::MAX)];
    let times = [
        None,
        Some(MILLENNIUM_MS),
        Some(MILLENNIUM_MS + 1),
        Some(2 * MILLENNIUM_MS),
        Some(u64::MAX),
    ];
    let nows = [0, MILLENNIUM_MS, 2 * MILLENNIUM_MS, u64::MAX];
    for now in nows {
        for ts in times.into_iter().flatten() {
            check_timestamp(now, ts);
        }
        for r0 in ranks {
            for r1 in ranks {
                for t0 in times {
                    for t1 in times {
                        for deprecated0 in [false, true] {
                            for deprecated1 in [false, true] {
                                let rows = [
                                    (r0, t0, deprecated0),
                                    (r1, t1, deprecated1),
                                    (None, None, false),
                                    (None, None, false),
                                ];
                                for provided in [None, Some(1)] {
                                    for len in 0..=2 {
                                        check_fold(now, provided, rows, len);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        check_fold(
            now,
            Some(1),
            [
                (Some(3), Some(MILLENNIUM_MS + 1), false),
                (Some(3), Some(2 * MILLENNIUM_MS), false),
                (None, Some(u64::MAX), false),
                (Some(1), None, true),
            ],
            4,
        );
    }
}
