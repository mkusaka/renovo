//! Source range current with no independently installed/locked version.
//! Unlike ordinary direct/PM exact lanes, never manufacture a locked
//! fallback from a sibling package or runtime constraint.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    Minimum,
    Maximum,
}

pub(super) fn unlocked_current<T: Ord + Clone>(
    choice: Choice,
    latest_in_range: Option<&T>,
    rows: &[(T, bool, bool)], // rank, matches range, deprecated
) -> Option<T> {
    for prefer_non_deprecated in [true, false] {
        let matching = || {
            rows.iter().filter(|(_, matches, deprecated)| {
                *matches && (!prefer_non_deprecated || !*deprecated)
            })
        };
        let mut iter = matching();
        if let (Some((only, _, _)), None) = (iter.next(), iter.next()) {
            return Some(only.clone());
        }
        let bounded = matching()
            .map(|(rank, _, _)| rank)
            .filter(|rank| latest_in_range.is_none_or(|latest| *rank <= latest));
        let selected = match choice {
            Choice::Minimum => bounded.min(),
            Choice::Maximum => bounded.max(),
        };
        if let Some(selected) = selected {
            return Some(selected.clone());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_no_lock_current_uses_source_range_only() {
        assert_eq!(unlocked_current::<u64>(Choice::Minimum, None, &[]), None);
        assert_eq!(
            unlocked_current(Choice::Maximum, Some(&1), &[(2, true, false)]),
            Some(2)
        );
        let rows = [
            (1, true, false),
            (2, true, false),
            (3, true, true),
            (4, false, false),
        ];
        assert_eq!(unlocked_current(Choice::Minimum, None, &rows), Some(1));
        assert_eq!(unlocked_current(Choice::Maximum, None, &rows), Some(2));
        assert_eq!(unlocked_current(Choice::Maximum, Some(&1), &rows), Some(1));
        assert_eq!(
            unlocked_current(Choice::Maximum, None, &[(1, true, true), (2, true, true)]),
            Some(2)
        );
        assert_eq!(unlocked_current(Choice::Minimum, Some(&0), &rows), None);
        assert_eq!(
            unlocked_current(Choice::Minimum, None, &[(1, false, false)]),
            None
        );
    }
}
