//! Derive operation previews from the very same selected candidate identities.
//! No repository configuration, caller report or preview grants authority.
mod condition;
use super::{Chosen, Coverage, INVALID, Profile, ReviewBasis, fingerprint, nullable, stable};
use crate::{
    Group,
    planner::operations::{
        POST_UPDATE, candidates::MergeFlags, commit_table, groups, limits, post_update,
    },
    reconcile::lifecycle::{MergeIntent, remaining, reviewed_flags},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Runtime {
    YarnClassic,
    Pnpm,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Trusted {
    pub(super) basis: ReviewBasis,
    automerge: bool,
    runtime: Runtime,
    runtime_version: String,
    allowed_options: Vec<String>,
    dashboard: bool,
    approval_required: bool,
    concurrent_limit: usize,
    hourly_limit: usize,
    #[serde(deserialize_with = "nullable")]
    open_prs: Option<usize>,
    #[serde(deserialize_with = "nullable")]
    created_this_hour: Option<usize>,
}

impl Trusted {
    pub(super) fn normalize(&mut self, profile: &Profile) -> Result<(), String> {
        let version = stable(&self.runtime_version).ok_or(INVALID)?;
        if self.allowed_options.len() > POST_UPDATE.len()
            || !match self.runtime {
                Runtime::YarnClassic => {
                    version.major == 1 && profile.basis.lock_path == "yarn.lock"
                }
                Runtime::Pnpm => version.major >= 9 && profile.basis.lock_path == "pnpm-lock.yaml",
            }
        {
            return Err(INVALID.into());
        }
        self.allowed_options.sort();
        if self
            .allowed_options
            .iter()
            .any(|s| !POST_UPDATE.contains(&s.as_str()))
            || self
                .allowed_options
                .windows(2)
                .any(|pair| pair[0] == pair[1])
        {
            return Err(INVALID.into());
        }
        let crate::lockfile::Strict(manifest) =
            serde_json::from_str(&profile.manifest).map_err(|_| INVALID)?;
        if let Some(manager) = manifest.get("packageManager") {
            let family = match self.runtime {
                Runtime::YarnClassic => "yarn",
                Runtime::Pnpm => "pnpm",
            };
            if manager.as_str().and_then(|value| value.split_once('@'))
                != Some((family, self.runtime_version.as_str()))
            {
                return Err(INVALID.into());
            }
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Serialize)]
pub(super) struct Flags {
    automerge: bool,
    platform: bool,
    automerge_type: groups::MergeType,
}

impl Flags {
    pub(super) fn from_coverage(value: groups::MergePolicy, cover: &Coverage) -> Option<Self> {
        let get = |key| cover.effective.get(key);
        if get("automerge").is_some_and(|v| v.as_bool() != Some(value.automerge))
            || get("platformAutomerge")
                .is_some_and(|v| v.as_bool() != Some(value.platform_automerge))
            || get("automergeType").is_some_and(|v| *v != json!(value.automerge_type))
            || cover.operation_uncertain()
        {
            return None;
        }
        Some(Self {
            automerge: value.automerge,
            platform: value.platform_automerge,
            automerge_type: value.automerge_type,
        })
    }
    fn merge_flags(self) -> MergeFlags {
        MergeFlags {
            automerge: self.automerge,
            platform: self.platform,
            pr: self.automerge_type == groups::MergeType::Pr,
        }
    }
}

#[derive(Debug, Serialize)]
pub(super) struct Quota {
    repository_concurrent_limit: usize,
    repository_hourly_limit: usize,
    trusted_concurrent_limit: usize,
    trusted_hourly_limit: usize,
    open_prs: Option<usize>,
    created_this_hour: Option<usize>,
    remaining_prs: Option<usize>,
    room_for_one: Option<bool>,
    dashboard_display_intent: bool,
    approval_required: bool,
    approval_conflict: bool,
    executable: bool,
}

pub(super) fn quota(profile: &Profile, trusted: &Trusted) -> Result<Quota, String> {
    let repository = limits::lifecycle_policy(&profile.config)?;
    let concurrent_unlimited = repository.concurrent == 0 && trusted.concurrent_limit == 0;
    let hourly_unlimited = repository.hourly == 0 && trusted.hourly_limit == 0;
    let concurrent = if concurrent_unlimited {
        Some(usize::MAX)
    } else {
        trusted.open_prs.map(|used| {
            remaining(repository.concurrent, used).min(remaining(trusted.concurrent_limit, used))
        })
    };
    let hourly = if hourly_unlimited {
        Some(usize::MAX)
    } else {
        trusted.created_this_hour.map(|used| {
            remaining(repository.hourly, used).min(remaining(trusted.hourly_limit, used))
        })
    };
    let capacity = concurrent.zip(hourly).map(|(a, b)| a.min(b));
    let dashboard = trusted.dashboard && repository.dashboard;
    let approval = trusted.approval_required || repository.approval;
    Ok(Quota {
        repository_concurrent_limit: repository.concurrent,
        repository_hourly_limit: repository.hourly,
        trusted_concurrent_limit: trusted.concurrent_limit,
        trusted_hourly_limit: trusted.hourly_limit,
        open_prs: trusted.open_prs,
        created_this_hour: trusted.created_this_hour,
        remaining_prs: capacity.filter(|_| !(concurrent_unlimited && hourly_unlimited)),
        room_for_one: capacity.map(|n| n > 0),
        dashboard_display_intent: dashboard,
        approval_required: approval,
        approval_conflict: approval && !dashboard,
        executable: false,
    })
}

#[derive(Debug, Serialize)]
pub(super) struct GroupReport {
    identity_sha256: String,
    group: Group,
    effective_group_slug: String,
    members: Vec<Chosen>,
    finite_membership_complete: bool,
    branch_identity_complete: bool,
    merge_preview: Option<MergeIntent>,
    operational_effects_checked: bool,
    known_members_commit_table: Option<commit_table::Report>,
    known_members_post_update: Option<post_update::Report>,
    artifact_complete: bool,
    executable: bool,
}

pub(super) fn compose(
    profile: &Profile,
    trusted: &Trusted,
    review_hashes: (&str, &str),
    name: String,
    slug: String,
    mut members: Vec<Chosen>,
    scope_complete: bool,
) -> Result<GroupReport, String> {
    // Internal identities, not caller-provided target updates or a review of
    // a separately supplied group. The existing preview validators receive
    // the exact same group, previous values, target values and raw profile.
    members.sort_by(|a, b| a.key.declaration.dep_name.cmp(&b.key.declaration.dep_name));
    let group = Group {
        name,
        updates: members.iter().map(|row| row.update.clone()).collect(),
    };
    let scope = json!({
        "schema": 1,
        "base": profile.basis.base,
        "profile": {
            "base": profile.basis.base,
            "config": profile.config,
            "config_sha256": profile.basis.config_sha256,
            "manifest": profile.manifest,
            "manifest_sha256": profile.basis.manifest_sha256,
        },
        "group": group,
        "observed": {
            "base": profile.basis.base,
            "group": group.name,
            "members": members.iter().map(|row|json!({
                "update":row.update,
                "current_version":row.key.locked_version,
                "new_version":row.key.target,
            })).collect::<Vec<Value>>(),
        }
    });
    let identity_sha256 = fingerprint(&json!({
        "basis": profile.basis,
        "observation_sha256": review_hashes.0,
        "trusted_sha256": review_hashes.1,
        "group": group,
        "effective_slug": slug,
        "members": members,
    }))?;
    let operations_checked = members.iter().all(|row| row.operations_checked);
    let table_request: commit_table::Request =
        serde_json::from_value(scope.clone()).map_err(|_| INVALID)?;
    let table = operations_checked
        .then(|| commit_table::preview(table_request))
        .transpose()?;
    let option_request: post_update::Request = serde_json::from_value(json!({
        "scope": scope,
        "lock": {
            "base": profile.basis.base,
            "path": profile.basis.lock_path,
            "contents": profile.lock,
            "sha256": profile.basis.lock_sha256,
        },
        "trusted": {
            "base": profile.basis.base,
            "runtime": trusted.runtime,
            "runtime_version": trusted.runtime_version,
            "allowed_options": trusted.allowed_options,
        },
    }))
    .map_err(|_| INVALID)?;
    let options = operations_checked
        .then(|| post_update::inspect(option_request))
        .transpose()?;
    let complete = condition::complete_for_review(scope_complete, members.len());
    // Even positive fold results are requested-intent previews for this
    // finite slice. They are never an SCM status, approval or permission.
    let merge_preview =
        condition::operation_preview(scope_complete, members.len(), operations_checked)
            .then(|| {
                reviewed_flags(
                    members
                        .iter()
                        .filter_map(|row| row.merge.map(Flags::merge_flags)),
                    trusted.automerge,
                )
            })
            .transpose()?;
    Ok(GroupReport {
        identity_sha256,
        group,
        effective_group_slug: slug,
        members,
        finite_membership_complete: complete,
        branch_identity_complete: false,
        merge_preview,
        operational_effects_checked: operations_checked,
        known_members_commit_table: table,
        known_members_post_update: options,
        artifact_complete: false,
        executable: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(config: &str) -> Profile {
        let basis = ReviewBasis {
            base: "a".repeat(40),
            config_sha256: String::new(),
            manifest_sha256: String::new(),
            lock_path: "yarn.lock".into(),
            lock_sha256: String::new(),
            rules_sha256: String::new(),
            recommended_groups_sha256: String::new(),
        };
        Profile {
            basis,
            config: config.into(),
            manifest: "{}".into(),
            lock: String::new(),
            rules: String::new(),
            recommended_groups: String::new(),
        }
    }
    fn trusted(profile: &Profile) -> Trusted {
        Trusted {
            basis: profile.basis.clone(),
            automerge: true,
            runtime: Runtime::YarnClassic,
            runtime_version: "1.22.22".into(),
            allowed_options: Vec::new(),
            dashboard: true,
            approval_required: false,
            concurrent_limit: 3,
            hourly_limit: 1,
            open_prs: Some(2),
            created_this_hour: Some(0),
        }
    }
    #[test]
    fn repository_limits_cannot_lift_independent_capacity_or_erase_approval() -> Result<(), String>
    {
        let profile = profile(
            "{extends:['config:best-practices'],prConcurrentLimit:0,prHourlyLimit:0,dependencyDashboard:false}",
        );
        let mut trusted = trusted(&profile);
        let room = quota(&profile, &trusted)?;
        assert_eq!(room.remaining_prs, Some(1));
        assert_eq!(room.room_for_one, Some(true));
        trusted.open_prs = Some(3);
        assert_eq!(quota(&profile, &trusted)?.room_for_one, Some(false));
        trusted.open_prs = None;
        assert_eq!(quota(&profile, &trusted)?.room_for_one, None);
        trusted.approval_required = true;
        let held = quota(&profile, &trusted)?;
        assert!(
            held.approval_required
                && held.approval_conflict
                && !held.dashboard_display_intent
                && !held.executable
        );
        Ok(())
    }
}
