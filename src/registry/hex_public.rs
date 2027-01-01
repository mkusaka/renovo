//! Historical public Hex JSON supplied in memory. Only direct public
//! packages are represented here, not organization or alternate registries.
use crate::unique_json::{Unique, object};
use serde::Deserialize;
use std::collections::BTreeMap;

const INVALID: &str = "unsupported public Hex observation";
const REGISTRY: &str = "https://hex.pm";

#[derive(Deserialize)]
#[serde(transparent)]
pub struct HexPublic(#[serde(deserialize_with = "object")] Observation);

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

pub(crate) struct Release {
    pub(crate) published: Option<u64>,
    pub(crate) retired: bool,
}

impl HexPublic {
    pub(crate) fn catalog(
        self,
        name: &str,
        now: u64,
    ) -> Result<BTreeMap<String, Release>, &'static str> {
        let Observation {
            observed_at,
            query,
            body: Unique(data),
        } = self.0;
        if !name.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
            || !name
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
            || query.package_name != name
            || query.registry_url != REGISTRY
            || query.url != format!("{REGISTRY}/api/packages/{name}")
            || observed_at > now
            || now > 253_402_300_799
        {
            return Err(INVALID);
        }
        // Keep the public catalog's identity checks, but retain the
        // declared current even if the source marks it as retired.
        super::identity::hexpm(name, &data).map_err(|_| INVALID)?;
        let mut versions = BTreeMap::new();
        for row in data["releases"].as_array().ok_or(INVALID)? {
            let version = row["version"].as_str().ok_or(INVALID)?;
            if row["url"] != format!("{}/releases/{version}", query.url)
                || row.get("retirement").is_some()
            {
                return Err(INVALID);
            }
            let published = row
                .get("inserted_at")
                .map(|raw| {
                    raw.as_str()
                        .and_then(super::metadata::fractional_utc_ceiling)
                        .filter(|&time| time > 946_684_800 && time <= observed_at)
                        .ok_or(INVALID)
                })
                .transpose()?;
            let release = Release {
                published,
                retired: false,
            };
            if versions.insert(version.to_owned(), release).is_some() {
                return Err(INVALID);
            }
        }
        if let Some(notes) = data.get("retirements") {
            for (version, note) in notes.as_object().ok_or(INVALID)? {
                if !note
                    .get("message")
                    .is_some_and(|m| m.is_null() || m.is_string())
                {
                    return Err(INVALID);
                }
                versions.get_mut(version).ok_or(INVALID)?.retired = true;
            }
        }
        Ok(versions)
    }
}
