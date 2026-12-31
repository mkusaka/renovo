//! Same-basis finite raw npm metadata review. The source calculates its
//! package-level timestamp/abandonment before candidate filtering and before
//! source-URL rules. Never infer actual release history, allow a candidate,
//! alter a dashboard, or dispatch work from these synthetic/reviewed rows.
mod condition;
use super::{
    Catalog, Coverage, DependencyKey, INVALID, MAX_DECLARATIONS, MAX_RELEASES, Origin, Profile,
    ReviewBasis, SourceContext, age, checked_with, fingerprint, groups, nullable, prefix, ranges,
    stable,
};
use crate::{
    Dependency,
    lockfile::Strict,
    planner::{operations::abandonment, validate_source},
};
use semver::{BuildMetadata, Version};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

const SCOPE: &str = "original_npm_raw_metadata_stage";
const MAX_MS: u64 = 253_402_300_799_999;
const MAX_VERSION_LABEL: usize = 256;
const JS_SAFE: u64 = (1 << 53) - 1;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    profile: Profile,
    observed: Observed,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observed {
    basis: ReviewBasis,
    origin: Origin,
    now_ms: u64,
    declarations: Vec<Observation>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    dep_type: String,
    dep_name: String,
    current_version: String,
    source: SourceContext,
    #[serde(deserialize_with = "nullable")]
    provided_most_recent_ms: Option<u64>,
    raw_releases: Vec<RawRelease>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct RawRelease {
    version: String,
    #[serde(deserialize_with = "nullable")]
    timestamp_ms: Option<u64>,
    deprecated: bool,
}

fn in_scope(section: &str) -> bool {
    matches!(
        section,
        "dependencies" | "devDependencies" | "packageManager"
    )
}

impl Observed {
    fn normalize(&mut self) -> Result<(), String> {
        if self.now_ms > MAX_MS || self.declarations.len() > MAX_DECLARATIONS {
            return Err(INVALID.into());
        }
        let mut count = 0;
        for row in &self.declarations {
            if !in_scope(&row.dep_type)
                || row.dep_name.len() > 214
                || stable(&row.current_version).is_none()
                || row.provided_most_recent_ms.is_some_and(|ts| ts > MAX_MS)
                || row.raw_releases.len() > MAX_RELEASES
            {
                return Err(INVALID.into());
            }
            if let Some(url) = row.source.url() {
                validate_source(url)?;
            }
            count += row.raw_releases.len();
            if count > MAX_RELEASES
                || row.raw_releases.iter().any(|release| {
                    release.version.len() > MAX_VERSION_LABEL
                        || release.timestamp_ms.is_some_and(|ts| ts > MAX_MS)
                })
            {
                return Err(INVALID.into());
            }
            // Raw source order and duplicate versions are semantically
            // significant: never sort or deduplicate these release rows.
        }
        self.declarations
            .sort_by(|a, b| (&a.dep_type, &a.dep_name).cmp(&(&b.dep_type, &b.dep_name)));
        if self
            .declarations
            .windows(2)
            .any(|w| (&w[0].dep_type, &w[0].dep_name) == (&w[1].dep_type, &w[1].dep_name))
        {
            return Err(INVALID.into());
        }
        Ok(())
    }
}

/// The pinned npm SemVer and Node raw comparators both use strict npm
/// isVersion/isGreaterThan, independent of Node LTS/stable selection. In
/// the reviewed ASCII domain, normalize the documented optional lower-v
/// prefix and outer ECMAScript ASCII whitespace; compare without build
/// metadata. Invalid labels still contribute timestamps. Refuse Unicode
/// whitespace and numeric prerelease identifiers beyond JS exact integers
/// rather than claim unreviewed comparison behavior.
fn rank(label: &str) -> Result<Option<Version>, ()> {
    if !label.is_ascii() {
        return Err(());
    }
    let label = label.trim_matches([' ', '\t', '\n', '\r', '\u{000b}', '\u{000c}']);
    let label = label.strip_prefix('v').unwrap_or(label);
    let Ok(mut version) = Version::parse(label) else {
        return Ok(None);
    };
    if [version.major, version.minor, version.patch]
        .into_iter()
        .any(|n| n > JS_SAFE)
    {
        // Pinned npm rejects core numeric components above MAX_SAFE_INTEGER.
        return Ok(None);
    }
    if version.pre.as_str().split('.').any(|part| {
        !part.is_empty()
            && part.bytes().all(|b| b.is_ascii_digit())
            && part.parse::<u64>().map_or(true, |n| n > JS_SAFE)
    }) {
        return Err(());
    }
    version.build = BuildMetadata::EMPTY;
    Ok(Some(version))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Npm,
    Node,
}

#[derive(Debug, Serialize)]
struct Policy {
    supported: bool,
    versioning: Option<Mode>,
    abandonment_threshold_ms: Option<u64>,
    coverage: Coverage,
}

fn policy(key: &DependencyKey, coverage: Coverage) -> Policy {
    let versioning = match coverage.effective.get("versioning") {
        None => Some(Mode::Npm),
        Some(v)
            if v.as_str() == Some("node")
                && key.dep_name == "@types/node"
                && key.dep_type == "devDependencies" =>
        {
            Some(Mode::Node)
        }
        _ => None,
    };
    let threshold = coverage
        .effective
        .get("abandonmentThreshold")
        .and_then(abandonment::duration);
    let supported = coverage.metadata_stage_supported()
        && coverage
            .effective
            .get("enabled")
            .is_none_or(|v| v.as_bool() == Some(true))
        && versioning.is_some()
        && threshold.is_some();
    Policy {
        supported,
        versioning: versioning.filter(|_| supported),
        abandonment_threshold_ms: threshold.flatten().filter(|_| supported),
        coverage,
    }
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    OutsideOriginalMetadataScope,
    HeldMissingObservation,
    HeldUnobservedSource,
    HeldPreLookupPolicy,
    HeldPostSourcePolicy,
    HeldUnsupportedRawVersionOrder,
    FiniteRawMetadataComplete,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum TimestampOrigin {
    DerivedHighestRelease,
    ProvidedRetained,
    Missing,
}

#[derive(Debug, Serialize)]
struct Decision {
    raw_release_count: usize,
    raw_highest_index: Option<usize>,
    raw_highest_version: Option<String>,
    greatest_valid_raw_timestamp_ms: Option<u64>,
    supplied_most_recent_ms: Option<u64>,
    most_recent_ms: Option<u64>,
    timestamp_origin: TimestampOrigin,
    derivation_skip: Option<&'static str>,
    is_abandoned: Option<bool>,
    future_timestamp: bool,
    executable: bool,
}

fn decision(observation: &Observation, now: u64, threshold: Option<u64>) -> Result<Decision, ()> {
    let rows = observation
        .raw_releases
        .iter()
        .map(|release| {
            Ok((
                rank(&release.version)?,
                release.timestamp_ms,
                release.deprecated,
            ))
        })
        .collect::<Result<Vec<_>, ()>>()?;
    let raw = condition::derive(now, observation.provided_most_recent_ms, rows);
    let (is_abandoned, future_timestamp) = abandonment::measure(threshold, raw.result_ms, now);
    let timestamp_origin = if raw.skipped.is_none() {
        TimestampOrigin::DerivedHighestRelease
    } else if raw.result_ms.is_some() {
        TimestampOrigin::ProvidedRetained
    } else {
        TimestampOrigin::Missing
    };
    let reason = raw.skipped.map(|skip| match skip {
        condition::Skip::NoValidHighestVersion => "no_valid_highest_version",
        condition::Skip::HighestDeprecated => "highest_deprecated",
        condition::Skip::HighestTimestampInvalidOrMissing => "highest_timestamp_invalid_or_missing",
        condition::Skip::AnotherRawTimestampNewer => "another_raw_timestamp_newer",
    });
    let raw_highest_version = raw
        .highest_index
        .and_then(|index| observation.raw_releases.get(index))
        .map(|row| row.version.clone());
    Ok(Decision {
        raw_release_count: observation.raw_releases.len(),
        raw_highest_index: raw.highest_index,
        raw_highest_version,
        greatest_valid_raw_timestamp_ms: raw.greatest_raw_timestamp_ms,
        supplied_most_recent_ms: observation.provided_most_recent_ms,
        most_recent_ms: raw.result_ms,
        timestamp_origin,
        derivation_skip: reason,
        is_abandoned,
        future_timestamp,
        executable: false,
    })
}

#[derive(Debug, Serialize)]
struct Declaration {
    key: DependencyKey,
    actual_current_version: Option<String>,
    source_status: &'static str,
    source_url: Option<String>,
    source_sha256: Option<String>,
    raw_input_sha256: Option<String>,
    pre_lookup_policy: Option<Policy>,
    post_source_policy: Option<Policy>,
    status: Status,
    decision: Option<Decision>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    basis: ReviewBasis,
    observation_sha256: String,
    identity_sha256: String,
    origin: Origin,
    now_ms: u64,
    scope: &'static str,
    finite_raw_metadata_scope_complete: bool,
    old_lock_graph_checked: bool,
    actual_release_history_verified: bool,
    full_config_supported: bool,
    full_repository_plan: bool,
    registry_availability_verified: bool,
    candidate_selection_verified: bool,
    artifact_complete: bool,
    dashboard_write: bool,
    executable: bool,
    outside_engine_keys: Vec<String>,
    declarations: Vec<Declaration>,
}

pub fn inspect(mut request: Request) -> Result<Report, String> {
    let profile = &request.profile;
    if request.schema != 1
        || request.observed.basis != profile.basis
        || super::coverage::original_lock_path(&profile.basis.config_sha256)
            != Some(profile.basis.lock_path.as_str())
    {
        return Err(INVALID.into());
    }
    let graph = profile.lock_index()?;
    request.observed.normalize()?;
    let observed = &request.observed;
    let catalog = Catalog::parse(&profile.config, &profile.rules)?;
    let (review, _) = checked_with(&profile.config, groups::capture).ok_or(INVALID)?;
    let _cfg = age::validated(&review)?;
    let Strict(manifest) = serde_json::from_str(&profile.manifest).map_err(|_| INVALID)?;
    let mut wanted: BTreeMap<_, _> = observed
        .declarations
        .iter()
        .map(|row| ((row.dep_type.clone(), row.dep_name.clone()), row))
        .collect();
    let mut declarations = Vec::new();
    let mut scope_complete = true;
    ranges::visit(&profile.manifest, |dep_type, name, package, current| {
        if declarations.len() >= MAX_DECLARATIONS {
            return Err(INVALID.into());
        }
        let observation = wanted.remove(&(dep_type.to_owned(), name.to_owned()));
        let mut row = Declaration {
            key: DependencyKey {
                dep_type,
                dep_name: name.into(),
                dependency: Dependency {
                    manager: "npm".into(),
                    datasource: "npm".into(),
                    file: "package.json".into(),
                    name: package.into(),
                    current: current.into(),
                },
            },
            actual_current_version: None,
            source_status: "not_reviewed",
            source_url: None,
            source_sha256: None,
            raw_input_sha256: None,
            pre_lookup_policy: None,
            post_source_policy: None,
            status: Status::OutsideOriginalMetadataScope,
            decision: None,
        };
        if !in_scope(dep_type) {
            if observation.is_some() {
                return Err(INVALID.into());
            }
            declarations.push(row);
            return Ok(());
        }
        // Alias, workspace and noncanonical graph identities have no claim
        // in this finite original-current stage.
        if name != package
            || (dep_type != "packageManager"
                && manifest[dep_type][name]
                    .as_str()
                    .is_none_or(|raw| raw != current))
        {
            return Err(INVALID.into());
        }
        let (op, bare) = prefix(current);
        let locked = if dep_type == "packageManager" || op.is_empty() {
            stable(bare).map(|_| bare)
        } else {
            graph.label(package, current)
        }
        .ok_or(INVALID)?;
        if stable(locked).is_none() {
            return Err(INVALID.into());
        }
        row.actual_current_version = Some(locked.into());
        row.status = Status::HeldMissingObservation;
        if let Some(obs) = observation {
            if obs.current_version != locked {
                return Err(INVALID.into());
            }
            row.source_status = obs.source.status();
            row.source_url = obs.source.url().map(str::to_owned);
            row.source_sha256 = Some(fingerprint(&obs.source)?);
            row.raw_input_sha256 = Some(fingerprint(obs)?);
            row.status = Status::HeldUnobservedSource;
            if !matches!(&obs.source, SourceContext::Unobserved) {
                // Before lookup, sourceUrl is absent (known false for the
                // source URL matcher), even if independently observed later.
                let pre = catalog.evaluate_raw_pin(
                    &row.key.dependency,
                    name,
                    dep_type,
                    None,
                    super::Source::Observed(None),
                )?;
                let post = catalog.evaluate_raw_pin(
                    &row.key.dependency,
                    name,
                    dep_type,
                    None,
                    obs.source.source(),
                )?;
                row.pre_lookup_policy = Some(policy(&row.key, pre));
                row.post_source_policy = Some(policy(&row.key, post));
                let pre = row.pre_lookup_policy.as_ref().ok_or(INVALID)?;
                let post = row.post_source_policy.as_ref().ok_or(INVALID)?;
                let ignored = review
                    .settings
                    .file_scope(&row.key.dependency)
                    .ok_or(INVALID)?;
                if !pre.supported
                    || review
                        .settings
                        .ignore_deps
                        .iter()
                        .chain(ignored)
                        .any(|ignored| ignored == name)
                {
                    row.status = Status::HeldPreLookupPolicy;
                } else if !post.supported {
                    row.status = Status::HeldPostSourcePolicy;
                } else if let Ok(value) =
                    decision(obs, observed.now_ms, pre.abandonment_threshold_ms)
                {
                    // Never derive using a post-source override: the raw
                    // computation occurred earlier, with the pre-lookup policy.
                    row.decision = Some(value);
                    row.status = Status::FiniteRawMetadataComplete;
                } else {
                    row.status = Status::HeldUnsupportedRawVersionOrder;
                }
            }
        }
        scope_complete &= row.status == Status::FiniteRawMetadataComplete;
        declarations.push(row);
        Ok(())
    })?;
    if !wanted.is_empty() {
        return Err(INVALID.into());
    }
    let observation_sha256 = fingerprint(observed)?;
    let identity_sha256 = fingerprint(&(&profile.basis, &observation_sha256, SCOPE))?;
    let outside_engine_keys = manifest
        .get("engines")
        .and_then(Value::as_object)
        .map(|entries| entries.keys().cloned().collect())
        .unwrap_or_default();
    Ok(Report {
        schema: 1,
        basis: profile.basis.clone(),
        observation_sha256,
        identity_sha256,
        origin: observed.origin,
        now_ms: observed.now_ms,
        scope: SCOPE,
        finite_raw_metadata_scope_complete: scope_complete,
        old_lock_graph_checked: true,
        actual_release_history_verified: false,
        full_config_supported: false,
        full_repository_plan: false,
        registry_availability_verified: false,
        candidate_selection_verified: false,
        artifact_complete: false,
        dashboard_write: false,
        executable: false,
        outside_engine_keys,
        declarations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_source_npm_node_raw_rank_distinguishes_invalid_and_unknown() -> Result<(), ()> {
        assert_eq!(rank(" v2.3.4+build.1 \t")?, rank("2.3.4+build.2")?);
        assert!(rank("2.3.4-alpha.10")? > rank("2.3.4-alpha.2")?);
        assert!(rank("2.3.4")? > rank("2.3.4-rc.1")?);
        for invalid in [
            "invalid-version",
            "01.2.3",
            "=1.2.3",
            "1.2.3-01",
            "9007199254740992.0.0",
        ] {
            assert_eq!(rank(invalid)?, None);
        }
        assert!(rank("9007199254740991.0.0")?.is_some());
        assert!(rank("2.3.4-9007199254740992").is_err());
        assert!(rank("\u{feff}2.3.4").is_err());
        Ok(())
    }
}
