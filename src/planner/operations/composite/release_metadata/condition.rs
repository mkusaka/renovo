//! Pure source current selection/filter order for the reviewed finite npm
//! metadata catalog. Version/range/stability ranks are supplied by the
//! independently checked caller. No candidate selection or permission.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Strategy {
    Pin,
    Bump,
    Replace,
    UpdateLockfile,
}

/// Source raw current: if exactly one satisfying row is visible it wins
/// before the latest cap or pin fallback. Otherwise pre-filter deprecated
/// versions, apply the latest range cap, and use the source strategy.
/// A fixed actual locked version is known in this reviewed direct scope.
pub(super) fn current<T: Ord + Clone>(
    locked: &T,
    exact: bool,
    strategy: Strategy,
    latest_in_range: Option<&T>,
    rows: &[(T, bool, bool)], // rank, satisfies declared range, deprecated
) -> Option<T> {
    if strategy == Strategy::UpdateLockfile
        || exact && rows.iter().any(|(rank, _, _)| rank == locked)
    {
        return Some(locked.clone());
    }
    for prefer_non_deprecated in [true, false] {
        let matching = || {
            rows.iter().filter(|(_, satisfies, deprecated)| {
                *satisfies && (!prefer_non_deprecated || !*deprecated)
            })
        };
        let mut versions = matching();
        if let (Some((only, _, _)), None) = (versions.next(), versions.next()) {
            return Some(only.clone());
        }
        // The pinned source fallback for pin uses the independently
        // observed actual locked version, even if no row remains.
        if strategy == Strategy::Pin {
            return Some(locked.clone());
        }
        let remaining = matching()
            .map(|(rank, _, _)| rank)
            .filter(|rank| latest_in_range.is_none_or(|latest| *rank <= latest));
        let chosen = if strategy == Strategy::Bump {
            remaining.min()
        } else {
            remaining.max()
        };
        if let Some(chosen) = chosen {
            return Some(chosen.clone());
        }
        if exact && strategy == Strategy::Replace {
            return Some(locked.clone());
        }
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Filter {
    CurrentOrOlder,
    DeprecatedFromCleanCurrent,
    MaximumMajorIncrement,
    AboveLatest,
    Unstable,
    Admitted,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Facts {
    pub(super) target_newer: bool,
    pub(super) current_present: bool,
    pub(super) current_deprecated: bool,
    pub(super) candidate_deprecated: bool,
    pub(super) current_major: u64,
    pub(super) candidate_major: u64,
    pub(super) max_major_increment: u64,
    pub(super) latest_cap_applies: bool,
    pub(super) candidate_above_latest: bool,
    pub(super) current_stable: bool,
    pub(super) candidate_stable: bool,
    pub(super) same_minor_patch: bool,
    pub(super) allow_unstable_same_major: bool,
}

/// Source defaults in the reviewed original profile: ignore deprecation
/// only from an observed clean current; limit major advance; respect latest
/// only when current <= latest; and condition unstable selection on whether
/// the current raw release exists and is stable.
pub(super) fn filter(f: Facts) -> Filter {
    if !f.target_newer {
        Filter::CurrentOrOlder
    } else if f.current_present && !f.current_deprecated && f.candidate_deprecated {
        Filter::DeprecatedFromCleanCurrent
    } else if f.max_major_increment > 0
        && f.candidate_major.saturating_sub(f.current_major) > f.max_major_increment
    {
        Filter::MaximumMajorIncrement
    } else if f.latest_cap_applies && f.candidate_above_latest {
        Filter::AboveLatest
    } else if !f.candidate_stable
        && (f.current_present && f.current_stable
            || f.current_major != f.candidate_major
            || !f.allow_unstable_same_major && !f.same_minor_patch)
    {
        Filter::Unstable
    } else {
        Filter::Admitted
    }
}

/// Observation age is an operator review boundary, not a latest-tag rule
/// or a release publication-age calculation. Future observation is invalid
/// for freshness; equality with the configured maximum remains fresh.
pub(super) fn freshness(now: u64, observed: u64, max_age: u64) -> Option<(u64, bool)> {
    now.checked_sub(observed).map(|age| (age, age <= max_age))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raw_current_prefers_sole_satisfying_and_non_deprecated_before_lock() {
        let lock = 10u64;
        assert_eq!(
            current(&lock, false, Strategy::Pin, Some(&9), &[(11, true, false)]),
            Some(11)
        );
        assert_eq!(
            current(
                &lock,
                false,
                Strategy::Pin,
                None,
                &[(10, true, true), (11, true, false), (20, false, false)]
            ),
            Some(11)
        );
        assert_eq!(
            current(
                &lock,
                false,
                Strategy::Pin,
                None,
                &[(10, true, false), (11, true, false)]
            ),
            Some(10)
        );
        assert_eq!(
            current(
                &lock,
                false,
                Strategy::Bump,
                None,
                &[(9, true, true), (11, true, false)]
            ),
            Some(11)
        );
        assert_eq!(
            current(
                &lock,
                false,
                Strategy::Bump,
                None,
                &[(10, true, true), (11, true, true)]
            ),
            Some(10)
        );
        assert_eq!(
            current(
                &lock,
                false,
                Strategy::Bump,
                Some(&9),
                &[(10, true, false), (11, true, false)]
            ),
            None
        );
        assert_eq!(
            current(
                &lock,
                true,
                Strategy::Pin,
                None,
                &[(10, true, true), (11, false, false)]
            ),
            Some(10)
        );
        assert_eq!(
            current(&lock, false, Strategy::UpdateLockfile, None, &[]),
            Some(10)
        );
    }
    #[test]
    fn source_gate_order_preserves_observed_current_and_latest_distinctions() {
        let base = Facts {
            target_newer: true,
            current_present: true,
            current_deprecated: false,
            candidate_deprecated: false,
            current_major: 10,
            candidate_major: 10,
            max_major_increment: 500,
            latest_cap_applies: true,
            candidate_above_latest: false,
            current_stable: true,
            candidate_stable: true,
            same_minor_patch: false,
            allow_unstable_same_major: false,
        };
        assert_eq!(filter(base), Filter::Admitted);
        assert_eq!(
            filter(Facts {
                candidate_deprecated: true,
                ..base
            }),
            Filter::DeprecatedFromCleanCurrent
        );
        assert_eq!(
            filter(Facts {
                candidate_deprecated: true,
                current_present: false,
                ..base
            }),
            Filter::Admitted
        );
        assert_eq!(
            filter(Facts {
                candidate_deprecated: true,
                current_deprecated: true,
                ..base
            }),
            Filter::Admitted
        );
        assert_eq!(
            filter(Facts {
                candidate_major: 510,
                ..base
            }),
            Filter::Admitted
        );
        assert_eq!(
            filter(Facts {
                candidate_major: 511,
                ..base
            }),
            Filter::MaximumMajorIncrement
        );
        assert_eq!(
            filter(Facts {
                candidate_above_latest: true,
                ..base
            }),
            Filter::AboveLatest
        );
        assert_eq!(
            filter(Facts {
                candidate_above_latest: true,
                latest_cap_applies: false,
                ..base
            }),
            Filter::Admitted
        );
        assert_eq!(
            filter(Facts {
                candidate_stable: false,
                ..base
            }),
            Filter::Unstable
        );
        assert_eq!(
            filter(Facts {
                candidate_stable: false,
                current_present: false,
                same_minor_patch: true,
                ..base
            }),
            Filter::Admitted
        );
        assert_eq!(
            filter(Facts {
                candidate_stable: false,
                current_stable: false,
                allow_unstable_same_major: true,
                ..base
            }),
            Filter::Admitted
        );
        assert_eq!(
            filter(Facts {
                candidate_stable: false,
                current_stable: false,
                candidate_major: 11,
                allow_unstable_same_major: true,
                ..base
            }),
            Filter::Unstable
        );
        assert_eq!(freshness(100, 99, 1), Some((1, true)));
        assert_eq!(freshness(100, 98, 1), Some((2, false)));
        assert_eq!(freshness(100, 101, 1), None);
    }
}
