//! A supplied, complete Galaxy V1 role search. Only per-version created
//! timestamps participate; neither role metadata nor release_date is a clock.
use crate::unique_json::{Unique, object};
use serde::Deserialize;
use std::collections::BTreeMap;

const INVALID: &str = "unsupported Galaxy role observation";
const REGISTRY: &str = "https://galaxy.ansible.com/";

#[derive(Deserialize)]
#[serde(transparent)]
pub struct GalaxyRole(#[serde(deserialize_with = "object")] Observation);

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

pub(crate) struct Catalog {
    pub(crate) labels: Vec<String>,
    pub(crate) published: BTreeMap<String, u64>,
}

impl GalaxyRole {
    pub(crate) fn catalog(self, name: &str, now: u64) -> Result<Catalog, &'static str> {
        let Observation {
            observed_at,
            query,
            body: Unique(page),
        } = self.0;
        let (owner, role) = name.split_once('.').ok_or(INVALID)?;
        if [owner, role].iter().any(|part| {
            part.is_empty()
                || !part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        }) || query.package_name != name
            || query.registry_url != REGISTRY
            || query.url != format!("{REGISTRY}api/v1/roles/?owner__username={owner}&name={role}")
            || observed_at > now
            || now > 253_402_300_799
        {
            return Err(INVALID);
        }
        // Keep the V1 reader's full-page identity, case and label checks.
        // In particular a second owner may have a different newest release.
        let raw = serde_json::to_vec(&page).map_err(|_| INVALID)?;
        let labels = super::galaxy::role(name, &raw).map_err(|_| INVALID)?;
        let row = page["results"]
            .as_array()
            .and_then(|rows| rows.iter().find(|row| row["github_user"] == owner))
            .ok_or(INVALID)?;
        let versions = row["summary_fields"]["versions"]
            .as_array()
            .ok_or(INVALID)?;
        let mut published = BTreeMap::new();
        for version in versions {
            if let Some(created) = version.get("created") {
                let time = created
                    .as_str()
                    .and_then(super::metadata::fractional_utc_ceiling)
                    .filter(|&t| t > 946_684_800 && t <= observed_at)
                    .ok_or(INVALID)?;
                let label = version["name"].as_str().ok_or(INVALID)?;
                published.insert(label.to_owned(), time);
            }
        }
        // The observed families are wholly dated or wholly undated. Mixed
        // coverage would need an independent pending/fallback comparison.
        if !published.is_empty() && published.len() != labels.len() {
            return Err(INVALID);
        }
        Ok(Catalog { labels, published })
    }
}
