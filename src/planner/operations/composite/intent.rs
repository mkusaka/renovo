//! Derive operation previews from the very same selected candidate identities.
//! No repository configuration, caller report or preview grants authority.
mod condition;
use super::{
    Chosen, Coverage, INVALID, Profile, ReviewBasis, Scope, branch_scope, fingerprint, nullable,
    stable,
};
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

#[derive(Clone, Deserialize, Serialize)]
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
    pub(super) fn maintenance_runtime(&self) -> (&'static str, &str) {
        let family = match self.runtime {
            Runtime::YarnClassic => "yarn_classic",
            Runtime::Pnpm => "pnpm",
        };
        (family, &self.runtime_version)
    }

    pub(super) fn maintenance_option_in_trusted_policy(&self, name: &str) -> bool {
        name == "yarnDedupeHighest"
            && self.runtime == Runtime::YarnClassic
            && self.allowed_options.iter().any(|allowed| allowed == name)
    }

    pub(super) fn action_group_merge_review(
        &self,
        flags: impl IntoIterator<Item = MergeFlags>,
    ) -> Result<MergeIntent, String> {
        reviewed_flags(flags, self.automerge).map_err(str::to_owned)
    }

    pub(super) fn maintenance_merge_review(
        &self,
        policy: &groups::MergePolicy,
    ) -> Result<MergeIntent, String> {
        // Maintenance has a branch-level requested policy, not a fabricated
        // dependency member, candidate update or authority to merge anything.
        reviewed_flags(
            [MergeFlags {
                automerge: policy.automerge,
                platform: policy.platform_automerge,
                pr: policy.automerge_type == groups::MergeType::Pr,
            }],
            self.automerge,
        )
        .map_err(str::to_owned)
    }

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
    pub(super) fn merge_flags(self) -> MergeFlags {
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

pub(super) enum GroupIdentity {
    Legacy {
        name: String,
        slug: String,
    },
    Rendered {
        bucket: branch_scope::BranchBucket,
        branch_name: String,
        hold: Option<&'static str>,
    },
}

#[derive(Debug, Serialize)]
struct BranchReview {
    bucket: branch_scope::BranchBucket,
    branch_name: String,
    candidate_group_name: Option<String>,
    presentation_group_name: Option<String>,
    source_group_slug: Option<String>,
    identity_hold: Option<&'static str>,
    finite_branch_identity_complete: bool,
    first_member: Option<String>,
    minimum_group_size: Option<usize>,
    source_dashboard_approval: Option<bool>,
    source_dashboard_pr_approval: Option<bool>,
    source_automerge_all_members: Option<bool>,
    source_first_member_platform_automerge: Option<bool>,
    source_first_member_automerge_type: Option<groups::MergeType>,
    operation_order_hold: Option<&'static str>,
}

// Existing reviewed_group sorting retains a paired @types rule regardless
// of group label. Source branch rendering uses that special order only for
// an ungrouped type pair. Keep this difference explicit rather than feed an
// unreviewed named-type pair to table/operation composition.
fn paired_types(members: &[Chosen]) -> bool {
    let Some(first) = members.first() else {
        return false;
    };
    let base = first
        .key
        .declaration
        .dep_name
        .strip_prefix("@types/")
        .unwrap_or(&first.key.declaration.dep_name);
    members.len() > 1
        && members
            .iter()
            .any(|row| row.key.declaration.dep_name.starts_with("@types/"))
        && members.iter().all(|row| {
            row.key
                .declaration
                .dep_name
                .strip_prefix("@types/")
                .unwrap_or(&row.key.declaration.dep_name)
                == base
        })
}

#[derive(Debug, Serialize)]
pub(super) struct GroupReport {
    identity_sha256: String,
    group: Group,
    effective_group_slug: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    branch_review: Option<BranchReview>,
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
    review_hashes: (&str, &str, Scope),
    identity_kind: GroupIdentity,
    mut members: Vec<Chosen>,
    scope_complete: bool,
) -> Result<GroupReport, String> {
    // Internal identities, not caller-provided target updates or a review of
    // a separately supplied group. The existing preview validators receive
    // the exact same group, previous values, target values and raw profile.
    members.sort_by(|a, b| a.key.declaration.dep_name.cmp(&b.key.declaration.dep_name));
    let all_flags = members.iter().all(|row| row.merge.is_some());
    let (name, slug, branch_review) = match identity_kind {
        GroupIdentity::Legacy { name, slug } => (name, Some(slug), None),
        GroupIdentity::Rendered {
            bucket,
            branch_name,
            hold,
        } => {
            let first = members.first().ok_or(INVALID)?;
            let branch = first.branch.as_ref().ok_or(INVALID)?;
            if branch.bucket != bucket || branch.branch_name != branch_name {
                return Err(INVALID.into());
            }
            let refs = members
                .iter()
                .map(|row| row.branch.as_ref().ok_or(INVALID))
                .collect::<Result<Vec<_>, _>>()?;
            let checked_hold = hold.or_else(|| branch_scope::membership_reason(&refs));
            let identity_checked = checked_hold.is_none();
            let complete = branch_scope::finite_membership_complete(
                scope_complete,
                identity_checked,
                members.len(),
            );
            let candidate_group_name = identity_checked
                .then(|| branch.candidate_group_name.clone())
                .flatten();
            let group_slug = identity_checked
                .then(|| branch.source_group_slug.clone())
                .flatten();
            let order_hold = (candidate_group_name.is_some() && paired_types(&members))
                .then_some("named_types_pair_table_order_unreviewed");
            let info = BranchReview {
                bucket,
                branch_name: branch_name.clone(),
                candidate_group_name: candidate_group_name.clone(),
                presentation_group_name: if complete && members.len() > 1 {
                    candidate_group_name
                } else {
                    None
                },
                source_group_slug: group_slug.clone(),
                identity_hold: checked_hold,
                finite_branch_identity_complete: complete,
                first_member: complete.then(|| first.key.declaration.dep_name.clone()),
                minimum_group_size: complete.then_some(1),
                source_dashboard_approval: complete.then_some(false),
                source_dashboard_pr_approval: complete.then_some(false),
                source_automerge_all_members: (complete && all_flags)
                    .then(|| members.iter().all(|m| m.merge.is_some_and(|f| f.automerge))),
                source_first_member_platform_automerge: if complete && all_flags {
                    first.merge.map(|f| f.platform)
                } else {
                    None
                },
                source_first_member_automerge_type: if complete && all_flags {
                    first.merge.map(|f| f.automerge_type)
                } else {
                    None
                },
                operation_order_hold: order_hold,
            };
            (branch_name, group_slug, Some(info))
        }
    };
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
    let mut identity = json!({
        "basis": profile.basis,
        "observation_sha256": review_hashes.0,
        "trusted_sha256": review_hashes.1,
        "group": group,
        "effective_slug": slug,
        "members": members,
    });
    // Preserve the original patch-only fingerprint format. Changing the
    // reviewed selection scope must never reuse that identity.
    if review_hashes.2 != Scope::Patch {
        identity["scope"] = json!(review_hashes.2);
    }
    if let Some(branch) = &branch_review {
        identity["branch_review"] = json!(branch);
    }
    let identity_sha256 = fingerprint(&identity)?;
    let operations_checked = members.iter().all(|row| row.operations_checked)
        && branch_review.as_ref().is_none_or(|branch| {
            branch.finite_branch_identity_complete && branch.operation_order_hold.is_none()
        });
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
    let complete = branch_review.as_ref().map_or_else(
        || condition::complete_for_review(scope_complete, members.len()),
        |branch| branch.finite_branch_identity_complete,
    );
    // Even positive fold results are requested-intent previews for this
    // finite slice. They are never an SCM status, approval or permission.
    let may_preview = if let Some(branch) = &branch_review {
        branch_scope::operation_preview(
            scope_complete,
            branch.identity_hold.is_none(),
            members.len(),
            operations_checked,
        )
    } else {
        condition::operation_preview(scope_complete, members.len(), operations_checked)
    };
    let merge_preview = may_preview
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
        branch_review,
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
