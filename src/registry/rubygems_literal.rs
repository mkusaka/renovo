//! One complete compact-index entry and two matching RubyGems V1 responses.
//! Dates are supplied by the V1 rows, never by the compact index header.
use crate::unique_json::{Unique, object};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const REGISTRY: &str = "https://rubygems.org";
const INVALID: &str = "unsupported supplied RubyGems metadata";

#[derive(Deserialize)]
#[serde(transparent)]
pub struct RubyGemsLiteral(#[serde(deserialize_with = "object")] Observation);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    observed_at: u64,
    #[serde(deserialize_with = "object")]
    query: Query,
    responses: Unique<false>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Query {
    package_name: String,
    registry_url: String,
}

// This mode represents a cold, one-package index. No deltas, platform
// suffixes or removed versions may supply a candidate. The final field
// is an opaque index marker, not a package version or a download URL.
fn compact<'a>(
    body: &'a str,
    name: &str,
    observed_at: u64,
) -> Result<(u64, BTreeSet<&'a str>), &'static str> {
    let mut lines = body.lines();
    let created = lines
        .next()
        .and_then(|line| line.strip_prefix("created_at: "))
        .and_then(super::metadata::utc_timestamp)
        .filter(|&t| t <= observed_at)
        .ok_or(INVALID)?;
    if lines.next() != Some("---") {
        return Err(INVALID);
    }
    let mut fields = lines.next().ok_or(INVALID)?.split(' ');
    if fields.next() != Some(name) || lines.next().is_some() {
        return Err(INVALID);
    }
    let mut versions = BTreeSet::new();
    for version in fields.next().ok_or(INVALID)?.split(',') {
        if version.is_empty() || !versions.insert(version) {
            return Err(INVALID);
        }
    }
    if fields.next().is_none_or(str::is_empty) || fields.next().is_some() {
        return Err(INVALID);
    }
    Ok((created, versions))
}

impl RubyGemsLiteral {
    pub(crate) fn catalog(
        self,
        name: &str,
        now: u64,
    ) -> Result<BTreeMap<String, u64>, &'static str> {
        let Observation {
            observed_at,
            query,
            responses: Unique(pages),
        } = self.0;
        if query.package_name != name
            || query.registry_url != REGISTRY
            || !name
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            || observed_at > now
            || now > 253_402_300_799
        {
            return Err(INVALID);
        }
        // The V1 example has nameless version rows. Bind every body by
        // its exact URL and require the compact row's independent name.
        let responses = pages.as_object().ok_or(INVALID)?;
        if responses.len() != 3
            || !responses
                .get(&format!("{REGISTRY}/api/v1/gems/{name}.json"))
                .and_then(Value::as_object)
                .is_some_and(serde_json::Map::is_empty)
        {
            return Err(INVALID);
        }
        let index = responses
            .get(&format!("{REGISTRY}/versions"))
            .and_then(Value::as_str)
            .ok_or(INVALID)?;
        let (created, mut expected) = compact(index, name, observed_at)?;
        let rows = responses
            .get(&format!("{REGISTRY}/api/v1/versions/{name}.json"))
            .and_then(Value::as_array)
            .ok_or(INVALID)?;
        let mut published = BTreeMap::new();
        for row in rows {
            let version = row["number"].as_str().ok_or(INVALID)?;
            if !row.as_object().is_some_and(|item| item.len() == 2) || !expected.remove(version) {
                return Err(INVALID);
            }
            let day = row["created_at"]
                .as_str()
                .filter(|s| s.len() == 10)
                .ok_or(INVALID)?;
            let time = super::metadata::utc_timestamp(&format!("{day}T00:00:00Z"))
                .filter(|&t| t > 946_684_800 && t <= created)
                .ok_or(INVALID)?;
            published.insert(version.to_owned(), time);
        }
        if !expected.is_empty() || published.is_empty() {
            return Err(INVALID);
        }
        Ok(published)
    }
}
