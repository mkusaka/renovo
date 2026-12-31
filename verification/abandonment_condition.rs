//! Standalone full-width proof for the production abandonment measurement.
#![forbid(unsafe_code)]

#[path = "../src/planner/operations/abandonment/condition.rs"]
mod condition;

use condition::measure;

fn check(threshold: Option<u64>, latest: Option<u64>, now: u64, later: u64) {
    let (observed, future) = measure(threshold, latest, now);
    let expected = match (threshold, latest) {
        (Some(duration), Some(date)) => {
            Some(u128::from(date) + u128::from(duration) < u128::from(now))
        }
        _ => None,
    };
    assert_eq!(observed, expected);
    assert_eq!(future, matches!(latest, Some(date) if date > now));
    assert_eq!(observed.is_some(), threshold.is_some() && latest.is_some());
    if future {
        assert_ne!(observed, Some(true));
    }
    if now <= later {
        let (later_observed, later_future) = measure(threshold, latest, later);
        assert!(!later_future || future);
        assert!(observed != Some(true) || later_observed == Some(true));
        assert_eq!(observed.is_some(), later_observed.is_some());
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(2)]
fn abandonment_measurement() {
    let threshold = kani::any::<bool>().then_some(kani::any());
    let latest = kani::any::<bool>().then_some(kani::any());
    check(threshold, latest, kani::any(), kani::any());
}

#[test]
fn concrete_abandonment_measurement() {
    let values = [0, 1, 2, 10, u64::MAX - 1, u64::MAX];
    let options: Vec<_> = std::iter::once(None)
        .chain(values.into_iter().map(Some))
        .collect();
    for threshold in &options {
        for latest in &options {
            for now in values {
                for later in values {
                    check(*threshold, *latest, now, later);
                }
            }
        }
    }
}
