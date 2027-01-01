//! In-memory npm package observations for ordinary offline planning.
//! Unlike raw inventory and plan-public, the planner needs deprecated
//! versions too: their eligibility depends on the observed current.
use crate::unique_json::{Unique, object};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(transparent)]
pub struct NpmPackument(#[serde(deserialize_with = "object")] Observation);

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
    url: String,
}

pub(crate) struct Catalog {
    pub latest: String,
    pub versions: BTreeMap<String, Release>,
}

pub(crate) struct Release {
    pub published: u64,
    pub deprecated: bool,
}

// The scheduler and durations use integer seconds. At integer t the
// source test t - age >= published_ms/1000 is exactly t - age >= ceil(date).
// Truncating 23:56:22.173Z would permit an update a second too early.
fn publication(raw: &str, observed_at: u64) -> Option<u64> {
    let (date, millis) = raw.strip_suffix('Z')?.split_once('.')?;
    if millis.len() != 3 || !millis.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let seconds = super::metadata::utc_timestamp(&format!("{date}Z"))?;
    let ceiling = seconds.checked_add(u64::from(millis != "000"))?;
    (ceiling > 946_684_800 && ceiling <= observed_at).then_some(ceiling)
}

// The source keeps the package identity intact. Only the request URL
// escapes the separator. This observation does not issue a request.
fn observed_url(name: &str) -> Option<String> {
    const REGISTRY: &str = "https://registry.npmjs.org";
    if let Some((scope, package)) = name.split_once('/') {
        return crate::lockfile::package_name(name)
            .then(|| format!("{REGISTRY}/{scope}%2F{package}"));
    }
    // Preserve the existing unscoped spelling rules.
    let plain = !name.is_empty()
        && name.len() <= 214
        && !name.starts_with(['.', '_'])
        && name.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_')
        });
    plain.then(|| format!("{REGISTRY}/{name}"))
}

impl NpmPackument {
    pub(crate) fn catalog(self, name: &str, now: u64) -> Option<Catalog> {
        let Observation {
            observed_at,
            query,
            body: Unique(body),
        } = self.0;
        if query.package_name != name
            || query.url != observed_url(name)?
            || body.get("name")?.as_str()? != name
            || observed_at > now
            || now > 253_402_300_799
        {
            return None;
        }
        let latest = body.get("dist-tags")?.get("latest")?.as_str()?;
        let times = body.get("time")?.as_object()?;
        let mut versions = BTreeMap::new();
        for (version, item) in body.get("versions")?.as_object()? {
            if item.get("name")?.as_str()? != name || item.get("version")?.as_str()? != version {
                return None;
            }
            let published = publication(times.get(version)?.as_str()?, observed_at)?;
            let deprecated = match item.get("deprecated") {
                None => false,
                Some(Value::String(notice)) => !notice.is_empty(),
                Some(Value::Bool(flag)) => *flag,
                _ => return None,
            };
            versions.insert(
                version.clone(),
                Release {
                    published,
                    deprecated,
                },
            );
        }
        // A deprecated latest has package-wide semantics in the original
        // adapter. It is not an individual-version notice in this scope.
        if versions.get(latest)?.deprecated {
            return None;
        }
        Some(Catalog {
            latest: latest.to_owned(),
            versions,
        })
    }
}
