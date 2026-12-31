//! Pure classification of the complete Gradle channel-flag domain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Flags {
    pub(super) snapshot: bool,
    pub(super) nightly: bool,
    pub(super) broken: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Projection {
    Excluded,
    Eligible,
    RequiresDeprecationContext,
}

pub(super) fn classify(flags: Flags) -> Projection {
    if flags.snapshot || flags.nightly {
        Projection::Excluded
    } else if flags.broken {
        Projection::RequiresDeprecationContext
    } else {
        Projection::Eligible
    }
}

/// The metadata list explicitly carries deprecation for the current release.
/// Missing current metadata is not equivalent to a non-deprecated current.
pub(super) fn deprecated_target(
    ignore_deprecated: bool,
    current_deprecated: Option<bool>,
    target_deprecated: bool,
) -> bool {
    ignore_deprecated && current_deprecated == Some(false) && target_deprecated
}

pub(super) fn response_fresh(now: u64, observed_at: u64, limit: u64) -> bool {
    now.checked_sub(observed_at)
        .is_some_and(|elapsed| elapsed <= limit)
}

pub(super) fn effective_age(minimum: u64, buffer: u64) -> Option<u64> {
    if minimum == 0 {
        Some(0)
    } else {
        minimum.checked_add(buffer)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReleaseAge {
    Ready,
    Pending,
    Missing,
    Future,
}

/// A future timestamp is visibly held even if no minimum age was requested.
/// This deliberate reviewed-data boundary is separate from upstream's no-age
/// behavior; the report is not an execution grant.
pub(super) fn release_age(
    now: u64,
    published: Option<u64>,
    minimum: u64,
    required: bool,
) -> ReleaseAge {
    match published {
        Some(date) if date > now => ReleaseAge::Future,
        Some(date) if now - date < minimum => ReleaseAge::Pending,
        Some(_) => ReleaseAge::Ready,
        None if minimum > 0 && required => ReleaseAge::Missing,
        None => ReleaseAge::Ready,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Flags, Projection, ReleaseAge, classify, deprecated_target, effective_age, release_age,
        response_fresh,
    };

    #[test]
    fn all_channel_and_deprecation_flag_combinations() {
        for bits in 0..8 {
            let flags = Flags {
                snapshot: bits & 1 != 0,
                nightly: bits & 2 != 0,
                broken: bits & 4 != 0,
            };
            let expected = match bits {
                0 => Projection::Eligible,
                4 => Projection::RequiresDeprecationContext,
                _ => Projection::Excluded,
            };
            assert_eq!(classify(flags), expected);
        }
    }

    #[test]
    fn missing_current_is_not_nondeprecated_current() {
        for current in [None, Some(true), Some(false)] {
            for ignore in [false, true] {
                for target in [false, true] {
                    assert_eq!(
                        deprecated_target(ignore, current, target),
                        ignore && current == Some(false) && target
                    );
                }
            }
        }
    }

    #[test]
    fn response_and_release_age_have_independent_full_width_bounds() {
        assert!(response_fresh(u64::MAX, u64::MAX - 1, 1));
        assert!(!response_fresh(u64::MAX, u64::MAX - 1, 0));
        assert!(!response_fresh(0, u64::MAX, u64::MAX));
        assert_eq!(effective_age(0, u64::MAX), Some(0));
        assert_eq!(effective_age(u64::MAX, 1), None);
        assert_eq!(
            release_age(u64::MAX, Some(1), u64::MAX - 1, true),
            ReleaseAge::Ready
        );
        assert_eq!(
            release_age(u64::MAX, Some(1), u64::MAX, true),
            ReleaseAge::Pending
        );
        assert_eq!(release_age(0, Some(u64::MAX), 0, false), ReleaseAge::Future);
        assert_eq!(release_age(0, None, 1, true), ReleaseAge::Missing);
        assert_eq!(release_age(0, None, 1, false), ReleaseAge::Ready);
    }
}
