//! Draft direct source current/no-installed-fallback checks.
//! Scope bounded symbolic rank arrays explicitly; no parser or runtime proof.
#![forbid(unsafe_code)]
#[path = "../src/planner/operations/composite/release_metadata/peer_engine/current.rs"]
mod condition;
use condition::{Choice, unlocked_current};

fn check_single(rank: u64, matches: bool, deprecated: bool, cap: Option<u64>) {
    for choice in [Choice::Minimum, Choice::Maximum] {
        assert_eq!(
            unlocked_current(choice, cap.as_ref(), &[(rank, matches, deprecated)]),
            matches.then_some(rank)
        );
    }
}
fn pass(
    choice: Choice,
    cap: Option<u64>,
    ranks: [u64; 2],
    visible: [bool; 2],
) -> Option<u64> {
    // Exactly one matching row wins before the cap, independent of rank.
    if visible[0] != visible[1] {
        return Some(if visible[0] { ranks[0] } else { ranks[1] });
    }
    let capped = [
        visible[0] && cap.is_none_or(|v| ranks[0] <= v),
        visible[1] && cap.is_none_or(|v| ranks[1] <= v),
    ];
    match capped {
        [false, false] => None,
        [true, false] => Some(ranks[0]),
        [false, true] => Some(ranks[1]),
        [true, true] => Some(if choice == Choice::Minimum {
            ranks[0].min(ranks[1])
        } else {
            ranks[0].max(ranks[1])
        }),
    }
}
fn check_two(choice: Choice, cap: Option<u64>, rows: [(u64, bool, bool); 2], length: usize) {
    let ranks = [rows[0].0, rows[1].0];
    let full = [length > 0 && rows[0].1, length > 1 && rows[1].1];
    let clean = [full[0] && !rows[0].2, full[1] && !rows[1].2];
    let expected = pass(choice, cap, ranks, clean).or_else(|| pass(choice, cap, ranks, full));
    let actual = unlocked_current(choice, cap.as_ref(), &rows[..length]);
    assert_eq!(actual, expected);
    // An unlocked source cannot synthesize a missing installed version.
    if let Some(rank) = actual {
        assert!((full[0] && rank == ranks[0]) || (full[1] && rank == ranks[1]));
    }
    if !full[0] && !full[1] {
        assert!(actual.is_none());
    }
}
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(4)]
fn composite_peer_engine_single_no_lock() {
    check_single(kani::any(), kani::any(), kani::any(), kani::any());
}
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(8)]
fn composite_peer_engine_two_bounded_ranks() {
    let choice = if kani::any() { Choice::Maximum } else { Choice::Minimum };
    let rows: [(u8, bool, bool); 2] = kani::any();
    let cap: Option<u8> = kani::any();
    check_two(
        choice,
        cap.map(u64::from),
        rows.map(|(rank, matching, deprecated)| (u64::from(rank), matching, deprecated)),
        usize::from(kani::any::<u8>() % 3),
    );
}
#[test]
fn concrete_composite_peer_engine_current() {
    for rank in [0, 1, 128, u64::MAX] {
        for cap in [None, Some(0), Some(1), Some(u64::MAX)] {
            for matches in [false, true] {
                for deprecated in [false, true] {
                    check_single(rank, matches, deprecated, cap);
                }
            }
            for rank2 in [0, 1, 128, u64::MAX] {
                for mask in 0..16u8 {
                    let row = [(rank, mask & 1 != 0, mask & 2 != 0),
                               (rank2, mask & 4 != 0, mask & 8 != 0)];
                    for length in 0..=2 {
                        for choice in [Choice::Minimum, Choice::Maximum] {
                            check_two(choice, cap, row, length);
                        }
                    }
                }
            }
        }
    }
}
