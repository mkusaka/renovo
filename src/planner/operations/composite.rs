//! Compose a finite, read-only ordinary npm patch candidate review from the
//! two pinned original profiles. No snapshot is executable or authorizes a
//! provider, artifact, lock rewrite, PR, merge or repository operation.
mod condition;
mod coverage;
mod intent;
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
    profile: Profile,
    observed: Observed,
    trusted: intent::Trusted,
}

#[derive(Deserialize)]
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

#[derive(Deserialize, Serialize)]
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
    cover: Option<Coverage>,
    effective_age_seconds: Option<u64>,
    group_name: Option<String>,
    group_slug: Option<String>,
    next_value: Option<String>,
    status: CandidateStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum CandidateStatus {
    CurrentOrOlder,
    OutsidePatchSelectionScope,
    HeldUnmodeledRuleEffect,
    HeldLocalSelectionPolicy,
    HeldComponentDisagreement,
    Disabled,
    HeldNonBumpRangeWorkflow,
    HeldUngroupedBranchIdentity,
    HeldGroupSlugIdentity,
    AgePending,
    Eligible,
    SelectedInFinitePatchScope,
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
            | Self::HeldGroupSlugIdentity => true,
            Self::CurrentOrOlder
            | Self::Disabled
            | Self::AgePending
            | Self::Eligible
            | Self::SelectedInFinitePatchScope => false,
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
    SelectedInFinitePatchScope,
    HeldCandidate,
    PendingOnly,
    NoAdvancingPatchInFiniteCatalog,
}

#[derive(Debug, Serialize)]
struct DeclarationReport {
    key: DependencyKey,
    locked_version: Option<String>,
    status: DeclarationStatus,
    candidates: Vec<CandidateReport>,
}

#[derive(Clone, Debug, Serialize)]
struct Chosen {
    key: CandidateKey,
    update: Update,
    merge: Option<intent::Flags>,
    operations_checked: bool,
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    basis: ReviewBasis,
    observation_sha256: String,
    trusted_sha256: String,
    origin: Origin,
    now: u64,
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
    fn lock_index(&self) -> Result<DirectRanges, String> {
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
        match basis.lock_path.as_str() {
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
    fn new(profile: &Profile) -> Result<Self, String> {
        let catalog = Catalog::parse(&profile.config, &profile.rules)?;
        let base =
            config::recommended_groups(profile.recommended_groups.clone()).map_err(|_| INVALID)?;
        let (review, (group, range)) = checked_with(&profile.config, |root| {
            candidate_groups::capture(root)?;
            Some((groups::capture(root)?, ranges::capture(root)?))
        })
        .ok_or(INVALID)?;
        age::validated(&review)?;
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
        cover: None,
        effective_age_seconds: None,
        group_name: None,
        group_slug: None,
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
    if kind != "patch" {
        row.status = CandidateStatus::OutsidePatchSelectionScope;
        return Ok((row, None));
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
    let Some(name) = row.group_name.as_deref().filter(|s| !s.trim().is_empty()) else {
        row.status = CandidateStatus::HeldUngroupedBranchIdentity;
        return Ok((row, None));
    };
    // Group identity cannot depend on an inferred empty or unsupported slug.
    let slug = row
        .group_slug
        .clone()
        .or_else(|| crate::planner::group::simple_slug(name));
    if slug.is_none() {
        row.status = CandidateStatus::HeldGroupSlugIdentity;
        return Ok((row, None));
    }
    row.group_slug = slug;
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
    };
    Ok((row, Some(chosen)))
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
    let lock = profile.lock_index()?;
    request.trusted.normalize(profile)?;
    let observed = &request.observed;
    let trusted = &request.trusted;
    let policy = Policy::new(profile)?;
    let observation_sha256 = fingerprint(observed)?;
    let trusted_sha256 = fingerprint(trusted)?;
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
    let mut groups = BTreeMap::<(String, String), Vec<Chosen>>::new();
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
        };
        let observation = wanted.remove(&(dep_type.to_owned(), name.to_owned()));
        if !matches!(dep_type, "dependencies" | "devDependencies") {
            // These declarations are represented but not included in the
            // finite ordinary direct patch completeness claim.
            if observation.is_some() {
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
            if observation.is_some() {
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
            if observation.is_some() {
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
        let mut winner: Option<(Version, usize, Chosen)> = None;
        for release in &observation.releases {
            let (candidate, chosen) = evaluate(
                &policy,
                &row.key,
                locked,
                observation,
                release,
                observed.now,
            )?;
            if candidate.status.is_hold() {
                scope_complete = false;
            }
            if let Some(chosen) = chosen {
                let version = stable(&release.version).ok_or(INVALID)?;
                if winner
                    .as_ref()
                    .is_none_or(|(current, _, _)| version > *current)
                {
                    winner = Some((version, row.candidates.len(), chosen));
                }
            }
            row.candidates.push(candidate);
        }
        if let Some((_, index, winner)) = winner {
            row.candidates[index].status = CandidateStatus::SelectedInFinitePatchScope;
            let selected = &row.candidates[index];
            let group = selected.group_name.clone().ok_or(INVALID)?;
            let slug = selected.group_slug.clone().ok_or(INVALID)?;
            groups.entry((group, slug)).or_default().push(winner);
            row.status = DeclarationStatus::SelectedInFinitePatchScope;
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
                DeclarationStatus::NoAdvancingPatchInFiniteCatalog
            };
        }
        declarations.push(row);
        Ok(())
    })?;
    if !wanted.is_empty() || declarations.len() > MAX_DECLARATIONS {
        return Err(INVALID.into());
    }
    let mut names = BTreeSet::new();
    let mut slugs = BTreeSet::new();
    if groups
        .keys()
        .any(|(name, slug)| !names.insert(name) || !slugs.insert(slug))
    {
        // Name/slug disagreement might alias groups during branch rendering;
        // do not collapse or present such membership as complete.
        scope_complete = false;
    }
    let mut reviewed_groups = Vec::new();
    for ((name, slug), members) in groups {
        reviewed_groups.push(intent::compose(
            profile,
            trusted,
            (&observation_sha256, &trusted_sha256),
            name,
            slug,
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
        finite_ordinary_patch_scope_complete: scope_complete,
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
            "minor_major_pin_digest_replacement_workflows",
            "lock_file_maintenance",
            "package_manager_release_age_sync",
            "abandonment_and_dashboard_rows",
            "pr_presentation_and_semantic_names",
            "branch_rendering_and_actual_membership",
            "artifact_and_provider_execution",
        ]),
        declarations,
        groups: reviewed_groups,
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
