//! Supplied Puppet Forge module records, not the mirror's results list.
use crate::planner::numeric_pin;
use crate::unique_json::{Unique, object};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

const REGISTRY: &str = "https://forgeapi.puppet.com";
const INVALID: &str = "unsupported supplied Puppet Forge module";

#[derive(Deserialize)]
#[serde(transparent)]
pub struct PuppetForge(#[serde(deserialize_with = "object")] Observation);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    observed_at: u64,
    #[serde(deserialize_with = "object")]
    query: Query,
    body: Unique<true>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Query {
    package_name: String,
    registry_url: String,
    url: String,
}

fn created(raw: &str) -> Option<u64> {
    // The archived SQL dates all use the explicit -0700 offset. Convert
    // that local time to UTC without assuming a host time zone. Other
    // formats and offsets need their own observations before admission.
    let (date, clock) = raw.strip_suffix(" -0700")?.split_once(' ')?;
    if date.len() != 10 || clock.len() != 8 {
        return None;
    }
    super::metadata::utc_timestamp(&format!("{date}T{clock}Z"))?.checked_add(7 * 3600)
}

impl PuppetForge {
    pub(crate) fn catalog(
        self,
        name: &str,
        now: u64,
    ) -> Result<BTreeMap<String, u64>, &'static str> {
        let Observation {
            observed_at,
            query,
            body: Unique(module),
        } = self.0;
        let uri = format!("/v3/modules/{name}");
        if query.package_name != name
            || query.registry_url != REGISTRY
            || query.url != format!("{REGISTRY}{uri}?exclude_fields=current_release")
            || observed_at > now
            || now > 253_402_300_799
            || module["uri"] != uri
            || ["deprecated_at", "deprecated_for", "superseded_by"]
                .iter()
                .any(|key| module.get(*key) != Some(&Value::Null))
        {
            return Err(INVALID);
        }
        // Reuse the module identity checks: owner, name, module and each
        // release slug must describe the exact extracted dependency.
        super::identity::puppet_module(name, &module).map_err(|_| INVALID)?;
        let mut published = BTreeMap::new();
        for row in module["releases"].as_array().ok_or(INVALID)? {
            let version = row["version"].as_str().ok_or(INVALID)?;
            let Some((v, 3)) = numeric_pin(version) else {
                return Err(INVALID);
            };
            // For this stable triple subset, coercion and strict ordering
            // agree and no value loses precision in the source lookup.
            if v.major.max(v.minor).max(v.patch) >= 1_u64 << 53
                || row["uri"] != format!("/v3/releases/{name}-{version}")
                || row["file_uri"] != format!("/v3/files/{name}-{version}.tar.gz")
                || row.get("deleted_at") != Some(&Value::Null)
            {
                return Err(INVALID);
            }
            let time = row["created_at"]
                .as_str()
                .and_then(created)
                .filter(|&t| t > 946_684_800 && t <= observed_at)
                .ok_or(INVALID)?;
            if published.insert(version.to_owned(), time).is_some() {
                return Err(INVALID);
            }
        }
        Ok(published)
    }
}
