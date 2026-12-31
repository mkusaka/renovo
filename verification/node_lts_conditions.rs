//! Direct checks of the fixed production Node LTS UTC decision.
#![forbid(unsafe_code)]

#[path = "../src/node_lts.rs"]
mod node_lts;

use node_lts::{candidate_allowed, lts_start, stable_major};

// Independently converted from the pinned upstream lib/data/node-js-schedule.json
// ISO dates with Python's UTC calendar. This is a finite pinned data table,
// not a claim about future upstream schedules or local timezone conversion.
const STARTS: [(u64, u64); 13] = [
    (4, 1_444_608_000),
    (6, 1_476_748_800),
    (8, 1_509_408_000),
    (10, 1_540_857_600),
    (12, 1_571_616_000),
    (14, 1_603_756_800),
    (16, 1_635_206_400),
    (18, 1_666_656_000),
    (20, 1_698_105_600),
    (22, 1_730_160_000),
    (24, 1_761_609_600),
    (26, 1_793_145_600),
    (27, 1_823_990_400),
];

fn reference_start(major: u64) -> Option<u64> {
    STARTS
        .iter()
        .find_map(|&(m, date)| (m == major).then_some(date))
}

fn reference_stable(major: u64, now: u64) -> bool {
    match reference_start(major) {
        Some(start) => start < now,
        None => false,
    }
}

fn check_schedule(major: u64, now: u64, later: u64) {
    let expected = reference_start(major);
    assert_eq!(lts_start(major), expected);
    assert_eq!(stable_major(major, now), reference_stable(major, now));
    if let Some(start) = expected {
        assert!(!stable_major(major, start));
        assert!(stable_major(major, start + 1));
    } else {
        assert!(!stable_major(major, u64::MAX));
    }
    if now <= later {
        assert!(!stable_major(major, now) || stable_major(major, later));
    }
}

fn check_candidate(
    current: u64,
    present: bool,
    current_pre: bool,
    next: u64,
    next_pre: bool,
    ignore: bool,
    now: u64,
) {
    let current_is_stable = present && !current_pre && reference_stable(current, now);
    let next_is_stable = !next_pre && reference_stable(next, now);
    let expected = match (ignore, next_is_stable, current_is_stable, next == current) {
        (false, _, _, _) | (true, true, _, _) | (true, false, false, true) => true,
        _ => false,
    };
    let accepted = candidate_allowed(current, present, current_pre, next, next_pre, ignore, now);
    assert_eq!(accepted, expected);
    if ignore && !next_is_stable && (current_is_stable || next != current) {
        assert!(!accepted);
    }
    if !ignore || next_is_stable {
        assert!(accepted);
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(14)]
fn node_lts_schedule_conditions() {
    check_schedule(kani::any(), kani::any(), kani::any());
    check_candidate(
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
fn concrete_node_lts_schedule_conditions() {
    let majors: Vec<u64> = (0..=31).chain([u64::MAX]).collect();
    let mut times = vec![0, u64::MAX];
    for (_, start) in STARTS {
        times.extend([start - 1, start, start + 1]);
    }
    for &major in &majors {
        for &time in &times {
            for &later in &times {
                check_schedule(major, time, later);
            }
            for &next in &majors {
                for flags in 0..16u8 {
                    check_candidate(
                        major,
                        flags & 1 != 0,
                        flags & 2 != 0,
                        next,
                        flags & 4 != 0,
                        flags & 8 != 0,
                        time,
                    );
                }
            }
        }
    }
}
