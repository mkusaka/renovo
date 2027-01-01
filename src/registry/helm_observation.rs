//! A supplied v1 index for one directly declared repository. Its chart
//! URLs, digests and project links never authorize fetching an artifact.
use crate::unique_json::object;
use serde::Deserialize;
use std::collections::BTreeMap;

const INVALID: &str = "unsupported Helm release observation";

#[derive(Deserialize)]
#[serde(transparent)]
pub struct HelmIndex(#[serde(deserialize_with = "object")] Observation);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    observed_at: u64,
    #[serde(deserialize_with = "object")]
    query: Query,
    body: String,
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

// The upstream schema keeps the first three fractional digits. A timestamp
// with positive milliseconds reaches a whole-second threshold only on the
// next tick. Round once here, never round a sub-millisecond remainder up.
fn published(raw: &str) -> Option<u64> {
    let (second, fraction) = raw.strip_suffix('Z')?.split_once('.')?;
    if !(3..=9).contains(&fraction.len()) || !fraction.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let epoch = super::metadata::utc_timestamp(&format!("{second}Z"))?;
    epoch.checked_add(u64::from(!fraction.starts_with("000")))
}

impl HelmIndex {
    pub(crate) const REGISTRY: &str = "https://charts.helm.sh/stable";

    pub(crate) fn catalog(self, name: &str, now: u64) -> Result<Catalog, &'static str> {
        let Observation {
            observed_at,
            query,
            body,
        } = self.0;
        if query.package_name != name
            || query.registry_url != Self::REGISTRY
            || query.url != format!("{}/index.yaml", Self::REGISTRY)
            || body.len() > 16 * 1024 * 1024
            || observed_at > now
            || now > 253_402_300_799
        {
            return Err(INVALID);
        }
        let mut dates = BTreeMap::new();
        let labels = super::helm::scan(body.as_bytes(), name, |version, created| {
            let timestamp = created
                .and_then(published)
                .filter(|&time| time > 946_684_800 && time <= observed_at)
                .ok_or(INVALID)?;
            dates.insert(version.to_owned(), timestamp);
            Ok(())
        })
        .map_err(|_| INVALID)?;
        Ok(Catalog {
            labels,
            published: dates,
        })
    }
}
