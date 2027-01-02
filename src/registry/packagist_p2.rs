//! Finite supplied P2 pages with explicit version/time on every row.
//! No transport, minifier fallback, PHP platform solver or lock execution.
use crate::planner::numeric_pin;
use crate::unique_json::{Unique, object};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const REGISTRY: &str = "https://repo.packagist.org";
const INVALID: &str = "unsupported supplied Packagist P2 page";

#[derive(Deserialize)]
#[serde(transparent)]
pub struct PackagistP2(#[serde(deserialize_with = "object")] Observation);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    observed_at: u64,
    #[serde(deserialize_with = "object")]
    query: Query,
    registry_meta: Unique<true>,
    stable: Unique<true>,
    dev: Unique<true>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Query {
    package_name: String,
    registry_url: String,
    packages_url: String,
    stable_url: String,
    dev_url: String,
}

fn owner(name: &str) -> bool {
    let Some((vendor, package)) = name.split_once('/') else {
        return false;
    };
    [vendor, package].iter().all(|part| {
        !part.is_empty()
            && part.bytes().all(|b| {
                b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_' | b'.')
            })
    })
}

fn utc(raw: &str) -> Option<u64> {
    if let Some(stamp) = raw.strip_suffix("+00:00") {
        super::metadata::utc_timestamp(&format!("{stamp}Z"))
    } else {
        super::metadata::utc_timestamp(raw)
    }
}

fn rows<'a>(page: &'a Value, name: &str) -> Option<&'a [Value]> {
    let map = page.as_object()?;
    if map.len() != 2 || map.get("minified")?.as_str()? != "composer/2.0" {
        return None;
    }
    let packages = map.get("packages")?.as_object()?;
    if packages.len() != 1 {
        return None;
    }
    let rows = packages.get(name)?.as_array()?;
    if rows.is_empty()
        || rows.len() > 1024
        || rows[0].get("name")?.as_str()? != name
        || rows[0].get("require")?.get("php")?.as_str()? != ">=5.3"
    {
        return None;
    }
    for r in rows {
        let value = r.as_object()?;
        // Only the observed, explicit stable metadata shape is projected.
        // Earlier rows may provide inert inherited fields, but version/time
        // are never guessed. Other publication/retirement policy held.
        if value.get("name").is_some_and(|x| x.as_str() != Some(name))
            || value.contains_key("published-time")
            || value.contains_key("abandoned")
            || value
                .get("require")
                .is_some_and(|x| x.get("php").and_then(Value::as_str) != Some(">=5.3"))
        {
            return None;
        }
    }
    Some(rows)
}

pub(crate) struct Catalog {
    pub(crate) labels: Vec<String>,
    pub(crate) published: BTreeMap<String, u64>,
}

impl PackagistP2 {
    pub(crate) fn catalog(
        self,
        name: &str,
        current: &str,
        now: u64,
    ) -> Result<Catalog, &'static str> {
        let Observation {
            observed_at,
            query,
            registry_meta: Unique(meta),
            stable: Unique(stable),
            dev: Unique(dev),
        } = self.0;
        let (current_version, precision) = numeric_pin(current).ok_or(INVALID)?;
        if precision != 3
            || !owner(name)
            || query.package_name != name
            || query.registry_url != REGISTRY
            || query.packages_url != format!("{REGISTRY}/packages.json")
            || query.stable_url != format!("{REGISTRY}/p2/{name}.json")
            || query.dev_url != format!("{REGISTRY}/p2/{name}~dev.json")
            || meta != serde_json::json!({"metadata-url":"/p2/%package%.json"})
            || observed_at != now
            || !(946_684_800..=253_402_300_799).contains(&now)
        {
            return Err(INVALID);
        }
        let mut seen_dev = BTreeSet::new();
        for row in rows(&dev, name).ok_or(INVALID)? {
            let raw = row["version"].as_str().ok_or(INVALID)?;
            if !raw.strip_prefix("dev-").is_some_and(|suffix| {
                !suffix.is_empty()
                    && suffix
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
            }) || row["version_normalized"].as_str() != Some(raw)
                || !seen_dev.insert(raw)
                || row["time"].as_str().and_then(utc).is_none()
            {
                return Err(INVALID);
            }
        }
        // The exact current and all potential stable upgrades must be
        // canonical full triplets. Older short labels are explicitly
        // compared, not rewritten or considered possible update targets.
        let mut seen = BTreeSet::new();
        let mut labels = Vec::new();
        let mut published = BTreeMap::new();
        for row in rows(&stable, name).ok_or(INVALID)? {
            let raw = row["version"].as_str().ok_or(INVALID)?;
            let label = raw.strip_prefix('v').ok_or(INVALID)?;
            let (version, width) = numeric_pin(label).ok_or(INVALID)?;
            if !(2..=3).contains(&width)
                || row["version_normalized"].as_str()
                    != Some(&format!(
                        "{}.{}.{}.0",
                        version.major, version.minor, version.patch
                    ))
                || !seen.insert(version.clone())
            {
                return Err(INVALID);
            }
            let date = row["time"]
                .as_str()
                .and_then(utc)
                .filter(|&date| date > 946_684_800 && date <= observed_at)
                .ok_or(INVALID)?;
            if width != 3 {
                if version >= current_version {
                    return Err(INVALID);
                }
                continue;
            }
            labels.push(label.to_owned());
            published.insert(label.to_owned(), date);
        }
        if !published.contains_key(current) {
            return Err(INVALID);
        }
        Ok(Catalog { labels, published })
    }
}
