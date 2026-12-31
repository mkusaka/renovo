//! Pure finite release-age admission, independent of observation parsing.
pub(super) fn age_pending(now: u64, published: Option<u64>, effective_age: u64) -> bool {
    effective_age > 0
        && !published
            .and_then(|time| now.checked_sub(time))
            .is_some_and(|elapsed| elapsed >= effective_age)
}

#[cfg(test)]
mod tests {
    use super::age_pending;

    #[test]
    fn positive_age_requires_a_timestamp_and_exact_elapsed_boundary() {
        for now in [0, 1, 100, u64::MAX] {
            assert!(!age_pending(now, None, 0));
            assert!(age_pending(now, None, 1));
            assert!(age_pending(now, Some(now), 1));
            assert_eq!(age_pending(now, Some(0), u64::MAX), now != u64::MAX);
            if now > 0 {
                assert!(!age_pending(now, Some(now - 1), 1));
                assert!(age_pending(now, Some(now - 1), 2));
            }
        }
        assert!(age_pending(1, Some(u64::MAX), 1));
    }
}
