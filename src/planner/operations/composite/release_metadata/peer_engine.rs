//! Exact original wildcard-peer and Node engine candidate review.
//! The sibling package graph is evidence of the actual source identity,
//! never a peer installed version. No runtime invocation or write authority.
mod current;
use super::super::{
    Coverage, INVALID, MAX_RELEASES, MAX_SECONDS, Origin, Policy, Profile, ReviewBasis, Scope,
    Source, SourceContext, age, branch_scope, digest, fingerprint, groups, intent, ranges,
};
use super::{
    FilterPolicy, Latest, Response, Versioning, condition, filter_label, rank, source_defaults,
};
use crate::{
    Dependency,
    lockfile::{Strict, npm::range},
    planner::{time::Age, validate_source},
    reconcile::lifecycle::MergeIntent,
};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;
const SCOPE: &str = "original_wildcard_peer_and_node_engine_stage";
const AGE: u64 = 606_600;
const ESLINT: [&str; 3] = [
    "9a16a24865f516ff47967a64f5f88487c2df97275cc5fc310ac7b7c92aa6776a",
    "0697774c75c657374d276ae2e3dd4b8ee545683e362007e06a91bbb4f9dc3c39",
    "9bfba30f87e5f143462e93e410acfe07ede705aaeb50aef67e587a6ee63af7ad",
];
const PI: [&str; 3] = [
    "a88d1e8e8b83750afa5a7bf69fb8b5cb819a47f466256966a27b085584627144",
    "3864c37d38868a1e49d9ab86d046e00d4605e0324539ac5477e3e1a99d6df317",
    "1ee6c4816d2ff778d6e4faf4affa25b909013b6cc821f2e444400203baf7b109",
];
#[derive(Clone, Copy)]
struct Spec {
    name: &'static str,
    sibling: Option<&'static str>,
    url: &'static str,
    configured: ranges::Strategy,
    strategy: ranges::Strategy,
}
impl Spec {
    fn engine(self) -> bool {
        self.sibling.is_none()
    }
    fn dep_type(self) -> &'static str {
        if self.engine() {
            "engines"
        } else {
            "peerDependencies"
        }
    }
    fn datasource(self) -> &'static str {
        if self.engine() { "node-version" } else { "npm" }
    }
    fn declaration(self) -> &'static str {
        if self.engine() { ">=22.18.0" } else { "*" }
    }
    fn versioning(self) -> Versioning {
        if self.engine() {
            Versioning::Node
        } else {
            Versioning::Npm
        }
    }
    fn rank(self, label: &str) -> Option<Version> {
        rank(if self.engine() {
            label.strip_prefix('v')?
        } else {
            label
        })
    }
}
const ESLINT_SPECS: [Spec; 3] = [
    Spec {
        name: "@typescript-eslint/parser",
        sibling: Some("4.25.0"),
        url: "https://github.com/typescript-eslint/typescript-eslint",
        configured: ranges::Strategy::Bump,
        strategy: ranges::Strategy::Bump,
    },
    Spec {
        name: "eslint",
        sibling: Some("7.27.0"),
        url: "https://github.com/eslint/eslint",
        configured: ranges::Strategy::Bump,
        strategy: ranges::Strategy::Bump,
    },
    Spec {
        name: "typescript",
        sibling: Some("4.2.4"),
        url: "https://github.com/Microsoft/TypeScript",
        configured: ranges::Strategy::Bump,
        strategy: ranges::Strategy::Bump,
    },
];
const PI_SPECS: [Spec; 2] = [
    Spec {
        name: "@earendil-works/pi-coding-agent",
        sibling: Some("1.11.0"),
        url: "https://github.com/earendil-works/pi",
        configured: ranges::Strategy::Auto,
        strategy: ranges::Strategy::Widen,
    },
    Spec {
        name: "node",
        sibling: None,
        url: "https://github.com/nodejs/node",
        configured: ranges::Strategy::Auto,
        strategy: ranges::Strategy::UpdateLockfile,
    },
];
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
    declarations: Vec<Declaration>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Declaration {
    dep_type: String,
    dep_name: String,
    declared_value: String,
    #[serde(deserialize_with = "super::nullable")]
    sibling_source_current: Option<String>,
    source: SourceContext,
    now: u64,
    response: Response,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Trusted {
    policy: intent::Trusted,
    max_response_age_seconds: u64,
}
#[derive(Debug, Serialize)]
struct Candidate {
    version: String,
    published: Option<u64>,
    deprecated: Option<bool>,
    source_stable: Option<bool>,
    stable_under_source_versioning: bool,
    filter_status: &'static str,
    source_new_value: Option<String>,
}
#[derive(Debug, Serialize)]
struct Proposal {
    kind: &'static str,
    bucket: branch_scope::BranchBucket,
    source_branch_name: String,
    group_name: Option<&'static str>,
    group_slug: Option<&'static str>,
    minimum_group_size: usize,
    candidate_coverage: Coverage,
    current_value: String,
    target_version: String,
    source_new_value: String,
    source_target_runtime_constraint: String,
    source_lockfile_update: bool,
    pending: bool,
    pending_versions: Vec<String>,
    effective_age_seconds: u64,
    source_automerge: bool,
    source_platform_automerge: bool,
    source_automerge_type: groups::MergeType,
    merge_preview: Option<MergeIntent>,
    manifest_preview: String,
    manifest_preview_sha256: String,
    lock_path: String,
    actual_target_runtime_verified: bool,
    target_runtime_authorized: bool,
    artifact_complete: bool,
    executable: bool,
}
#[derive(Debug, Serialize)]
struct Row {
    dep_type: &'static str,
    dep_name: &'static str,
    declared_value: &'static str,
    datasource: &'static str,
    sibling_source_current: Option<&'static str>,
    extracted_locked_version: Option<String>,
    source_status: &'static str,
    source_url: Option<String>,
    now: Option<u64>,
    status: &'static str,
    response_observed_at: Option<u64>,
    response_age_seconds: Option<u64>,
    latest_status: &'static str,
    latest_version: Option<String>,
    source_lookup_current: Option<String>,
    source_skip_reason: Option<&'static str>,
    policy: Option<FilterPolicy>,
    candidates: Vec<Candidate>,
    proposals: Vec<Proposal>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    basis: ReviewBasis,
    origin: Origin,
    scope: &'static str,
    observation_sha256: String,
    trusted_sha256: String,
    identity_sha256: String,
    root_policy: intent::Quota,
    rows: Vec<Row>,
    finite_source_peer_engine_scope_complete: bool,
    independent_declaration_observation_clocks: bool,
    old_graph_checked: bool,
    sibling_is_peer_runtime_version: bool,
    actual_runtime_version_verified: bool,
    actual_target_graph_verified: bool,
    ordinary_branch_collisions_checked: bool,
    full_config_supported: bool,
    full_repository_plan: bool,
    registry_availability_verified: bool,
    artifact_complete: bool,
    executable: bool,
}
fn specs(profile: &Profile) -> Result<&'static [Spec], String> {
    let basis = &profile.basis;
    let hashes = [
        basis.config_sha256.as_str(),
        basis.manifest_sha256.as_str(),
        basis.lock_sha256.as_str(),
    ];
    let selected: &[Spec] = match (hashes, basis.lock_path.as_str()) {
        (ESLINT, "yarn.lock") => &ESLINT_SPECS,
        (PI, "pnpm-lock.yaml") => &PI_SPECS,
        _ => return Err(INVALID.into()),
    };
    let graph = profile.lock_index()?;
    let Strict(manifest) = serde_json::from_str(&profile.manifest).map_err(|_| INVALID)?;
    let count = |key: &str| {
        manifest
            .get(key)
            .and_then(Value::as_object)
            .map_or(0, serde_json::Map::len)
    };
    if count("peerDependencies") + count("engines") != selected.len() {
        return Err(INVALID.into());
    }
    for spec in selected {
        if manifest[spec.dep_type()][spec.name].as_str() != Some(spec.declaration()) {
            return Err(INVALID.into());
        }
        if let Some(expected) = spec.sibling {
            let sibling = ["dependencies", "devDependencies"]
                .into_iter()
                .filter_map(|k| manifest[k][spec.name].as_str())
                .collect::<Vec<_>>();
            let [req] = sibling.as_slice() else {
                return Err(INVALID.into());
            };
            let actual = graph
                .label(spec.name, req)
                .or_else(|| super::super::stable(req).map(|_| *req));
            if actual != Some(expected) {
                return Err(INVALID.into());
            }
        }
    }
    Ok(selected)
}
fn checked_policy(
    profile: &Profile,
    spec: Spec,
    dep: &Dependency,
    source: &SourceContext,
) -> Result<Option<FilterPolicy>, String> {
    let policy = Policy::new(profile, Scope::SeparateBuckets)?;
    let pre = policy.catalog.evaluate_raw_pin(
        dep,
        spec.name,
        spec.dep_type(),
        None,
        Source::Observed(None),
    )?;
    let post =
        policy
            .catalog
            .evaluate_raw_pin(dep, spec.name, spec.dep_type(), None, source.source())?;
    let (configured, strategy) = ranges::decision(
        &policy.review,
        &policy.range,
        dep,
        spec.name,
        spec.dep_type(),
    )?;
    if (configured, strategy) != (spec.configured, spec.strategy)
        || !source_defaults(&pre, configured)
        || !source_defaults(&post, configured)
        || pre.effective.contains_key("versioning")
        || post.effective.contains_key("versioning")
    {
        return Ok(None);
    }
    let ignored = policy.review.settings.file_scope(dep).ok_or(INVALID)?;
    if policy
        .review
        .settings
        .ignore_deps
        .iter()
        .chain(ignored)
        .any(|n| n == spec.name)
    {
        return Ok(None);
    }
    Ok(Some(FilterPolicy {
        versioning: spec.versioning(),
        configured_range_strategy: configured,
        range_strategy: strategy,
        respect_latest: true,
        ignore_deprecated: true,
        ignore_unstable: true,
        max_major_increment: super::MAX_MAJOR_INCREMENT,
        pre_lookup_coverage: pre,
        post_source_coverage: post,
    }))
}
fn engine_proposal(
    profile: &Profile,
    dep: &Dependency,
    source: &SourceContext,
    now: u64,
    current: &Version,
    candidate: &Candidate,
    trusted: &intent::Trusted,
) -> Result<Option<Proposal>, String> {
    let target = rank(candidate.version.strip_prefix('v').ok_or(INVALID)?).ok_or(INVALID)?;
    // Only the measured original source's same-major prerelease fallback
    // belongs to this finite lane. Other advancing engine modes are held.
    if target.major != current.major || target.minor == current.minor || target.pre.is_empty() {
        return Ok(None);
    }
    let kind = "minor";
    let policy = Policy::new(profile, Scope::SeparateBuckets)?;
    let cover = policy
        .catalog
        .evaluate(dep, "node", "engines", kind, source.source())?;
    let checked_age = |k: &str, s: u64| {
        cover.effective.get(k).is_none_or(|v| {
            if v.is_null() {
                s == 0
            } else {
                serde_json::from_value::<Age>(v.clone()).is_ok_and(|a| a.0 == s)
            }
        })
    };
    let mut age = age::Decision::new("npm", "node-version", Some("engines"), kind);
    age.apply_named(age::validated(&policy.review)?, dep, "node")?;
    let merge = groups::merge_policy(
        &policy.review,
        &policy.group,
        dep,
        "node",
        Some("engines"),
        kind,
    )?;
    if !source_defaults(&cover, ranges::Strategy::Auto)
        || !policy.catalog.known_absent_group_identity(&cover)
        || cover.effective.contains_key("versioning")
        || !checked_age("minimumReleaseAge", age.age_seconds)
        || !checked_age("minimumReleaseAgeBuffer", age.buffer_seconds)
        || cover
            .effective
            .get("internalChecksFilter")
            .is_some_and(|v| v.as_str() != Some("strict"))
        || age.effective_seconds != AGE
        || !merge.automerge
        || merge.platform_automerge
        || merge.automerge_type != groups::MergeType::Pr
    {
        return Ok(None);
    }
    let Some(flags) = intent::Flags::from_coverage(merge, &cover) else {
        return Ok(None);
    };
    let value = candidate.source_new_value.as_ref().ok_or(INVALID)?;
    let old = "\">=22.18.0\"";
    if profile.manifest.matches(old).count() != 1 {
        return Err(INVALID.into());
    }
    let preview = profile.manifest.replacen(old, &format!("\"{value}\""), 1);
    let Strict(mut expected) = serde_json::from_str(&profile.manifest).map_err(|_| INVALID)?;
    expected["engines"]["node"] = json!(value);
    let Strict(actual) = serde_json::from_str(&preview).map_err(|_| INVALID)?;
    if actual != expected {
        return Err(INVALID.into());
    }
    let bucket = branch_scope::BranchBucket::NonMajor;
    let branch = branch_scope::render(bucket, "node", None, None, target.major).ok_or(INVALID)?;
    let pending = super::super::condition::age_pending(now, candidate.published, AGE);
    Ok(Some(Proposal {
        kind,
        bucket,
        source_branch_name: branch.branch_name,
        group_name: None,
        group_slug: None,
        minimum_group_size: 1,
        candidate_coverage: cover,
        current_value: format!("v{current}"),
        target_version: candidate.version.clone(),
        source_new_value: value.clone(),
        source_target_runtime_constraint: value.clone(),
        source_lockfile_update: false,
        pending,
        pending_versions: Vec::new(),
        effective_age_seconds: AGE,
        source_automerge: true,
        source_platform_automerge: false,
        source_automerge_type: groups::MergeType::Pr,
        merge_preview: if pending {
            None
        } else {
            Some(trusted.action_group_merge_review([flags.merge_flags()])?)
        },
        manifest_preview_sha256: digest(&preview),
        manifest_preview: preview,
        lock_path: profile.basis.lock_path.clone(),
        actual_target_runtime_verified: false,
        target_runtime_authorized: false,
        artifact_complete: false,
        executable: false,
    }))
}
fn review_row(
    profile: &Profile,
    spec: Spec,
    evidence: Option<&Declaration>,
    trusted: &Trusted,
) -> Result<Row, String> {
    let mut report = Row {
        dep_type: spec.dep_type(),
        dep_name: spec.name,
        declared_value: spec.declaration(),
        datasource: spec.datasource(),
        sibling_source_current: spec.sibling,
        extracted_locked_version: None,
        source_status: "unobserved",
        source_url: None,
        now: None,
        status: "held_missing_declaration",
        response_observed_at: None,
        response_age_seconds: None,
        latest_status: "unobserved",
        latest_version: None,
        source_lookup_current: None,
        source_skip_reason: None,
        policy: None,
        candidates: Vec::new(),
        proposals: Vec::new(),
    };
    let Some(evidence) = evidence else {
        return Ok(report);
    };
    if evidence.declared_value != spec.declaration()
        || evidence.sibling_source_current.as_deref() != spec.sibling
        || evidence.now > MAX_SECONDS
    {
        return Err(INVALID.into());
    }
    if let Some(url) = evidence.source.url() {
        validate_source(url)?;
        if url != spec.url {
            return Err(INVALID.into());
        }
    }
    report.now = Some(evidence.now);
    report.source_status = evidence.source.status();
    report.source_url = evidence.source.url().map(str::to_owned);
    report.status = "held_unobserved_response";
    let Response::Observed {
        observed_at,
        latest,
        raw_releases,
    } = &evidence.response
    else {
        return Ok(report);
    };
    if *observed_at > MAX_SECONDS
        || latest.label().is_some_and(|v| v.len() > 256)
        || raw_releases.len() > MAX_RELEASES
    {
        return Err(INVALID.into());
    }
    let mut distinct = BTreeSet::new();
    if raw_releases.iter().any(|r| {
        r.version.len() > 256
            || r.published.is_some_and(|n| n > MAX_SECONDS)
            || !distinct.insert(r.version.as_str())
    }) {
        return Err(INVALID.into());
    }
    report.response_observed_at = Some(*observed_at);
    report.latest_status = latest.status();
    report.latest_version = latest.label().map(str::to_owned);
    let Some((response_age, fresh)) =
        condition::freshness(evidence.now, *observed_at, trusted.max_response_age_seconds)
    else {
        report.status = "held_future_response";
        return Ok(report);
    };
    report.response_age_seconds = Some(response_age);
    if !fresh {
        report.status = "held_stale_response";
        return Ok(report);
    }
    if evidence.source.url() != Some(spec.url) {
        report.status = "held_unobserved_source";
        return Ok(report);
    }
    if matches!(latest, Latest::Unobserved) {
        report.status = "held_unobserved_latest";
        return Ok(report);
    }
    if spec.engine() && !matches!(latest, Latest::ObservedAbsent) {
        report.status = "held_unsupported_source_metadata";
        return Ok(report);
    }
    if raw_releases.is_empty() {
        report.status = "held_empty_raw_response";
        return Ok(report);
    }
    if spec.engine()
        && raw_releases
            .iter()
            .any(|r| r.source_stable.is_none() || r.deprecated.is_some())
    {
        report.status = "held_unsupported_source_metadata";
        return Ok(report);
    }
    let latest_rank = match latest.label() {
        None => None,
        Some(v) => match spec.rank(v) {
            Some(v) => Some(v),
            None => {
                report.status = "held_unsupported_release_label";
                return Ok(report);
            }
        },
    };
    let Some(ranks) = raw_releases
        .iter()
        .map(|r| spec.rank(&r.version))
        .collect::<Option<Vec<_>>>()
    else {
        report.status = "held_unsupported_release_label";
        return Ok(report);
    };
    let dep = Dependency {
        file: "package.json".into(),
        manager: "npm".into(),
        datasource: spec.datasource().into(),
        name: spec.name.into(),
        current: spec.declaration().into(),
    };
    let Some(policy) = checked_policy(profile, spec, &dep, &evidence.source)? else {
        report.status = "held_unsupported_source_policy";
        return Ok(report);
    };
    report.policy = Some(policy);
    let matching = ranks
        .iter()
        .zip(raw_releases)
        .map(|(v, r)| {
            range(spec.declaration(), Some(v))
                .map(|matches| (v.clone(), matches, r.deprecated == Some(true)))
        })
        .collect::<Option<Vec<_>>>()
        .ok_or(INVALID)?;
    let latest_in_range = latest_rank
        .as_ref()
        .filter(|v| range(spec.declaration(), Some(v)) == Some(true));
    let choice = if spec.strategy == ranges::Strategy::Bump {
        current::Choice::Minimum
    } else {
        current::Choice::Maximum
    };
    let Some(current) = current::unlocked_current(choice, latest_in_range, &matching) else {
        report.status = "reviewed_source_skip";
        report.source_skip_reason = Some("invalid-value");
        return Ok(report);
    };
    let idx = ranks.iter().position(|v| v == &current).ok_or(INVALID)?;
    let current_release = &raw_releases[idx];
    report.source_lookup_current = Some(current_release.version.clone());
    let mode = spec.versioning();
    let current_stable = mode.stable(&current, current_release.source_stable, evidence.now);
    let latest_cap = latest_rank
        .as_ref()
        .is_some_and(|latest| &current <= latest);
    for (release, target) in raw_releases.iter().zip(&ranks) {
        let target_stable = mode.stable(target, release.source_stable, evidence.now);
        let gate = condition::filter(condition::Facts {
            target_newer: target > &current,
            current_present: true,
            current_deprecated: current_release.deprecated == Some(true),
            candidate_deprecated: release.deprecated == Some(true),
            current_major: current.major,
            candidate_major: target.major,
            max_major_increment: super::MAX_MAJOR_INCREMENT,
            latest_cap_applies: latest_cap,
            candidate_above_latest: latest_rank.as_ref().is_some_and(|v| target > v),
            current_stable,
            candidate_stable: target_stable,
            same_minor_patch: current.minor == target.minor && current.patch == target.patch,
            allow_unstable_same_major: spec.engine(),
        });
        let source_new_value = (spec.engine()
            && gate == condition::Filter::Admitted
            && !target.pre.is_empty()
            && target.major == current.major
            && target.minor != current.minor)
            .then(|| target.to_string());
        report.candidates.push(Candidate {
            version: release.version.clone(),
            published: release.published,
            deprecated: release.deprecated,
            source_stable: release.source_stable,
            stable_under_source_versioning: target_stable,
            filter_status: filter_label(gate),
            source_new_value,
        });
    }
    let admitted = report
        .candidates
        .iter()
        .filter(|r| r.filter_status == "admitted")
        .collect::<Vec<_>>();
    if spec.engine() {
        if admitted.len() > 1 || admitted.iter().any(|r| r.source_new_value.is_none()) {
            report.status = "held_unsupported_engine_update";
            return Ok(report);
        }
        for candidate in admitted {
            let Some(proposal) = engine_proposal(
                profile,
                &dep,
                &evidence.source,
                evidence.now,
                &current,
                candidate,
                &trusted.policy,
            )?
            else {
                report.status = "held_unsupported_engine_update";
                return Ok(report);
            };
            report.proposals.push(proposal)
        }
    }
    report.status = "reviewed";
    Ok(report)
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
    let specs = specs(profile)?;
    request.trusted.policy.normalize(profile)?;
    let declarations = &mut request.observed.declarations;
    if declarations.len() > specs.len() {
        return Err(INVALID.into());
    }
    declarations.sort_by(|a, b| (&a.dep_type, &a.dep_name).cmp(&(&b.dep_type, &b.dep_name)));
    if declarations
        .windows(2)
        .any(|pair| pair[0].dep_type == pair[1].dep_type && pair[0].dep_name == pair[1].dep_name)
        || declarations.iter().any(|d| {
            !specs
                .iter()
                .any(|s| s.dep_type() == d.dep_type && s.name == d.dep_name)
        })
    {
        return Err(INVALID.into());
    }
    let observation_sha256 = fingerprint(&request.observed)?;
    let trusted_sha256 = fingerprint(&request.trusted)?;
    let identity_sha256 =
        fingerprint(&(&profile.basis, &observation_sha256, &trusted_sha256, SCOPE))?;
    let mut rows = specs
        .iter()
        .copied()
        .map(|s| {
            review_row(
                profile,
                s,
                request
                    .observed
                    .declarations
                    .iter()
                    .find(|d| d.dep_type == s.dep_type() && d.dep_name == s.name),
                &request.trusted,
            )
        })
        .collect::<Result<Vec<_>, _>>()?;
    let complete = rows
        .iter()
        .all(|r| matches!(r.status, "reviewed" | "reviewed_source_skip"));
    if !complete {
        for row in &mut rows {
            for proposal in &mut row.proposals {
                proposal.merge_preview = None
            }
        }
    }
    Ok(Report {
        schema: 1,
        basis: profile.basis.clone(),
        origin: request.observed.origin,
        scope: SCOPE,
        observation_sha256,
        trusted_sha256,
        identity_sha256,
        root_policy: intent::quota(profile, &request.trusted.policy)?,
        rows,
        finite_source_peer_engine_scope_complete: complete,
        independent_declaration_observation_clocks: true,
        old_graph_checked: true,
        sibling_is_peer_runtime_version: false,
        actual_runtime_version_verified: false,
        actual_target_graph_verified: false,
        ordinary_branch_collisions_checked: false,
        full_config_supported: false,
        full_repository_plan: false,
        registry_availability_verified: false,
        artifact_complete: false,
        executable: false,
    })
}

pub(in crate::planner::operations::composite) fn inspect_joint(
    profile: Profile,
    origin: Origin,
    policy: intent::Trusted,
    max_response_age_seconds: u64,
    now: u64,
    evidence: Vec<(
        super::super::joint_source::inventory::Entry,
        SourceContext,
        Response,
    )>,
) -> Result<Report, String> {
    let mut declarations = Vec::with_capacity(evidence.len());
    for (row, source, response) in evidence {
        declarations.push(Declaration {
            dep_type: row.dep_type.into(),
            dep_name: row.name,
            declared_value: row.current_value.ok_or(INVALID)?,
            sibling_source_current: row.sibling_source_current,
            source,
            now,
            response,
        });
    }
    let observed = Observed {
        basis: profile.basis.clone(),
        origin,
        declarations,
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
        let mut flattened = vec![];
        for row in self.rows {
            for p in row.proposals {
                flattened.push(Member {
                    manager: "npm",
                    file: "package.json".into(),
                    dep_type: Some(row.dep_type.into()),
                    name: Some(row.dep_name.into()),
                    kind: p.kind,
                    bucket: Some(match p.bucket {
                        branch_scope::BranchBucket::Major => "major",
                        branch_scope::BranchBucket::NonMajor => "non-major",
                    }),
                    current_value: Some(row.declared_value.into()),
                    current_version: row.source_lookup_current.clone(),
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
                });
            }
        }
        Stage {
            lane: "peer_engine",
            complete: self.finite_source_peer_engine_scope_complete,
            flattened,
        }
    }
}

impl Report {
    pub(in crate::planner::operations::composite) fn full_tree_facts(
        &self,
    ) -> Vec<super::super::complete_tree_candidate::RootFact> {
        self.rows
            .iter()
            .map(|row| super::super::complete_tree_candidate::RootFact {
                dep_type: row.dep_type,
                name: row.dep_name.into(),
                source_current: row.source_lookup_current.clone(),
                source_skip_reason: row.source_skip_reason,
                complete: matches!(row.status, "reviewed" | "reviewed_source_skip"),
            })
            .collect()
    }
}
