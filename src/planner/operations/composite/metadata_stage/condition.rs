//! Raw metadata fold before candidate/stable filtering. Ordering is supplied
//! by the source-version projection; invalid labels have no rank but still
//! contribute a valid timestamp. Preserve source order for equal versions.
pub(super) const MILLENNIUM_MS: u64 = 946_684_800_000;
pub(super) const DAY_MS: u64 = 86_400_000;

pub(super) fn valid_timestamp(now: u64, timestamp: u64) -> bool {
    timestamp > MILLENNIUM_MS && u128::from(timestamp) < u128::from(now) + u128::from(DAY_MS)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Skip {
    NoValidHighestVersion,
    HighestDeprecated,
    HighestTimestampInvalidOrMissing,
    AnotherRawTimestampNewer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Decision {
    pub(super) highest_index: Option<usize>,
    pub(super) greatest_raw_timestamp_ms: Option<u64>,
    pub(super) result_ms: Option<u64>,
    pub(super) skipped: Option<Skip>,
}

pub(super) fn derive<T: Ord>(
    now: u64,
    provided: Option<u64>,
    rows: impl IntoIterator<Item = (Option<T>, Option<u64>, bool)>,
) -> Decision {
    let mut highest: Option<(usize, T, Option<u64>, bool)> = None;
    let mut greatest_raw = None;
    for (index, (rank, timestamp, deprecated)) in rows.into_iter().enumerate() {
        let timestamp = timestamp.filter(|ts| valid_timestamp(now, *ts));
        greatest_raw = greatest_raw.max(timestamp);
        if let Some(rank) = rank
            && highest
                .as_ref()
                .is_none_or(|(_, previous, _, _)| rank > *previous)
        {
            highest = Some((index, rank, timestamp, deprecated));
        }
    }
    let (highest_index, skipped, result_ms) = match highest {
        None => (None, Some(Skip::NoValidHighestVersion), provided),
        Some((index, _, _, true)) => (Some(index), Some(Skip::HighestDeprecated), provided),
        Some((index, _, None, false)) => (
            Some(index),
            Some(Skip::HighestTimestampInvalidOrMissing),
            provided,
        ),
        Some((index, _, Some(timestamp), false)) => {
            if greatest_raw.is_some_and(|latest| latest > timestamp) {
                (Some(index), Some(Skip::AnotherRawTimestampNewer), provided)
            } else {
                (Some(index), None, Some(timestamp))
            }
        }
    };
    Decision {
        highest_index,
        greatest_raw_timestamp_ms: greatest_raw,
        result_ms,
        skipped,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_first_equal_and_all_raw_timestamp_order() {
        let now = 2 * MILLENNIUM_MS;
        let older = now - 10_000;
        let newer = now - 1;
        assert!(!valid_timestamp(now, MILLENNIUM_MS));
        assert!(valid_timestamp(now, MILLENNIUM_MS + 1));
        assert!(!valid_timestamp(now, now + DAY_MS));
        assert!(valid_timestamp(now, now + DAY_MS - 1));
        assert!(valid_timestamp(u64::MAX, u64::MAX));
        let prior = Some(older - 1);
        let first_old = derive(
            now,
            prior,
            [(Some(2), Some(older), false), (Some(2), Some(newer), false)],
        );
        assert_eq!(first_old.highest_index, Some(0));
        assert_eq!(first_old.greatest_raw_timestamp_ms, Some(newer));
        assert_eq!(first_old.result_ms, prior);
        assert_eq!(first_old.skipped, Some(Skip::AnotherRawTimestampNewer));
        let invalid_later = derive(
            now,
            None,
            [(Some(2), Some(older), false), (None, Some(newer), false)],
        );
        assert_eq!(invalid_later.highest_index, Some(0));
        assert_eq!(invalid_later.skipped, Some(Skip::AnotherRawTimestampNewer));
        assert_eq!(invalid_later.result_ms, None);
        let first_recent = derive(
            now,
            prior,
            [(Some(2), Some(newer), false), (Some(2), Some(older), false)],
        );
        assert_eq!(first_recent.result_ms, Some(newer));
        assert_eq!(first_recent.skipped, None);
        let deprecated = derive(
            now,
            prior,
            [(Some(2), Some(newer), true), (Some(1), Some(older), false)],
        );
        assert_eq!(deprecated.result_ms, prior);
        assert_eq!(deprecated.skipped, Some(Skip::HighestDeprecated));
        let empty = derive::<u64>(now, prior, []);
        assert_eq!(empty.result_ms, prior);
        assert_eq!(empty.skipped, Some(Skip::NoValidHighestVersion));
        let no_date = derive(now, prior, [(Some(3), Some(MILLENNIUM_MS), false)]);
        assert_eq!(no_date.result_ms, prior);
        assert_eq!(
            no_date.skipped,
            Some(Skip::HighestTimestampInvalidOrMissing)
        );
    }
}
