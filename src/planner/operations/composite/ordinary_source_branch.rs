//! Joint original ordinary npm source proposals (raw pin + ordinary) and
//! actual finite branch membership. Source flags, not artifact/merge authority.
mod membership;
use super::{
    CandidateReport, CandidateStatus, Coverage, DependencyKey, INVALID, Observed, Origin, Policy,
    Profile, ReviewBasis, Scope, age, branch_scope, candidate_groups, digest, effects_agree,
    evaluate, fingerprint, groups, intent, prefix, ranges, raw_pin, release_metadata, stable,
};
use crate::{Dependency, providers::npm_literal_preview};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};
const SCOPE: &str = "original_ordinary_npm_source_branch_stage";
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
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    #[serde(default)]
    include_literal_previews: bool,
    profile: Profile,
    observed: Observed,
    source_catalog: release_metadata::Mode,
    trusted: intent::Trusted,
}
#[derive(Debug, Serialize)]
struct DeclarationReview {
    key: DependencyKey,
    locked: Option<String>,
    status: &'static str,
    raw_pin_review: Option<raw_pin::DeclarationReport>,
    source_metadata_review: Option<release_metadata::Review>,
    ordinary_candidates: Vec<CandidateReport>,
    flattened_indices: Vec<usize>,
}
#[derive(Debug, Serialize)]
struct Proposal {
    manager: &'static str,
    file: String,
    dep_type: &'static str,
    name: String,
    #[serde(rename = "type")]
    kind: &'static str,
    bucket: Option<&'static str>,
    current_value: String,
    current_version: String,
    current_digest: Option<String>,
    release: String,
    value: String,
    digest: Option<String>,
    pending: bool,
    pending_versions: Vec<String>,
    lockfile_update: bool,
    source_branch_name: String,
    source_group_name: Option<String>,
    source_group_slug: Option<String>,
    source_file_replace_position: Option<usize>,
    source_automerge: bool,
    source_platform_automerge: bool,
    source_automerge_type: groups::MergeType,
    source_minimum_group_size: usize,
    lookup_kind: &'static str,
    pin_age_exempt: bool,
    lookup_effective_age_seconds: u64,
    emitted_effective_age_seconds: u64,
    source_is_bump: bool,
    candidate_coverage: Coverage,
    emitted_candidate_coverage: Option<Coverage>,
    executable: bool,
}
#[derive(Debug, Serialize)]
struct Branch {
    name: String,
    group: Option<String>,
    slug: Option<String>,
    pending: bool,
    auto: bool,
    platform: bool,
    mode: groups::MergeType,
    minimum_group_size: usize,
    member_indices: Vec<usize>,
    finite_membership_complete: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    literal_preview_status: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    literal_manifest_preview: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    literal_manifest_preview_sha256: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    literal_manifest_edit_count: Option<usize>,
    merge_authorized: bool,
    executable: bool,
}
#[derive(Debug, Serialize)]
struct Drop {
    branch: String,
    reason: &'static str,
    winner_index: Option<usize>,
    discard_index: usize,
}
#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    basis: ReviewBasis,
    origin: Origin,
    now: u64,
    scope: &'static str,
    observation_sha256: String,
    trusted_sha256: String,
    identity_sha256: String,
    source_catalog: release_metadata::Summary,
    root_policy: intent::Quota,
    declarations: Vec<DeclarationReview>,
    flattened: Vec<Proposal>,
    branches: Vec<Branch>,
    membership_drops: Vec<Drop>,
    finite_ordinary_source_branch_scope_complete: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    literal_preview_scope_complete: Option<bool>,
    actual_registry_verified: bool,
    full_config_supported: bool,
    full_repository_plan: bool,
    artifact_complete: bool,
    executable: bool,
    outside_review: [&'static str; 4],
}
fn expected_count(profile: &Profile) -> Result<usize, String> {
    let b = &profile.basis;
    let hashes = [
        b.config_sha256.as_str(),
        b.manifest_sha256.as_str(),
        b.lock_sha256.as_str(),
    ];
    match (hashes, b.lock_path.as_str()) {
        (ESLINT, "yarn.lock") => Ok(14),
        (PI, "pnpm-lock.yaml") => Ok(5),
        _ => Err(INVALID.into()),
    }
}
fn proposal(
    policy: &Policy,
    key: &DependencyKey,
    locked: &str,
    source: &str,
    observation: &super::Observation,
    member: raw_pin::SourceMember,
    raw: bool,
) -> Result<Option<Proposal>, String> {
    if member.lookup_kind != member.kind
        || member.lockfile_update
        || !matches!(member.kind, "pin" | "patch" | "minor" | "major")
    {
        return Ok(None);
    }
    let dep = &key.dependency;
    let cover = if raw {
        policy.catalog.evaluate_raw_pin(
            dep,
            &key.dep_name,
            key.dep_type,
            Some(member.kind),
            observation.source.source(),
        )?
    } else {
        policy.catalog.evaluate(
            dep,
            &key.dep_name,
            key.dep_type,
            member.kind,
            observation.source.source(),
        )?
    };
    if !cover.candidate_complete || !cover.merge_flag_effects_known() {
        return Ok(None);
    }
    let mut assignment = candidate_groups::assign(
        &policy.base,
        &policy.review.settings,
        dep,
        &key.dep_name,
        key.dep_type,
        member.kind,
        Some(source),
    )?;
    if member.kind == "pin" {
        // Fixed source update-type defaults precede the matched rules. The
        // original recommended monorepo rules do not match pin; an actual
        // explicit group (definitelyTyped) replaces the default.
        if assignment.name.is_none()
            && assignment.slug.is_none()
            && !cover.effective.contains_key("groupName")
            && !cover.effective.contains_key("groupSlug")
        {
            assignment.name = Some("Pin Dependencies".into());
            assignment.slug = Some("pin-dependencies".into());
        }
        if assignment.name.is_none() || !member.pin_age_exempt || member.pending {
            return Ok(None);
        }
    }
    let (configured, resulting) = ranges::decision(
        &policy.review,
        &policy.range,
        dep,
        &key.dep_name,
        key.dep_type,
    )?;
    let mut release_age = age::Decision::new("npm", "npm", Some(key.dep_type), member.lookup_kind);
    release_age.apply_named(&policy.review.settings, dep, &key.dep_name)?;
    if !effects_agree(&cover, &assignment, &release_age, configured, true)
        || member.kind == "pin" && release_age.effective_seconds != 0
    {
        return Ok(None);
    }
    // Lookup age is evaluated before the source generateUpdate's isBump
    // flag. Only in-range bump strategy ordinary updates receive that flag.
    // Re-evaluate the actual pinned update-type matcher at emission; its
    // bump age exemption must not retroactively make a pending lookup ready.
    let source_is_bump = if !raw && resulting == ranges::Strategy::Bump {
        crate::lockfile::npm::range(&dep.current, Some(&stable(&member.release).ok_or(INVALID)?))
            .ok_or(INVALID)?
    } else {
        false
    };
    let emitted_candidate_coverage = if source_is_bump {
        Some(policy.catalog.evaluate_emitted_bump(
            dep,
            &key.dep_name,
            key.dep_type,
            member.kind,
            observation.source.source(),
        )?)
    } else {
        None
    };
    let emitted = emitted_candidate_coverage.as_ref().unwrap_or(&cover);
    let emitted_effective_age_seconds = if source_is_bump {
        if !emitted.candidate_complete
            || !emitted.merge_flag_effects_known()
            || emitted.effective.get("minimumReleaseAge") != Some(&serde_json::Value::Null)
        {
            return Ok(None);
        }
        let mut emitted_age =
            age::Decision::new("npm", "npm", Some(key.dep_type), member.lookup_kind);
        emitted_age.apply_named(&policy.review.settings, dep, &key.dep_name)?;
        emitted_age.age_seconds = 0;
        emitted_age.effective_seconds = 0;
        if !effects_agree(emitted, &assignment, &emitted_age, configured, true) {
            return Ok(None);
        }
        0
    } else {
        release_age.effective_seconds
    };
    if assignment.name.is_some() && assignment.slug.is_none() {
        assignment.slug = assignment
            .name
            .as_deref()
            .and_then(crate::planner::group::simple_slug);
        if assignment.slug.is_none() {
            return Ok(None);
        }
    }
    let which = if member.kind == "major" {
        branch_scope::BranchBucket::Major
    } else {
        branch_scope::BranchBucket::NonMajor
    };
    let Some(branch) = branch_scope::render(
        which,
        &key.dep_name,
        assignment.name.as_deref(),
        assignment.slug.as_deref(),
        stable(&member.release).ok_or(INVALID)?.major,
    ) else {
        return Ok(None);
    };
    let merge = groups::merge_policy(
        &policy.review,
        &policy.group,
        dep,
        &key.dep_name,
        Some(key.dep_type),
        member.kind,
    )?;
    // Compare source merge flags independently from action/worker authority.
    let get = |k| emitted.effective.get(k);
    if get("automerge").is_some_and(|v| v.as_bool() != Some(merge.automerge))
        || get("platformAutomerge").is_some_and(|v| v.as_bool() != Some(merge.platform_automerge))
        || get("automergeType").is_some_and(|v| *v != json!(merge.automerge_type))
    {
        return Ok(None);
    }
    Ok(Some(Proposal {
        manager: "npm",
        file: dep.file.clone(),
        dep_type: key.dep_type,
        name: key.dep_name.clone(),
        kind: member.kind,
        bucket: member.bucket,
        current_value: dep.current.clone(),
        current_version: locked.into(),
        current_digest: None,
        release: member.release,
        value: member.value,
        digest: None,
        pending: member.pending,
        pending_versions: member.pending_versions,
        lockfile_update: false,
        source_branch_name: branch.branch_name,
        source_group_name: branch.candidate_group_name,
        source_group_slug: branch.source_group_slug,
        source_file_replace_position: None,
        source_automerge: merge.automerge,
        source_platform_automerge: merge.platform_automerge,
        source_automerge_type: merge.automerge_type,
        source_minimum_group_size: 1,
        lookup_kind: member.lookup_kind,
        pin_age_exempt: member.pin_age_exempt,
        lookup_effective_age_seconds: release_age.effective_seconds,
        emitted_effective_age_seconds,
        source_is_bump,
        candidate_coverage: cover,
        emitted_candidate_coverage,
        executable: false,
    }))
}
/// Source highest ready else highest pending, independent buckets. The
/// older ordinary review only exposes ready chosen rows and is unchanged.
fn ordinary_members(
    policy: &Policy,
    key: &DependencyKey,
    locked: &str,
    observation: &super::Observation,
    metadata: &release_metadata::Review,
    now: u64,
) -> Result<(Vec<CandidateReport>, Vec<raw_pin::SourceMember>, bool), String> {
    let mut rows = Vec::new();
    let mut complete = true;
    let mut buckets = BTreeMap::<bool, Vec<(semver::Version, usize, bool)>>::new();
    for release in &observation.releases {
        if !metadata.admits(&release.version) {
            continue;
        }
        let (row, _) = evaluate(
            policy,
            key,
            locked,
            observation,
            release,
            now,
            Scope::SeparateBuckets,
        )?;
        match row.status {
            CandidateStatus::Eligible | CandidateStatus::AgePending => {
                let major = row.kind == Some("major");
                buckets.entry(major).or_default().push((
                    stable(&release.version).ok_or(INVALID)?,
                    rows.len(),
                    row.status == CandidateStatus::AgePending,
                ));
            }
            _ => complete = false,
        }
        rows.push(row);
    }
    let mut members = Vec::new();
    for (major, mut options) in buckets {
        options.sort_by(|a, b| a.0.cmp(&b.0));
        let Some(index) = options
            .iter()
            .rposition(|(_, _, pending)| !*pending)
            .or_else(|| options.len().checked_sub(1))
        else {
            continue;
        };
        let (_, row_index, pending) = &options[index];
        let row = &rows[*row_index];
        let kind = row.kind.ok_or(INVALID)?;
        let pending_versions = if *pending {
            Vec::new()
        } else {
            options[index + 1..]
                .iter()
                .map(|(_, i, _)| rows[*i].key.target.clone())
                .collect()
        };
        members.push(raw_pin::SourceMember {
            kind,
            bucket: Some(if major { "major" } else { "non-major" }),
            lookup_kind: kind,
            release: row.key.target.clone(),
            value: row.next_value.clone().ok_or(INVALID)?,
            pending: *pending,
            pending_versions,
            lockfile_update: false,
            pin_age_exempt: false,
        });
    }
    Ok((rows, members, complete))
}
fn assemble(flattened: &[Proposal], scope_complete: bool) -> (Vec<Branch>, Vec<Drop>, bool) {
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    let mut indices = BTreeMap::new();
    for (index, p) in flattened.iter().enumerate() {
        let branch = &p.source_branch_name;
        let group = if let Some(group) = indices.get(branch).copied() {
            group
        } else {
            let group = groups.len();
            indices.insert(branch.clone(), group);
            groups.push((branch.clone(), Vec::new()));
            group
        };
        groups[group].1.push(index);
    }
    let mut branches = Vec::new();
    let mut drops = Vec::new();
    let mut complete = scope_complete;
    for (name, indices) in groups {
        let members = indices
            .iter()
            .map(|i| {
                let p = &flattened[*i];
                membership::Member {
                    file: &p.file,
                    dep_type: p.dep_type,
                    name: &p.name,
                    current: &p.current_value,
                    value: &p.value,
                    kind: p.kind,
                    group: p.source_group_name.as_deref(),
                    slug: p.source_group_slug.as_deref(),
                    pending: p.pending,
                }
            })
            .collect::<Vec<_>>();
        let reviewed = membership::review(&members);
        complete &= reviewed.complete;
        for d in reviewed.dropped {
            drops.push(Drop {
                branch: name.clone(),
                reason: d.reason.label(),
                winner_index: d.winner.map(|i| indices[i]),
                discard_index: indices[d.discard],
            });
        }
        let member_indices = reviewed
            .retained
            .into_iter()
            .map(|i| indices[i])
            .collect::<Vec<_>>();
        let Some(first) = member_indices.first().map(|i| &flattened[*i]) else {
            complete = false;
            continue;
        };
        let names = member_indices
            .iter()
            .map(|i| flattened[*i].name.as_str())
            .collect::<BTreeSet<_>>();
        let releases = member_indices
            .iter()
            .map(|i| flattened[*i].release.as_str())
            .collect::<BTreeSet<_>>();
        let group_eligible = names.len() > 1 || releases.len() > 1;
        branches.push(Branch {
            name,
            group: if group_eligible {
                first.source_group_name.clone()
            } else {
                None
            },
            slug: first.source_group_slug.clone(),
            pending: member_indices.iter().all(|i| flattened[*i].pending),
            auto: member_indices
                .iter()
                .all(|i| flattened[*i].source_automerge),
            platform: first.source_platform_automerge,
            mode: first.source_automerge_type,
            minimum_group_size: first.source_minimum_group_size,
            member_indices,
            finite_membership_complete: reviewed.complete && scope_complete,
            literal_preview_status: None,
            literal_manifest_preview: None,
            literal_manifest_preview_sha256: None,
            literal_manifest_edit_count: None,
            merge_authorized: false,
            executable: false,
        });
    }
    if !complete {
        for b in &mut branches {
            b.finite_membership_complete = false;
        }
    }
    (branches, drops, complete)
}
pub fn inspect(mut request: Request) -> Result<Report, String> {
    let profile = &request.profile;
    if request.schema != 1
        || request.observed.basis != profile.basis
        || request.trusted.basis != profile.basis
    {
        return Err(INVALID.into());
    }
    let expected = expected_count(profile)?;
    let graph = profile.lock_index()?;
    request.observed.normalize()?;
    request.source_catalog.normalize(&profile.basis)?;
    request.trusted.normalize(profile)?;
    let policy = Policy::new(profile, Scope::SeparateBuckets)?;
    let raw_policy = raw_pin::RawPolicy::new(profile)?;
    let observation_sha256 = request.source_catalog.observation_hash(&request.observed)?;
    let trusted_sha256 = request.source_catalog.trusted_hash(&request.trusted)?;
    let identity_sha256 = if request.include_literal_previews {
        fingerprint(&(
            &profile.basis,
            &observation_sha256,
            &trusted_sha256,
            SCOPE,
            "literal_previews",
        ))?
    } else {
        fingerprint(&(&profile.basis, &observation_sha256, &trusted_sha256, SCOPE))?
    };
    let mut wanted = request
        .observed
        .declarations
        .iter()
        .map(|o| ((o.dep_type.clone(), o.dep_name.clone()), o))
        .collect::<BTreeMap<_, _>>();
    let mut evidence = request.source_catalog.declarations();
    let mut declarations = Vec::new();
    let mut flattened = Vec::new();
    let mut complete = true;
    ranges::visit(&profile.manifest, |section, name, package, requirement| {
        if !matches!(section, "dependencies" | "devDependencies") {
            return Ok(());
        }
        if name != package {
            return Err(INVALID.into());
        }
        let key = DependencyKey {
            dep_type: section,
            dep_name: name.into(),
            dependency: Dependency {
                manager: "npm".into(),
                datasource: "npm".into(),
                file: "package.json".into(),
                name: package.into(),
                current: requirement.into(),
            },
        };
        let mut row = DeclarationReview {
            key: key.clone(),
            locked: None,
            status: "held_missing_direct_lock",
            raw_pin_review: None,
            source_metadata_review: None,
            ordinary_candidates: Vec::new(),
            flattened_indices: Vec::new(),
        };
        let observation = wanted.remove(&(section.to_owned(), name.to_owned()));
        let raw = evidence.remove(&(section.to_owned(), name.to_owned()));
        let Some(locked) = graph
            .label(package, requirement)
            .or_else(|| stable(requirement).map(|_| requirement))
        else {
            complete = false;
            declarations.push(row);
            return Ok(());
        };
        row.locked = Some(locked.into());
        let Some(observation) = observation else {
            row.status = "held_missing_observation";
            complete = false;
            declarations.push(row);
            return Ok(());
        };
        if observation.current_version != locked {
            return Err(INVALID.into());
        }
        let Some(raw) = raw else {
            row.status = "held_missing_source_catalog";
            complete = false;
            declarations.push(row);
            return Ok(());
        };
        let metadata = release_metadata::inspect(
            &policy,
            &key,
            locked,
            observation,
            raw,
            request.observed.now,
            request.source_catalog.max_age(),
        )?;
        let is_raw = section == "devDependencies" && prefix(requirement).0 == "^";
        let members = if is_raw {
            let reviewed = raw_pin::projection(
                &raw_policy,
                key.clone(),
                locked,
                observation,
                request.observed.now,
                true,
                Some(metadata),
            )?;
            let members = reviewed.source_members();
            row.raw_pin_review = Some(reviewed);
            match members {
                Some(m) => m,
                None => {
                    row.status = "held_raw_pin_stage";
                    complete = false;
                    declarations.push(row);
                    return Ok(());
                }
            }
        } else {
            if metadata.status != release_metadata::Status::Reviewed {
                row.status = "held_source_metadata";
                row.source_metadata_review = Some(metadata);
                complete = false;
                declarations.push(row);
                return Ok(());
            }
            let (candidates, members, supported) = ordinary_members(
                &policy,
                &key,
                locked,
                observation,
                &metadata,
                request.observed.now,
            )?;
            row.ordinary_candidates = candidates;
            row.source_metadata_review = Some(metadata);
            if !supported {
                row.status = "held_ordinary_candidate";
                complete = false;
                declarations.push(row);
                return Ok(());
            }
            members
        };
        let Some(source) = observation.source.url() else {
            row.status = "held_source_context";
            complete = false;
            declarations.push(row);
            return Ok(());
        };
        row.status = "reviewed";
        for member in members {
            match proposal(&policy, &key, locked, source, observation, member, is_raw)? {
                Some(p) => {
                    row.flattened_indices.push(flattened.len());
                    flattened.push(p)
                }
                None => {
                    row.status = "held_branch_candidate_policy";
                    complete = false;
                }
            }
        }
        declarations.push(row);
        Ok(())
    })?;
    if !wanted.is_empty() || !evidence.is_empty() || declarations.len() != expected {
        return Err(INVALID.into());
    }
    let (mut branches, membership_drops, complete) = assemble(&flattened, complete);
    let literal_preview_scope_complete = if request.include_literal_previews {
        let mut preview_complete = complete;
        for branch in &mut branches {
            if !complete || !branch.finite_membership_complete {
                branch.literal_preview_status = Some("held_incomplete_source_membership");
                preview_complete = false;
                continue;
            }
            let edits = branch
                .member_indices
                .iter()
                .map(|index| {
                    let member = &flattened[*index];
                    npm_literal_preview::Edit {
                        section: member.dep_type,
                        name: &member.name,
                        old: &member.current_value,
                        new: &member.value,
                        pin: member.kind == "pin",
                    }
                })
                .collect::<Vec<_>>();
            match npm_literal_preview::preview(&profile.manifest, &edits) {
                Ok(preview) => {
                    branch.literal_preview_status = Some("reviewed_source_literal_preview");
                    branch.literal_manifest_preview_sha256 = Some(digest(&preview.contents));
                    branch.literal_manifest_preview = Some(preview.contents);
                    branch.literal_manifest_edit_count = Some(preview.edit_count);
                }
                Err(_) => {
                    branch.literal_preview_status = Some("held_unsupported_literal_edit");
                    preview_complete = false;
                }
            }
        }
        Some(preview_complete)
    } else {
        None
    };
    Ok(Report {
        schema: 1,
        basis: profile.basis.clone(),
        origin: request.observed.origin,
        now: request.observed.now,
        scope: SCOPE,
        observation_sha256,
        trusted_sha256,
        identity_sha256,
        source_catalog: request.source_catalog.summary()?,
        root_policy: intent::quota(profile, &request.trusted)?,
        declarations,
        flattened,
        branches,
        membership_drops,
        finite_ordinary_source_branch_scope_complete: complete,
        literal_preview_scope_complete,
        actual_registry_verified: false,
        full_config_supported: false,
        full_repository_plan: false,
        artifact_complete: false,
        executable: false,
        outside_review: [
            "peer_engine_package_manager_actions_maintenance",
            "actual_registry_runtime_archive_and_new_lock_graph",
            "source_pin_manual_release_age_validation",
            "artifact_workers_provider_branch_pr_and_execution",
        ],
    })
}

// Internal typed joint input is bound by the common fixture review. No
// standalone CLI report can be supplied as evidence for branch membership.
pub(super) fn inspect_joint(
    profile: Profile,
    observed: Observed,
    source_catalog: release_metadata::Mode,
    trusted: intent::Trusted,
) -> Result<Report, String> {
    inspect(Request {
        schema: 1,
        include_literal_previews: false,
        profile,
        observed,
        source_catalog,
        trusted,
    })
}

impl Report {
    pub(super) fn into_joint(self) -> super::joint_source::model::Stage {
        use super::joint_source::model::{Member, Stage};
        Stage {
            lane: "ordinary",
            complete: self.finite_ordinary_source_branch_scope_complete,
            flattened: self
                .flattened
                .into_iter()
                .map(|p| Member {
                    manager: p.manager,
                    file: p.file,
                    dep_type: Some(p.dep_type.into()),
                    name: Some(p.name),
                    kind: p.kind,
                    bucket: p.bucket,
                    current_value: Some(p.current_value),
                    current_version: Some(p.current_version),
                    current_digest: p.current_digest,
                    release: Some(p.release),
                    value: Some(p.value),
                    digest: p.digest,
                    pending: p.pending,
                    pending_versions: p.pending_versions,
                    lockfile_update: p.lockfile_update,
                    source_is_bump: p.source_is_bump,
                    source_branch_name: p.source_branch_name,
                    source_group_name: p.source_group_name,
                    source_group_slug: p.source_group_slug,
                    source_file_replace_position: p.source_file_replace_position,
                    source_automerge: p.source_automerge,
                    source_platform_automerge: p.source_platform_automerge,
                    source_automerge_type: p.source_automerge_type,
                    source_minimum_group_size: p.source_minimum_group_size,
                })
                .collect(),
        }
    }
}

impl Report {
    pub(super) fn full_tree_facts(&self) -> Vec<super::complete_tree_candidate::RootFact> {
        self.declarations
            .iter()
            .map(|row| super::complete_tree_candidate::RootFact {
                dep_type: row.key.dep_type,
                name: row.key.dep_name.clone(),
                source_current: row
                    .raw_pin_review
                    .as_ref()
                    .and_then(|r| r.lookup_current())
                    .or_else(|| {
                        row.source_metadata_review
                            .as_ref()
                            .and_then(|r| r.lookup_current())
                    })
                    .map(str::to_owned),
                source_skip_reason: None,
                complete: row.status == "reviewed",
            })
            .collect()
    }
}
