//! A supplied first and final GitHub release page. This is not a transport,
//! a list of all tags, or a replacement for the name-only REST inventory.
use crate::unique_json::object;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

const INVALID: &str = "unsupported GitHub release page";

#[derive(Deserialize)]
#[serde(transparent)]
pub struct GithubReleasePage(#[serde(deserialize_with = "object")] Observation);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    observed_at: u64,
    #[serde(deserialize_with = "object")]
    query: Query,
    #[serde(deserialize_with = "object")]
    payload: Payload,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Query {
    package_name: String,
    // Only a first page with a null cursor.
    #[serde(rename = "cursor")]
    _cursor: (),
    count: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Payload {
    #[serde(deserialize_with = "object")]
    page_info: PageInfo,
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct PageInfo {
    has_next_page: bool,
    #[serde(rename = "endCursor")]
    _end_cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(transparent)]
struct Node(#[serde(deserialize_with = "object")] Release);

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Release {
    version: String,
    release_timestamp: Option<String>,
    is_draft: bool,
    is_prerelease: bool,
    // GitHub's other response fields are not version or source overrides.
    #[serde(rename = "url")]
    _url: String,
    #[serde(rename = "id", deserialize_with = "Deserialize::deserialize")]
    _id: Option<u64>,
    #[serde(rename = "name", deserialize_with = "Deserialize::deserialize")]
    _name: Option<String>,
    #[serde(rename = "description", deserialize_with = "Deserialize::deserialize")]
    _description: Option<String>,
}

#[derive(Default)]
pub(crate) struct Catalog {
    pub(crate) dates: BTreeMap<String, u64>,
    pub(crate) prereleases: BTreeSet<String>,
}

fn published(raw: &str) -> Option<u64> {
    if raw.len() == 10 {
        return super::metadata::utc_timestamp(&format!("{raw}T00:00:00Z"));
    }
    super::metadata::utc_timestamp(raw)
}

impl GithubReleasePage {
    /// All three admitted managers extract a leading v before versioning.
    /// The source's draft check precedes that manager filter. Keep a
    /// separate prerelease set: a plain numeric label can be unstable.
    pub(crate) fn literal_catalog(self, repo: &str, now: u64) -> Result<Catalog, &'static str> {
        let Observation {
            observed_at,
            query,
            payload,
        } = self.0;
        if query.package_name != repo
            || !(1..=100).contains(&query.count)
            || payload.page_info.has_next_page
            || payload.nodes.is_empty()
            || payload.nodes.len() > query.count
            || observed_at > now
            || now > 253_402_300_799
        {
            return Err(INVALID);
        }
        let mut catalog = Catalog::default();
        for Node(row) in payload.nodes {
            if row.is_draft {
                continue;
            }
            let Some(version) = row.version.strip_prefix('v') else {
                continue;
            };
            let date = row
                .release_timestamp
                .as_deref()
                .and_then(published)
                .ok_or(INVALID)?;
            if date <= 946_684_800
                || date > observed_at
                || catalog.dates.insert(version.to_owned(), date).is_some()
            {
                return Err(INVALID);
            }
            if row.is_prerelease {
                catalog.prereleases.insert(version.to_owned());
            }
        }
        Ok(catalog)
    }
}
