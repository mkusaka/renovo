//! Original Pi's exact pinned action workflow, full raw policy and reviewed
//! finite tag/digest claims. Distinguish lookup proposals, branch-member
//! priority and pending filtering. No digest grant, patch, registry/network
//! access or provider authority is returned or invoked.
mod condition;
use super::{
    Catalog, Coverage, INVALID, MAX_RELEASES, MAX_SECONDS, Origin, Profile, ReviewBasis,
    SourceContext, age, checked_with, fingerprint, groups, intent, nullable, stable,
};
use crate::{
    Dependency,
    planner::{time::Age, validate_source, versioning::Versioning},
    providers::{WorkflowLiteral, digest::matches_annotation, workflow_literals},
    reconcile::lifecycle::MergeIntent,
};
use condition::MemberChoice;
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const PATH: &str = ".github/workflows/ci.yml";
const WORKFLOW_SHA256: &str = "84ca36f25785dc4fc9ee430097131ff93855a7dbf728aa0e06ec04fcda376ddf";
const GROUP: &str = "github-actions non-major updates";
const SLUG: &str = "github-actions-non-major-updates";
const BRANCH: &str = "renovate/github-actions-non-major-updates";
const ACTIONS: usize = 3;
const SCOPE: &str = "original_pi_pinned_action_stage";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    #[serde(default)]
    include_extraction_skips: bool,
    profile: Profile,
    workflow: Workflow,
    observed: Observed,
    trusted: Trusted,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Workflow {
    basis: ReviewBasis,
    path: String,
    contents: String,
    sha256: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Trusted {
    workflow_sha256: String,
    policy: intent::Trusted,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observed {
    basis: ReviewBasis,
    workflow_sha256: String,
    origin: Origin,
    now: u64,
    actions: Vec<Observation>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    name: String,
    tag: String,
    current_digest: String,
    source: SourceContext,
    releases: Vec<Release>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Release {
    tag: String,
    digest: String,
    #[serde(deserialize_with = "nullable")]
    published: Option<u64>,
}

fn tag_version(tag: &str) -> Option<Version> {
    stable(tag.strip_prefix('v')?)
}
fn commit(value: &str) -> bool {
    value.len() == 40
        && value.bytes().any(|b| b != b'0')
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn part(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 214
        && !value.starts_with('-')
        && !value.ends_with('-')
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}
fn canonical_action(name: &str) -> bool {
    name.split_once('/')
        .is_some_and(|(owner, repo)| part(owner) && part(repo))
}
impl Observed {
    fn normalize(&mut self) -> Result<(), String> {
        if self.now > MAX_SECONDS || self.actions.len() > ACTIONS {
            return Err(INVALID.into());
        }
        let mut count = 0;
        for row in &mut self.actions {
            if !canonical_action(&row.name)
                || tag_version(&row.tag).is_none()
                || !commit(&row.current_digest)
                || row.releases.len() > MAX_RELEASES
            {
                return Err(INVALID.into());
            }
            if let Some(url) = row.source.url() {
                validate_source(url)?;
            }
            count += row.releases.len();
            if count > MAX_RELEASES {
                return Err(INVALID.into());
            }
            if row.releases.iter().any(|r| {
                tag_version(&r.tag).is_none()
                    || !commit(&r.digest)
                    || r.published.is_some_and(|ts| ts > MAX_SECONDS)
            }) {
                return Err(INVALID.into());
            }
            row.releases.sort_by_cached_key(|r| tag_version(&r.tag));
            if row
                .releases
                .windows(2)
                .any(|pair| pair[0].tag == pair[1].tag)
            {
                return Err(INVALID.into());
            }
        }
        self.actions.sort_by(|a, b| a.name.cmp(&b.name));
        if self
            .actions
            .windows(2)
            .any(|pair| pair[0].name == pair[1].name)
        {
            return Err(INVALID.into());
        }
        Ok(())
    }
}

#[derive(Debug, Serialize)]
struct Pin {
    name: String,
    tag: String,
    digest: String,
}

/// Reuse the existing workflow parser and annotation matcher as a read-only
/// identity check. Do not call the digest apply/approval or rewrite helper.
fn pins(workflow: &Workflow) -> Result<Vec<Pin>, String> {
    if workflow.path != PATH
        || workflow.sha256 != WORKFLOW_SHA256
        || super::digest(&workflow.contents) != workflow.sha256
    {
        return Err(INVALID.into());
    }
    let mut pins = Vec::new();
    workflow_literals(&workflow.contents, |literal, value, span| {
        if let WorkflowLiteral::Action {
            reference,
            repository,
        } = literal
        {
            if reference != repository || !canonical_action(repository) || !commit(value) {
                return Err(INVALID.into());
            }
            let tail = workflow.contents[span.end..].lines().next().unwrap_or("");
            let comment = tail
                .strip_prefix(['\'', '"'])
                .unwrap_or(tail)
                .trim_matches(' ');
            // The source file is exact and has a plain vMAJOR.MINOR.PATCH
            // annotation; the same existing digest annotation check must pass.
            let tag = comment.strip_prefix("# ").ok_or(INVALID)?;
            if tag_version(tag).is_none() || !matches_annotation(comment, tag) {
                return Err(INVALID.into());
            }
            pins.push(Pin {
                name: repository.into(),
                tag: tag.into(),
                digest: value.into(),
            });
        }
        Ok(())
    })?;
    pins.sort_by(|a, b| a.name.cmp(&b.name));
    if pins.len() != ACTIONS || pins.windows(2).any(|pair| pair[0].name == pair[1].name) {
        return Err(INVALID.into());
    }
    Ok(pins)
}

/// These are exact original workflow extraction skips, not dependency
/// versions or runnable lookup/artifact proposals. The numeric candidate
/// scanner intentionally omits them; only the opt-in pinned inventory
/// retains their source identities for whole-scope reconciliation.
#[derive(Debug, Serialize)]
struct ExtractionSkip {
    dep_type: &'static str,
    name: &'static str,
    package_name: &'static str,
    datasource: &'static str,
    current_value: Option<&'static str>,
    source_versioning: Option<&'static str>,
    extract_version: Option<&'static str>,
    skip_reason: &'static str,
    skip_stage: Option<&'static str>,
    lookup_eligible: bool,
    executable: bool,
}

fn extraction_skips(workflow: &Workflow) -> Result<[ExtractionSkip; 2], String> {
    // pins() also checks the exact original workflow hash. Do not generalize
    // this finite source observation to other YAML, runners or tool inputs.
    if workflow.path != PATH
        || workflow.sha256 != WORKFLOW_SHA256
        || super::digest(&workflow.contents) != workflow.sha256
        || workflow
            .contents
            .lines()
            .filter(|l| l.trim() == "runs-on: ubuntu-latest")
            .count()
            != 1
        || workflow
            .contents
            .lines()
            .filter(|l| l.trim() == "node-version-file: .node-version")
            .count()
            != 1
        || workflow
            .contents
            .lines()
            .any(|l| l.trim_start().starts_with("node-version:"))
    {
        return Err(INVALID.into());
    }
    Ok([
        ExtractionSkip {
            dep_type: "github-runner",
            name: "ubuntu",
            package_name: "ubuntu",
            datasource: "github-runners",
            current_value: Some("latest"),
            source_versioning: None,
            extract_version: None,
            skip_reason: "invalid-version",
            skip_stage: None,
            lookup_eligible: false,
            executable: false,
        },
        ExtractionSkip {
            dep_type: "uses-with",
            name: "node",
            package_name: "actions/node-versions",
            datasource: "github-releases",
            current_value: None,
            source_versioning: Some("node"),
            extract_version: Some(r"^(?<version>\d+\.\d+\.\d+)(-\d+)?$"),
            skip_reason: "unspecified-version",
            skip_stage: Some("extract"),
            lookup_eligible: false,
            executable: false,
        },
    ])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Patch,
    Minor,
    Major,
    Digest,
}
impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Patch => "patch",
            Self::Minor => "minor",
            Self::Major => "major",
            Self::Digest => "digest",
        }
    }
    fn bucket(self) -> Option<&'static str> {
        match self {
            Self::Patch | Self::Minor => Some("non-major"),
            Self::Major => Some("major"),
            Self::Digest => None,
        }
    }
    fn group(self) -> Option<&'static str> {
        (self != Self::Major).then_some(GROUP)
    }
}
fn classify(current: &Version, target: &Version) -> Option<Kind> {
    if target <= current {
        None
    } else if target.major != current.major {
        Some(Kind::Major)
    } else if target.minor != current.minor {
        Some(Kind::Minor)
    } else {
        Some(Kind::Patch)
    }
}
const KINDS: [Kind; 4] = [Kind::Patch, Kind::Minor, Kind::Major, Kind::Digest];

#[derive(Debug, Serialize)]
struct PolicyFact {
    kind: Kind,
    effective_age_seconds: u64,
    group_name: Option<&'static str>,
    source_automerge: bool,
    source_platform_automerge: bool,
    source_automerge_type: groups::MergeType,
    coverage: Coverage,
    supported: bool,
    #[serde(skip)]
    flags: Option<intent::Flags>,
}

fn policy_facts(
    review: &super::super::Review,
    local: &groups::Local,
    catalog: &Catalog,
    pin: &Pin,
    source: &SourceContext,
) -> Result<Vec<PolicyFact>, String> {
    policy_facts_at(review, local, catalog, pin, source, PATH)
}

// The old public CI-only contract still uses PATH. The complete-tree
// coordinator supplies an independently validated original occurrence path.
fn policy_facts_at(
    review: &super::super::Review,
    local: &groups::Local,
    catalog: &Catalog,
    pin: &Pin,
    source: &SourceContext,
    file: &str,
) -> Result<Vec<PolicyFact>, String> {
    let dep = Dependency {
        manager: "github-actions".into(),
        datasource: "github-tags".into(),
        file: file.into(),
        name: pin.name.clone(),
        current: pin.tag.clone(),
    };
    let cfg = age::validated(review)?;
    let mut result = Vec::new();
    for kind in KINDS {
        let cover = catalog.evaluate(&dep, &pin.name, "action", kind.label(), source.source())?;
        let mut age = age::Decision::new(
            "github-actions",
            "github-tags",
            Some("action"),
            kind.label(),
        );
        age.apply_named(cfg, &dep, &pin.name)?;
        let merge =
            groups::merge_policy(review, local, &dep, &pin.name, Some("action"), kind.label())?;
        let source_auto = merge.automerge;
        let platform = merge.platform_automerge;
        let mode = merge.automerge_type;
        let flags = intent::Flags::from_coverage(merge, &cover);
        let expected_group = kind.group();
        let group = cover.effective.get("groupName").and_then(Value::as_str);
        let checked_age = |key: &str, expected: u64| {
            cover.effective.get(key).is_none_or(|v| {
                if v.is_null() {
                    expected == 0
                } else {
                    serde_json::from_value::<Age>(v.clone()).is_ok_and(|a| a.0 == expected)
                }
            })
        };
        let supported = cover.candidate_complete
            && flags.is_some()
            && group == expected_group
            && cover.effective.get("groupSlug").is_none_or(Value::is_null)
            && (expected_group.is_some() || catalog.known_absent_group_identity(&cover))
            && !cover.effective.contains_key("rangeStrategy")
            && cover
                .effective
                .get("enabled")
                .is_none_or(|v| v.as_bool() == Some(true))
            && cover
                .effective
                .get("internalChecksFilter")
                .is_none_or(|v| v.as_str() == Some("strict"))
            && checked_age("minimumReleaseAge", age.age_seconds)
            && checked_age("minimumReleaseAgeBuffer", age.buffer_seconds)
            && age.effective_seconds == 606_600
            && source_auto
            && !platform
            && mode == groups::MergeType::Pr
            && matches!(
                cfg.versioning(&dep, None, Some("action")),
                Versioning::Semver | Versioning::GithubActions
            );
        result.push(PolicyFact {
            kind,
            effective_age_seconds: age.effective_seconds,
            group_name: expected_group,
            source_automerge: source_auto,
            source_platform_automerge: platform,
            source_automerge_type: mode,
            coverage: cover,
            supported,
            flags,
        });
    }
    Ok(result)
}

#[derive(Clone, Debug, Serialize)]
struct Candidate {
    kind: Kind,
    tag: String,
    digest: String,
    published: Option<u64>,
    pending: bool,
}
#[derive(Clone, Debug, Serialize)]
struct Lookup {
    kind: Kind,
    bucket: Option<&'static str>,
    new_tag: String,
    new_digest: String,
    pending: bool,
    pending_versions: Vec<String>,
    flattened_branch_name: String,
    flattened_group_name: Option<&'static str>,
}

fn lookup_of(
    pin: &Pin,
    candidate: &Candidate,
    pending_versions: Vec<String>,
) -> Result<Lookup, String> {
    let branch = if candidate.kind == Kind::Major {
        format!(
            "renovate/{}-{}.x",
            pin.name.replace('/', "-"),
            tag_version(&candidate.tag).ok_or(INVALID)?.major
        )
    } else {
        BRANCH.into()
    };
    Ok(Lookup {
        kind: candidate.kind,
        bucket: candidate.kind.bucket(),
        new_tag: candidate.tag.clone(),
        new_digest: candidate.digest.clone(),
        pending: candidate.pending,
        pending_versions,
        flattened_branch_name: branch,
        flattened_group_name: candidate.kind.group(),
    })
}
fn select(pin: &Pin, candidates: &[Candidate]) -> Result<Option<Lookup>, String> {
    let pending = candidates.iter().map(|c| c.pending).collect::<Vec<_>>();
    let Some((index, selected_pending)) = condition::select_bucket(&pending) else {
        return Ok(None);
    };
    let alternatives = candidates
        .iter()
        .enumerate()
        .filter(|(i, c)| condition::pending_alternative(index, selected_pending, *i, c.pending))
        .map(|(_, c)| c.tag.clone())
        .collect();
    Ok(Some(lookup_of(pin, &candidates[index], alternatives)?))
}
fn finite_lookup(
    pin: &Pin,
    observed: &Observation,
    policies: &[PolicyFact],
    now: u64,
) -> Result<(Vec<Candidate>, Vec<Lookup>), String> {
    let current = tag_version(&pin.tag).ok_or(INVALID)?;
    let current_row = observed
        .releases
        .iter()
        .find(|row| row.tag == pin.tag)
        .ok_or(INVALID)?;
    let mut ordinary = Vec::new();
    let mut major = Vec::new();
    let mut digest_candidate = None;
    let age = |kind| {
        policies
            .iter()
            .find(|p| p.kind == kind)
            .map(|p| p.effective_age_seconds)
            .ok_or(INVALID)
    };
    for release in &observed.releases {
        let Some(kind) = classify(&current, &tag_version(&release.tag).ok_or(INVALID)?) else {
            continue;
        };
        let pending = super::condition::age_pending(now, release.published, age(kind)?);
        let candidate = Candidate {
            kind,
            tag: release.tag.clone(),
            digest: release.digest.clone(),
            published: release.published,
            pending,
        };
        if kind == Kind::Major {
            major.push(candidate);
        } else {
            ordinary.push(candidate);
        }
    }
    if current_row.digest != pin.digest {
        let pending = super::condition::age_pending(now, current_row.published, age(Kind::Digest)?);
        digest_candidate = Some(Candidate {
            kind: Kind::Digest,
            tag: pin.tag.clone(),
            digest: current_row.digest.clone(),
            published: current_row.published,
            pending,
        });
    }
    let mut lookups = Vec::new();
    if let Some(row) = select(pin, &ordinary)? {
        lookups.push(row);
    }
    if let Some(row) = select(pin, &major)? {
        lookups.push(row);
    }
    if let Some(row) = &digest_candidate {
        lookups.push(lookup_of(pin, row, Vec::new())?);
    }
    ordinary.extend(major);
    ordinary.extend(digest_candidate);
    Ok((ordinary, lookups))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    HeldMissingObservation,
    HeldUnobservedSource,
    HeldMissingCurrentTag,
    HeldUnsupportedPolicy,
    FiniteLookupComplete,
}
#[derive(Debug, Serialize)]
struct ActionRow {
    pin: Pin,
    source_status: &'static str,
    source_url: Option<String>,
    status: Status,
    policies: Vec<PolicyFact>,
    candidates: Vec<Candidate>,
    lookup_proposals: Vec<Lookup>,
}
#[derive(Debug, Serialize)]
struct Member {
    name: String,
    current_tag: String,
    current_digest: String,
    lookup: Lookup,
}
#[derive(Debug, Serialize)]
struct Branch {
    identity_sha256: String,
    name: String,
    presentation_group_name: Option<&'static str>,
    group_slug: Option<&'static str>,
    source_pending: bool,
    minimum_group_size: usize,
    source_automerge: bool,
    source_platform_automerge: bool,
    source_automerge_type: groups::MergeType,
    finite_membership_complete: bool,
    merge_preview: Option<MergeIntent>,
    members: Vec<Member>,
    executable: bool,
}

fn branches(
    rows: &[ActionRow],
    trusted: &intent::Trusted,
    scope_complete: bool,
    identity_basis: &Value,
) -> Result<Vec<Branch>, String> {
    let mut groups = BTreeMap::<String, Vec<(Member, intent::Flags)>>::new();
    for row in rows {
        let ordinary = row
            .lookup_proposals
            .iter()
            .find(|u| matches!(u.kind, Kind::Patch | Kind::Minor));
        let digest = row.lookup_proposals.iter().find(|u| u.kind == Kind::Digest);
        let nonmajor = match condition::member_choice(ordinary.is_some(), digest.is_some()) {
            Some(MemberChoice::Ordinary) => ordinary,
            Some(MemberChoice::Digest) => digest,
            None => None,
        };
        let major = row.lookup_proposals.iter().find(|u| u.kind == Kind::Major);
        for selected in [nonmajor, major].into_iter().flatten() {
            let flags = row
                .policies
                .iter()
                .find(|p| p.kind == selected.kind)
                .and_then(|p| p.flags)
                .ok_or(INVALID)?;
            groups
                .entry(selected.flattened_branch_name.clone())
                .or_default()
                .push((
                    Member {
                        name: row.pin.name.clone(),
                        current_tag: row.pin.tag.clone(),
                        current_digest: row.pin.digest.clone(),
                        lookup: selected.clone(),
                    },
                    flags,
                ));
        }
    }
    let mut branches = Vec::new();
    for (name, mut members) in groups {
        let any_ready = members.iter().any(|(row, _)| !row.lookup.pending);
        members.retain(|(row, _)| condition::keep_selected_member(any_ready, row.lookup.pending));
        members.sort_by(|(a, _), (b, _)| a.name.cmp(&b.name));
        if members.is_empty() {
            return Err(INVALID.into());
        }
        let grouped = name == BRANCH;
        if !grouped && members.len() != 1 {
            return Err(INVALID.into());
        }
        let merge_preview =
            if scope_complete && any_ready {
                Some(trusted.action_group_merge_review(
                    members.iter().map(|(_, flags)| flags.merge_flags()),
                )?)
            } else {
                None
            };
        let identity_sha256 = fingerprint(&json!({
            "basis":identity_basis,"scope":SCOPE,"branch":name,
            "pending":!any_ready,"finite_membership_complete":scope_complete,
            "members":members.iter().map(|(row,_)|row).collect::<Vec<_>>(),
        }))?;
        branches.push(Branch {
            identity_sha256,
            name,
            presentation_group_name: condition::presentation_group(grouped, members.len())
                .then_some(GROUP),
            group_slug: grouped.then_some(SLUG),
            source_pending: !any_ready,
            minimum_group_size: 1,
            source_automerge: true,
            source_platform_automerge: false,
            source_automerge_type: groups::MergeType::Pr,
            finite_membership_complete: scope_complete,
            merge_preview,
            members: members.into_iter().map(|(row, _)| row).collect(),
            executable: false,
        });
    }
    Ok(branches)
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    basis: ReviewBasis,
    workflow_sha256: String,
    observation_sha256: String,
    trusted_sha256: String,
    identity_sha256: String,
    origin: Origin,
    now: u64,
    scope: &'static str,
    finite_lookup_and_membership_complete: bool,
    old_workflow_pins_checked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    finite_workflow_extraction_inventory_checked: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_extraction_skips: Option<[ExtractionSkip; 2]>,
    root_policy: intent::Quota,
    actions: Vec<ActionRow>,
    source_branch_reviews: Vec<Branch>,
    full_config_supported: bool,
    full_repository_plan: bool,
    actual_target_commit_availability_verified: bool,
    registry_availability_verified: bool,
    artifact_complete: bool,
    executable: bool,
    outside_review: [&'static str; 4],
}

pub fn inspect(mut request: Request) -> Result<Report, String> {
    let profile = &request.profile;
    if request.schema != 1
        || request.workflow.basis != profile.basis
        || request.observed.basis != profile.basis
        || request.trusted.policy.basis != profile.basis
        || request.observed.workflow_sha256 != request.workflow.sha256
        || request.trusted.workflow_sha256 != request.workflow.sha256
        || profile.basis.lock_path != "pnpm-lock.yaml"
    {
        return Err(INVALID.into());
    }
    let _lock = profile.lock_index()?;
    if super::coverage::original_lock_path(&profile.basis.config_sha256) != Some("pnpm-lock.yaml") {
        return Err(INVALID.into());
    }
    request.observed.normalize()?;
    request.trusted.policy.normalize(profile)?;
    let pins = pins(&request.workflow)?;
    let source_extraction_skips = request
        .include_extraction_skips
        .then(|| extraction_skips(&request.workflow))
        .transpose()?;
    let catalog = Catalog::parse(&profile.config, &profile.rules)?;
    let (review, local) = checked_with(&profile.config, groups::capture).ok_or(INVALID)?;
    let root_cfg = &review.settings;
    if !catalog.bucket_defaults_only()
        || !catalog.branch_defaults_only()
        || !root_cfg.separate_major_minor.unwrap_or(true)
        || root_cfg.separate_minor_patch.unwrap_or(false)
        || root_cfg.separate_multiple_minor.unwrap_or(false)
        || root_cfg.separate_multiple_major.unwrap_or(false)
    {
        return Err(INVALID.into());
    }
    let root_policy = intent::quota(profile, &request.trusted.policy)?;
    let mut wanted: BTreeMap<_, _> = request
        .observed
        .actions
        .iter()
        .map(|row| (row.name.as_str(), row))
        .collect();
    let mut scope_complete = true;
    let mut actions = Vec::new();
    for pin in pins {
        let got = wanted.remove(pin.name.as_str());
        let mut row = ActionRow {
            pin,
            source_status: "not_reviewed",
            source_url: None,
            status: Status::HeldMissingObservation,
            policies: Vec::new(),
            candidates: Vec::new(),
            lookup_proposals: Vec::new(),
        };
        if let Some(observed) = got {
            if observed.tag != row.pin.tag || observed.current_digest != row.pin.digest {
                return Err(INVALID.into());
            }
            row.source_status = observed.source.status();
            row.source_url = observed.source.url().map(str::to_owned);
            if let Some(url) = observed.source.url() {
                if url != format!("https://github.com/{}", row.pin.name) {
                    return Err(INVALID.into());
                }
                if observed.releases.iter().any(|r| r.tag == row.pin.tag) {
                    row.policies =
                        policy_facts(&review, &local, &catalog, &row.pin, &observed.source)?;
                    if row.policies.iter().all(|p| p.supported) {
                        (row.candidates, row.lookup_proposals) =
                            finite_lookup(&row.pin, observed, &row.policies, request.observed.now)?;
                        row.status = Status::FiniteLookupComplete;
                    } else {
                        row.status = Status::HeldUnsupportedPolicy;
                    }
                } else {
                    row.status = Status::HeldMissingCurrentTag;
                }
            } else {
                row.status = Status::HeldUnobservedSource;
            }
        }
        scope_complete &= matches!(&row.status, Status::FiniteLookupComplete);
        actions.push(row);
    }
    if !wanted.is_empty() {
        return Err(INVALID.into());
    }
    let observation_sha256 = fingerprint(&request.observed)?;
    let trusted_sha256 = fingerprint(&request.trusted)?;
    let mut identity_basis = json!({"basis":profile.basis,"workflow_sha256":request.workflow.sha256,"observation_sha256":observation_sha256,"trusted_sha256":trusted_sha256});
    if let Some(skips) = &source_extraction_skips {
        identity_basis["source_extraction_skips"] = json!(skips);
    }
    let source_branch_reviews = branches(
        &actions,
        &request.trusted.policy,
        scope_complete,
        &identity_basis,
    )?;
    let identity_sha256 = fingerprint(
        &json!({"scope":SCOPE,"basis":identity_basis,"finite_membership_complete":scope_complete,"branches":source_branch_reviews.iter().map(|branch|&branch.identity_sha256).collect::<Vec<_>>()}),
    )?;
    Ok(Report {
        schema: 1,
        basis: profile.basis.clone(),
        workflow_sha256: request.workflow.sha256,
        observation_sha256,
        trusted_sha256,
        identity_sha256,
        origin: request.observed.origin,
        now: request.observed.now,
        scope: SCOPE,
        finite_lookup_and_membership_complete: scope_complete,
        old_workflow_pins_checked: true,
        finite_workflow_extraction_inventory_checked: source_extraction_skips
            .as_ref()
            .map(|_| true),
        source_extraction_skips,
        root_policy,
        actions,
        source_branch_reviews,
        full_config_supported: false,
        full_repository_plan: false,
        actual_target_commit_availability_verified: false,
        registry_availability_verified: false,
        artifact_complete: false,
        executable: false,
        outside_review: [
            if request.include_extraction_skips {
                "custom_regex_and_other_repository_file_inventory"
            } else {
                "custom_regex_and_other_workflow_inventory"
            },
            "actual_tag_commit_and_timestamp_provenance",
            "artifact_preview_and_digest_grant",
            "provider_branch_pr_and_execution",
        ],
    })
}

pub(super) fn inspect_joint(
    profile: Profile,
    workflow: super::joint_source::inventory::Workflow,
    origin: Origin,
    now: u64,
    policy: intent::Trusted,
    evidence: Vec<(
        super::joint_source::inventory::Entry,
        SourceContext,
        Vec<super::joint_source::ActionRelease>,
    )>,
) -> Result<Report, String> {
    let workflow = Workflow {
        basis: workflow.basis,
        path: workflow.path,
        contents: workflow.contents,
        sha256: workflow.sha256,
    };
    let mut actions = Vec::with_capacity(evidence.len());
    for (row, source, raw_releases) in evidence {
        actions.push(Observation {
            name: row.name,
            tag: row.current_value.ok_or(INVALID)?,
            current_digest: row.current_digest.ok_or(INVALID)?,
            source,
            releases: raw_releases
                .into_iter()
                .map(|r| Release {
                    tag: r.tag,
                    digest: r.digest,
                    published: r.published,
                })
                .collect(),
        });
    }
    let observed = Observed {
        basis: profile.basis.clone(),
        workflow_sha256: workflow.sha256.clone(),
        origin,
        now,
        actions,
    };
    let trusted = Trusted {
        workflow_sha256: workflow.sha256.clone(),
        policy,
    };
    inspect(Request {
        schema: 1,
        include_extraction_skips: true,
        profile,
        workflow,
        observed,
        trusted,
    })
}
impl Report {
    pub(super) fn into_joint(self) -> Result<super::joint_source::model::Stage, String> {
        use super::joint_source::model::{Member, Stage};
        let mut flattened = vec![];
        for row in self.actions {
            for p in row.lookup_proposals {
                let facts = row
                    .policies
                    .iter()
                    .find(|fact| fact.kind == p.kind)
                    .ok_or(INVALID)?;
                flattened.push(Member {
                    manager: "github-actions",
                    file: PATH.into(),
                    dep_type: Some("action".into()),
                    name: Some(row.pin.name.clone()),
                    kind: p.kind.label(),
                    bucket: p.bucket,
                    current_value: Some(row.pin.tag.clone()),
                    current_version: Some(row.pin.tag.clone()),
                    current_digest: Some(row.pin.digest.clone()),
                    release: (p.kind != Kind::Digest).then(|| p.new_tag.clone()),
                    value: Some(p.new_tag),
                    digest: Some(p.new_digest),
                    pending: p.pending,
                    pending_versions: p.pending_versions,
                    lockfile_update: false,
                    source_is_bump: false,
                    source_branch_name: p.flattened_branch_name,
                    source_group_name: p.flattened_group_name.map(str::to_owned),
                    source_group_slug: p
                        .flattened_group_name
                        .map(|_| "github-actions-non-major-updates".into()),
                    source_file_replace_position: None,
                    source_automerge: facts.source_automerge,
                    source_platform_automerge: facts.source_platform_automerge,
                    source_automerge_type: facts.source_automerge_type,
                    source_minimum_group_size: 1,
                });
            }
        }
        Ok(Stage {
            lane: "actions",
            complete: self.finite_lookup_and_membership_complete,
            flattened,
        })
    }
}

/// Complete-tree internal adapter for one independently extracted pinned
/// occurrence. The old three-pin CI-only request/report remains unchanged.
pub(super) fn review_pinned_occurrence(
    review: &super::super::Review,
    local: &groups::Local,
    catalog: &Catalog,
    row: &super::complete_tree_source::Entry,
    source: &SourceContext,
    raw: &[super::joint_source::ActionRelease],
    now: u64,
) -> Result<super::complete_tree_candidate::OccurrenceReview, String> {
    use super::complete_tree_candidate::{OccurrenceReview, Proposal, SourceBranch};
    let pin = Pin {
        name: row.name.clone(),
        tag: row.current_value.clone().ok_or(INVALID)?,
        digest: row.current_digest.clone().ok_or(INVALID)?,
    };
    if !canonical_action(&pin.name)
        || tag_version(&pin.tag).is_none()
        || !commit(&pin.digest)
        || raw.len() > MAX_RELEASES
        || now > MAX_SECONDS
    {
        return Err(INVALID.into());
    }
    let mut observed = Observation {
        name: pin.name.clone(),
        tag: pin.tag.clone(),
        current_digest: pin.digest.clone(),
        source: source.clone(),
        releases: raw
            .iter()
            .map(|r| Release {
                tag: r.tag.clone(),
                digest: r.digest.clone(),
                published: r.published,
            })
            .collect(),
    };
    if observed.releases.iter().any(|r| {
        tag_version(&r.tag).is_none()
            || !commit(&r.digest)
            || r.published.is_some_and(|ts| ts > MAX_SECONDS)
    }) {
        return Err(INVALID.into());
    }
    observed
        .releases
        .sort_by_cached_key(|r| tag_version(&r.tag));
    if observed
        .releases
        .windows(2)
        .any(|pair| pair[0].tag == pair[1].tag)
    {
        return Err(INVALID.into());
    }
    if !observed.releases.iter().any(|r| r.tag == pin.tag) {
        return Ok(OccurrenceReview::held(
            row,
            "held_missing_current_action_tag",
        ));
    }
    let facts = policy_facts_at(review, local, catalog, &pin, source, &row.file)?;
    if !facts.iter().all(|fact| fact.supported) {
        return Ok(OccurrenceReview::held(
            row,
            "held_unsupported_action_policy",
        ));
    }
    let (_, lookups) = finite_lookup(&pin, &observed, &facts, now)?;
    let mut proposals = Vec::with_capacity(lookups.len());
    for p in lookups {
        let fact = facts.iter().find(|f| f.kind == p.kind).ok_or(INVALID)?;
        let mut out = Proposal::for_occurrence(
            row,
            source,
            Some(pin.tag.clone()),
            p.kind.label(),
            SourceBranch {
                name: p.flattened_branch_name,
                group_name: p.flattened_group_name.map(str::to_owned),
                group_slug: p.flattened_group_name.map(|_| SLUG.into()),
                automerge: fact.source_automerge,
                platform_automerge: fact.source_platform_automerge,
                automerge_type: fact.source_automerge_type,
                minimum_group_size: 1,
            },
        );
        out.bucket = p.bucket;
        out.release = (p.kind != Kind::Digest).then(|| p.new_tag.clone());
        out.value = Some(p.new_tag);
        out.digest = Some(p.new_digest);
        out.pending = p.pending;
        out.pending_versions = p.pending_versions;
        proposals.push(out);
    }
    Ok(OccurrenceReview::reviewed(
        row,
        Some(pin.tag),
        None,
        proposals,
    ))
}

/// Reuse the already separately checked bucket selection condition for the
/// distinct floating occurrence lane; inputs are sorted raw tag candidates.
pub(super) fn occurrence_bucket(pending: &[bool]) -> Option<(usize, bool)> {
    condition::select_bucket(pending)
}
pub(super) fn occurrence_pending_alternative(
    selected: usize,
    all_pending: bool,
    index: usize,
    pending: bool,
) -> bool {
    condition::pending_alternative(selected, all_pending, index, pending)
}
