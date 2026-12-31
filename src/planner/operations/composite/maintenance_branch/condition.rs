//! Pure conservative rule-match partition and optional manager age intent.
//! The caller establishes the exact maintenance stage and trusted rule facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RuleClass {
    MissingIdentity,
    OtherLiteralManager,
    DistinctLockfileUpdate,
    Unresolved,
}

pub(super) fn rule_class(
    missing_identity: bool,
    other_literal_manager: bool,
    distinct: bool,
) -> RuleClass {
    if missing_identity {
        RuleClass::MissingIdentity
    } else if other_literal_manager {
        RuleClass::OtherLiteralManager
    } else if distinct {
        RuleClass::DistinctLockfileUpdate
    } else {
        RuleClass::Unresolved
    }
}

/// Source lock-maintenance configured age and manager floor. This is not the
/// manager's own settings or enforcement, and does not cover security updates.
pub(super) fn synchronized_age(
    sync: bool,
    configured_seconds: u64,
    manager_floor_seconds: u64,
) -> Option<u64> {
    sync.then(|| configured_seconds.max(manager_floor_seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partition_precedence_and_sync_off_not_zero() {
        for bits in 0u8..8 {
            let class = rule_class(bits & 1 != 0, bits & 2 != 0, bits & 4 != 0);
            assert_eq!(
                class,
                [
                    RuleClass::Unresolved,
                    RuleClass::MissingIdentity,
                    RuleClass::OtherLiteralManager,
                    RuleClass::MissingIdentity,
                    RuleClass::DistinctLockfileUpdate,
                    RuleClass::MissingIdentity,
                    RuleClass::OtherLiteralManager,
                    RuleClass::MissingIdentity
                ][usize::from(bits)]
            );
        }
        assert_eq!(synchronized_age(false, u64::MAX, 0), None);
        assert_eq!(synchronized_age(true, 0, 0), Some(0));
        assert_eq!(synchronized_age(true, 3, 7), Some(7));
        assert_eq!(synchronized_age(true, u64::MAX, 7), Some(u64::MAX));
    }
}
