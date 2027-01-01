//! Bind scoped merge observations to exact desired groups and the base ref.
//! Repository-level intent is a restriction on an independently trusted
//! policy, never an approval or an authority to perform a merge.
mod condition;
use crate::{
    Group,
    planner::operations::candidates::{MergeFlags, derive_merge_flags},
};
use condition::{Flags, Summary};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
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

/// The supervisor supplies the exact reviewed bytes for this base. Hashes
/// detect accidental drift; they do not establish provenance or authorization.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Profile {
    base: String,
    config: String,
    manifest: String,
    config_sha256: String,
    manifest_sha256: String,
}

impl Profile {
    pub(super) fn matches_config(&self, config: &str, digest: &str) -> bool {
        self.config == config && self.config_sha256 == digest
    }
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
    requested_flags(flags, trusted)
}

/// Fold already independently derived review flags. No desired group or
/// adapter authorization is manufactured by this read-only projection.
pub(crate) fn reviewed_flags(
    flags: impl IntoIterator<Item = MergeFlags>,
    trusted: bool,
) -> Result<MergeIntent, &'static str> {
    requested_flags(
        flags.into_iter().map(|flags| Flags {
            automerge: flags.automerge,
            platform: flags.platform,
            pr: flags.pr,
        }),
        trusted,
    )
}

fn requested_flags(
    flags: impl IntoIterator<Item = Flags>,
    trusted: bool,
) -> Result<MergeIntent, &'static str> {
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

/// Derive only from an existing complete typed source review. Missing
/// member identities stay absent in the scoped map: the lifecycle's existing
/// source checks hold them, and a scoped map never falls back to broad policy.
pub(super) fn derive_source<'a>(
    desired: &BTreeMap<&'a str, &Group>,
    checked: &crate::planner::operations::composite::original_internal_checks::Reviewed,
    trusted: bool,
) -> Result<BTreeMap<&'a str, MergeIntent>, String> {
    if checked.summary.status != "reviewed_finite_ordinary" || desired.len() > MAX_GROUPS {
        return Err(INVALID.into());
    }
    let mut result = BTreeMap::new();
    for (&name, group) in desired {
        if let Some(flags) = checked.merge_flags_for(group)? {
            result.insert(name, reviewed_flags(flags.iter().copied(), trusted)?);
        }
    }
    Ok(result)
}

/// Derive the merge restrictions from immutable reviewed configuration/data.
/// The group membership and artifact review remain independent prerequisites.
pub(super) fn derive_profile<'a>(
    base: &str,
    desired: &BTreeMap<&'a str, &Group>,
    profile: &Profile,
    trusted: bool,
) -> Result<BTreeMap<&'a str, MergeIntent>, String> {
    let valid_digest = |bytes: &str, expected: &str| {
        bytes.len() <= 1_048_576 && format!("{:x}", Sha256::digest(bytes.as_bytes())) == expected
    };
    if profile.base != base
        || desired.len() > MAX_GROUPS
        || !valid_digest(&profile.config, &profile.config_sha256)
        || !valid_digest(&profile.manifest, &profile.manifest_sha256)
        || desired.values().any(|group| group.updates.is_empty())
    {
        return Err(INVALID.into());
    }
    let flags = derive_merge_flags(
        &profile.config,
        &profile.manifest,
        desired.values().flat_map(|group| group.updates.iter()),
    )
    .map_err(|_| INVALID)?;
    let mut flags = flags.into_iter();
    let mut result = BTreeMap::new();
    for (&name, group) in desired {
        let count = group.updates.len();
        if count > MAX_MEMBERS || flags.len() < count {
            return Err(INVALID.into());
        }
        let members = flags.by_ref().take(count).map(
            |MergeFlags {
                 automerge,
                 platform,
                 pr,
             }| Flags {
                automerge,
                platform,
                pr,
            },
        );
        result.insert(name, requested_flags(members, trusted)?);
    }
    if flags.next().is_some() {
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
