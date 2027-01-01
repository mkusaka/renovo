//! Opt-in source release-catalog observation for the same ordinary
//! composite. Raw current resolution and filtering precede existing
//! candidate/age/group selection. No registry fetch or artifact authority.
mod condition;
pub mod package_manager;
pub mod peer_engine;
use super::{
    Coverage, DependencyKey, INVALID, MAX_DECLARATIONS, MAX_RELEASES, MAX_SECONDS, Observation,
    Policy, ReviewBasis, Source, SourceContext, fingerprint, nullable, prefix, ranges, stable,
};
use crate::planner::validate_source;
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const MAX_JS_CORE: u64 = (1 << 53) - 1;
const MAX_MAJOR_INCREMENT: u64 = 500;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Mode {
    observed: Observed,
    trusted: Trusted,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Observed {
    basis: ReviewBasis,
    declarations: Vec<Declaration>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Trusted {
    basis: ReviewBasis,
    max_response_age_seconds: u64,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Declaration {
    dep_type: String,
    dep_name: String,
    current_version: String,
    source: SourceContext,
    response: Response,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Response {
    Unobserved,
    Observed {
        observed_at: u64,
        latest: Latest,
        raw_releases: Vec<Release>,
    },
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum Latest {
    Unobserved,
    ObservedAbsent,
    Present { version: String },
}

impl Latest {
    pub(super) fn status(&self) -> &'static str {
        match self {
            Self::Unobserved => "unobserved",
            Self::ObservedAbsent => "observed_absent",
            Self::Present { .. } => "present",
        }
    }
    pub(super) fn label(&self) -> Option<&str> {
        match self {
            Self::Present { version } => Some(version),
            _ => None,
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Release {
    pub(super) version: String,
    #[serde(deserialize_with = "nullable")]
    pub(super) published: Option<u64>,
    // Null means an observed source field was absent, never an unobserved
    // response. Missing fields are not accepted by this explicit schema.
    #[serde(deserialize_with = "nullable")]
    pub(super) deprecated: Option<bool>,
    #[serde(deserialize_with = "nullable")]
    pub(super) source_stable: Option<bool>,
}

#[derive(Debug, Serialize)]
pub(super) struct Summary {
    observation_sha256: String,
    freshness_policy_sha256: String,
    max_response_age_seconds: u64,
    actual_registry_response_verified: bool,
    executable: bool,
}

impl Declaration {
    pub(super) fn bind(
        dep_type: String,
        dep_name: String,
        current_version: String,
        source: SourceContext,
        response: Response,
    ) -> Self {
        Self {
            dep_type,
            dep_name,
            current_version,
            source,
            response,
        }
    }
}
impl Mode {
    pub(super) fn from_joint(
        basis: ReviewBasis,
        declarations: Vec<Declaration>,
        max_response_age_seconds: u64,
    ) -> Self {
        Self {
            observed: Observed {
                basis: basis.clone(),
                declarations,
            },
            trusted: Trusted {
                basis,
                max_response_age_seconds,
            },
        }
    }

    pub(super) fn normalize(&mut self, basis: &ReviewBasis) -> Result<(), String> {
        if self.observed.basis != *basis
            || self.trusted.basis != *basis
            || self.trusted.max_response_age_seconds > MAX_SECONDS
            || self.observed.declarations.len() > MAX_DECLARATIONS
        {
            return Err(INVALID.into());
        }
        let mut total = 0;
        for row in &self.observed.declarations {
            if !matches!(row.dep_type.as_str(), "dependencies" | "devDependencies")
                || row.dep_name.len() > 214
                || stable(&row.current_version).is_none()
            {
                return Err(INVALID.into());
            }
            if let Some(url) = row.source.url() {
                validate_source(url)?;
            }
            if let Response::Observed {
                observed_at,
                latest,
                raw_releases,
            } = &row.response
            {
                if *observed_at > MAX_SECONDS
                    || latest.label().is_some_and(|label| label.len() > 256)
                    || raw_releases.len() > MAX_RELEASES
                {
                    return Err(INVALID.into());
                }
                total += raw_releases.len();
                if total > MAX_RELEASES {
                    return Err(INVALID.into());
                }
                let mut versions = BTreeSet::new();
                for release in raw_releases {
                    // Duplicate raw labels can change the source's first
                    // current metadata row. They are outside this finite
                    // candidate domain; reject rather than deduplicate.
                    if release.version.len() > 256
                        || release.published.is_some_and(|ts| ts > MAX_SECONDS)
                        || !versions.insert(release.version.as_str())
                    {
                        return Err(INVALID.into());
                    }
                }
                // Preserve raw release order in the evidence hash and report.
            }
        }
        self.observed
            .declarations
            .sort_by(|a, b| (&a.dep_type, &a.dep_name).cmp(&(&b.dep_type, &b.dep_name)));
        if self
            .observed
            .declarations
            .windows(2)
            .any(|w| (&w[0].dep_type, &w[0].dep_name) == (&w[1].dep_type, &w[1].dep_name))
        {
            return Err(INVALID.into());
        }
        Ok(())
    }

    pub(super) fn declarations(&self) -> BTreeMap<(String, String), &Declaration> {
        self.observed
            .declarations
            .iter()
            .map(|row| ((row.dep_type.clone(), row.dep_name.clone()), row))
            .collect()
    }

    pub(super) fn observation_hash(&self, legacy: &super::Observed) -> Result<String, String> {
        fingerprint(&(legacy, &self.observed))
    }

    pub(super) fn trusted_hash(&self, legacy: &super::intent::Trusted) -> Result<String, String> {
        fingerprint(&(legacy, &self.trusted))
    }

    pub(super) fn max_age(&self) -> u64 {
        self.trusted.max_response_age_seconds
    }

    pub(super) fn summary(&self) -> Result<Summary, String> {
        Ok(Summary {
            observation_sha256: fingerprint(&self.observed)?,
            freshness_policy_sha256: fingerprint(&self.trusted)?,
            max_response_age_seconds: self.max_age(),
            actual_registry_response_verified: false,
            executable: false,
        })
    }
}

/// Native ordinary grouping supports canonical stable labels; the explicit
/// source filter additionally observes canonical prereleases, never asks
/// the old supplied stable-list parser to reinterpret them.
pub(in crate::planner) fn rank(label: &str) -> Option<Version> {
    if label.len() > 128 {
        return None;
    }
    let version = Version::parse(label).ok()?;
    if version.to_string() != label
        || !version.build.is_empty()
        || [version.major, version.minor, version.patch]
            .into_iter()
            .any(|n| n > MAX_JS_CORE)
        || version.pre.as_str().split('.').any(|part| {
            !part.is_empty()
                && part.bytes().all(|b| b.is_ascii_digit())
                && !part.parse::<u64>().is_ok_and(|n| n <= MAX_JS_CORE)
        })
    {
        return None;
    }
    Some(version)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Versioning {
    Npm,
    Node,
}

impl Versioning {
    fn stable(self, version: &Version, source_flag: Option<bool>, now: u64) -> bool {
        version.pre.is_empty()
            && source_flag != Some(false)
            && (self != Self::Node || crate::node_lts::stable_major(version.major, now))
    }
}

fn source_versioning(key: &DependencyKey, coverage: &Coverage) -> Option<Versioning> {
    match coverage.effective.get("versioning") {
        None => Some(Versioning::Npm),
        Some(v)
            if v.as_str() == Some("node")
                && key.dep_type == "devDependencies"
                && key.dep_name == "@types/node" =>
        {
            Some(Versioning::Node)
        }
        _ => None,
    }
}

pub(super) fn source_defaults(coverage: &Coverage, configured: ranges::Strategy) -> bool {
    coverage.metadata_stage_supported() && source_default_values(coverage, configured)
}
/// Field equality only; caller must establish its own candidate effect
/// completeness, including any separate explicitly reviewed replacement.
pub(super) fn source_default_values(coverage: &Coverage, configured: ranges::Strategy) -> bool {
    let get = |key| coverage.effective.get(key);
    get("enabled").is_none_or(|v| v.as_bool() == Some(true))
        && get("rangeStrategy").is_none_or(|v| *v == json!(configured))
        && get("respectLatest").is_none_or(|v| v.as_bool() == Some(true))
        && get("ignoreDeprecated").is_none_or(|v| v.as_bool() == Some(true))
        && get("ignoreUnstable").is_none_or(|v| v.as_bool() == Some(true))
        && get("maxMajorIncrement").is_none_or(|v| v.as_u64() == Some(MAX_MAJOR_INCREMENT))
        && get("allowedVersions").is_none_or(Value::is_null)
        && get("followTag").is_none_or(Value::is_null)
}

#[derive(Debug, Serialize)]
struct FilterPolicy {
    versioning: Versioning,
    configured_range_strategy: ranges::Strategy,
    range_strategy: ranges::Strategy,
    respect_latest: bool,
    ignore_deprecated: bool,
    ignore_unstable: bool,
    max_major_increment: u64,
    pre_lookup_coverage: Coverage,
    post_source_coverage: Coverage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Status {
    HeldUnobservedResponse,
    HeldUnobservedSource,
    HeldUnobservedLatest,
    HeldFutureResponse,
    HeldStaleResponse,
    HeldUnsupportedReleaseLabel,
    HeldEmptyRawResponse,
    HeldUnsupportedSourcePolicy,
    HeldMissingRawCurrent,
    HeldRawCurrentConflict,
    HeldAdmittedPrerelease,
    Reviewed,
}

#[derive(Debug, Serialize)]
struct FilterRow {
    version: String,
    published: Option<u64>,
    deprecated: Option<bool>,
    source_stable: Option<bool>,
    stable_under_source_versioning: bool,
    status: &'static str,
}

#[derive(Debug, Serialize)]
pub(super) struct Review {
    pub(super) status: Status,
    input_sha256: String,
    response_observed_at: Option<u64>,
    response_age_seconds: Option<u64>,
    latest_status: &'static str,
    latest_version: Option<String>,
    policy: Option<FilterPolicy>,
    raw_lookup_current: Option<String>,
    raw_current_conflicts_installed: Option<bool>,
    raw_current_observed: Option<bool>,
    raw_current_deprecated: Option<bool>,
    raw_current_stable: Option<bool>,
    filtered_rows: Vec<FilterRow>,
    executable: bool,
    #[serde(skip)]
    admitted: BTreeSet<String>,
}

impl Review {
    pub(super) fn lookup_current(&self) -> Option<&str> {
        self.raw_lookup_current.as_deref()
    }

    pub(super) fn admits(&self, version: &str) -> bool {
        self.admitted.contains(version)
    }

    /// A raw pin review intentionally represents a current different from
    /// the independently installed lock. Never promote this exception to
    /// the ordinary installed-lock stage, and never admit prereleases into
    /// the existing canonical stable raw pin/replace algorithm.
    pub(super) fn raw_pin_current(&self) -> Option<(&str, bool)> {
        let current = self.raw_lookup_current.as_deref()?;
        if !matches!(
            self.status,
            Status::Reviewed | Status::HeldRawCurrentConflict
        ) || stable(current).is_none()
            || self.admitted.iter().any(|v| stable(v).is_none())
        {
            return None;
        }
        Some((current, self.raw_current_observed?))
    }
}

fn filter_label(status: condition::Filter) -> &'static str {
    match status {
        condition::Filter::CurrentOrOlder => "current_or_older",
        condition::Filter::DeprecatedFromCleanCurrent => "deprecated_from_clean_current",
        condition::Filter::MaximumMajorIncrement => "maximum_major_increment",
        condition::Filter::AboveLatest => "above_latest",
        condition::Filter::Unstable => "unstable",
        condition::Filter::Admitted => "admitted",
    }
}

pub(super) fn inspect(
    policy: &Policy,
    key: &DependencyKey,
    locked: &str,
    legacy: &Observation,
    evidence: &Declaration,
    now: u64,
    max_age: u64,
) -> Result<Review, String> {
    if evidence.dep_type != legacy.dep_type
        || evidence.dep_name != legacy.dep_name
        || evidence.current_version != locked
        || legacy.current_version != locked
        || fingerprint(&evidence.source)? != fingerprint(&legacy.source)?
    {
        return Err(INVALID.into());
    }
    let mut report = Review {
        status: Status::HeldUnobservedResponse,
        input_sha256: fingerprint(evidence)?,
        response_observed_at: None,
        response_age_seconds: None,
        latest_status: "unobserved",
        latest_version: None,
        policy: None,
        raw_lookup_current: None,
        raw_current_conflicts_installed: None,
        raw_current_observed: None,
        raw_current_deprecated: None,
        raw_current_stable: None,
        filtered_rows: Vec::new(),
        executable: false,
        admitted: BTreeSet::new(),
    };
    let Response::Observed {
        observed_at,
        latest,
        raw_releases,
    } = &evidence.response
    else {
        return Ok(report);
    };
    report.response_observed_at = Some(*observed_at);
    report.latest_status = latest.status();
    report.latest_version = latest.label().map(str::to_owned);
    let Some((response_age, fresh)) = condition::freshness(now, *observed_at, max_age) else {
        report.status = Status::HeldFutureResponse;
        return Ok(report);
    };
    report.response_age_seconds = Some(response_age);
    if !fresh {
        report.status = Status::HeldStaleResponse;
        return Ok(report);
    }
    if matches!(&evidence.source, SourceContext::Unobserved) {
        report.status = Status::HeldUnobservedSource;
        return Ok(report);
    }
    if matches!(latest, Latest::Unobserved) {
        report.status = Status::HeldUnobservedLatest;
        return Ok(report);
    }
    if raw_releases.is_empty() {
        // The full upstream lookup does not reach raw-current resolution
        // when there is no version-like response. A typed empty catalog is
        // not evidence of an advancing/current candidate scope.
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
        .map(|release| rank(&release.version))
        .collect::<Option<Vec<_>>>()
    else {
        report.status = Status::HeldUnsupportedReleaseLabel;
        return Ok(report);
    };
    // The old transport's stable labels must be exactly the stable rows
    // of the observed raw response, not a caller-chosen prefiltered list.
    let stable_projection: BTreeMap<_, _> = raw_releases
        .iter()
        .zip(&ranks)
        .filter(|(_, v)| v.pre.is_empty())
        .map(|(r, _)| (r.version.as_str(), r.published))
        .collect();
    let supplied: BTreeMap<_, _> = legacy
        .releases
        .iter()
        .map(|r| (r.version.as_str(), r.published))
        .collect();
    if stable_projection != supplied {
        return Err(INVALID.into());
    }
    let pre = policy.catalog.evaluate_raw_pin(
        &key.dependency,
        &key.dep_name,
        key.dep_type,
        None,
        Source::Observed(None),
    )?;
    let post = policy.catalog.evaluate_raw_pin(
        &key.dependency,
        &key.dep_name,
        key.dep_type,
        None,
        evidence.source.source(),
    )?;
    let (configured, strategy) = ranges::decision(
        &policy.review,
        &policy.range,
        &key.dependency,
        &key.dep_name,
        key.dep_type,
    )?;
    let versioning = source_versioning(key, &pre);
    let cfg = &policy.review.settings;
    let ignored = cfg.file_scope(&key.dependency).ok_or(INVALID)?;
    if !source_defaults(&pre, configured)
        || !source_defaults(&post, configured)
        || versioning.is_none()
        || versioning != source_versioning(key, &post)
        || cfg
            .ignore_deps
            .iter()
            .chain(ignored)
            .any(|name| name == &key.dep_name)
    {
        report.status = Status::HeldUnsupportedSourcePolicy;
        return Ok(report);
    }
    let versioning = versioning.ok_or(INVALID)?;
    let strategy_for_current = match strategy {
        ranges::Strategy::Pin => condition::Strategy::Pin,
        ranges::Strategy::Bump => condition::Strategy::Bump,
        ranges::Strategy::Replace => condition::Strategy::Replace,
        ranges::Strategy::UpdateLockfile => condition::Strategy::UpdateLockfile,
        _ => {
            report.status = Status::HeldUnsupportedSourcePolicy;
            return Ok(report);
        }
    };
    report.policy = Some(FilterPolicy {
        versioning,
        configured_range_strategy: configured,
        range_strategy: strategy,
        respect_latest: true,
        ignore_deprecated: true,
        ignore_unstable: true,
        max_major_increment: MAX_MAJOR_INCREMENT,
        pre_lookup_coverage: pre,
        post_source_coverage: post,
    });
    let installed = stable(locked).ok_or(INVALID)?;
    let declared = &key.dependency.current;
    let mut current_rows = Vec::with_capacity(ranks.len());
    for (release, rank) in raw_releases.iter().zip(&ranks) {
        let matches = crate::lockfile::npm::range(declared, Some(rank)).ok_or(INVALID)?;
        current_rows.push((rank.clone(), matches, release.deprecated == Some(true)));
    }
    let latest_in_range = if let Some(latest) = latest_rank.as_ref() {
        crate::lockfile::npm::range(declared, Some(latest))
            .ok_or(INVALID)?
            .then_some(latest)
    } else {
        None
    };
    let Some(current) = condition::current(
        &installed,
        prefix(declared).0.is_empty(),
        strategy_for_current,
        latest_in_range,
        &current_rows,
    ) else {
        report.status = Status::HeldMissingRawCurrent;
        return Ok(report);
    };
    report.raw_lookup_current = Some(current.to_string());
    report.raw_current_conflicts_installed = Some(current != installed);
    let current_raw = ranks
        .iter()
        .position(|rank| rank == &current)
        .and_then(|i| raw_releases.get(i));
    report.raw_current_observed = Some(current_raw.is_some());
    report.raw_current_deprecated = current_raw.map(|r| r.deprecated == Some(true));
    report.raw_current_stable =
        current_raw.map(|r| versioning.stable(&current, r.source_stable, now));
    let latest_cap = latest_rank.as_ref().is_some_and(|v| &current <= v);
    let mut admitted_prerelease = false;
    for (release, target) in raw_releases.iter().zip(&ranks) {
        let candidate_stable = versioning.stable(target, release.source_stable, now);
        let status = condition::filter(condition::Facts {
            target_newer: target > &current,
            current_present: current_raw.is_some(),
            current_deprecated: report.raw_current_deprecated.unwrap_or(false),
            candidate_deprecated: release.deprecated == Some(true),
            current_major: current.major,
            candidate_major: target.major,
            max_major_increment: MAX_MAJOR_INCREMENT,
            latest_cap_applies: latest_cap,
            candidate_above_latest: latest_rank.as_ref().is_some_and(|latest| target > latest),
            current_stable: report.raw_current_stable.unwrap_or(false),
            candidate_stable,
            same_minor_patch: current.minor == target.minor && current.patch == target.patch,
            allow_unstable_same_major: versioning == Versioning::Node,
        });
        if status == condition::Filter::Admitted {
            report.admitted.insert(release.version.clone());
            admitted_prerelease |= !target.pre.is_empty();
        }
        report.filtered_rows.push(FilterRow {
            version: release.version.clone(),
            published: release.published,
            deprecated: release.deprecated,
            source_stable: release.source_stable,
            stable_under_source_versioning: candidate_stable,
            status: filter_label(status),
        });
    }
    report.status = if current != installed {
        Status::HeldRawCurrentConflict
    } else if admitted_prerelease {
        Status::HeldAdmittedPrerelease
    } else {
        Status::Reviewed
    };
    Ok(report)
}

/// Same source Node rank and filter used by the raw metadata review; the
/// distinct nodenv exact-file lane has a known observed current and no latest.
pub(super) fn node_rank(label: &str) -> Option<Version> {
    rank(label.strip_prefix('v')?)
}
pub(super) fn node_exact_admitted(
    current: &Version,
    target: &Version,
    current_row: &Release,
    target_row: &Release,
    now: u64,
) -> bool {
    condition::filter(condition::Facts {
        target_newer: target > current,
        current_present: true,
        current_deprecated: current_row.deprecated == Some(true),
        candidate_deprecated: target_row.deprecated == Some(true),
        current_major: current.major,
        candidate_major: target.major,
        max_major_increment: MAX_MAJOR_INCREMENT,
        latest_cap_applies: false,
        candidate_above_latest: false,
        current_stable: Versioning::Node.stable(current, current_row.source_stable, now),
        candidate_stable: Versioning::Node.stable(target, target_row.source_stable, now),
        same_minor_patch: current.major == target.major && current.minor == target.minor,
        allow_unstable_same_major: true,
    }) == condition::Filter::Admitted
}

/// The ordinary packument lane requires a directly observed stable pin
/// and latest tag. Only release eligibility is shared with the composite;
/// there is no lock resolution, source authority or stage here.
pub(in crate::planner) fn npm_exact_admitted(
    current: &Version,
    latest: &Version,
    target: &Version,
    current_deprecated: bool,
    candidate_deprecated: bool,
) -> bool {
    condition::filter(condition::Facts {
        target_newer: target > current,
        current_present: true,
        current_deprecated,
        candidate_deprecated,
        current_major: current.major,
        candidate_major: target.major,
        max_major_increment: MAX_MAJOR_INCREMENT,
        latest_cap_applies: current <= latest,
        candidate_above_latest: target > latest,
        current_stable: current.pre.is_empty(),
        candidate_stable: target.pre.is_empty(),
        same_minor_patch: current.minor == target.minor && current.patch == target.patch,
        allow_unstable_same_major: false,
    }) == condition::Filter::Admitted
}

pub(super) fn stable_exact_admitted(
    current: &Version,
    target: &Version,
    current_row: &Release,
    target_row: &Release,
) -> bool {
    condition::filter(condition::Facts {
        target_newer: target > current,
        current_present: true,
        current_deprecated: current_row.deprecated == Some(true),
        candidate_deprecated: target_row.deprecated == Some(true),
        current_major: current.major,
        candidate_major: target.major,
        max_major_increment: MAX_MAJOR_INCREMENT,
        latest_cap_applies: false,
        candidate_above_latest: false,
        current_stable: current.pre.is_empty() && current_row.source_stable != Some(false),
        candidate_stable: target.pre.is_empty() && target_row.source_stable != Some(false),
        same_minor_patch: current.major == target.major && current.minor == target.minor,
        allow_unstable_same_major: false,
    }) == condition::Filter::Admitted
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raw_pin_current_may_report_conflict_but_not_admitted_prerelease_or_unknown() {
        let mut review = Review {
            status: Status::HeldRawCurrentConflict,
            input_sha256: String::new(),
            response_observed_at: Some(0),
            response_age_seconds: Some(0),
            latest_status: "observed_absent",
            latest_version: None,
            policy: None,
            raw_lookup_current: Some("1.0.1".into()),
            raw_current_conflicts_installed: Some(true),
            raw_current_observed: Some(true),
            raw_current_deprecated: Some(false),
            raw_current_stable: Some(true),
            filtered_rows: Vec::new(),
            executable: false,
            admitted: BTreeSet::from(["1.1.0".into()]),
        };
        assert_eq!(review.raw_pin_current(), Some(("1.0.1", true)));
        review.admitted.insert("1.2.0-alpha.1".into());
        assert_eq!(review.raw_pin_current(), None);
        review.admitted.remove("1.2.0-alpha.1");
        review.status = Status::HeldStaleResponse;
        assert_eq!(review.raw_pin_current(), None);
        review.status = Status::Reviewed;
        review.raw_lookup_current = Some("1.0.0+build".into());
        assert_eq!(review.raw_pin_current(), None);
        review.raw_lookup_current = Some("1.0.0".into());
        review.raw_current_observed = Some(false);
        assert_eq!(review.raw_pin_current(), Some(("1.0.0", false)));
        review.raw_current_observed = None;
        assert_eq!(review.raw_pin_current(), None);
    }

    #[test]
    fn candidate_metadata_rank_has_explicit_canonical_domain() {
        assert!(rank("2.0.0-alpha.1").is_some());
        assert!(rank("2.0.0").is_some());
        assert!(rank("v2.0.0").is_none());
        assert!(rank("2.0.0+build").is_none());
        assert!(rank("9007199254740992.0.0").is_none());
        assert!(rank("2.0.0-9007199254740992").is_none());
        assert!(Versioning::Npm.stable(&Version::new(2, 0, 0), None, 100));
        assert!(!Versioning::Npm.stable(&Version::new(2, 0, 0), Some(false), 100));
    }
}
