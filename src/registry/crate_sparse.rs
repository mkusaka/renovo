//! One caller-supplied sparse index. The crates.io API inventory keeps
//! its separate, label-only contract; this path never fetches metadata.
use crate::unique_json::{Unique, from_object, object};
use semver::Version;
use serde::Deserialize;
use std::collections::BTreeMap;

const INVALID: &str = "unsupported crate sparse snapshot";

#[derive(Deserialize)]
#[serde(transparent)]
pub struct CrateSparse(#[serde(deserialize_with = "object")] Observation);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    observed_at: u64,
    #[serde(deserialize_with = "object")]
    query: Query,
    #[serde(deserialize_with = "object")]
    config: Config,
    body: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Query {
    package_name: String,
    registry_url: String,
    url: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    dl: String,
}

pub(crate) struct Release {
    pub(crate) yanked: bool,
    pub(crate) published: Option<u64>,
}

impl CrateSparse {
    pub(crate) fn catalog(
        self,
        name: &str,
        now: u64,
    ) -> Result<BTreeMap<String, Release>, &'static str> {
        let Observation {
            observed_at,
            query,
            config,
            body,
        } = self.0;
        // Only the observed four-or-more-character sparse layout and
        // download-only config. An API URL would require a second source.
        if !(4..=64).contains(&name.len())
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
            || query.package_name != name
            || query.registry_url != "sparse+https://index.crates.io"
            || query.url
                != format!(
                    "https://index.crates.io/{}/{}/{name}",
                    &name[..2],
                    &name[2..4]
                )
            || config.dl != "https://static.crates.io/crates"
            || observed_at > now
            || now > 253_402_300_799
        {
            return Err(INVALID);
        }
        let mut releases = BTreeMap::new();
        for line in body.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let Unique(row) = from_object::<Unique<true>>(line.as_bytes()).map_err(|_| INVALID)?;
            let raw = row["vers"].as_str().ok_or(INVALID)?;
            let version = Version::parse(raw).map_err(|_| INVALID)?;
            // Rust constraints in the source are metadata. This manifest
            // profile supplies no rust-version or compiler constraints.
            if row["name"] != name
                || !version.pre.is_empty()
                || !version.build.is_empty()
                || row.get("rust_version").is_some_and(|v| !v.is_string())
            {
                return Err(INVALID);
            }
            let published = row
                .get("pubtime")
                .map(|time| {
                    super::metadata::utc_timestamp(time.as_str().ok_or(INVALID)?)
                        .filter(|&stamp| stamp > 946_684_800 && stamp <= observed_at)
                        .ok_or(INVALID)
                })
                .transpose()?;
            let yanked = row["yanked"].as_bool().ok_or(INVALID)?;
            if releases
                .insert(raw.to_owned(), Release { yanked, published })
                .is_some()
            {
                return Err(INVALID);
            }
        }
        Ok(releases)
    }
}
