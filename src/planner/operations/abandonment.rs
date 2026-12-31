//! Pinned abandonment metadata over exact reviewed root npm declarations.
//! No release lookup, planning permission or dashboard write.
mod condition;
use super::{INVALID, checked_with, groups, ranges};
use crate::{Dependency, lockfile::package_name};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const YEAR_MS: u64 = 31_557_600_000;
const MAX_MS: u64 = 253_402_300_799_999; // stable UTC timestamp through year 9999
const MAX_OBSERVATIONS: usize = 4096;

// Pinned durations and a restricted single whole-number unit for local
// overrides. Explicit zero and null skip the abandonment check.
pub(super) fn duration(value: &Value) -> Option<Option<u64>> {
    if value.is_null() {
        return Some(None);
    }
    let text = value.as_str()?.trim();
    let suffix = text.trim_start_matches(|c: char| c.is_ascii_digit());
    let count = text[..text.len() - suffix.len()].parse::<u64>().ok()?;
    let unit = match suffix.trim_start() {
        "ms" | "millisecond" | "milliseconds" => 1,
        "s" | "second" | "seconds" => 1000,
        "m" | "mins" | "minute" | "minutes" => 60_000,
        "h" | "hr" | "hour" | "hours" => 3_600_000,
        "d" | "day" | "days" => 86_400_000,
        "w" | "week" | "weeks" => 604_800_000,
        "M" | "month" | "months" => 2_592_000_000,
        "y" | "year" | "years" => YEAR_MS,
        _ => return None,
    };
    let threshold = count.checked_mul(unit).filter(|value| *value <= MAX_MS)?;
    Some((threshold > 0).then_some(threshold))
}

fn nullable_timestamp<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u64>, D::Error> {
    Option::<u64>::deserialize(d)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    base: String,
    profile: Profile,
    observed: Observed,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    base: String,
    config: String,
    config_sha256: String,
    manifest: String,
    manifest_sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observed {
    base: String,
    now_ms: u64,
    declarations: Vec<Observation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    dep_type: String,
    dep_name: String,
    package_name: String,
    current: String,
    #[serde(deserialize_with = "nullable_timestamp")]
    most_recent_ms: Option<u64>,
}

struct Local {
    rules: Vec<Option<Option<u64>>>,
}

fn capture(root: &Map<String, Value>) -> Option<Local> {
    groups::capture(root)?;
    if let Some(value) = root.get("abandonmentThreshold") {
        duration(value)?;
    }
    let mut rules = Vec::new();
    if let Some(items) = root.get("packageRules") {
        for item in items.as_array()? {
            let rule = item.as_object()?;
            let threshold = match rule.get("abandonmentThreshold") {
                None => None,
                Some(value) => {
                    // The lookup has no selected update kind yet.
                    if rule.contains_key("matchUpdateTypes") {
                        return None;
                    }
                    Some(duration(value)?)
                }
            };
            rules.push(threshold);
        }
    }
    Some(Local { rules })
}

// Four rule projection from pinned abandonments:recommended. Its
// wildcard rule follows any root value, so root overrides do not win;
// explicit later matching packageRules can still change or clear it.
fn baseline(package: &str) -> Option<u64> {
    if package.starts_with("@types/") {
        return None;
    }
    Some(match package {
        "eslint-plugin-no-only-tests" => 5 * YEAR_MS,
        "lodash" => 6 * YEAR_MS,
        _ => YEAR_MS,
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Disabled,
    MissingTimestamp,
    NotAbandoned,
    Abandoned,
}

#[derive(Debug, Serialize)]
struct Decision {
    threshold_ms: Option<u64>,
    status: Status,
    is_abandoned: Option<bool>,
    future_timestamp: bool,
}

/// Same proven strict threshold arithmetic for the composite raw stage.
pub(super) fn measure(
    threshold: Option<u64>,
    latest: Option<u64>,
    now: u64,
) -> (Option<bool>, bool) {
    condition::measure(threshold, latest, now)
}

fn decide(threshold: Option<u64>, latest: Option<u64>, now: u64) -> Decision {
    let (is_abandoned, future_timestamp) = measure(threshold, latest, now);
    let status = match (threshold, is_abandoned) {
        (None, _) => Status::Disabled,
        (Some(_), None) => Status::MissingTimestamp,
        (Some(_), Some(false)) => Status::NotAbandoned,
        (Some(_), Some(true)) => Status::Abandoned,
    };
    Decision {
        threshold_ms: threshold,
        status,
        is_abandoned,
        future_timestamp,
    }
}

#[derive(Debug, Serialize)]
pub struct Report {
    schema: u8,
    full_config_supported: bool,
    expected_base: String,
    checked: usize,
    decisions: Vec<Decision>,
    dashboard_write: bool,
    executable: bool,
}

fn base_valid(base: &str) -> bool {
    matches!(base.len(), 40 | 64)
        && base.bytes().all(|b| b.is_ascii_hexdigit())
        && base.bytes().any(|b| b != b'0')
}
fn digest_valid(value: &str, digest: &str) -> bool {
    value.len() <= 1_048_576 && format!("{:x}", Sha256::digest(value.as_bytes())) == digest
}

pub fn inspect(request: Request) -> Result<Report, String> {
    if request.schema != 1
        || !base_valid(&request.base)
        || request.profile.base != request.base
        || request.observed.base != request.base
        || request.observed.now_ms > MAX_MS
        || request.observed.declarations.is_empty()
        || request.observed.declarations.len() > MAX_OBSERVATIONS
        || !digest_valid(&request.profile.config, &request.profile.config_sha256)
        || !digest_valid(&request.profile.manifest, &request.profile.manifest_sha256)
    {
        return Err(INVALID.into());
    }
    let (review, local) = checked_with(&request.profile.config, capture).ok_or(INVALID)?;
    let settings = &review.settings;
    if settings.enabled == Some(false)
        || settings
            .enabled_managers
            .as_ref()
            .is_some_and(|items| !items.iter().any(|name| name == "npm"))
    {
        return Err(INVALID.into());
    }
    let first = settings
        .package_rules
        .len()
        .checked_sub(local.rules.len())
        .ok_or(INVALID)?;
    let mut wanted = BTreeMap::new();
    for (index, item) in request.observed.declarations.iter().enumerate() {
        if !matches!(
            item.dep_type.as_str(),
            "dependencies" | "devDependencies" | "optionalDependencies" | "peerDependencies"
        ) || !package_name(&item.dep_name)
            || !package_name(&item.package_name)
            || item.current.len() > 128
            || item
                .most_recent_ms
                .is_some_and(|timestamp| timestamp > MAX_MS)
            || wanted
                .insert(
                    (item.dep_type.as_str(), item.dep_name.as_str()),
                    (index, item),
                )
                .is_some()
        {
            return Err(INVALID.into());
        }
    }
    let mut decisions = (0..wanted.len()).map(|_| None).collect::<Vec<_>>();
    ranges::visit(
        &request.profile.manifest,
        |section, name, package, current| {
            let Some((index, item)) = wanted.get(&(section, name)) else {
                return Ok(());
            };
            if decisions[*index].is_some()
                || package != item.package_name
                || current != item.current
            {
                return Err(INVALID.into());
            }
            let dep = Dependency {
                file: "package.json".into(),
                manager: "npm".into(),
                datasource: "npm".into(),
                name: package.into(),
                current: current.into(),
            };
            let ignored = settings.file_scope(&dep).ok_or(INVALID)?;
            if settings
                .ignore_deps
                .iter()
                .chain(ignored)
                .any(|ignored| ignored == name)
            {
                return Err(INVALID.into());
            }
            let mut threshold = baseline(package);
            let mut enabled = true;
            for (rule, override_threshold) in
                settings.package_rules[first..].iter().zip(&local.rules)
            {
                if rule.matches(&dep, None, name, Some(section))
                    && rule.match_update_types.is_none()
                {
                    enabled = rule.enabled.unwrap_or(enabled);
                    if let Some(replacement) = override_threshold {
                        threshold = *replacement;
                    }
                }
            }
            if !enabled {
                return Err(INVALID.into());
            }
            decisions[*index] = Some(decide(
                threshold,
                item.most_recent_ms,
                request.observed.now_ms,
            ));
            Ok(())
        },
    )?;
    let decisions = decisions
        .into_iter()
        .collect::<Option<Vec<_>>>()
        .ok_or(INVALID)?;
    Ok(Report {
        schema: 1,
        full_config_supported: false,
        expected_base: request.base,
        checked: decisions.len(),
        decisions,
        dashboard_write: false,
        executable: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_threshold_boundary_missing_and_future_are_distinct() {
        let threshold = Some(YEAR_MS);
        let now = 2 * YEAR_MS;
        assert_eq!(
            decide(threshold, Some(YEAR_MS), now).is_abandoned,
            Some(false)
        );
        assert_eq!(
            decide(threshold, Some(YEAR_MS - 1), now).is_abandoned,
            Some(true)
        );
        assert_eq!(
            decide(threshold, Some(YEAR_MS + 1), now).is_abandoned,
            Some(false)
        );
        let future = decide(threshold, Some(now + 1), now);
        assert!(future.future_timestamp);
        assert_eq!(future.is_abandoned, Some(false));
        assert!(matches!(
            decide(threshold, None, now).status,
            Status::MissingTimestamp
        ));
        assert!(matches!(decide(None, None, now).status, Status::Disabled));
        assert_eq!(
            decide(Some(MAX_MS), Some(MAX_MS), MAX_MS).is_abandoned,
            Some(false)
        );
    }

    #[test]
    fn finite_pinned_thresholds_and_restricted_duration() {
        assert_eq!(baseline("widget"), Some(YEAR_MS));
        assert_eq!(baseline("@types/eslint"), None);
        assert_eq!(baseline("eslint-plugin-no-only-tests"), Some(5 * YEAR_MS));
        assert_eq!(baseline("lodash"), Some(6 * YEAR_MS));
        assert_eq!(
            duration(&Value::String("2 years".into())),
            Some(Some(2 * YEAR_MS))
        );
        assert_eq!(
            duration(&Value::String("1 month".into())),
            Some(Some(2_592_000_000))
        );
        assert_eq!(duration(&Value::String("0 days".into())), Some(None));
        assert_eq!(duration(&Value::Null), Some(None));
        for bad in [
            "2.5 years",
            "1 year 2 days",
            "bad",
            "999999999999999999999 years",
        ] {
            assert_eq!(duration(&Value::String(bad.into())), None);
        }
    }
}
