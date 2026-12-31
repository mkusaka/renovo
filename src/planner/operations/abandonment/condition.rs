//! Pure abandonment arithmetic on two independently observed UTC instants.
pub(super) fn measure(
    threshold: Option<u64>,
    latest: Option<u64>,
    now: u64,
) -> (Option<bool>, bool) {
    let future = latest.is_some_and(|date| date > now);
    let abandoned = threshold.zip(latest).map(|(duration, date)| {
        // Strictly past the threshold, equivalent to widened addition.
        // No subtraction overflow for future timestamps.
        now.checked_sub(date)
            .is_some_and(|elapsed| elapsed > duration)
    });
    (abandoned, future)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widened_addition_matches_bounded_subtraction_at_all_edges() {
        let bounds = [0, 1, 2, 10, u64::MAX - 1, u64::MAX];
        for now in bounds {
            for date in bounds {
                for duration in bounds {
                    let (abandoned, future) = measure(Some(duration), Some(date), now);
                    assert_eq!(future, date > now);
                    assert_eq!(
                        abandoned,
                        Some(u128::from(date) + u128::from(duration) < u128::from(now))
                    );
                }
            }
        }
        assert_eq!(measure(None, Some(u64::MAX), 0), (None, true));
        assert_eq!(measure(Some(1), None, 0), (None, false));
    }
}
