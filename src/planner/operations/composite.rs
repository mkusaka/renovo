//! Compose a finite, read-only ordinary npm candidate review from the
//! two pinned original profiles. No snapshot is executable or authorizes a
//! provider, artifact, lock rewrite, PR, merge or repository operation.
pub mod action_stage;
mod branch_scope;
mod bucket;
mod complete_tree_action;
mod complete_tree_action_artifact;
pub mod complete_tree_artifact;
pub mod complete_tree_candidate;
pub mod complete_tree_source;
mod condition;
mod coverage;
mod intent;
pub mod joint_source;
pub mod maintenance_branch;
pub mod metadata_stage;
pub mod ordinary_source_branch;
mod original_branch_presentation;
mod original_combined_presentation;
pub mod original_historical_range;
pub(crate) mod original_internal_checks;
mod original_mixed_app_node;
mod original_mixed_pin_lifecycle;
mod original_package_manager_lifecycle;
pub mod original_pi_node24;
mod original_pure_actions;
mod original_regex_ordinary;
mod original_remaining_ordinary;
pub mod original_tree_pins;
pub mod original_whole_lifecycle;
pub mod raw_pin;
mod release_metadata;
pub use release_metadata::package_manager::{
    Report as PackageManagerStageReport, Request as PackageManagerStageRequest,
    inspect as inspect_package_manager_stage,
};
pub use release_metadata::peer_engine::{
    Report as PeerEngineStageReport, Request as PeerEngineStageRequest,
    inspect as inspect_peer_engine_stage,
};
pub(in crate::planner) use release_metadata::{npm_exact_admitted, rank as npm_rank};
pub mod replacement_stage;
use super::{INVALID, age, candidate_groups, candidates, checked_with, groups, ranges};
use crate::{
    Dependency, Update,
    lockfile::{Strict, npm::DirectRanges},
    planner::{Config, config, time::Age, validate_source, versioning::Versioning},
};
use coverage::{Catalog, Coverage, Source};
use semver::Version;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const MAX_DECLARATIONS: usize = 128;
const MAX_RELEASES: usize = 256;
const MAX_TEXT: usize = 1024 * 1024;
const MAX_LOCK: usize = 8 * MAX_TEXT;
const MAX_SECONDS: u64 = 253_402_300_799;
const PINNED_GROUP_CATALOG: &str =
    "aa7239faca42a3d2a33a9c955f5a71e8f3258d50c7e6501563cac05412a97282";

fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    reader: D,
) -> Result<Option<T>, D::Error> {
    Option::<T>::deserialize(reader)
}
fn digest(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}
fn fingerprint(value: &impl Serialize) -> Result<String, String> {
    let bytes = serde_json::to_vec(value).map_err(|_| INVALID)?;
    Ok(format!("{:x}", Sha256::digest(bytes)))
}
fn valid_base(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value.bytes().all(|b| b.is_ascii_hexdigit())
        && value.bytes().any(|b| b != b'0')
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct ReviewBasis {
    base: String,
    config_sha256: String,
    manifest_sha256: String,
    lock_path: String,
    lock_sha256: String,
    rules_sha256: String,
    recommended_groups_sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    #[serde(default)]
    scope: Scope,
    profile: Profile,
    observed: Observed,
    trusted: intent::Trusted,
    #[serde(default)]
    source_catalog: Option<release_metadata::Mode>,
}

/// The original patch-only behavior remains the default. Non-major scope
/// explicitly selects from the source's shared patch+minor bucket and treats
/// separate major buckets as outside, never as reviewed ordinary updates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Scope {
    #[default]
    #[serde(rename = "ordinary_patch")]
    Patch,
    #[serde(rename = "ordinary_non_major")]
    NonMajor,
    #[serde(rename = "ordinary_major")]
    Major,
    #[serde(rename = "ordinary_separate_buckets")]
    SeparateBuckets,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lane {
    PatchOnly,
    NonMajor,
    Major,
    IndependentMajor,
    IndependentNonMajor,
    HeldOutsidePatch,
}
impl Lane {
    fn label(self) -> Option<&'static str> {
        match self {
            Self::PatchOnly => bucket::ReviewBucket::PatchOnly,
            Self::NonMajor | Self::IndependentNonMajor => bucket::ReviewBucket::SharedNonMajor,
            Self::Major | Self::IndependentMajor => bucket::ReviewBucket::IndependentMajor,
            Self::HeldOutsidePatch => bucket::ReviewBucket::HeldOutsidePatch,
        }
        .label()
    }
    fn active_bucket(self) -> Option<branch_scope::BranchBucket> {
        match self {
            Self::PatchOnly | Self::NonMajor => Some(branch_scope::BranchBucket::NonMajor),
            Self::Major => Some(branch_scope::BranchBucket::Major),
            _ => None,
        }
    }
}
impl Scope {
    fn branch_mode(self) -> bool {
        matches!(self, Self::Major | Self::SeparateBuckets)
    }
    fn lane(self, kind: &str) -> Option<Lane> {
        let kind = match kind {
            "patch" => bucket::Kind::Patch,
            "minor" => bucket::Kind::Minor,
            "major" => bucket::Kind::Major,
            _ => return None,
        };
        if self.branch_mode() {
            let which = if kind == bucket::Kind::Major {
                branch_scope::BranchBucket::Major
            } else {
                branch_scope::BranchBucket::NonMajor
            };
            return Some(if !branch_scope::admitted(self == Self::Major, which) {
                Lane::IndependentNonMajor
            } else if which == branch_scope::BranchBucket::Major {
                Lane::Major
            } else {
                Lane::NonMajor
            });
        }
        Some(match bucket::review_bucket(self == Self::NonMajor, kind) {
            bucket::ReviewBucket::PatchOnly => Lane::PatchOnly,
            bucket::ReviewBucket::SharedNonMajor => Lane::NonMajor,
            bucket::ReviewBucket::IndependentMajor => Lane::IndependentMajor,
            bucket::ReviewBucket::HeldOutsidePatch => Lane::HeldOutsidePatch,
        })
    }
    fn selected_candidate(self) -> CandidateStatus {
        match self {
            Self::Patch => CandidateStatus::SelectedInFinitePatchScope,
            Self::NonMajor => CandidateStatus::SelectedInFiniteNonMajorScope,
            Self::Major => CandidateStatus::SelectedInFiniteMajorScope,
            Self::SeparateBuckets => CandidateStatus::SelectedInFiniteSeparateBucketsScope,
        }
    }
    fn selected_declaration(self) -> DeclarationStatus {
        match self {
            Self::Patch => DeclarationStatus::SelectedInFinitePatchScope,
            Self::NonMajor => DeclarationStatus::SelectedInFiniteNonMajorScope,
            Self::Major => DeclarationStatus::SelectedInFiniteMajorScope,
            Self::SeparateBuckets => DeclarationStatus::SelectedInFiniteSeparateBucketsScope,
        }
    }
    fn no_advancing_declaration(self) -> DeclarationStatus {
        match self {
            Self::Patch => DeclarationStatus::NoAdvancingPatchInFiniteCatalog,
            Self::NonMajor => DeclarationStatus::NoAdvancingNonMajorInFiniteCatalog,
            Self::Major => DeclarationStatus::NoAdvancingMajorInFiniteCatalog,
            Self::SeparateBuckets => DeclarationStatus::NoAdvancingOrdinaryInFiniteCatalog,
        }
    }
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    basis: ReviewBasis,
    config: String,
    manifest: String,
    lock: String,
    rules: String,
    recommended_groups: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Origin {
    SyntheticFinite,
    ReviewedFinite,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observed {
    basis: ReviewBasis,
    origin: Origin,
    now: u64,
    declarations: Vec<Observation>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    dep_type: String,
    dep_name: String,
    current_version: String,
    source: SourceContext,
    releases: Vec<Release>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
enum SourceContext {
    Unobserved,
    Observed {
        #[serde(deserialize_with = "nullable")]
        url: Option<String>,
    },
}
impl SourceContext {
    fn source(&self) -> Source<'_> {
        match self {
            Self::Unobserved => Source::Unobserved,
            Self::Observed { url } => Source::Observed(url.as_deref()),
        }
    }
    fn status(&self) -> &'static str {
        match self {
            Self::Unobserved => "unobserved",
            Self::Observed { url: None } => "observed_absent",
            Self::Observed { url: Some(_) } => "observed_present",
        }
    }
    fn url(&self) -> Option<&str> {
        match self {
            Self::Unobserved => None,
            Self::Observed { url } => url.as_deref(),
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Release {
    version: String,
    #[serde(deserialize_with = "nullable")]
    published: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
struct DependencyKey {
    dep_type: &'static str,
    dep_name: String,
    dependency: Dependency,
}

#[derive(Debug, Clone, Serialize)]
struct CandidateKey {
    declaration: DependencyKey,
    locked_version: String,
    target: String,
    source_sha256: String,
    source_status: &'static str,
    publication_timestamp: Option<u64>,
}

#[derive(Debug, Serialize)]
struct CandidateReport {
    key: CandidateKey,
    kind: Option<&'static str>,
    review_bucket: Option<&'static str>,
    cover: Option<Coverage>,
    effective_age_seconds: Option<u64>,
    group_name: Option<String>,
    group_slug: Option<String>,
    branch: Option<branch_scope::CandidateBranch>,
    next_value: Option<String>,
    status: CandidateStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum CandidateStatus {
    CurrentOrOlder,
    OutsidePatchSelectionScope,
    OutsideIndependentMajorScope,
    OutsideIndependentNonMajorScope,
    HeldUnmodeledRuleEffect,
    HeldLocalSelectionPolicy,
    HeldComponentDisagreement,
    Disabled,
    HeldNonBumpRangeWorkflow,
    HeldUngroupedBranchIdentity,
    HeldGroupSlugIdentity,
    HeldBranchIdentity,
    AgePending,
    Eligible,
    SelectedInFinitePatchScope,
    SelectedInFiniteNonMajorScope,
    SelectedInFiniteMajorScope,
    SelectedInFiniteSeparateBucketsScope,
}
impl CandidateStatus {
    fn is_hold(self) -> bool {
        match self {
            Self::OutsidePatchSelectionScope
            | Self::HeldUnmodeledRuleEffect
            | Self::HeldLocalSelectionPolicy
            | Self::HeldComponentDisagreement
            | Self::HeldNonBumpRangeWorkflow
            | Self::HeldUngroupedBranchIdentity
            | Self::HeldGroupSlugIdentity
            | Self::HeldBranchIdentity => true,
            Self::CurrentOrOlder
            | Self::OutsideIndependentMajorScope
            | Self::OutsideIndependentNonMajorScope
            | Self::Disabled
            | Self::AgePending
            | Self::Eligible
            | Self::SelectedInFinitePatchScope
            | Self::SelectedInFiniteNonMajorScope
            | Self::SelectedInFiniteMajorScope
            | Self::SelectedInFiniteSeparateBucketsScope => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum DeclarationStatus {
    OutsideOrdinaryDirectScope,
    HeldAmbiguousOrAliasedDirectDeclaration,
    HeldMissingDirectLock,
    HeldMissingFiniteCatalog,
    HeldCurrentReleaseUnobserved,
    HeldRawCurrentMayDiffer,
    HeldMissingSourceCatalog,
    HeldSourceCatalogMetadata,
    SelectedInFinitePatchScope,
    SelectedInFiniteNonMajorScope,
    SelectedInFiniteMajorScope,
    SelectedInFiniteSeparateBucketsScope,
    HeldCandidate,
    PendingOnly,
    NoAdvancingPatchInFiniteCatalog,
    NoAdvancingNonMajorInFiniteCatalog,
    NoAdvancingMajorInFiniteCatalog,
    NoAdvancingOrdinaryInFiniteCatalog,
}

#[derive(Debug, Serialize)]
struct DeclarationReport {
    key: DependencyKey,
    locked_version: Option<String>,
    status: DeclarationStatus,
    candidates: Vec<CandidateReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_catalog: Option<release_metadata::Review>,
}

#[derive(Clone, Debug, Serialize)]
struct Chosen {
    key: CandidateKey,
    update: Update,
    merge: Option<intent::Flags>,
    operations_checked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    branch: Option<branch_scope::CandidateBranch>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    basis: ReviewBasis,
    observation_sha256: String,
    trusted_sha256: String,
    origin: Origin,
    now: u64,
    scope: Scope,
    finite_scope_complete: bool,
    finite_ordinary_non_major_scope_complete: bool,
    finite_ordinary_major_scope_complete: bool,
    finite_separate_buckets_scope_complete: bool,
    finite_ordinary_patch_scope_complete: bool,
    full_config_supported: bool,
    full_repository_plan: bool,
    registry_availability_verified: bool,
    artifact_complete: bool,
    executable: bool,
    root_policy: intent::Quota,
    outside_review: BTreeSet<&'static str>,
    declarations: Vec<DeclarationReport>,
    groups: Vec<intent::GroupReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_catalog: Option<release_metadata::Summary>,
}

fn stable(value: &str) -> Option<Version> {
    if value.len() > 128 {
        return None;
    }
    let version = Version::parse(value).ok()?;
    (version.to_string() == value
        && version.pre.is_empty()
        && version.build.is_empty()
        && [version.major, version.minor, version.patch]
            .into_iter()
            .all(|n| n < (1u64 << 53)))
    .then_some(version)
}

fn prefix(value: &str) -> (&str, &str) {
    if value.starts_with(['^', '~']) {
        value.split_at(1)
    } else {
        ("", value)
    }
}

impl Profile {
    fn validate_basis(&self) -> Result<(), String> {
        let basis = &self.basis;
        if !valid_base(&basis.base)
            || self.config.len() > MAX_TEXT
            || self.manifest.len() > MAX_TEXT
            || self.lock.len() > MAX_LOCK
            || self.rules.len() > coverage::MAX_CATALOG
            || self.recommended_groups.len() > MAX_TEXT
            || digest(&self.config) != basis.config_sha256
            || digest(&self.manifest) != basis.manifest_sha256
            || digest(&self.lock) != basis.lock_sha256
            || digest(&self.rules) != basis.rules_sha256
            || digest(&self.recommended_groups) != basis.recommended_groups_sha256
            || basis.recommended_groups_sha256 != PINNED_GROUP_CATALOG
        {
            return Err(INVALID.into());
        }
        if !matches!(basis.lock_path.as_str(), "yarn.lock" | "pnpm-lock.yaml") {
            return Err(INVALID.into());
        }
        Ok(())
    }

    fn lock_index(&self) -> Result<DirectRanges, String> {
        self.validate_basis()?;
        match self.basis.lock_path.as_str() {
            "yarn.lock" => DirectRanges::yarn(&self.manifest, &self.lock),
            "pnpm-lock.yaml" => DirectRanges::pnpm(&self.manifest, &self.lock),
            _ => None,
        }
        .ok_or_else(|| INVALID.into())
    }
}

impl Observed {
    fn normalize(&mut self) -> Result<(), String> {
        if self.now > MAX_SECONDS || self.declarations.len() > MAX_DECLARATIONS {
            return Err(INVALID.into());
        }
        let mut count = 0;
        for obs in &mut self.declarations {
            if stable(&obs.current_version).is_none()
                || obs.dep_type.len() > 32
                || obs.dep_name.len() > 214
                || obs.releases.len() > MAX_RELEASES
            {
                return Err(INVALID.into());
            }
            if let Some(url) = obs.source.url() {
                validate_source(url)?;
            }
            count += obs.releases.len();
            if count > MAX_RELEASES {
                return Err(INVALID.into());
            }
            obs.releases.sort_by(|a, b| a.version.cmp(&b.version));
            if obs.releases.iter().any(|release| {
                stable(&release.version).is_none()
                    || release.published.is_some_and(|ts| ts > MAX_SECONDS)
            }) || obs
                .releases
                .windows(2)
                .any(|pair| pair[0].version == pair[1].version)
            {
                return Err(INVALID.into());
            }
        }
        self.declarations
            .sort_by(|a, b| (&a.dep_type, &a.dep_name).cmp(&(&b.dep_type, &b.dep_name)));
        if self.declarations.windows(2).any(|pair| {
            pair[0].dep_type == pair[1].dep_type && pair[0].dep_name == pair[1].dep_name
        }) {
            return Err(INVALID.into());
        }
        Ok(())
    }
}

struct Policy {
    catalog: Catalog,
    base: Config,
    review: super::Review,
    group: groups::Local,
    range: Vec<bool>,
}

impl Policy {
    fn new(profile: &Profile, scope: Scope) -> Result<Self, String> {
        let catalog = Catalog::parse(&profile.config, &profile.rules)?;
        let base =
            config::recommended_groups(profile.recommended_groups.clone()).map_err(|_| INVALID)?;
        let (review, (group, range)) = checked_with(&profile.config, |root| {
            candidate_groups::capture(root)?;
            Some((groups::capture(root)?, ranges::capture(root)?))
        })
        .ok_or(INVALID)?;
        age::validated(&review)?;
        if scope != Scope::Patch {
            // The exact pinned full rule catalogs have no bucket override;
            // validate local/root defaults too, instead of assuming an
            // independent major bucket for an arbitrary policy.
            let cfg = &review.settings;
            if !catalog.bucket_defaults_only()
                || (scope.branch_mode() && !catalog.branch_defaults_only())
                || !cfg.separate_major_minor.unwrap_or(true)
                || cfg.separate_minor_patch.unwrap_or(false)
                || cfg.separate_multiple_minor.unwrap_or(false)
                || cfg.separate_multiple_major.unwrap_or(false)
            {
                return Err(INVALID.into());
            }
        }
        Ok(Self {
            catalog,
            base,
            review,
            group,
            range,
        })
    }
}

/// Coverage is deliberately cross-checked against the existing independently
/// reviewed component calculators. Any disagreement in the modeled effects
/// becomes a hold, not a completed candidate.
fn effects_agree(
    cover: &Coverage,
    assignment: &candidate_groups::Assignment,
    age: &age::Decision,
    configured: ranges::Strategy,
    enabled: bool,
) -> bool {
    let get = |key| cover.effective.get(key);
    let age_matches = |key, seconds| {
        get(key).is_none_or(|value| match value {
            Value::Null => seconds == 0,
            value => serde_json::from_value::<Age>(value.clone())
                .is_ok_and(|duration| duration.0 == seconds),
        })
    };
    let same_name = get("groupName").is_none_or(|v| match v {
        Value::Null => assignment.name.is_none(),
        Value::String(name) => assignment.name.as_ref() == Some(name),
        _ => false,
    });
    // A prior slug can be replaced by a later groupName. The independently
    // implemented group assignment calculates this; a literal direct match
    // OR the canonical implied replacement is the only reviewed shape here.
    let same_slug = get("groupSlug").is_none_or(|v| match v {
        Value::Null => assignment.slug.is_none(),
        Value::String(slug) => {
            assignment.slug.as_ref() == Some(slug)
                || assignment
                    .name
                    .as_deref()
                    .and_then(crate::planner::group::simple_slug)
                    == assignment.slug
        }
        _ => false,
    });
    same_name
        && same_slug
        && age_matches("minimumReleaseAge", age.age_seconds)
        && age_matches("minimumReleaseAgeBuffer", age.buffer_seconds)
        && get("rangeStrategy").is_none_or(|v| *v == json!(configured))
        && get("enabled").is_none_or(|v| v.as_bool() == Some(enabled))
        && get("internalChecksFilter").is_none_or(|v| v.as_str() == Some("strict"))
        && get("ignoreUnstable").is_none_or(|v| v.as_bool() == Some(true))
}

/// Return the independently reviewed patch candidate and its report. Highest
/// age-eligible selection happens only after every supplied release is inspected.
fn evaluate(
    policy: &Policy,
    key: &DependencyKey,
    locked: &str,
    observation: &Observation,
    release: &Release,
    now: u64,
    scope: Scope,
) -> Result<(CandidateReport, Option<Chosen>), String> {
    let dep = &key.dependency;
    let kind = candidates::kind(locked, &release.version);
    let mut row = CandidateReport {
        key: CandidateKey {
            declaration: key.clone(),
            locked_version: locked.into(),
            target: release.version.clone(),
            source_sha256: fingerprint(&observation.source)?,
            source_status: observation.source.status(),
            publication_timestamp: release.published,
        },
        kind,
        review_bucket: kind.and_then(|kind| scope.lane(kind)).and_then(Lane::label),
        cover: None,
        effective_age_seconds: None,
        group_name: None,
        group_slug: None,
        branch: None,
        next_value: None,
        status: CandidateStatus::CurrentOrOlder,
    };
    let Some(kind) = kind else {
        return Ok((row, None));
    };
    let cover = policy.catalog.evaluate(
        dep,
        &key.dep_name,
        key.dep_type,
        kind,
        observation.source.source(),
    )?;
    let modeled = cover.candidate_complete;
    row.cover = Some(cover);
    let lane = scope.lane(kind).ok_or(INVALID)?;
    match lane {
        Lane::PatchOnly | Lane::NonMajor | Lane::Major => {}
        Lane::IndependentMajor => {
            // Full rule/catalog validation above established independent
            // source buckets. A major release is reported, never selected
            // or allowed to make non-major membership incomplete by itself.
            row.status = CandidateStatus::OutsideIndependentMajorScope;
            return Ok((row, None));
        }
        Lane::IndependentNonMajor => {
            row.status = CandidateStatus::OutsideIndependentNonMajorScope;
            return Ok((row, None));
        }
        Lane::HeldOutsidePatch => {
            row.status = CandidateStatus::OutsidePatchSelectionScope;
            return Ok((row, None));
        }
    }
    if !modeled {
        row.status = CandidateStatus::HeldUnmodeledRuleEffect;
        return Ok((row, None));
    }
    let cfg = &policy.review.settings;
    let source = observation.source.url();
    let matching = || {
        cfg.package_rules
            .iter()
            .filter(|rule| rule.matches(dep, source, &key.dep_name, Some(key.dep_type)))
    };
    let versioning = matching()
        .rev()
        .find_map(|rule| rule.versioning)
        .unwrap_or(cfg.versioning);
    let current = stable(locked).ok_or(INVALID)?;
    let local_policy =
        cfg.policy_for_rules(dep, &key.dep_name, kind, Some(&current), None, matching());
    let ignored = cfg.file_scope(dep).ok_or(INVALID)?;
    if !matches!(versioning, Versioning::Npm | Versioning::Semver)
        || local_policy.allowed.is_some()
        || local_policy.schedule.is_some()
        || cfg
            .ignore_deps
            .iter()
            .chain(ignored)
            .any(|name| name == &key.dep_name)
    {
        row.status = CandidateStatus::HeldLocalSelectionPolicy;
        return Ok((row, None));
    }
    let assignment = candidate_groups::assign(
        &policy.base,
        cfg,
        dep,
        &key.dep_name,
        key.dep_type,
        kind,
        source,
    )?;
    let (configured, resulting) = ranges::decision(
        &policy.review,
        &policy.range,
        dep,
        &key.dep_name,
        key.dep_type,
    )?;
    let mut release_age = age::Decision::new("npm", "npm", Some(key.dep_type), kind);
    release_age.apply_named(cfg, dep, &key.dep_name)?;
    row.effective_age_seconds = Some(release_age.effective_seconds);
    let cover = row.cover.as_ref().ok_or(INVALID)?;
    if !effects_agree(
        cover,
        &assignment,
        &release_age,
        configured,
        local_policy.enabled,
    ) {
        row.status = CandidateStatus::HeldComponentDisagreement;
        return Ok((row, None));
    }
    if !local_policy.enabled {
        row.status = CandidateStatus::Disabled;
        return Ok((row, None));
    }
    row.group_name = assignment.name;
    row.group_slug = assignment.slug;
    let (operator, _) = prefix(&dep.current);
    // Exact versions can use the source's early exact-value return for all
    // ordinary strategies. Preserve a caret/tilde only for the reviewed bump
    // behavior. Pin staging, lock-only, widening and replace semantics are
    // independently assessed, but cannot masquerade as this manifest edit.
    if !operator.is_empty() && resulting != ranges::Strategy::Bump {
        row.status = CandidateStatus::HeldNonBumpRangeWorkflow;
        return Ok((row, None));
    }
    if let Some(name) = row.group_name.as_deref().filter(|s| !s.trim().is_empty()) {
        // Group identity cannot depend on an inferred empty/unsupported slug.
        row.group_slug = row
            .group_slug
            .clone()
            .or_else(|| crate::planner::group::simple_slug(name));
        if row.group_slug.is_none() {
            row.status = CandidateStatus::HeldGroupSlugIdentity;
            return Ok((row, None));
        }
    } else if !scope.branch_mode() {
        row.status = CandidateStatus::HeldUngroupedBranchIdentity;
        return Ok((row, None));
    }
    if scope.branch_mode() {
        let which = lane.active_bucket().ok_or(INVALID)?;
        let target = stable(&release.version).ok_or(INVALID)?;
        let Some(branch) = branch_scope::render(
            which,
            &key.dep_name,
            row.group_name.as_deref(),
            row.group_slug.as_deref(),
            target.major,
        ) else {
            row.status = CandidateStatus::HeldBranchIdentity;
            return Ok((row, None));
        };
        row.branch = Some(branch);
    }
    row.next_value = Some(format!("{operator}{}", release.version));
    if condition::age_pending(now, release.published, release_age.effective_seconds) {
        row.status = CandidateStatus::AgePending;
        return Ok((row, None));
    }
    let flags = groups::merge_policy(
        &policy.review,
        &policy.group,
        dep,
        &key.dep_name,
        Some(key.dep_type),
        kind,
    )?;
    // Unknown operation effects cannot erase a selected candidate, but
    // prevent its group from being represented as a complete operation preview.
    let flags = intent::Flags::from_coverage(flags, cover);
    row.status = CandidateStatus::Eligible;
    let chosen = Chosen {
        key: row.key.clone(),
        update: Update {
            dep: dep.clone(),
            next: row.next_value.clone().ok_or(INVALID)?,
        },
        merge: flags,
        operations_checked: flags.is_some(),
        branch: row.branch.clone(),
    };
    Ok((row, Some(chosen)))
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum GroupKey {
    Legacy(String, String),
    Rendered(branch_scope::BranchBucket, String),
}

pub fn inspect(mut request: Request) -> Result<Report, String> {
    let profile = &request.profile;
    if request.schema != 1
        || request.observed.basis != profile.basis
        || request.trusted.basis != profile.basis
    {
        return Err(INVALID.into());
    }
    request.observed.normalize()?;
    if let Some(catalog) = &mut request.source_catalog {
        catalog.normalize(&profile.basis)?;
    }
    let lock = profile.lock_index()?;
    request.trusted.normalize(profile)?;
    let observed = &request.observed;
    let trusted = &request.trusted;
    let policy = Policy::new(profile, request.scope)?;
    // The existing mode's exact serialized observations, hashes and
    // contracts remain unchanged; an explicit source catalog binds its full
    // observed response and independent freshness policy to group identities.
    let observation_sha256 = match &request.source_catalog {
        Some(catalog) => catalog.observation_hash(observed)?,
        None => fingerprint(observed)?,
    };
    let trusted_sha256 = match &request.source_catalog {
        Some(catalog) => catalog.trusted_hash(trusted)?,
        None => fingerprint(trusted)?,
    };
    let mut source_catalog_wanted = request
        .source_catalog
        .as_ref()
        .map(release_metadata::Mode::declarations);
    let catalog_summary = request
        .source_catalog
        .as_ref()
        .map(release_metadata::Mode::summary)
        .transpose()?;
    let root_policy = intent::quota(profile, trusted)?;
    let Strict(manifest) = serde_json::from_str(&profile.manifest).map_err(|_| INVALID)?;
    let mut wanted: BTreeMap<_, _> = observed
        .declarations
        .iter()
        .map(|obs| ((obs.dep_type.clone(), obs.dep_name.clone()), obs))
        .collect();
    let mut declarations = Vec::new();
    let mut seen = BTreeMap::<(String, String), usize>::new();
    let declaration_count =
        ranges::visit(&profile.manifest, |section, name, package, requirement| {
            if matches!(
                section,
                "dependencies" | "devDependencies" | "optionalDependencies" | "peerDependencies"
            ) {
                *seen
                    .entry((package.into(), requirement.into()))
                    .or_default() += 1;
            }
            if name.len() > 214 {
                return Err(INVALID.into());
            }
            Ok(())
        })?;
    if declaration_count > MAX_DECLARATIONS {
        return Err(INVALID.into());
    }
    let mut scope_complete = true;
    let mut groups = BTreeMap::<GroupKey, Vec<Chosen>>::new();
    ranges::visit(&profile.manifest, |dep_type, name, package, requirement| {
        let key = DependencyKey {
            dep_type,
            dep_name: name.into(),
            dependency: Dependency {
                current: requirement.into(),
                datasource: "npm".into(),
                file: "package.json".into(),
                manager: "npm".into(),
                name: package.into(),
            },
        };
        let mut row = DeclarationReport {
            key,
            locked_version: None,
            status: DeclarationStatus::OutsideOrdinaryDirectScope,
            candidates: Vec::new(),
            source_catalog: None,
        };
        let observation = wanted.remove(&(dep_type.to_owned(), name.to_owned()));
        let source_evidence = source_catalog_wanted
            .as_mut()
            .and_then(|catalog| catalog.remove(&(dep_type.to_owned(), name.to_owned())));
        if !matches!(dep_type, "dependencies" | "devDependencies") {
            // These declarations are represented but not included in the
            // finite ordinary direct patch completeness claim.
            if observation.is_some() || source_evidence.is_some() {
                return Err(INVALID.into());
            }
            declarations.push(row);
            return Ok(());
        }
        // Bind section/local/package identity to the original manifest bytes.
        // No alias or repeated registry identity can consume a direct label.
        if name != package
            || manifest[dep_type][name].as_str() != Some(requirement)
            || seen.get(&(package.into(), requirement.into())) != Some(&1)
        {
            if observation.is_some() || source_evidence.is_some() {
                return Err(INVALID.into());
            }
            scope_complete = false;
            row.status = DeclarationStatus::HeldAmbiguousOrAliasedDirectDeclaration;
            declarations.push(row);
            return Ok(());
        }
        let (operator, bare) = prefix(requirement);
        let locked = if operator.is_empty() {
            // The complete Yarn/PNPM graph verifies exact direct roots even
            // when its narrow range index does not retain them individually.
            stable(bare).map(|_| bare)
        } else {
            lock.label(package, requirement)
        };
        let Some(locked) = locked.filter(|value| stable(value).is_some()) else {
            if observation.is_some() || source_evidence.is_some() {
                return Err(INVALID.into());
            }
            scope_complete = false;
            row.status = DeclarationStatus::HeldMissingDirectLock;
            declarations.push(row);
            return Ok(());
        };
        row.locked_version = Some(locked.into());
        let Some(observation) = observation else {
            scope_complete = false;
            row.status = DeclarationStatus::HeldMissingFiniteCatalog;
            declarations.push(row);
            return Ok(());
        };
        if observation.current_version != locked {
            // Contradictory provenance is invalid, not a choice between the
            // lower bound and an untrusted replacement current version.
            return Err(INVALID.into());
        }
        if let Some(catalog) = &request.source_catalog {
            let Some(evidence) = source_evidence else {
                row.status = DeclarationStatus::HeldMissingSourceCatalog;
                scope_complete = false;
                declarations.push(row);
                return Ok(());
            };
            let reviewed = release_metadata::inspect(
                &policy,
                &row.key,
                locked,
                observation,
                evidence,
                observed.now,
                catalog.max_age(),
            )?;
            let source_complete = reviewed.status == release_metadata::Status::Reviewed;
            row.source_catalog = Some(reviewed);
            if !source_complete {
                row.status = DeclarationStatus::HeldSourceCatalogMetadata;
                scope_complete = false;
                declarations.push(row);
                return Ok(());
            }
        } else {
            if !observation
                .releases
                .iter()
                .any(|release| release.version == locked)
            {
                scope_complete = false;
                row.status = DeclarationStatus::HeldCurrentReleaseUnobserved;
                declarations.push(row);
                return Ok(());
            }
            // The source bump resolver takes the lowest satisfying reviewed
            // release, which must agree with the actual direct lock in this slice.
            // A lower satisfying release is outside the verified lock-current
            // interpretation; do not silently relabel the candidate's current.
            if !operator.is_empty()
                && observation.releases.iter().any(|release| {
                    match (stable(&release.version), stable(locked)) {
                        (Some(candidate), Some(current)) if candidate < current => {
                            crate::lockfile::npm::range(requirement, Some(&candidate)) == Some(true)
                        }
                        _ => false,
                    }
                })
            {
                row.status = DeclarationStatus::HeldRawCurrentMayDiffer;
                scope_complete = false;
                declarations.push(row);
                return Ok(());
            }
        }
        let mut winners =
            BTreeMap::<branch_scope::BranchBucket, (bucket::Core, usize, Chosen)>::new();
        for release in &observation.releases {
            if row
                .source_catalog
                .as_ref()
                .is_some_and(|review| !review.admits(&release.version))
            {
                // The source metadata report preserves excluded raw rows;
                // they cannot enter ordinary candidate, age or group logic.
                continue;
            }
            let (candidate, chosen) = evaluate(
                &policy,
                &row.key,
                locked,
                observation,
                release,
                observed.now,
                request.scope,
            )?;
            if candidate.status.is_hold() {
                scope_complete = false;
            }
            if let Some(chosen) = chosen {
                let version = stable(&release.version).ok_or(INVALID)?;
                // Only canonical stable versions enter this fold, so the
                // numeric core ordering is exactly their SemVer ordering.
                let core = (version.major, version.minor, version.patch);
                let active = request
                    .scope
                    .lane(candidate.kind.ok_or(INVALID)?)
                    .and_then(Lane::active_bucket)
                    .ok_or(INVALID)?;
                if bucket::prefer_candidate(
                    winners.get(&active).map(|(current, _, _)| *current),
                    core,
                ) {
                    winners.insert(active, (core, row.candidates.len(), chosen));
                }
            }
            row.candidates.push(candidate);
        }
        if !winners.is_empty() {
            for (which, (_, index, winner)) in winners {
                row.candidates[index].status = request.scope.selected_candidate();
                let selected = &row.candidates[index];
                let key = if request.scope.branch_mode() {
                    let identity = selected.branch.as_ref().ok_or(INVALID)?;
                    if identity.bucket != which {
                        return Err(INVALID.into());
                    }
                    GroupKey::Rendered(which, identity.branch_name.clone())
                } else {
                    GroupKey::Legacy(
                        selected.group_name.clone().ok_or(INVALID)?,
                        selected.group_slug.clone().ok_or(INVALID)?,
                    )
                };
                groups.entry(key).or_default().push(winner);
            }
            row.status = request.scope.selected_declaration();
        } else {
            row.status = if row.candidates.iter().any(|c| c.status.is_hold()) {
                DeclarationStatus::HeldCandidate
            } else if row
                .candidates
                .iter()
                .any(|c| c.status == CandidateStatus::AgePending)
            {
                DeclarationStatus::PendingOnly
            } else {
                request.scope.no_advancing_declaration()
            };
        }
        declarations.push(row);
        Ok(())
    })?;
    if !wanted.is_empty()
        || source_catalog_wanted
            .as_ref()
            .is_some_and(|catalog| !catalog.is_empty())
        || declarations.len() > MAX_DECLARATIONS
    {
        return Err(INVALID.into());
    }
    let mut names = BTreeSet::new();
    let mut slugs = BTreeSet::new();
    let mut rendered_names = BTreeMap::new();
    let mut cross_collisions = BTreeSet::new();
    for key in groups.keys() {
        match key {
            GroupKey::Legacy(name, slug) => {
                if !names.insert(name) || !slugs.insert(slug) {
                    scope_complete = false;
                }
            }
            GroupKey::Rendered(bucket, name) => {
                if rendered_names
                    .insert(name, *bucket)
                    .is_some_and(|prior| prior != *bucket)
                {
                    cross_collisions.insert(name.clone());
                    scope_complete = false;
                }
            }
        }
    }
    let mut branch_holds = BTreeMap::new();
    for (key, members) in &groups {
        if let GroupKey::Rendered(_, name) = key {
            let branches = members
                .iter()
                .map(|row| row.branch.as_ref().ok_or(INVALID))
                .collect::<Result<Vec<_>, _>>()?;
            let reason = if cross_collisions.contains(name) {
                Some("cross_bucket_branch_name_collision")
            } else {
                branch_scope::membership_reason(&branches)
            };
            if let Some(reason) = reason {
                branch_holds.insert(key.clone(), reason);
                scope_complete = false;
            }
        }
    }
    let mut reviewed_groups = Vec::new();
    for (key, members) in groups {
        let hold = branch_holds.get(&key).copied();
        let identity = match key {
            GroupKey::Legacy(name, slug) => intent::GroupIdentity::Legacy { name, slug },
            GroupKey::Rendered(bucket, branch_name) => intent::GroupIdentity::Rendered {
                bucket,
                branch_name,
                hold,
            },
        };
        reviewed_groups.push(intent::compose(
            profile,
            trusted,
            (&observation_sha256, &trusted_sha256, request.scope),
            identity,
            members,
            scope_complete,
        )?);
    }
    Ok(Report {
        schema: 1,
        basis: profile.basis.clone(),
        observation_sha256,
        trusted_sha256,
        origin: observed.origin,
        now: observed.now,
        scope: request.scope,
        finite_scope_complete: scope_complete,
        finite_ordinary_non_major_scope_complete: request.scope == Scope::NonMajor
            && scope_complete,
        finite_ordinary_major_scope_complete: request.scope == Scope::Major && scope_complete,
        finite_separate_buckets_scope_complete: request.scope == Scope::SeparateBuckets
            && scope_complete,
        finite_ordinary_patch_scope_complete: request.scope == Scope::Patch && scope_complete,
        full_config_supported: false,
        full_repository_plan: false,
        registry_availability_verified: false,
        artifact_complete: false,
        executable: false,
        root_policy,
        outside_review: BTreeSet::from([
            "full_registry_lookup_and_availability",
            "source_prelookup_transforms",
            "peer_widening_and_aliases",
            "package_manager_and_engines",
            "non_npm_and_custom_managers",
            match request.scope {
                Scope::Patch => "minor_major_pin_digest_replacement_workflows",
                Scope::NonMajor => "major_pin_digest_replacement_workflows",
                Scope::Major => "nonmajor_pin_digest_replacement_workflows",
                Scope::SeparateBuckets => "pin_digest_replacement_workflows",
            },
            "lock_file_maintenance",
            "package_manager_release_age_sync",
            "abandonment_and_dashboard_rows",
            "pr_presentation_and_semantic_names",
            if request.scope.branch_mode() {
                "arbitrary_branch_templates_and_full_actual_membership"
            } else {
                "branch_rendering_and_actual_membership"
            },
            "artifact_and_provider_execution",
        ]),
        declarations,
        groups: reviewed_groups,
        source_catalog: catalog_summary,
    })
}

#[cfg(test)]
mod tests {
    use super::{Observed, fingerprint};
    use serde_json::{Value, json};

    fn basis() -> Value {
        json!({"base":"a".repeat(40),"config_sha256":"1".repeat(64),
            "manifest_sha256":"2".repeat(64),"lock_path":"yarn.lock",
            "lock_sha256":"3".repeat(64),"rules_sha256":"4".repeat(64),
            "recommended_groups_sha256":"5".repeat(64)})
    }
    fn declaration(name: &str) -> Value {
        json!({"dep_type":"dependencies","dep_name":name,"current_version":"1.0.0",
            "source":{"status":"observed","url":null},"releases":[
            {"version":"1.0.0","published":null},{"version":"1.0.1","published":0}]})
    }
    fn observed(declarations: Vec<Value>) -> Value {
        json!({"basis":basis(),"origin":"synthetic_finite","now":123,"declarations":declarations})
    }

    #[test]
    fn finite_catalog_hash_is_stable_only_under_order_not_observation_changes() -> Result<(), String>
    {
        let left = observed(vec![declaration("a"), declaration("b")]);
        let mut right = observed(vec![declaration("b"), declaration("a")]);
        right["declarations"][0]["releases"]
            .as_array_mut()
            .unwrap()
            .reverse();
        let mut a: Observed = serde_json::from_value(left).unwrap();
        let mut b: Observed = serde_json::from_value(right.clone()).unwrap();
        a.normalize()?;
        b.normalize()?;
        assert_eq!(fingerprint(&a)?, fingerprint(&b)?);
        right["declarations"][0]["source"] = json!({"status":"unobserved"});
        let mut c: Observed = serde_json::from_value(right).unwrap();
        c.normalize()?;
        assert_ne!(fingerprint(&a)?, fingerprint(&c)?);
        Ok(())
    }

    #[test]
    fn finite_catalog_rejects_duplicates_unsupported_labels_and_missing_null_observations() {
        let mut duplicate = declaration("a");
        duplicate["releases"][1]["version"] = json!("1.0.0");
        let mut malformed = declaration("a");
        malformed["releases"][1]["version"] = json!("1.0.1-alpha.1");
        for value in [
            observed(vec![declaration("a"), declaration("a")]),
            observed(vec![duplicate]),
            observed(vec![malformed]),
        ] {
            let mut parsed: Observed = serde_json::from_value(value).unwrap();
            assert!(parsed.normalize().is_err());
        }
        let mut missing = declaration("a");
        missing["source"] = json!({"status":"observed"});
        assert!(serde_json::from_value::<Observed>(observed(vec![missing])).is_err());
        let mut missing = declaration("a");
        missing["releases"][0]
            .as_object_mut()
            .unwrap()
            .remove("published");
        assert!(serde_json::from_value::<Observed>(observed(vec![missing])).is_err());
    }
}
