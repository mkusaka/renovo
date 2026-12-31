//! Exact original Pi packageManager candidate review. Verify the old tool
//! and app graph separately; target runtime/tool graph/restore is a future
//! artifact boundary, not implied by a source-ready manifest preview.
mod selection;
use super::super::{
    Coverage, DependencyKey, INVALID, MAX_RELEASES, MAX_SECONDS, Origin, Policy, Profile,
    ReviewBasis, Scope, Source, SourceContext, age, branch_scope, digest, fingerprint, groups,
    intent, ranges,
};
use super::{
    Latest, Response, Versioning, condition, filter_label, rank, source_defaults, source_versioning,
};
use crate::{
    Dependency, Update,
    lockfile::{Strict, pnpm::pins::project_document},
    planner::{document, time::Age, validate_source},
    reconcile::lifecycle::MergeIntent,
};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const SCOPE: &str = "original_pi_package_manager_stage";
const CONFIG_SHA: &str = "a88d1e8e8b83750afa5a7bf69fb8b5cb819a47f466256966a27b085584627144";
const MANIFEST_SHA: &str = "3864c37d38868a1e49d9ab86d046e00d4605e0324539ac5477e3e1a99d6df317";
const LOCK_SHA: &str = "1ee6c4816d2ff778d6e4faf4affa25b909013b6cc821f2e444400203baf7b109";
const CURRENT: &str = "12.26.0";
const DECLARATION: &str = "pnpm@12.26.0";
const URL: &str = "https://github.com/pnpm/pnpm";
const LOCK_PATH: &str = "pnpm-lock.yaml";
const SOURCE_AGE: u64 = 606_600;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    profile: Profile,
    observed: Observed,
    trusted: Trusted,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observed {
    basis: ReviewBasis,
    origin: Origin,
    now: u64,
    declared_runtime: String,
    source: SourceContext,
    response: Response,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Trusted {
    policy: intent::Trusted,
    max_response_age_seconds: u64,
}

impl Observed {
    fn validate(&self) -> Result<(), String> {
        if self.now > MAX_SECONDS || self.declared_runtime != DECLARATION {
            return Err(INVALID.into());
        }
        if let Some(url) = self.source.url() {
            validate_source(url)?;
            if url != URL {
                return Err(INVALID.into());
            }
        }
        if let Response::Observed {
            observed_at,
            latest,
            raw_releases,
        } = &self.response
        {
            if *observed_at > MAX_SECONDS
                || latest.label().is_some_and(|label| label.len() > 256)
                || raw_releases.len() > MAX_RELEASES
            {
                return Err(INVALID.into());
            }
            let mut distinct = BTreeSet::new();
            for release in raw_releases {
                if release.version.len() > 256
                    || release.published.is_some_and(|ts| ts > MAX_SECONDS)
                    || !distinct.insert(release.version.as_str())
                {
                    return Err(INVALID.into());
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
struct OldGraphs {
    documents: usize,
    tool_document_sha256: String,
    application_document_sha256: String,
    tool_lock_version: &'static str,
    application_lock_version: &'static str,
    tool_specifier: &'static str,
    tool_version: &'static str,
    tool_package_records: usize,
    tool_snapshot_records: usize,
    tool_optional_platform_dependencies: usize,
    application_tool_importer_present: bool,
    tool_graph_checked: bool,
    application_graph_checked: bool,
    actual_old_runtime_execution_verified: bool,
}

fn old_graphs(profile: &Profile) -> Result<OldGraphs, String> {
    // This is the exact original Pi manifest and two-document lock, not
    // an arbitrary pnpm lock with tool metadata. Existing direct_ranges
    // validates both the old environment/tool and ordinary app graphs.
    if profile.basis.config_sha256 != CONFIG_SHA
        || profile.basis.manifest_sha256 != MANIFEST_SHA
        || profile.basis.lock_sha256 != LOCK_SHA
        || profile.basis.lock_path != LOCK_PATH
    {
        return Err(INVALID.into());
    }
    let _graph = profile.lock_index()?;
    let Strict(manifest) = serde_json::from_str(&profile.manifest).map_err(|_| INVALID)?;
    let manager = manifest
        .get("packageManager")
        .and_then(Value::as_str)
        .ok_or(INVALID)?;
    if manager != DECLARATION {
        return Err(INVALID.into());
    }
    let raw = profile.lock.strip_prefix("---\n").ok_or(INVALID)?;
    let (tool_doc, app_doc) = raw.split_once("\n---\n").ok_or(INVALID)?;
    let checked_app = project_document(&profile.lock, || Some(manager)).ok_or(INVALID)?;
    if app_doc != checked_app
        || app_doc.contains("\n---\n")
        || tool_doc.contains("\n---\n")
        || !tool_doc.starts_with("lockfileVersion: '9.0'\n")
        || !app_doc.starts_with("lockfileVersion: '9.0'\n")
        || app_doc.contains("\n    packageManagerDependencies:")
    {
        return Err(INVALID.into());
    }
    let (_, tail) = tool_doc.split_once("\n\npackages:\n\n").ok_or(INVALID)?;
    let (packages, snapshots) = tail.split_once("\n\nsnapshots:\n\n").ok_or(INVALID)?;
    let records = |text: &str| {
        text.lines()
            .filter(|line| {
                line.starts_with("  ") && !line.starts_with("    ") && line.ends_with(':')
            })
            .count()
    };
    let (_, platforms) = snapshots
        .split_once("\n  pnpm@12.26.0:\n    optionalDependencies:\n")
        .ok_or(INVALID)?;
    let names = platforms
        .lines()
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>();
    if records(packages) != 17
        || records(snapshots) != 17
        || names.len() != 16
        || names
            .iter()
            .any(|line| !line.starts_with("      '@pnpm/exe.") || !line.ends_with(": 12.26.0"))
    {
        return Err(INVALID.into());
    }
    Ok(OldGraphs {
        documents: 2,
        tool_document_sha256: digest(tool_doc),
        application_document_sha256: digest(app_doc),
        tool_lock_version: "9.0",
        application_lock_version: "9.0",
        tool_specifier: CURRENT,
        tool_version: CURRENT,
        tool_package_records: 17,
        tool_snapshot_records: 17,
        tool_optional_platform_dependencies: 16,
        application_tool_importer_present: false,
        tool_graph_checked: true,
        application_graph_checked: true,
        actual_old_runtime_execution_verified: false,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Patch,
    Minor,
    Major,
}
impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Patch => "patch",
            Self::Minor => "minor",
            Self::Major => "major",
        }
    }
    fn bucket(self) -> branch_scope::BranchBucket {
        match self {
            Self::Major => branch_scope::BranchBucket::Major,
            _ => branch_scope::BranchBucket::NonMajor,
        }
    }
    fn classify(current: &Version, target: &Version) -> Self {
        if current.major != target.major {
            Self::Major
        } else if current.minor != target.minor {
            Self::Minor
        } else {
            Self::Patch
        }
    }
}

#[derive(Debug, Serialize)]
struct PolicyFact {
    kind: Kind,
    effective_age_seconds: u64,
    source_automerge: bool,
    source_platform_automerge: bool,
    source_automerge_type: groups::MergeType,
    group_name: Option<&'static str>,
    coverage: Coverage,
    #[serde(skip)]
    merge: intent::Flags,
}

#[derive(Debug, Serialize)]
struct SourcePolicy {
    versioning: &'static str,
    configured_range_strategy: ranges::Strategy,
    source_range_strategy: ranges::Strategy,
    pre_lookup_coverage: Coverage,
    post_source_coverage: Coverage,
    respect_latest: bool,
    ignore_deprecated: bool,
    ignore_unstable: bool,
    max_major_increment: u64,
    manager_release_age_sync: bool,
    synchronized_manager_age_seconds: Option<u64>,
    candidates: Vec<PolicyFact>,
}

fn checked_policy(
    profile: &Profile,
    dep: &Dependency,
    key: &DependencyKey,
    source: &SourceContext,
) -> Result<Option<SourcePolicy>, String> {
    let policy = Policy::new(profile, Scope::SeparateBuckets)?;
    let pre = policy.catalog.evaluate_raw_pin(
        dep,
        "pnpm",
        "packageManager",
        None,
        Source::Observed(None),
    )?;
    let post =
        policy
            .catalog
            .evaluate_raw_pin(dep, "pnpm", "packageManager", None, source.source())?;
    let (configured, strategy) =
        ranges::decision(&policy.review, &policy.range, dep, "pnpm", "packageManager")?;
    let ignored = policy.review.settings.file_scope(dep).ok_or(INVALID)?;
    if configured != ranges::Strategy::Auto
        || strategy != ranges::Strategy::UpdateLockfile
        || !source_defaults(&pre, configured)
        || !source_defaults(&post, configured)
        || source_versioning(key, &pre) != Some(Versioning::Npm)
        || source_versioning(key, &post) != Some(Versioning::Npm)
        || policy
            .review
            .settings
            .ignore_deps
            .iter()
            .chain(ignored)
            .any(|name| name == "pnpm")
        || !policy.catalog.known_absent_group_identity(&pre)
        || !policy.catalog.known_absent_group_identity(&post)
    {
        return Ok(None);
    }
    // Independent manager-scope source options, not a candidate's policy
    // override or actual pnpm runtime enforcement. The exact Pi raw config
    // leaves the known source manager release-age sync default off.
    let Value::Object(root) = document::parse(&profile.config).map_err(|_| INVALID)? else {
        return Err(INVALID.into());
    };
    if [
        "npm",
        "minimumReleaseAgePackageManager",
        "minimumReleaseAgePackageManagerSync",
    ]
    .iter()
    .any(|k| root.contains_key(*k))
    {
        return Ok(None);
    }
    let mut candidates = Vec::new();
    let cfg = age::validated(&policy.review)?;
    for kind in [Kind::Patch, Kind::Minor, Kind::Major] {
        let cover = policy.catalog.evaluate(
            dep,
            "pnpm",
            "packageManager",
            kind.label(),
            source.source(),
        )?;
        let mut release_age =
            age::Decision::new("npm", "npm", Some("packageManager"), kind.label());
        release_age.apply_named(cfg, dep, "pnpm")?;
        let merge = groups::merge_policy(
            &policy.review,
            &policy.group,
            dep,
            "pnpm",
            Some("packageManager"),
            kind.label(),
        )?;
        let checked_age = |key: &str, seconds: u64| {
            cover.effective.get(key).is_none_or(|v| {
                if v.is_null() {
                    seconds == 0
                } else {
                    serde_json::from_value::<Age>(v.clone()).is_ok_and(|a| a.0 == seconds)
                }
            })
        };
        if !source_defaults(&cover, configured)
            || !policy.catalog.known_absent_group_identity(&cover)
            || !checked_age("minimumReleaseAge", release_age.age_seconds)
            || !checked_age("minimumReleaseAgeBuffer", release_age.buffer_seconds)
            || cover
                .effective
                .get("internalChecksFilter")
                .is_some_and(|v| v.as_str() != Some("strict"))
            || source_versioning(key, &cover) != Some(Versioning::Npm)
            || release_age.effective_seconds != SOURCE_AGE
            || !merge.automerge
            || merge.platform_automerge
            || merge.automerge_type != groups::MergeType::Pr
        {
            return Ok(None);
        }
        let source_auto = merge.automerge;
        let platform = merge.platform_automerge;
        let mode = merge.automerge_type;
        let Some(flags) = intent::Flags::from_coverage(merge, &cover) else {
            return Ok(None);
        };
        candidates.push(PolicyFact {
            kind,
            effective_age_seconds: release_age.effective_seconds,
            source_automerge: source_auto,
            source_platform_automerge: platform,
            source_automerge_type: mode,
            group_name: None,
            coverage: cover,
            merge: flags,
        });
    }
    Ok(Some(SourcePolicy {
        versioning: "npm",
        configured_range_strategy: configured,
        source_range_strategy: strategy,
        pre_lookup_coverage: pre,
        post_source_coverage: post,
        respect_latest: true,
        ignore_deprecated: true,
        ignore_unstable: true,
        max_major_increment: super::MAX_MAJOR_INCREMENT,
        manager_release_age_sync: false,
        synchronized_manager_age_seconds: None,
        candidates,
    }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    HeldUnobservedResponse,
    HeldUnobservedSource,
    HeldUnobservedLatest,
    HeldFutureResponse,
    HeldStaleResponse,
    HeldUnsupportedReleaseLabel,
    HeldEmptyRawResponse,
    HeldUnsupportedPolicy,
    HeldAdmittedPrerelease,
    Reviewed,
}

#[derive(Debug, Serialize)]
struct Candidate {
    version: String,
    published: Option<u64>,
    deprecated: Option<bool>,
    source_stable: Option<bool>,
    filter_status: &'static str,
    kind: Option<Kind>,
    age_seconds: Option<u64>,
    pending: Option<bool>,
}

#[derive(Clone, Debug, Serialize)]
struct Proposal {
    kind: Kind,
    bucket: branch_scope::BranchBucket,
    source_branch_name: String,
    group_name: Option<&'static str>,
    group_slug: Option<&'static str>,
    current_value: &'static str,
    target_version: String,
    source_new_value: String,
    source_lockfile_update: bool,
    pending: bool,
    pending_versions: Vec<String>,
    source_automerge: bool,
    source_platform_automerge: bool,
    source_automerge_type: groups::MergeType,
    minimum_group_size: usize,
    merge_preview: Option<MergeIntent>,
    manifest_preview: String,
    manifest_preview_sha256: String,
    lock_path: &'static str,
    source_target_runtime_constraint: String,
    target_runtime_verified: bool,
    target_runtime_authorized: bool,
    target_tool_graph_verified: bool,
    target_application_graph_verified: bool,
    artifact_complete: bool,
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
    old_graphs: OldGraphs,
    root_policy: intent::Quota,
    status: Status,
    finite_source_package_manager_scope_complete: bool,
    source_status: &'static str,
    source_url: Option<String>,
    response_observed_at: Option<u64>,
    response_age_seconds: Option<u64>,
    latest_status: &'static str,
    latest_version: Option<String>,
    current_declaration: &'static str,
    source_extraction_locked_version: Option<String>,
    source_lookup_current: Option<&'static str>,
    current_release_observed: Option<bool>,
    policy: Option<SourcePolicy>,
    candidates: Vec<Candidate>,
    proposals: Vec<Proposal>,
    ordinary_branch_collisions_checked: bool,
    actual_target_runtime_verified: bool,
    actual_target_graph_verified: bool,
    full_config_supported: bool,
    full_repository_plan: bool,
    registry_availability_verified: bool,
    artifact_complete: bool,
    executable: bool,
    outside_review: [&'static str; 4],
}

fn proposal(
    profile: &Profile,
    dep: &Dependency,
    policy: &SourcePolicy,
    trusted: &intent::Trusted,
    candidates: &[Candidate],
    bucket: &[(Version, usize)],
) -> Result<Option<Proposal>, String> {
    let pending = bucket
        .iter()
        .map(|(_, index)| candidates[*index].pending.ok_or(INVALID))
        .collect::<Result<Vec<_>, _>>()?;
    let Some((chosen, winner_pending)) = selection::select(&pending) else {
        return Ok(None);
    };
    let (rank, index) = &bucket[chosen];
    let target = &candidates[*index];
    let kind = target.kind.ok_or(INVALID)?;
    let fact = policy
        .candidates
        .iter()
        .find(|f| f.kind == kind)
        .ok_or(INVALID)?;
    let branch =
        branch_scope::render(kind.bucket(), "pnpm", None, None, rank.major).ok_or(INVALID)?;
    let alternatives = bucket
        .iter()
        .enumerate()
        .filter(|(index, _)| {
            selection::pending_alternative(chosen, winner_pending, *index, pending[*index])
        })
        .map(|(_, (_, index))| candidates[*index].version.clone())
        .collect();
    // Existing literal provider edits an in-memory manifest only. Verify
    // that no semantic member apart from the exact packageManager changed.
    let preview = crate::providers::edit(
        &profile.manifest,
        &Update {
            dep: dep.clone(),
            next: target.version.clone(),
        },
    )?;
    let Strict(mut expected) = serde_json::from_str(&profile.manifest).map_err(|_| INVALID)?;
    expected["packageManager"] = json!(format!("pnpm@{}", target.version));
    let Strict(actual) = serde_json::from_str(&preview).map_err(|_| INVALID)?;
    if actual != expected {
        return Err(INVALID.into());
    }
    Ok(Some(Proposal {
        kind,
        bucket: kind.bucket(),
        source_branch_name: branch.branch_name,
        group_name: None,
        group_slug: None,
        current_value: CURRENT,
        target_version: target.version.clone(),
        source_new_value: target.version.clone(),
        source_lockfile_update: false,
        pending: winner_pending,
        pending_versions: alternatives,
        source_automerge: fact.source_automerge,
        source_platform_automerge: fact.source_platform_automerge,
        source_automerge_type: fact.source_automerge_type,
        minimum_group_size: 1,
        merge_preview: if winner_pending {
            None
        } else {
            Some(trusted.action_group_merge_review([fact.merge.merge_flags()])?)
        },
        manifest_preview_sha256: digest(&preview),
        manifest_preview: preview,
        lock_path: LOCK_PATH,
        source_target_runtime_constraint: target.version.clone(),
        target_runtime_verified: false,
        target_runtime_authorized: false,
        target_tool_graph_verified: false,
        target_application_graph_verified: false,
        artifact_complete: false,
        executable: false,
    }))
}

pub fn inspect(mut request: Request) -> Result<Report, String> {
    let profile = &request.profile;
    if request.schema != 1
        || request.observed.basis != profile.basis
        || request.trusted.policy.basis != profile.basis
        || request.trusted.max_response_age_seconds > MAX_SECONDS
    {
        return Err(INVALID.into());
    }
    let graphs = old_graphs(profile)?;
    request.observed.validate()?;
    request.trusted.policy.normalize(profile)?;
    let dep = Dependency {
        file: "package.json".into(),
        manager: "npm".into(),
        datasource: "npm".into(),
        name: "pnpm".into(),
        current: CURRENT.into(),
    };
    let key = DependencyKey {
        dep_type: "packageManager",
        dep_name: "pnpm".into(),
        dependency: dep.clone(),
    };
    let observation_sha256 = fingerprint(&request.observed)?;
    let trusted_sha256 = fingerprint(&request.trusted)?;
    let identity_sha256 =
        fingerprint(&(&profile.basis, &observation_sha256, &trusted_sha256, SCOPE))?;
    let mut report = Report {
        schema: 1,
        basis: profile.basis.clone(),
        observation_sha256,
        trusted_sha256,
        identity_sha256,
        origin: request.observed.origin,
        now: request.observed.now,
        scope: SCOPE,
        old_graphs: graphs,
        root_policy: intent::quota(profile, &request.trusted.policy)?,
        status: Status::HeldUnobservedResponse,
        finite_source_package_manager_scope_complete: false,
        source_status: request.observed.source.status(),
        source_url: request.observed.source.url().map(str::to_owned),
        response_observed_at: None,
        response_age_seconds: None,
        latest_status: "unobserved",
        latest_version: None,
        current_declaration: DECLARATION,
        source_extraction_locked_version: None,
        source_lookup_current: None,
        current_release_observed: None,
        policy: None,
        candidates: Vec::new(),
        proposals: Vec::new(),
        ordinary_branch_collisions_checked: false,
        actual_target_runtime_verified: false,
        actual_target_graph_verified: false,
        full_config_supported: false,
        full_repository_plan: false,
        registry_availability_verified: false,
        artifact_complete: false,
        executable: false,
        outside_review: [
            "ordinary_membership_and_branch_collisions",
            "target_pnpm_runtime_archive_receipt_and_execution",
            "target_tool_and_application_lock_graph_regeneration",
            "artifact_validation_and_provider_authority",
        ],
    };
    let Response::Observed {
        observed_at,
        latest,
        raw_releases,
    } = &request.observed.response
    else {
        return Ok(report);
    };
    report.response_observed_at = Some(*observed_at);
    report.latest_status = latest.status();
    report.latest_version = latest.label().map(str::to_owned);
    let Some((response_age, fresh)) = condition::freshness(
        request.observed.now,
        *observed_at,
        request.trusted.max_response_age_seconds,
    ) else {
        report.status = Status::HeldFutureResponse;
        return Ok(report);
    };
    report.response_age_seconds = Some(response_age);
    if !fresh {
        report.status = Status::HeldStaleResponse;
        return Ok(report);
    }
    if request.observed.source.url() != Some(URL) {
        report.status = Status::HeldUnobservedSource;
        return Ok(report);
    }
    if matches!(latest, Latest::Unobserved) {
        report.status = Status::HeldUnobservedLatest;
        return Ok(report);
    }
    if raw_releases.is_empty() {
        report.status = Status::HeldEmptyRawResponse;
        return Ok(report);
    }
    let latest_rank = match latest.label() {
        None => None,
        Some(label) => match rank(label) {
            Some(v) => Some(v),
            None => {
                report.status = Status::HeldUnsupportedReleaseLabel;
                return Ok(report);
            }
        },
    };
    let Some(ranks) = raw_releases
        .iter()
        .map(|r| rank(&r.version))
        .collect::<Option<Vec<_>>>()
    else {
        report.status = Status::HeldUnsupportedReleaseLabel;
        return Ok(report);
    };
    let Some(policy) = checked_policy(profile, &dep, &key, &request.observed.source)? else {
        report.status = Status::HeldUnsupportedPolicy;
        return Ok(report);
    };
    report.policy = Some(policy);
    let policy = report.policy.as_ref().ok_or(INVALID)?;
    // The exact source tool declaration has no ordinary extracted locked
    // version; npm's exact literal current remains the current even when
    // its release row is absent from this finite observed response.
    let current = Version::parse(CURRENT).map_err(|_| INVALID)?;
    report.source_lookup_current = Some(CURRENT);
    let current_release = ranks
        .iter()
        .position(|rank| rank == &current)
        .and_then(|index| raw_releases.get(index));
    report.current_release_observed = Some(current_release.is_some());
    let current_stable = current_release
        .is_some_and(|r| Versioning::Npm.stable(&current, r.source_stable, request.observed.now));
    let latest_cap = latest_rank
        .as_ref()
        .is_some_and(|latest| &current <= latest);
    let mut nonmajor = Vec::new();
    let mut major = Vec::new();
    let mut admitted_prerelease = false;
    for (i, (release, target)) in raw_releases.iter().zip(&ranks).enumerate() {
        let filtered = condition::filter(condition::Facts {
            target_newer: target > &current,
            current_present: current_release.is_some(),
            current_deprecated: current_release.is_some_and(|r| r.deprecated == Some(true)),
            candidate_deprecated: release.deprecated == Some(true),
            current_major: current.major,
            candidate_major: target.major,
            max_major_increment: super::MAX_MAJOR_INCREMENT,
            latest_cap_applies: latest_cap,
            candidate_above_latest: latest_rank.as_ref().is_some_and(|latest| target > latest),
            current_stable,
            candidate_stable: Versioning::Npm.stable(
                target,
                release.source_stable,
                request.observed.now,
            ),
            same_minor_patch: current.minor == target.minor && current.patch == target.patch,
            allow_unstable_same_major: false,
        });
        let mut candidate = Candidate {
            version: release.version.clone(),
            published: release.published,
            deprecated: release.deprecated,
            source_stable: release.source_stable,
            filter_status: filter_label(filtered),
            kind: None,
            age_seconds: None,
            pending: None,
        };
        if filtered == condition::Filter::Admitted {
            if !target.pre.is_empty() {
                admitted_prerelease = true;
            } else {
                let kind = Kind::classify(&current, target);
                let fact = policy
                    .candidates
                    .iter()
                    .find(|p| p.kind == kind)
                    .ok_or(INVALID)?;
                candidate.kind = Some(kind);
                candidate.age_seconds = Some(fact.effective_age_seconds);
                candidate.pending = Some(super::super::condition::age_pending(
                    request.observed.now,
                    release.published,
                    fact.effective_age_seconds,
                ));
                if kind == Kind::Major {
                    major.push((target.clone(), i));
                } else {
                    nonmajor.push((target.clone(), i));
                }
            }
        }
        report.candidates.push(candidate);
    }
    if admitted_prerelease {
        report.status = Status::HeldAdmittedPrerelease;
        return Ok(report);
    }
    for bucket in [&mut nonmajor, &mut major] {
        bucket.sort_unstable_by(|a, b| a.0.cmp(&b.0));
        if let Some(proposal) = proposal(
            profile,
            &dep,
            policy,
            &request.trusted.policy,
            &report.candidates,
            bucket,
        )? {
            report.proposals.push(proposal);
        }
    }
    report.status = Status::Reviewed;
    report.finite_source_package_manager_scope_complete = true;
    Ok(report)
}

pub(in crate::planner::operations::composite) fn inspect_joint(
    profile: Profile,
    origin: Origin,
    now: u64,
    source: SourceContext,
    response: Response,
    policy: intent::Trusted,
    max_response_age_seconds: u64,
) -> Result<Report, String> {
    let observed = Observed {
        basis: profile.basis.clone(),
        origin,
        now,
        declared_runtime: DECLARATION.into(),
        source,
        response,
    };
    inspect(Request {
        schema: 1,
        profile,
        observed,
        trusted: Trusted {
            policy,
            max_response_age_seconds,
        },
    })
}

impl Report {
    pub(in crate::planner::operations::composite) fn into_joint(
        self,
    ) -> super::super::joint_source::model::Stage {
        use super::super::joint_source::model::{Member, Stage};
        Stage {
            lane: "package_manager",
            complete: self.finite_source_package_manager_scope_complete,
            flattened: self
                .proposals
                .into_iter()
                .map(|p| Member {
                    manager: "npm",
                    file: "package.json".into(),
                    dep_type: Some("packageManager".into()),
                    name: Some("pnpm".into()),
                    kind: p.kind.label(),
                    bucket: Some(match p.bucket {
                        branch_scope::BranchBucket::Major => "major",
                        branch_scope::BranchBucket::NonMajor => "non-major",
                    }),
                    current_value: Some(p.current_value.into()),
                    current_version: Some(p.current_value.into()),
                    current_digest: None,
                    release: Some(p.target_version),
                    value: Some(p.source_new_value),
                    digest: None,
                    pending: p.pending,
                    pending_versions: p.pending_versions,
                    lockfile_update: p.source_lockfile_update,
                    source_is_bump: false,
                    source_branch_name: p.source_branch_name,
                    source_group_name: p.group_name.map(str::to_owned),
                    source_group_slug: p.group_slug.map(str::to_owned),
                    source_file_replace_position: None,
                    source_automerge: p.source_automerge,
                    source_platform_automerge: p.source_platform_automerge,
                    source_automerge_type: p.source_automerge_type,
                    source_minimum_group_size: p.minimum_group_size,
                })
                .collect(),
        }
    }
}

impl Report {
    pub(in crate::planner::operations::composite) fn full_tree_facts(
        &self,
    ) -> Vec<super::super::complete_tree_candidate::RootFact> {
        vec![super::super::complete_tree_candidate::RootFact {
            dep_type: "packageManager",
            name: "pnpm".into(),
            source_current: self.source_lookup_current.map(str::to_owned),
            source_skip_reason: None,
            complete: self.finite_source_package_manager_scope_complete,
        }]
    }
}

/// Reuse the same verified source ready/pending bucket selection for other
/// exact source version lanes, returning indices only.
pub(in crate::planner::operations::composite) fn source_bucket_selection(
    pending: &[bool],
) -> Option<(usize, bool, Vec<usize>)> {
    let (chosen, winner_pending) = selection::select(pending)?;
    let alternatives = pending
        .iter()
        .enumerate()
        .filter_map(|(index, &p)| {
            selection::pending_alternative(chosen, winner_pending, index, p).then_some(index)
        })
        .collect();
    Some((chosen, winner_pending, alternatives))
}
