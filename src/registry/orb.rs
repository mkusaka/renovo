//! One public CircleCI package with inline versions. Flat mirror snapshots
//! keep the separate GraphQL-shaped reader in registry::packages.
use crate::unique_json::object;
use serde::Deserialize;
use std::collections::BTreeSet;

const INVALID: &str = "invalid CircleCI package";

// The pinned response embeds the complete version list. Unknown fields on
// these envelopes could carry pagination, errors or additional references.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page<'a> {
    #[serde(borrow)]
    data: [Row<'a>; 1],
}

#[derive(Deserialize)]
struct Row<'a>(#[serde(borrow, deserialize_with = "object")] Package<'a>);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Package<'a> {
    #[serde(borrow, deserialize_with = "object")]
    attributes: Attributes<'a>,
    #[serde(borrow, deserialize_with = "object")]
    references: References<'a>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Attributes<'a> {
    is_private: bool,
    #[serde(borrow)]
    name: Option<&'a str>,
    #[serde(rename = "home_url", borrow)]
    _home_url: Option<&'a str>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct References<'a> {
    #[serde(borrow)]
    orb_versions: Vec<Version<'a>>,
}

#[derive(Deserialize)]
struct Version<'a>(#[serde(borrow, deserialize_with = "object")] Entry<'a>);

#[derive(Deserialize)]
struct Entry<'a> {
    #[serde(borrow, deserialize_with = "object")]
    attributes: Release<'a>,
}

#[derive(Deserialize)]
struct Release<'a> {
    version: &'a str,
}

pub(crate) fn releases(package: &str, body: &[u8]) -> Result<Vec<String>, String> {
    let page: Page<'_> = crate::unique_json::from_object(body).map_err(|_| INVALID)?;
    let [Row(row)] = page.data;
    if row.attributes.is_private || row.attributes.name.is_some_and(|name| name != package) {
        return Err(INVALID.into());
    }
    let mut versions = BTreeSet::new();
    for Version(entry) in row.references.orb_versions {
        let version = entry.attributes.version;
        super::validate_name(version)?;
        if semver::Version::parse(version).is_err() || !versions.insert(version) {
            return Err(INVALID.into());
        }
    }
    if versions.is_empty() {
        return Err(INVALID.into());
    }
    Ok(versions.into_iter().map(str::to_owned).collect())
}
