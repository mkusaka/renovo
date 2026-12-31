//! Source-compatible stage projection for the canonical stable caret pin
//! workflow under the two exact original raw profiles. It never constructs
//! a patch or an ordinary Group: a selected release may differ from its
//! literal manifest range, and raw pin may conflict with actual lock.
mod condition;
use super::{
    Catalog, Coverage, DependencyKey, INVALID, Observed, Origin, Policy, Profile, ReviewBasis,
    Scope, age, checked_with, fingerprint, groups, ranges, release_metadata, stable,
};
use crate::{Dependency, lockfile::Strict, planner::time::Age};
use condition::{Core, Kind};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    profile: Profile,
    observed: Observed,
    #[serde(default)]
    source_catalog: Option<release_metadata::Mode>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Versioning {
    Npm,
    Node,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    CompleteSourceStageReview,
    HeldUnsupportedPreLookup,
    HeldIncompleteCandidateRuleCoverage,
    HeldMissingFiniteReleaseCatalog,
    HeldExplicitSourceMetadata,
}

#[derive(Debug, Serialize)]
struct Pin {
    source_pin_value: String,
    release: String,
    conflicts_installed_lock: bool,
    age_exempt: bool,
    executable: bool,
    coverage: Coverage,
}

#[derive(Debug, Serialize)]
struct Candidate {
    release: String,
    publication_timestamp: Option<u64>,
    lookup_kind: Option<&'static str>,
    effective_age_seconds: Option<u64>,
    pending: Option<bool>,
    status: &'static str,
    coverage: Option<Coverage>,
}

#[derive(Debug, Serialize)]
struct Ordinary {
    bucket: &'static str,
    lookup_kind: &'static str,
    final_type: &'static str,
    release: String,
    manifest_value: String,
    range_floor_target_equal: bool,
    target_relation_to_actual_lock: &'static str,
    explicit_lockfile_update: bool,
    pending: bool,
    pending_versions: Vec<String>,
    survives_noop: bool,
    executable: bool,
}

#[derive(Debug, Serialize)]
pub(super) struct DeclarationReport {
    key: DependencyKey,
    actual_locked: String,
    reported_current: Option<String>,
    lookup_current: Option<String>,
    lookup_current_in_finite_catalog: Option<bool>,
    lookup_conflicts_installed_lock: Option<bool>,
    source_status: &'static str,
    source_sha256: String,
    versioning: Option<Versioning>,
    configured_range_strategy: Option<&'static str>,
    ordinary_range_strategy: Option<&'static str>,
    pre_lookup_source_coverage: Coverage,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_metadata_review: Option<release_metadata::Review>,
    pin: Option<Pin>,
    candidates: Vec<Candidate>,
    intermediate: Vec<Ordinary>,
    final_ordinary_indices: Vec<usize>,
    stage_status: Status,
    executable: bool,
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    basis: ReviewBasis,
    observation_sha256: String,
    origin: Origin,
    now: u64,
    finite_named_raw_stage_complete: bool,
    full_config_supported: bool,
    full_repository_plan: bool,
    registry_availability_verified: bool,
    artifact_complete: bool,
    executable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    source_catalog: Option<release_metadata::Summary>,
    outside_review: BTreeSet<&'static str>,
    declarations: Vec<DeclarationReport>,
}

fn core(version: &Version) -> Core {
    (version.major, version.minor, version.patch)
}
fn label((major, minor, patch): Core) -> String {
    format!("{major}.{minor}.{patch}")
}

pub(super) struct RawPolicy {
    catalog: Catalog,
    review: super::super::Review,
    range: Vec<bool>,
}
impl RawPolicy {
    pub(super) fn new(profile: &Profile) -> Result<Self, String> {
        let catalog = Catalog::parse(&profile.config, &profile.rules)?;
        let (review, range) = checked_with(&profile.config, |root| {
            groups::capture(root)?;
            ranges::capture(root)
        })
        .ok_or(INVALID)?;
        let cfg = age::validated(&review)?;
        if !catalog.bucket_defaults_only()
            || !cfg.separate_major_minor.unwrap_or(true)
            || cfg.separate_minor_patch.unwrap_or(false)
            || cfg.separate_multiple_minor.unwrap_or(false)
            || cfg.separate_multiple_major.unwrap_or(false)
        {
            return Err(INVALID.into());
        }
        Ok(Self {
            catalog,
            review,
            range,
        })
    }
}

fn checked_age(coverage: &Coverage, policy: &age::Decision) -> bool {
    let get = |key| coverage.effective.get(key);
    let agrees = |key, seconds| {
        get(key).is_none_or(|value| match value {
            Value::Null => seconds == 0,
            other => serde_json::from_value::<Age>(other.clone()).is_ok_and(|age| age.0 == seconds),
        })
    };
    agrees("minimumReleaseAge", policy.age_seconds)
        && agrees("minimumReleaseAgeBuffer", policy.buffer_seconds)
        && get("internalChecksFilter").is_none_or(|value| value.as_str() == Some("strict"))
        && get("rangeStrategy").is_none_or(|value| value.as_str() == Some("pin"))
}

fn versioning(coverage: &Coverage, key: &DependencyKey) -> Option<Versioning> {
    if !coverage.candidate_complete
        || coverage
            .effective
            .get("enabled")
            .is_some_and(|v| v.as_bool() != Some(true))
    {
        return None;
    }
    match coverage.effective.get("versioning") {
        None => Some(Versioning::Npm),
        Some(v) if v.as_str() == Some("node") && key.dep_name == "@types/node" => {
            Some(Versioning::Node)
        }
        _ => None,
    }
}

pub(super) fn projection(
    policy: &RawPolicy,
    key: DependencyKey,
    locked: &str,
    observation: &super::Observation,
    now: u64,
    explicit_source_catalog: bool,
    source_metadata_review: Option<release_metadata::Review>,
) -> Result<DeclarationReport, String> {
    let pre = policy.catalog.evaluate_raw_pin(
        &key.dependency,
        &key.dep_name,
        key.dep_type,
        None,
        observation.source.source(),
    )?;
    let mode = versioning(&pre, &key);
    let (configured, resulting) = ranges::decision(
        &policy.review,
        &policy.range,
        &key.dependency,
        &key.dep_name,
        key.dep_type,
    )?;
    let mut row = DeclarationReport {
        key,
        actual_locked: locked.into(),
        reported_current: None,
        lookup_current: None,
        lookup_current_in_finite_catalog: None,
        lookup_conflicts_installed_lock: None,
        source_status: observation.source.status(),
        source_sha256: fingerprint(&observation.source)?,
        versioning: mode,
        configured_range_strategy: None,
        ordinary_range_strategy: None,
        pre_lookup_source_coverage: pre,
        source_metadata_review,
        pin: None,
        candidates: Vec::new(),
        intermediate: Vec::new(),
        final_ordinary_indices: Vec::new(),
        stage_status: Status::HeldUnsupportedPreLookup,
        executable: false,
    };
    let Some(mode) = mode else { return Ok(row) };
    if configured != ranges::Strategy::Pin
        || resulting != ranges::Strategy::Pin
        || row
            .pre_lookup_source_coverage
            .effective
            .get("rangeStrategy")
            .and_then(Value::as_str)
            != Some("pin")
        || row
            .pre_lookup_source_coverage
            .effective
            .get("ignoreUnstable")
            .is_some_and(|v| v.as_bool().is_none())
    {
        return Ok(row);
    }
    let ignored = policy
        .review
        .settings
        .file_scope(&row.key.dependency)
        .ok_or(INVALID)?;
    if policy
        .review
        .settings
        .ignore_deps
        .iter()
        .chain(ignored)
        .any(|name| name == &row.key.dep_name)
    {
        return Ok(row);
    }
    row.configured_range_strategy = Some("pin");
    row.ordinary_range_strategy = Some("replace");
    if observation.releases.is_empty() && !explicit_source_catalog {
        row.stage_status = Status::HeldMissingFiniteReleaseCatalog;
        return Ok(row);
    }
    let actual = core(&stable(locked).ok_or(INVALID)?);
    let req = &row.key.dependency.current;
    let released = observation
        .releases
        .iter()
        .map(|release| {
            let version = stable(&release.version).ok_or(INVALID)?;
            let satisfying = crate::lockfile::npm::range(req, Some(&version)).ok_or(INVALID)?;
            Ok((core(&version), satisfying, release))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let (current, current_present) = if explicit_source_catalog {
        let Some((current, present)) = row
            .source_metadata_review
            .as_ref()
            .and_then(release_metadata::Review::raw_pin_current)
        else {
            row.stage_status = Status::HeldExplicitSourceMetadata;
            return Ok(row);
        };
        (core(&stable(current).ok_or(INVALID)?), present)
    } else {
        let current = condition::lookup_current(
            actual,
            released
                .iter()
                .filter_map(|(version, satisfies, _)| satisfies.then_some(*version)),
        );
        (
            current,
            released.iter().any(|(version, _, _)| *version == current),
        )
    };
    let conflicts = current != actual;
    row.lookup_current = Some(label(current));
    row.lookup_current_in_finite_catalog = Some(current_present);
    row.lookup_conflicts_installed_lock = Some(conflicts);
    let pin_coverage = policy.catalog.evaluate_raw_pin(
        &row.key.dependency,
        &row.key.dep_name,
        row.key.dep_type,
        Some("pin"),
        observation.source.source(),
    )?;
    let pin_complete = pin_coverage.candidate_complete;
    row.pin = Some(Pin {
        source_pin_value: label(current),
        release: label(current),
        conflicts_installed_lock: conflicts,
        age_exempt: true,
        executable: false,
        coverage: pin_coverage,
    });
    let mut coverage_complete = pin_complete;
    let mut nonmajor = Vec::new();
    let mut major = Vec::new();
    let ignore_unstable = row
        .pre_lookup_source_coverage
        .effective
        .get("ignoreUnstable")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    for (version, _, release) in &released {
        let mut candidate = Candidate {
            release: release.version.clone(),
            publication_timestamp: release.published,
            lookup_kind: None,
            effective_age_seconds: None,
            pending: None,
            status: "not_advancing_raw_lookup_current",
            coverage: None,
        };
        if *version <= current {
            row.candidates.push(candidate);
            continue;
        }
        if explicit_source_catalog
            && !row
                .source_metadata_review
                .as_ref()
                .is_some_and(|metadata| metadata.admits(&release.version))
        {
            candidate.status = "filtered_explicit_source_metadata";
            row.candidates.push(candidate);
            continue;
        }
        if !explicit_source_catalog
            && mode == Versioning::Node
            && !crate::node_lts::candidate_allowed(
                current.0,
                current_present,
                false,
                version.0,
                false,
                ignore_unstable,
                now,
            )
        {
            candidate.status = "filtered_node_lts";
            row.candidates.push(candidate);
            continue;
        }
        let lookup_kind = condition::kind(current, *version);
        let kind = lookup_kind.label();
        candidate.lookup_kind = Some(kind);
        let cover = policy.catalog.evaluate_raw_pin(
            &row.key.dependency,
            &row.key.dep_name,
            row.key.dep_type,
            Some(kind),
            observation.source.source(),
        )?;
        let mut age_policy = age::Decision::new("npm", "npm", Some(row.key.dep_type), kind);
        age_policy.apply_named(
            &policy.review.settings,
            &row.key.dependency,
            &row.key.dep_name,
        )?;
        let supported = cover.candidate_complete
            && versioning(&cover, &row.key) == Some(mode)
            && checked_age(&cover, &age_policy);
        candidate.coverage = Some(cover);
        candidate.effective_age_seconds = Some(age_policy.effective_seconds);
        if !supported {
            coverage_complete = false;
            candidate.status = "held_candidate_rule_coverage";
            row.candidates.push(candidate);
            continue;
        }
        let pending =
            super::condition::age_pending(now, release.published, age_policy.effective_seconds);
        candidate.pending = Some(pending);
        candidate.status = if pending { "pending" } else { "eligible" };
        let set = if lookup_kind == Kind::Major {
            &mut major
        } else {
            &mut nonmajor
        };
        set.push((*version, pending));
        row.candidates.push(candidate);
    }
    if !coverage_complete {
        row.stage_status = Status::HeldIncompleteCandidateRuleCoverage;
        return Ok(row);
    }
    for (bucket, mut versions) in [("non-major", nonmajor), ("major", major)] {
        versions.sort_by_key(|(core, _)| *core);
        let Some((index, pending)) = condition::select_bucket(&versions) else {
            continue;
        };
        let target = versions[index].0;
        let floor = condition::replacement_floor(actual, target);
        let manifest_value = format!("^{}", label(floor));
        let survives_noop = manifest_value != *req;
        let pending_versions = if pending {
            Vec::new()
        } else {
            versions[index + 1..]
                .iter()
                .map(|(v, _)| label(*v))
                .collect()
        };
        let ordinary = Ordinary {
            bucket,
            lookup_kind: condition::kind(current, target).label(),
            final_type: condition::kind(actual, target).label(),
            release: label(target),
            range_floor_target_equal: floor == target,
            manifest_value,
            target_relation_to_actual_lock: match target.cmp(&actual) {
                std::cmp::Ordering::Less => "older",
                std::cmp::Ordering::Equal => "same",
                std::cmp::Ordering::Greater => "advance",
            },
            explicit_lockfile_update: false,
            pending,
            pending_versions,
            survives_noop,
            executable: false,
        };
        if survives_noop {
            row.final_ordinary_indices.push(row.intermediate.len());
        }
        row.intermediate.push(ordinary);
    }
    row.reported_current = Some(locked.into());
    row.stage_status = Status::CompleteSourceStageReview;
    Ok(row)
}

/// Internal source-stage projection only; all fields originate from the
/// checked raw stage, never a caller supplied serialized stage result.
pub(super) struct SourceMember {
    pub(super) kind: &'static str,
    pub(super) bucket: Option<&'static str>,
    pub(super) lookup_kind: &'static str,
    pub(super) release: String,
    pub(super) value: String,
    pub(super) pending: bool,
    pub(super) pending_versions: Vec<String>,
    pub(super) lockfile_update: bool,
    pub(super) pin_age_exempt: bool,
}
impl DeclarationReport {
    pub(super) fn lookup_current(&self) -> Option<&str> {
        self.lookup_current.as_deref()
    }
    pub(super) fn source_members(&self) -> Option<Vec<SourceMember>> {
        if self.stage_status != Status::CompleteSourceStageReview {
            return None;
        }
        let pin = self.pin.as_ref()?;
        let mut members = vec![SourceMember {
            kind: "pin",
            bucket: None,
            lookup_kind: "pin",
            release: pin.release.clone(),
            value: pin.source_pin_value.clone(),
            pending: false,
            pending_versions: Vec::new(),
            lockfile_update: false,
            pin_age_exempt: pin.age_exempt,
        }];
        for index in &self.final_ordinary_indices {
            let u = self.intermediate.get(*index)?;
            if !u.survives_noop {
                return None;
            }
            members.push(SourceMember {
                kind: u.final_type,
                bucket: Some(u.bucket),
                lookup_kind: u.lookup_kind,
                release: u.release.clone(),
                value: u.manifest_value.clone(),
                pending: u.pending,
                pending_versions: u.pending_versions.clone(),
                lockfile_update: u.explicit_lockfile_update,
                pin_age_exempt: false,
            });
        }
        Some(members)
    }
}

/// The requested names are a finite, explicit subset of root dev caret
/// declarations. All still bind to the full original verified graph.
pub fn inspect(mut request: Request) -> Result<Report, String> {
    if request.schema != 1
        || request.observed.basis != request.profile.basis
        || request.observed.declarations.is_empty()
    {
        return Err(INVALID.into());
    }
    request.observed.normalize()?;
    if let Some(mode) = request.source_catalog.as_mut() {
        mode.normalize(&request.profile.basis)?;
    }
    let profile = &request.profile;
    let graph = profile.lock_index()?;
    let policy = RawPolicy::new(profile)?;
    let Strict(manifest) = serde_json::from_str(&profile.manifest).map_err(|_| INVALID)?;
    let observation_sha256 = match &request.source_catalog {
        Some(mode) => mode.observation_hash(&request.observed)?,
        None => fingerprint(&request.observed)?,
    };
    let source_catalog_summary = request
        .source_catalog
        .as_ref()
        .map(release_metadata::Mode::summary)
        .transpose()?;
    let source_policy = request
        .source_catalog
        .as_ref()
        .map(|_| Policy::new(profile, Scope::SeparateBuckets))
        .transpose()?;
    let source_declarations = request
        .source_catalog
        .as_ref()
        .map(release_metadata::Mode::declarations)
        .unwrap_or_default();
    let observed = &request.observed;
    let mut requested: BTreeMap<_, _> = observed
        .declarations
        .iter()
        .map(|obs| ((obs.dep_type.clone(), obs.dep_name.clone()), obs))
        .collect();
    if source_declarations
        .keys()
        .any(|key| !requested.contains_key(key))
    {
        return Err(INVALID.into());
    }
    let mut ordinary_counts = BTreeMap::<String, usize>::new();
    ranges::visit(&profile.manifest, |section, _, package, _| {
        if matches!(section, "dependencies" | "devDependencies") {
            *ordinary_counts.entry(package.into()).or_default() += 1;
        }
        Ok(())
    })?;
    let mut declarations = Vec::new();
    ranges::visit(&profile.manifest, |dep_type, name, package, requirement| {
        let Some(obs) = requested.remove(&(dep_type.to_owned(), name.to_owned())) else {
            return Ok(());
        };
        if dep_type != "devDependencies"
            || name != package
            || !requirement.starts_with('^')
            || stable(&requirement[1..]).is_none()
            || manifest[dep_type][name].as_str() != Some(requirement)
            || ordinary_counts.get(package) != Some(&1)
        {
            return Err(INVALID.into());
        }
        let locked = graph.label(package, requirement).ok_or(INVALID)?;
        if locked != obs.current_version || stable(locked).is_none() {
            return Err(INVALID.into());
        }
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
        let metadata = match (
            source_policy.as_ref(),
            source_declarations.get(&(dep_type.to_owned(), name.to_owned())),
            request.source_catalog.as_ref(),
        ) {
            (Some(source_policy), Some(evidence), Some(mode)) => Some(release_metadata::inspect(
                source_policy,
                &key,
                locked,
                obs,
                evidence,
                observed.now,
                mode.max_age(),
            )?),
            _ => None,
        };
        declarations.push(projection(
            &policy,
            key,
            locked,
            obs,
            observed.now,
            request.source_catalog.is_some(),
            metadata,
        )?);
        Ok(())
    })?;
    if !requested.is_empty() {
        return Err(INVALID.into());
    }
    Ok(Report {
        schema: 1,
        basis: profile.basis.clone(),
        observation_sha256,
        origin: observed.origin,
        now: observed.now,
        finite_named_raw_stage_complete: declarations
            .iter()
            .all(|row| row.stage_status == Status::CompleteSourceStageReview),
        full_config_supported: false,
        full_repository_plan: false,
        registry_availability_verified: false,
        artifact_complete: false,
        executable: false,
        source_catalog: source_catalog_summary,
        outside_review: BTreeSet::from([
            "non_caret_or_prerelease_values",
            if request.source_catalog.is_some() {
                "actual_registry_metadata_authenticity"
            } else {
                "unobserved_registry_tags_and_deprecation"
            },
            "other_versioning_and_range_strategies",
            "peer_optional_and_other_managers",
            "replacement_alias_digest_and_lockfile_only",
            "full_branch_and_group_membership",
            "worker_artifact_and_provider_execution",
        ]),
        declarations,
    })
}
