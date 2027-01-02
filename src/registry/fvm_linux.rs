//! Dated releases for one supplied Linux index. A channel record is not
//! an SDK download. An archive name only ties the row to this platform.
use super::metadata::fractional_utc_ceiling;
use crate::planner::numeric_pin;
use crate::unique_json::{Unique, object};
use serde::Deserialize;
use std::collections::BTreeMap;

const REGISTRY: &str = "https://storage.googleapis.com";
const BASE: &str = "https://storage.googleapis.com/flutter_infra_release/releases";
const INDEX: &str =
    "https://storage.googleapis.com/flutter_infra_release/releases/releases_linux.json";

#[derive(Deserialize)]
#[serde(transparent)]
pub struct FvmLinux(#[serde(deserialize_with = "object")] Observation);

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

impl FvmLinux {
    pub(crate) fn catalog(self, now: u64) -> Option<BTreeMap<String, u64>> {
        let Observation {
            observed_at,
            query,
            responses: Unique(pages),
        } = self.0;
        if query.package_name != "flutter/flutter"
            || query.registry_url != REGISTRY
            || observed_at > now
            || now > 253_402_300_799
            || pages.as_object()?.len() != 1
        {
            return None;
        }
        let page = pages.get(INDEX)?;
        if page.get("base_url")? != BASE {
            return None;
        }
        let current = page.pointer("/current_release/stable")?.as_str()?;
        let mut latest = None;
        let mut stable = BTreeMap::new();
        for row in page.get("releases")?.as_array()? {
            // A beta row can have the same bare version AND the same
            // hash as a stable release, but a different release date.
            // Filter before matching versions, hashes or timestamps.
            match row.get("channel")?.as_str()? {
                "stable" => {}
                "dev" | "beta" => continue,
                _ => return None,
            }
            let label = row.get("version")?.as_str()?;
            let (version, 3) = numeric_pin(label)? else {
                return None;
            };
            let hash = row.get("hash")?.as_str()?;
            let published = fractional_utc_ceiling(row.get("release_date")?.as_str()?)?;
            if version.major.max(version.minor).max(version.patch) >= 1_u64 << 53
                || hash.is_empty()
                || row.get("archive")?.as_str()?
                    != format!("stable/linux/flutter_linux_{label}-stable.tar.xz")
                || published <= 946_684_800
                || published > observed_at
                || stable.insert(label.to_owned(), published).is_some()
            {
                return None;
            }
            if latest.as_ref().is_none_or(|(last, _)| &version > last) {
                latest = Some((version, hash));
            }
        }
        (latest?.1 == current).then_some(stable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn same_version_beta_does_not_supply_the_stable_timestamp() {
        let data: Value =
            serde_json::from_str(include_str!("../../fixtures/fvm-linux.reference.json")).unwrap();
        let page: FvmLinux = serde_json::from_value(json!({
            "observed_at": 1_648_869_662_u64,
            "query": {"packageName": data["package_name"], "registryUrl": data["registry"]},
            "responses": data["responses"]
        }))
        .unwrap();
        let stable = page.catalog(1_648_869_662).unwrap();
        assert_eq!(stable.len(), 10);
        // 2021-09-08T15:47:00.801Z, not 2021-09-10T22:05:24.891Z.
        assert_eq!(stable["2.5.0"], 1_631_116_021);
        assert_eq!(stable["2.10.2"], 1_645_245_459);
        assert_eq!(stable["2.10.3"], 1_646_275_863);
    }
}
