//! Bind scoped merge observations to exact desired groups and the base ref.
//! Repository-level intent is a restriction on an independently trusted
//! policy, never an approval or an authority to perform a merge.
mod condition;
use crate::Group;
use condition::{Flags, Summary};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const INVALID: &str = "invalid or incomplete group merge intent";
const MAX_GROUPS: usize = 4096;
const MAX_MEMBERS: usize = 4096;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Observation {
    base: String,
    group: String,
    members: Vec<Member>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Member {
    file: String,
    manager: String,
    datasource: String,
    name: String,
    current: String,
    next: String,
    automerge: bool,
    platform_automerge: bool,
    automerge_type: MergeType,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum MergeType {
    Pr,
    Branch,
    PrComment,
    Label,
}

impl Member {
    fn key(&self) -> [&str; 6] {
        [
            &self.file,
            &self.manager,
            &self.datasource,
            &self.name,
            &self.current,
            &self.next,
        ]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeMode {
    PlatformNativePr,
    RenovoManagedPr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeIntentStatus {
    Requested,
    MemberOptOut,
    UnsupportedMode,
    DisabledByTrustedPolicy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MergeIntent {
    pub status: MergeIntentStatus,
    pub mode: Option<MergeMode>,
}

impl MergeIntent {
    pub(super) fn permits(self) -> bool {
        self.status == MergeIntentStatus::Requested
    }
}

fn requested(members: &[Member], trusted: bool) -> Result<MergeIntent, &'static str> {
    let flags = members.iter().map(|member| Flags {
        automerge: member.automerge,
        platform: member.platform_automerge,
        pr: member.automerge_type == MergeType::Pr,
    });
    let mode = |platform| {
        if platform {
            MergeMode::PlatformNativePr
        } else {
            MergeMode::RenovoManagedPr
        }
    };
    // The SCM path observes PRs only. Renovate uses the sorted first
    // upgrade's remaining merge settings; require agreement until that
    // full ordering and other execution modes have been implemented.
    Ok(match condition::summarize(flags, trusted).ok_or(INVALID)? {
        Summary::MemberOptOut => MergeIntent {
            status: MergeIntentStatus::MemberOptOut,
            mode: None,
        },
        Summary::UnsupportedMode => MergeIntent {
            status: MergeIntentStatus::UnsupportedMode,
            mode: None,
        },
        Summary::DisabledByTrustedPolicy { platform } => MergeIntent {
            status: MergeIntentStatus::DisabledByTrustedPolicy,
            mode: Some(mode(platform)),
        },
        Summary::Requested { platform } => MergeIntent {
            status: MergeIntentStatus::Requested,
            mode: Some(mode(platform)),
        },
    })
}

/// An explicit scope must account for every desired group and its exact current
/// and target values once. Omitted, stale, duplicate or foreign group evidence
/// cannot silently fall back to the broad legacy flag.
pub(super) fn validate<'a>(
    base: &str,
    desired: &BTreeMap<&'a str, &Group>,
    observations: &[Observation],
    trusted: bool,
) -> Result<BTreeMap<&'a str, MergeIntent>, String> {
    if observations.len() != desired.len() || observations.len() > MAX_GROUPS {
        return Err(INVALID.into());
    }
    let mut result = BTreeMap::new();
    for observed in observations {
        if observed.base != base {
            return Err(INVALID.into());
        }
        let (&name, group) = desired
            .get_key_value(observed.group.as_str())
            .ok_or(INVALID)?;
        if observed.members.is_empty()
            || observed.members.len() > MAX_MEMBERS
            || observed.members.len() != group.updates.len()
        {
            return Err(INVALID.into());
        }
        let expected: BTreeSet<_> = group.updates.iter().map(super::super::key).collect();
        let actual: BTreeSet<_> = observed.members.iter().map(Member::key).collect();
        // Reject ambiguous duplicate ownership even if the surrounding group
        // structure happens to compare equal. No subset can establish the
        // all-member invariant.
        if expected.len() != group.updates.len()
            || actual.len() != observed.members.len()
            || expected != actual
            || expected
                .iter()
                .flatten()
                .any(|part| part.is_empty() || part.len() > 4096)
            || result
                .insert(name, requested(&observed.members, trusted)?)
                .is_some()
        {
            return Err(INVALID.into());
        }
    }
    if result.keys().ne(desired.keys()) {
        return Err(INVALID.into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn member(auto: bool, platform: bool, kind: MergeType) -> Member {
        Member {
            file: "package.json".into(),
            manager: "npm".into(),
            datasource: "npm".into(),
            name: "tool".into(),
            current: "1.0.0".into(),
            next: "1.1.0".into(),
            automerge: auto,
            platform_automerge: platform,
            automerge_type: kind,
        }
    }

    #[test]
    fn all_three_members_and_the_trusted_flag_are_required() -> Result<(), &'static str> {
        for flags in 0..8u8 {
            let members = (0..3)
                .map(|bit| member(flags & (1 << bit) != 0, false, MergeType::Pr))
                .collect::<Vec<_>>();
            for trusted in [false, true] {
                let intent = requested(&members, trusted)?;
                assert_eq!(intent.permits(), flags == 7 && trusted);
                if flags != 7 {
                    assert_eq!(intent.status, MergeIntentStatus::MemberOptOut);
                }
            }
        }
        assert!(requested(&[], true).is_err());
        Ok(())
    }

    #[test]
    fn mixed_modes_never_request_an_unsupported_merge() -> Result<(), &'static str> {
        for second in [
            member(true, true, MergeType::Pr),
            member(true, false, MergeType::Branch),
            member(true, false, MergeType::PrComment),
            member(true, false, MergeType::Label),
        ] {
            let intent = requested(&[member(true, false, MergeType::Pr), second], true)?;
            assert_eq!(intent.status, MergeIntentStatus::UnsupportedMode);
            assert!(!intent.permits());
        }
        Ok(())
    }
}
