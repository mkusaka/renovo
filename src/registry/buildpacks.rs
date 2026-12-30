//! Select an exact namespace/name from the public Buildpacks v1 index.
//! The latest release's opaque UUID is independent of its package key.
use crate::unique_json::{from_object, object};
use serde::Deserialize;
use std::collections::BTreeSet;

const INVALID: &str = "invalid buildpack metadata";

#[derive(Deserialize)]
struct Latest<'a> {
    namespace: &'a str,
    name: &'a str,
    version: &'a str,
}

#[derive(Deserialize)]
struct Release<'a> {
    version: &'a str,
}

#[derive(Deserialize)]
struct Row<'a>(#[serde(borrow, deserialize_with = "object")] Release<'a>);

#[derive(Deserialize)]
struct Page<'a> {
    #[serde(borrow, deserialize_with = "object")]
    latest: Latest<'a>,
    #[serde(borrow)]
    versions: Vec<Row<'a>>,
    #[serde(default, borrow)]
    id: Option<&'a str>,
}

pub(crate) fn releases(package: &str, body: &[u8]) -> Result<Vec<String>, String> {
    let page: Page<'_> = from_object(body).map_err(|_| INVALID)?;
    if package.split_once('/') != Some((page.latest.namespace, page.latest.name))
        || page.id.is_some_and(|name| name != package)
    {
        return Err(INVALID.into());
    }
    let mut names = BTreeSet::new();
    for Row(row) in page.versions {
        super::validate_name(row.version)?;
        if !names.insert(row.version) {
            return Err(INVALID.into());
        }
    }
    if !names.contains(page.latest.version) {
        return Err(INVALID.into());
    }
    Ok(names.into_iter().map(str::to_owned).collect())
}
