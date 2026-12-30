//! Public Galaxy v1 role search. Keep role versions separate from the
//! flat release pages used by mirrors and ignore unrelated metadata.
use crate::unique_json::{from_object, object};
use serde::Deserialize;
use std::collections::BTreeSet;

const INVALID: &str = "invalid Galaxy role catalog";

#[derive(Deserialize)]
struct Page<'a> {
    count: usize,
    #[serde(rename = "next")]
    _next: (),
    #[serde(rename = "previous")]
    _previous: (),
    #[serde(borrow)]
    results: Vec<Row<'a>>,
}

#[derive(Deserialize)]
struct Row<'a>(#[serde(borrow, deserialize_with = "object")] Role<'a>);

#[derive(Deserialize)]
struct Role<'a> {
    username: &'a str,
    github_user: &'a str,
    name: &'a str,
    #[serde(borrow, deserialize_with = "object")]
    summary_fields: Summary<'a>,
}

#[derive(Deserialize)]
struct Summary<'a> {
    #[serde(borrow, deserialize_with = "object")]
    namespace: Named<'a>,
    #[serde(borrow)]
    versions: Vec<Version<'a>>,
}

#[derive(Deserialize)]
struct Named<'a> {
    name: &'a str,
}

#[derive(Deserialize)]
struct Version<'a>(#[serde(borrow, deserialize_with = "object")] Named<'a>);

pub(crate) fn role(package: &str, body: &[u8]) -> Result<Vec<String>, String> {
    let (owner, name) = package.split_once('.').ok_or(INVALID)?;
    let page: Page<'_> = from_object(body).map_err(|_| INVALID)?;
    if page.count != page.results.len() {
        return Err(INVALID.into());
    }
    let mut selected = None;
    for Row(row) in page.results {
        // Search can include owners differing only in case. A case
        // variant is never eligible to supply versions for this grant.
        if row.name != name
            || !row.username.eq_ignore_ascii_case(owner)
            || row.github_user != row.username
            || row.summary_fields.namespace.name != row.username
        {
            return Err(INVALID.into());
        }
        if row.username == owner && selected.replace(row.summary_fields.versions).is_some() {
            return Err(INVALID.into());
        }
    }
    let mut names = BTreeSet::new();
    for Version(version) in selected.ok_or(INVALID)? {
        super::validate_name(version.name)?;
        if !names.insert(version.name) {
            return Err(INVALID.into());
        }
    }
    if names.is_empty() {
        return Err(INVALID.into());
    }
    Ok(names.into_iter().map(str::to_owned).collect())
}
