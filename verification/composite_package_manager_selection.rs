//! Draft exact package-manager bucket selection predicates; no proof
//! registration until the independently native-fixed source is known and
//! the specific Kani harness succeeds.
#![forbid(unsafe_code)]
#[path = "../src/planner/operations/composite/release_metadata/package_manager/selection.rs"]
mod selection;
use selection::{pending_alternative, select};

fn check_selection(pending: &[bool]) {
    let chosen = select(pending);
    assert_eq!(chosen.is_none(), pending.is_empty());
    if let Some((index, winner_pending)) = chosen {
        assert!(index < pending.len());
        assert_eq!(winner_pending, pending[index]);
        if winner_pending {
            // Pending fallback only when there is no ready member at all.
            assert_eq!(index + 1, pending.len());
            assert!(pending.iter().all(|flag| *flag));
        } else {
            // Highest ready is characterized without another rposition.
            assert!(!pending[index]);
            assert!(pending[index + 1..].iter().all(|flag| *flag));
        }
        for (candidate, flag) in pending.iter().copied().enumerate() {
            assert_eq!(
                pending_alternative(index, winner_pending, candidate, flag),
                !winner_pending && flag && candidate > index
            );
        }
    }
}
fn check_alternative(selected: usize, winner_pending: bool, index: usize, pending: bool) {
    let actual = pending_alternative(selected, winner_pending, index, pending);
    assert_eq!(actual, !winner_pending && pending && selected < index);
    if actual {
        assert!(index.checked_sub(selected).is_some_and(|distance| distance > 0));
    } else if !winner_pending && pending {
        assert!(index <= selected);
    }
}
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn composite_package_manager_pending_alternative() {
    check_alternative(kani::any(), kani::any(), kani::any(), kani::any());
}
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(6)]
fn composite_package_manager_select_four() {
    let flags: [bool; 4] = kani::any();
    let n = usize::from(kani::any::<u8>() % 5);
    check_selection(&flags[..n]);
}
#[test]
fn concrete_composite_package_manager_selection() {
    for length in 0..=8 {
        for mask in 0..1usize << length {
            let values = (0..length)
                .map(|i| mask & (1usize << i) != 0)
                .collect::<Vec<_>>();
            check_selection(&values);
        }
    }
    for selected in [0, 1, usize::MAX - 1, usize::MAX] {
        for index in [0, 1, usize::MAX - 1, usize::MAX] {
            for winner_pending in [false, true] {
                for pending in [false, true] {
                    check_alternative(selected, winner_pending, index, pending);
                }
            }
        }
    }
}
