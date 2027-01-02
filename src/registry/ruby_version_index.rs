//! One offline Ruby day table, not a list of Git tags. Date-only
//! values use the pinned reader's UTC midnight convention.
use super::metadata::utc_timestamp;
use crate::planner::numeric_pin;
use crate::unique_json::{Unique, object};
use roxmltree::{Document, Node};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

const REGISTRY: &str = "https://www.ruby-lang.org/";
const INDEX: &str = "https://www.ruby-lang.org/en/downloads/releases/";
const OPEN: &str = r#"<table class="release-list">"#;

#[derive(Deserialize)]
#[serde(transparent)]
pub struct RubyVersionIndex(#[serde(deserialize_with = "object")] Observation);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    observed_at: u64,
    #[serde(deserialize_with = "object")]
    query: Query,
    responses: Unique<true>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Query {
    package_name: String,
    registry_url: String,
}

// Only these three numbered suffixes were observed as unstable by
// both comparators. An unknown suffix is not evidence of instability.
fn stable(label: &str) -> Option<bool> {
    let (core, suffix) = match label.split_once('-') {
        None => (label, None),
        Some((core, tail)) => (core, Some(tail)),
    };
    let (version, 3) = numeric_pin(core)? else {
        return None;
    };
    if version.major.max(version.minor).max(version.patch) >= 1_u64 << 53 {
        return None;
    }
    if let Some(suffix) = suffix {
        let number = ["preview", "rc", "p"]
            .into_iter()
            .find_map(|prefix| suffix.strip_prefix(prefix))?;
        if number.is_empty()
            || number.starts_with('0')
            || !number.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
    }
    Some(suffix.is_none())
}

fn cell<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    let child = node.first_child()?;
    if !node.has_tag_name("td") || !child.is_text() || child.next_sibling().is_some() {
        return None;
    }
    child.text()
}

fn dates(page: &str, observed_at: u64) -> Option<BTreeMap<String, u64>> {
    // Only this XML-compatible fragment is parsed. The rest of the
    // archived page, including all external links, stays inert.
    if page.matches("release-list").count() != 1 {
        return None;
    }
    let start = page.find(OPEN)?;
    let table = &page[start..];
    let end = table.find("</table>")? + "</table>".len();
    let doc = Document::parse(&table[..end]).ok()?;
    let mut rows = doc.root_element().children().filter(Node::is_element);
    let header = rows.next()?;
    if !header.has_tag_name("tr")
        || !header
            .children()
            .filter(Node::is_element)
            .map(|node| {
                if node.has_tag_name("th") {
                    node.text()
                } else {
                    None
                }
            })
            .eq([
                Some("Release Version"),
                Some("Release Date"),
                Some("Release Notes"),
            ])
    {
        return None;
    }
    let mut seen = BTreeSet::new();
    let mut published = BTreeMap::new();
    for row in rows {
        let mut cells = row.children().filter(Node::is_element);
        let label = cell(cells.next()?)?.strip_prefix("Ruby ")?;
        let day = cell(cells.next()?)?;
        let notes = cells.next()?;
        if !row.has_tag_name("tr")
            || !notes.has_tag_name("td")
            || cells.next().is_some()
            || !seen.insert(label)
        {
            return None;
        }
        let timestamp = utc_timestamp(&format!("{day}T00:00:00Z"))?;
        if timestamp <= 946_684_800 || timestamp > observed_at {
            return None;
        }
        if stable(label)? {
            published.insert(label.to_owned(), timestamp);
        }
    }
    (!published.is_empty()).then_some(published)
}

impl RubyVersionIndex {
    pub(crate) fn catalog(self, package: &str, now: u64) -> Option<BTreeMap<String, u64>> {
        let Observation {
            observed_at,
            query,
            responses: Unique(pages),
        } = self.0;
        if query.package_name != package
            || query.registry_url != REGISTRY
            || observed_at > now
            || now > 253_402_300_799
            || pages.as_object()?.len() != 1
        {
            return None;
        }
        dates(pages.get(INDEX)?.as_str()?, observed_at)
    }
}
