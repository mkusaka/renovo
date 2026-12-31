//! Same-basis proposal/branch/schedule review for the two exact original raw
//! full best-practices profiles. No fake dependency, release, Group or Update,
//! and no refresh, provider operation or real merge authority.
mod condition;
use self::condition::{RuleClass, rule_class, synchronized_age};
use super::{
    Catalog, INVALID, MAX_SECONDS, Origin, Profile, ReviewBasis, fingerprint, groups, intent,
};
use crate::{
    planner::{document, maintenance, time::Age},
    reconcile::lifecycle::MergeIntent,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

const SOURCE_BRANCH: &str = "renovate/lock-file-maintenance";
const MANAGER_FLOOR_SECONDS: u64 = 3 * 86400;
const SOURCE_SCHEDULE: [&str; 1] = ["* 0-3 * * 1"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    profile: Profile,
    observed: Clock,
    trusted: intent::Trusted,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Clock {
    basis: ReviewBasis,
    origin: Origin,
    now: u64,
}

#[derive(Debug, Default, PartialEq, Eq, Serialize)]
struct RuleNonMatch {
    missing_identity: usize,
    other_literal_manager: usize,
    distinct_lockfile_update: usize,
    unresolved: Vec<usize>,
}

const ABSENT_FIELDS: [&str; 6] = [
    "matchDatasources",
    "matchPackageNames",
    "matchDepNames",
    "matchDepTypes",
    "matchSourceUrls",
    "matchCurrentValue",
];

/// The exact source defaults have no dependency identity in this stage.
/// Only matcher behaviors independently checked by the pinned source oracle
/// establish a mismatch. In particular, do not evaluate arbitrary JSONata or
/// interpret a negated/glob manager expression as a literal other manager.
fn classify(rule: &Map<String, Value>) -> RuleClass {
    let missing_identity = ABSENT_FIELDS.iter().any(|key| rule.contains_key(*key));
    let other_literal_manager = rule
        .get("matchManagers")
        .and_then(Value::as_array)
        .is_some_and(|items| {
            !items.is_empty()
                && items.iter().all(|item| {
                    item.as_str().is_some_and(|name| {
                        !name.is_empty()
                            && name != "npm"
                            && name.bytes().all(|b| {
                                b.is_ascii_lowercase()
                                    || b.is_ascii_digit()
                                    || b == b'.'
                                    || b == b'-'
                            })
                    })
                })
        });
    // A repository-wide lock refresh has isLockFileMaintenance, not an
    // update of one locked dependency. The source treats these separately.
    let distinct_lockfile_update =
        rule.get("matchJsonata") == Some(&json!(["isLockfileUpdate = true"]));
    rule_class(
        missing_identity,
        other_literal_manager,
        distinct_lockfile_update,
    )
}

fn partition(rows: &[Value]) -> Result<RuleNonMatch, String> {
    let mut result = RuleNonMatch::default();
    for (index, row) in rows.iter().enumerate() {
        match classify(row.as_object().ok_or(INVALID)?) {
            RuleClass::MissingIdentity => result.missing_identity += 1,
            RuleClass::OtherLiteralManager => result.other_literal_manager += 1,
            RuleClass::DistinctLockfileUpdate => result.distinct_lockfile_update += 1,
            RuleClass::Unresolved => result.unresolved.push(index),
        }
    }
    if !result.unresolved.is_empty() {
        return Err(INVALID.into());
    }
    Ok(result)
}

#[derive(Debug, Serialize)]
struct AgeIntent {
    configured_minimum_age_seconds: u64,
    manager_floor_seconds: u64,
    manager_sync: bool,
    synchronized_minimum_age_seconds: Option<u64>,
    actual_manager_age_enforced: Option<bool>,
    actual_manager_enforcement_verified: bool,
}

#[derive(Debug, Serialize)]
struct OptionIntent {
    name: String,
    intersects_trusted_policy: bool,
    maintenance_worker_verified: bool,
    executable: bool,
}

#[derive(Debug, Serialize)]
struct Proposal {
    branch_name: &'static str,
    manager: &'static str,
    package_file: &'static str,
    update_type: &'static str,
    is_lock_file_maintenance: bool,
    dependency_name: Option<String>,
    datasource: Option<String>,
    new_value: Option<String>,
    new_version: Option<String>,
    candidate_group: Option<String>,
    presentation_group: Option<String>,
    source_schedule: [&'static str; 1],
    source_timezone: &'static str,
    schedule_window: maintenance::Window,
    source_update_not_scheduled: bool,
    source_recreate_when: &'static str,
    source_automerge: bool,
    source_platform_automerge: bool,
    source_automerge_type: groups::MergeType,
    source_dashboard_approval: bool,
    source_pr_approval: bool,
    // This is a requested intent on the source branch, not a live PR result.
    merge_preview: MergeIntent,
    age: AgeIntent,
    post_update_options: Vec<OptionIntent>,
    lock_path: String,
    runtime: String,
    runtime_version: String,
    existing_branch_state_observed: bool,
    ordinary_branch_collisions_checked: bool,
    executable: bool,
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    basis: ReviewBasis,
    observation_sha256: String,
    trusted_sha256: String,
    identity_sha256: String,
    origin: Origin,
    now: u64,
    scope: &'static str,
    finite_maintenance_policy_complete: bool,
    source_proposal: bool,
    matched_package_rule_count_first_pass: usize,
    matched_package_rule_count_second_pass: usize,
    package_rule_non_matches: RuleNonMatch,
    old_lock_graph_checked: bool,
    inventory: maintenance::Inventory,
    root_policy: intent::Quota,
    proposal: Proposal,
    full_config_supported: bool,
    full_repository_plan: bool,
    registry_availability_verified: bool,
    artifact_complete: bool,
    executable: bool,
    outside_review: [&'static str; 6],
}

fn root_policy(config: &Map<String, Value>) -> Result<groups::MergePolicy, String> {
    let read = |key: &str, fallback: bool| {
        config
            .get(key)
            .map_or(Some(fallback), Value::as_bool)
            .ok_or(INVALID)
    };
    let automerge_type = match config.get("automergeType") {
        None => groups::MergeType::Pr,
        Some(value) if value.as_str() == Some("pr") => groups::MergeType::Pr,
        _ => return Err(INVALID.into()),
    };
    Ok(groups::MergePolicy {
        automerge: read("automerge", false)?,
        platform_automerge: read("platformAutomerge", true)?,
        automerge_type,
    })
}

/// Review the exact same raw source/clock/trusted context as a complete-tree
/// candidate. No separate caller-provided profile can drift this operation.
pub(super) fn review_same_source(
    profile: &Profile,
    origin: Origin,
    now: u64,
    trusted: &intent::Trusted,
) -> Result<Report, String> {
    inspect(Request {
        schema: 1,
        profile: profile.clone(),
        observed: Clock {
            basis: profile.basis.clone(),
            origin,
            now,
        },
        trusted: trusted.clone(),
    })
}

pub fn inspect(mut request: Request) -> Result<Report, String> {
    let profile = &request.profile;
    if request.schema != 1
        || request.observed.basis != profile.basis
        || request.trusted.basis != profile.basis
        || request.observed.now > MAX_SECONDS
    {
        return Err(INVALID.into());
    }
    // Same raw profile / rules / manifest / lock / recommended-catalog binding
    // as the ordinary and pin-stage inspectors, with no release catalog.
    let _lock = profile.lock_index()?;
    let catalog_rows = Catalog::verified_rows(&profile.config, &profile.rules)?;
    if super::coverage::original_lock_path(&profile.basis.config_sha256)
        != Some(profile.basis.lock_path.as_str())
    {
        return Err(INVALID.into());
    }
    request.trusted.normalize(profile)?;
    let coverage = partition(&catalog_rows)?;
    let Value::Object(root) = document::parse(&profile.config).map_err(|_| INVALID)? else {
        return Err(INVALID.into());
    };
    // The two exact pinned configs have no override at these independent
    // branch/manager defaults. Re-check before deriving the raw-root effects.
    if [
        "lockFileMaintenance",
        "npm",
        "timezone",
        "branchName",
        "branchTopic",
        "branchPrefix",
        "additionalBranchPrefix",
        "group",
        "groupName",
        "groupSlug",
        "dependencyDashboardApproval",
        "prCreation",
        "updateNotScheduled",
        "recreateWhen",
        "minimumReleaseAgePackageManager",
        "minimumReleaseAgePackageManagerSync",
    ]
    .iter()
    .any(|key| root.contains_key(*key))
    {
        return Err(INVALID.into());
    }
    let facts = maintenance::inspect_targets(
        json!({"schema":1,"config":profile.config,"files":{"package.json":profile.manifest,(&profile.basis.lock_path):profile.lock}})
            .to_string()
            .as_bytes(),
        request.observed.now,
    )?;
    if !facts.npm_maintenance_intent
        || !matches!(
            (&facts.inventory, profile.basis.lock_path.as_str()),
            (maintenance::Inventory::Yarn, "yarn.lock")
                | (maintenance::Inventory::Pnpm, "pnpm-lock.yaml")
        )
        || facts.maintenance_window == maintenance::Window::Disabled
    {
        return Err(INVALID.into());
    }
    let root_merge = root_policy(&root)?;
    let root_policy = intent::quota(profile, &request.trusted)?;
    let source_age = root.get("minimumReleaseAge").cloned().ok_or(INVALID)?;
    let minimum_age = serde_json::from_value::<Age>(source_age)
        .map_err(|_| INVALID)?
        .0;
    let (runtime, runtime_version) = request.trusted.maintenance_runtime();
    let mut options = Vec::new();
    if let Some(raw_options) = root.get("postUpdateOptions") {
        let rows = raw_options.as_array().ok_or(INVALID)?;
        for option in rows {
            let name = option.as_str().ok_or(INVALID)?;
            if name != "yarnDedupeHighest" || runtime != "yarn_classic" || !options.is_empty() {
                return Err(INVALID.into());
            }
            options.push(OptionIntent {
                name: name.into(),
                intersects_trusted_policy: request
                    .trusted
                    .maintenance_option_in_trusted_policy(name),
                maintenance_worker_verified: false,
                executable: false,
            });
        }
    }
    let observation_sha256 = fingerprint(&request.observed)?;
    let trusted_sha256 = fingerprint(&request.trusted)?;
    let proposal = Proposal {
        branch_name: SOURCE_BRANCH,
        manager: "npm",
        package_file: "package.json",
        update_type: "lockFileMaintenance",
        is_lock_file_maintenance: true,
        dependency_name: None,
        datasource: None,
        new_value: None,
        new_version: None,
        candidate_group: None,
        presentation_group: None,
        source_schedule: SOURCE_SCHEDULE,
        source_timezone: "UTC",
        schedule_window: facts.maintenance_window,
        source_update_not_scheduled: true,
        source_recreate_when: "always",
        source_automerge: root_merge.automerge,
        source_platform_automerge: root_merge.platform_automerge,
        source_automerge_type: root_merge.automerge_type,
        source_dashboard_approval: false,
        source_pr_approval: false,
        merge_preview: request.trusted.maintenance_merge_review(&root_merge)?,
        age: AgeIntent {
            configured_minimum_age_seconds: minimum_age,
            manager_floor_seconds: MANAGER_FLOOR_SECONDS,
            manager_sync: false,
            synchronized_minimum_age_seconds: synchronized_age(
                false,
                minimum_age,
                MANAGER_FLOOR_SECONDS,
            ),
            actual_manager_age_enforced: None,
            actual_manager_enforcement_verified: false,
        },
        post_update_options: options,
        lock_path: profile.basis.lock_path.clone(),
        runtime: runtime.into(),
        runtime_version: runtime_version.into(),
        existing_branch_state_observed: false,
        ordinary_branch_collisions_checked: false,
        executable: false,
    };
    let identity_sha256 = fingerprint(&json!({
        "scope":"maintenance_branch",
        "basis":profile.basis,
        "observation_sha256":observation_sha256,
        "trusted_sha256":trusted_sha256,
        "proposal":proposal,
    }))?;
    Ok(Report {
        schema: 1,
        basis: profile.basis.clone(),
        observation_sha256,
        trusted_sha256,
        identity_sha256,
        origin: request.observed.origin,
        now: request.observed.now,
        scope: "maintenance_branch",
        finite_maintenance_policy_complete: true,
        source_proposal: true,
        matched_package_rule_count_first_pass: 0,
        matched_package_rule_count_second_pass: 0,
        package_rule_non_matches: coverage,
        old_lock_graph_checked: true,
        inventory: facts.inventory,
        root_policy,
        proposal,
        full_config_supported: false,
        full_repository_plan: false,
        registry_availability_verified: false,
        artifact_complete: false,
        executable: false,
        outside_review: [
            "ordinary_plan_and_branch_collisions",
            "workspace_or_multiple_lockfile_maintenance",
            "lock_refresh_artifact",
            "actual_package_manager_release_age_enforcement",
            "existing_branch_pr_dashboard_approval_rebase_state",
            "provider_and_worker_execution",
        ],
    })
}

pub(super) fn inspect_joint(
    profile: Profile,
    origin: Origin,
    now: u64,
    trusted: intent::Trusted,
) -> Result<Report, String> {
    let observed = Clock {
        basis: profile.basis.clone(),
        origin,
        now,
    };
    inspect(Request {
        schema: 1,
        profile,
        observed,
        trusted,
    })
}

impl Report {
    pub(super) fn into_joint(self) -> super::joint_source::model::Stage {
        use super::joint_source::model::{Member, Stage};
        let p = self.proposal;
        let flattened = if self.source_proposal {
            vec![Member {
                manager: p.manager,
                file: p.package_file.into(),
                dep_type: None,
                name: None,
                kind: p.update_type,
                bucket: None,
                current_value: None,
                current_version: None,
                current_digest: None,
                release: None,
                value: None,
                digest: None,
                pending: false,
                pending_versions: vec![],
                lockfile_update: false,
                source_is_bump: false,
                source_branch_name: p.branch_name.into(),
                source_group_name: p.candidate_group,
                source_group_slug: None,
                source_file_replace_position: None,
                source_automerge: p.source_automerge,
                source_platform_automerge: p.source_platform_automerge,
                source_automerge_type: p.source_automerge_type,
                source_minimum_group_size: 1,
            }]
        } else {
            vec![]
        };
        Stage {
            lane: "maintenance",
            complete: self.finite_maintenance_policy_complete,
            flattened,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maintenance_known_non_match_is_not_an_ordinary_package_match() {
        let classify_value = |v: Value| classify(v.as_object().unwrap());
        for key in ABSENT_FIELDS {
            assert_eq!(
                classify_value(json!({(key):["*"]})),
                RuleClass::MissingIdentity
            );
        }
        assert_eq!(
            classify_value(json!({"matchManagers":["gradle","github-actions","custom.regex"]})),
            RuleClass::OtherLiteralManager
        );
        for name in ["npm", "*", "!npm", "n?m", "/npm/", "NPM", ""] {
            assert_eq!(
                classify_value(json!({"matchManagers":[name]})),
                RuleClass::Unresolved
            );
        }
        assert_eq!(
            classify_value(json!({"matchJsonata":["isLockfileUpdate = true"]})),
            RuleClass::DistinctLockfileUpdate
        );
        assert_eq!(
            classify_value(json!({"matchJsonata":["isLockFileMaintenance = true"]})),
            RuleClass::Unresolved
        );
        assert!(partition(&[json!({"matchManagers":["npm"],"automerge":true})]).is_err());
    }
}
