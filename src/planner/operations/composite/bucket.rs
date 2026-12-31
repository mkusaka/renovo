//! Pure classification and stable numeric maximum for the reviewed finite
//! source buckets. Independent major releases never enter non-major selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Patch,
    Minor,
    Major,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReviewBucket {
    PatchOnly,
    SharedNonMajor,
    IndependentMajor,
    HeldOutsidePatch,
}
impl ReviewBucket {
    pub(super) fn label(self) -> Option<&'static str> {
        match self {
            Self::PatchOnly => Some("patch-only"),
            Self::SharedNonMajor => Some("non-major"),
            Self::IndependentMajor => Some("major"),
            Self::HeldOutsidePatch => None,
        }
    }
}

pub(super) fn review_bucket(nonmajor: bool, kind: Kind) -> ReviewBucket {
    match (nonmajor, kind) {
        (false, Kind::Patch) => ReviewBucket::PatchOnly,
        (true, Kind::Patch | Kind::Minor) => ReviewBucket::SharedNonMajor,
        (true, Kind::Major) => ReviewBucket::IndependentMajor,
        (false, Kind::Minor | Kind::Major) => ReviewBucket::HeldOutsidePatch,
    }
}

pub(super) type Core = (u64, u64, u64);
/// Caller has already proved both the stable version and bucket eligibility.
/// Lexical equality keeps the already observed member, rather than silently
/// selecting a duplicate evidence row (which the parser also rejects).
pub(super) fn prefer_candidate(current: Option<Core>, candidate: Core) -> bool {
    current.is_none_or(|old| candidate > old)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn patch_and_minor_share_one_nonmajor_bucket_only_under_explicit_mode() {
        assert_eq!(review_bucket(false, Kind::Patch), ReviewBucket::PatchOnly);
        assert_eq!(
            review_bucket(false, Kind::Minor),
            ReviewBucket::HeldOutsidePatch
        );
        assert_eq!(
            review_bucket(false, Kind::Major),
            ReviewBucket::HeldOutsidePatch
        );
        assert_eq!(
            review_bucket(true, Kind::Patch),
            ReviewBucket::SharedNonMajor
        );
        assert_eq!(
            review_bucket(true, Kind::Minor),
            ReviewBucket::SharedNonMajor
        );
        assert_eq!(
            review_bucket(true, Kind::Major),
            ReviewBucket::IndependentMajor
        );
    }
    #[test]
    fn stable_highest_eligible_minor_supersedes_any_patch_independently_of_order() {
        let patch = (1, 0, u64::MAX);
        let minor = (1, 1, 0);
        assert!(prefer_candidate(None, patch));
        assert!(prefer_candidate(None, minor));
        assert!(prefer_candidate(Some(patch), minor));
        assert!(!prefer_candidate(Some(minor), patch));
        assert!(!prefer_candidate(Some(minor), minor));
    }
}
