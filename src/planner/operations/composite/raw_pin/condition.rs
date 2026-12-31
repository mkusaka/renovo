//! Pure source-stage operations for the restricted canonical stable caret
//! lane. No repository bytes, release metadata, authorization or execution.
pub(super) type Core = (u64, u64, u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Patch,
    Minor,
    Major,
}
impl Kind {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Patch => "patch",
            Self::Minor => "minor",
            Self::Major => "major",
        }
    }
}

/// Source pin lookup takes a sole satisfying release before considering the
/// installed lock; otherwise pin falls back to the verified locked version.
pub(super) fn lookup_current(locked: Core, satisfying: impl IntoIterator<Item = Core>) -> Core {
    let mut versions = satisfying.into_iter();
    let first = versions.next();
    match (first, versions.next()) {
        (Some(only), None) => only,
        _ => locked,
    }
}

/// The pinned source classifies by equality, not by ordering. Filtering is
/// separate; a raw lookup-current conflict may therefore change the final
/// type computed from the actual installed version.
pub(super) fn kind(current: Core, target: Core) -> Kind {
    if current.0 != target.0 {
        Kind::Major
    } else if current.1 != target.1 {
        Kind::Minor
    } else {
        Kind::Patch
    }
}

/// Source replace-caret arithmetic on the actual installed current, rather
/// than the manifest floor or the separately resolved lookup current. It
/// may preserve the actual lock, return the target, or normalize trailing
/// components after advancing the leading nonzero position.
pub(super) fn replacement_floor(installed: Core, target: Core) -> Core {
    let old = [installed.0, installed.1, installed.2];
    let new = [target.0, target.1, target.2];
    let mut result = [0; 3];
    let mut leading_zero = true;
    let mut replace = false;
    for i in 0..3 {
        let leading = leading_zero && (old[i] != 0 || new[i] != 0);
        if leading {
            leading_zero = false;
        }
        if leading && new[i] > old[i] {
            replace = true;
        }
        if !replace && new[i] < old[i] {
            return target;
        }
        if leading {
            result[i] = new[i];
        }
    }
    if replace {
        (result[0], result[1], result[2])
    } else {
        installed
    }
}

/// Sorted ascending source bucket. Highest eligible wins; if every release
/// is pending, retain the latest with the distinct pending flag. Candidate
/// metadata and bucket admission are already bound by the caller.
pub(super) fn select_bucket(candidates: &[(Core, bool)]) -> Option<(usize, bool)> {
    candidates
        .iter()
        .rposition(|(_, pending)| !*pending)
        .map(|index| (index, false))
        .or_else(|| candidates.len().checked_sub(1).map(|index| (index, true)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pin_conflict_and_source_replace_floor_are_distinct() {
        let locked = (26, 6, 12);
        assert_eq!(lookup_current(locked, [(26, 6, 11)]), (26, 6, 11));
        assert_eq!(lookup_current(locked, [(26, 6, 13)]), (26, 6, 13));
        assert_eq!(lookup_current(locked, []), locked);
        assert_eq!(lookup_current(locked, [(26, 6, 11), (26, 6, 13)]), locked);
        assert_eq!(replacement_floor(locked, (26, 6, 13)), locked);
        assert_eq!(replacement_floor(locked, (26, 7, 0)), (26, 7, 0));
        assert_eq!(replacement_floor((1, 11, 0), (1, 12, 0)), (1, 11, 0));
        assert_eq!(replacement_floor((0, 0, 47), (0, 0, 48)), (0, 0, 48));
        assert_eq!(replacement_floor((1, 2, 3), (2, 4, 5)), (2, 0, 0));
        assert_eq!(replacement_floor((0, 2, 3), (0, 3, 5)), (0, 3, 0));
    }
    #[test]
    fn source_pending_bucket_fallback_retains_distinct_state() {
        let older = (1, 2, 3);
        let newer = (1, 3, 0);
        assert_eq!(select_bucket(&[]), None);
        assert_eq!(
            select_bucket(&[(older, false), (newer, true)]),
            Some((0, false))
        );
        assert_eq!(
            select_bucket(&[(older, true), (newer, true)]),
            Some((1, true))
        );
        assert_eq!(
            select_bucket(&[(older, true), (newer, false)]),
            Some((1, false))
        );
        assert_eq!(kind(older, newer), Kind::Minor);
        assert_eq!(kind(newer, older), Kind::Minor);
    }
}
