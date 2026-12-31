//! Offline Quay pagination. The trusted caller supplies already-read pages.
//! This does not select an endpoint, authorize a follow-up GET or prove the
//! identity or completeness of a live registry response by itself.
use crate::unique_json::{Unique, from_object, object};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use std::collections::BTreeSet;

const MAX_INPUT: usize = 16 * 1024 * 1024;
const MAX_PAGES: usize = 128;
const PAGE_LIMIT: usize = 100;
const BAD: &str = "invalid Quay page catalog";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    schema: u16,
    package: String,
    pages: Vec<NamedPage>,
}

#[derive(Deserialize)]
#[serde(transparent)]
struct NamedPage(#[serde(deserialize_with = "object")] Page);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    request_page: usize,
    package: String,
    #[serde(deserialize_with = "object")]
    response: Response,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Response {
    #[serde(default, deserialize_with = "present_page")]
    page: Option<usize>,
    has_additional: bool,
    tags: Vec<Unique<true>>,
}

fn present_page<'de, D: Deserializer<'de>>(d: D) -> Result<Option<usize>, D::Error> {
    usize::deserialize(d).map(Some)
}

fn canonical_package(package: &str) -> bool {
    let part = |value: &str| {
        !value.is_empty()
            && !matches!(value, "." | "..")
            && value.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(&byte)
            })
    };
    package.len() <= 512
        && package
            .strip_prefix("quay.io/")
            .and_then(|value| value.split_once('/'))
            .is_some_and(|(namespace, image)| part(namespace) && part(image))
}

/// Assemble an explicitly complete, consecutively numbered offline catalog.
/// The caller remains responsible for authenticating each page against its
/// independently approved request. No registry credential or request URL is
/// accepted here. Keep the final observed position of each exact tag.
pub fn planning_pages(package: &str, input: &[u8]) -> Result<Vec<String>, String> {
    if input.len() > MAX_INPUT || !canonical_package(package) {
        return Err(BAD.into());
    }
    let data: Input = from_object(input).map_err(|_| BAD)?;
    if data.schema != 1 || data.package != package || !(1..=MAX_PAGES).contains(&data.pages.len()) {
        return Err(BAD.into());
    }
    let count = data.pages.len();
    for (index, NamedPage(page)) in data.pages.iter().enumerate() {
        let number = index + 1;
        let additional = number < count;
        let response = &page.response;
        if page.request_page != number
            || page.package != package
            || response.page.is_some_and(|reported| reported != number)
            || response.has_additional != additional
            || response.tags.len() > PAGE_LIMIT
            || (additional && response.tags.is_empty())
        {
            return Err(BAD.into());
        }
    }
    let mut seen = BTreeSet::new();
    let mut ordered = Vec::new();
    for NamedPage(page) in data.pages.iter().rev() {
        for row in page.response.tags.iter().rev() {
            let name = row.0.get("name").and_then(Value::as_str).ok_or(BAD)?;
            super::validate_name(name)?;
            if seen.insert(name) {
                ordered.push(name.to_owned());
            }
        }
    }
    ordered.reverse();
    Ok(ordered)
}
