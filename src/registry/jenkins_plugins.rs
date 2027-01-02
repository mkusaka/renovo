//! The supplied update site consists of a plugin directory and the matching
//! versions document. Source and download URLs remain inert metadata.
use super::metadata::utc_timestamp;
use crate::planner::numeric_pin;
use crate::unique_json::{Unique, object};
use semver::Version;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

const SITE: &str = "https://updates.jenkins.io";
const INFO: &str = "https://updates.jenkins.io/current/update-center.actual.json";
const VERSIONS: &str = "https://updates.jenkins.io/current/plugin-versions.json";

#[derive(Deserialize)]
#[serde(transparent)]
pub struct JenkinsPlugins(#[serde(deserialize_with = "object")] Observation);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    observed_at: u64,
    #[serde(deserialize_with = "object")]
    query: Query,
    responses: Unique<true>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Query {
    package_name: String,
    registry_url: String,
}

fn stable(raw: &str) -> Option<Version> {
    let (version, 3) = numeric_pin(raw)? else {
        return None;
    };
    // Canonical triples only: no Maven qualifiers or equivalent spellings.
    (version.major.max(version.minor).max(version.patch) < 1_u64 << 53).then_some(version)
}

fn build_date(raw: &str) -> Option<u64> {
    // UTC, as observed in the fixed test. Do not consult host locale/timezone.
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let (month, rest) = raw.split_once(' ')?;
    let (day, year) = rest.split_once(", ")?;
    let number = MONTHS.iter().position(|&m| m == month)? + 1;
    if day.len() != 2 || year.len() != 4 {
        return None;
    }
    utc_timestamp(&format!("{year}-{number:02}-{day}T00:00:00Z"))
}

fn published(row: &Value) -> Option<u64> {
    match (row.get("releaseTimestamp"), row.get("buildDate")) {
        (Some(timestamp), None) => {
            let raw = timestamp.as_str()?;
            // The archived example spells an exact second with two zeroes.
            if let Some(second) = raw.strip_suffix(".00Z") {
                utc_timestamp(&format!("{second}Z"))
            } else {
                utc_timestamp(raw)
            }
        }
        (None, Some(date)) => build_date(date.as_str()?),
        _ => None,
    }
}

fn plugin<'a>(body: &'a Value, name: &str) -> Option<&'a Value> {
    let map = body.get("plugins")?.as_object()?;
    if map.len() != 1 {
        return None;
    }
    map.get(name)
}

impl JenkinsPlugins {
    pub(crate) fn catalog(self, name: &str, now: u64) -> Option<BTreeMap<String, Option<u64>>> {
        let Observation {
            observed_at,
            query,
            responses: Unique(pages),
        } = self.0;
        if query.package_name != name
            || query.registry_url != SITE
            || observed_at > now
            || now > 253_402_300_799
            || pages.as_object()?.len() != 2
            || plugin(pages.get(INFO)?, name)?.get("name")?.as_str()? != name
        {
            return None;
        }
        let rows = plugin(pages.get(VERSIONS)?, name)?.as_object()?;
        let mut versions = BTreeMap::new();
        for (label, row) in rows {
            if row.get("version")?.as_str()? != label {
                return None;
            }
            // A core requirement is metadata, not a claim of compatibility.
            // No core is selected in the observed, unfiltered lookup.
            if let Some(core) = row.get("requiredCore") {
                stable(core.as_str()?)?;
            }
            versions.insert(stable(label)?, (label, row));
        }
        let mut result = BTreeMap::new();
        for (index, (label, row)) in versions.into_values().enumerate() {
            // The oldest current pin alone may lack a date. It can never
            // be an upgrade target because the current pin must be present.
            let date = if index == 0
                && row.get("releaseTimestamp").is_none()
                && row.get("buildDate").is_none()
            {
                None
            } else {
                Some(published(row).filter(|&t| t > 946_684_800 && t <= observed_at)?)
            };
            result.insert(label.clone(), date);
        }
        Some(result)
    }
}
