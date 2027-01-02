//! An offline NuGet V3 observation: a service index, one inline
//! registration page, and its latest stable NuSpec. No URL is fetched.
use super::metadata::{fractional_utc_ceiling, utc_timestamp};
use crate::planner::numeric_pin;
use crate::unique_json::{Unique, object};
use roxmltree::Document;
use semver::Version;
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const INDEX: &str = "https://api.nuget.org/v3/index.json";
const REG: &str = "https://api.nuget.org/v3/registration5-gz-semver2/";
const FLAT: &str = "https://api.nuget.org/v3-flatcontainer/";

#[derive(Deserialize)]
#[serde(transparent)]
pub struct NugetV3Registration(#[serde(deserialize_with = "object")] Observation);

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

fn service(index: &Value, kind: &str, url: &str) -> Option<()> {
    let mut matches = index
        .get("resources")?
        .as_array()?
        .iter()
        .filter(|v| v["@type"] == kind);
    (matches.next()?.get("@id")? == url && matches.next().is_none()).then_some(())
}

fn nuspec(xml: &str, name: &str, label: &str) -> Option<()> {
    let doc = Document::parse(xml).ok()?;
    let root = doc.root_element();
    let mut matches = root
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "metadata");
    let metadata = matches.next()?;
    if root.tag_name().name() != "package" || matches.next().is_some() {
        return None;
    }
    for (key, expected) in [("id", name), ("version", label)] {
        let mut rows = metadata
            .children()
            .filter(|n| n.is_element() && n.tag_name().name() == key);
        if rows.next()?.text()? != expected || rows.next().is_some() {
            return None;
        }
    }
    Some(())
}

fn published(raw: &str) -> Option<u64> {
    let utc = raw.strip_suffix("+00:00")?;
    if let Some((s, fraction)) = utc.split_once('.') {
        if !(1..=3).contains(&fraction.len()) {
            return None;
        }
        fractional_utc_ceiling(&format!("{s}.{fraction:0<3}Z"))
    } else {
        utc_timestamp(&format!("{utc}Z"))
    }
}

// Only three-part stable versions can be planned. The tool manager
// rejects all four-part labels; for XML prove that any such listed
// label is strictly older, rather than ignoring a possible update.
fn classify(label: &str, current: &Version, tool: bool) -> Option<bool> {
    if let Ok(version) = Version::parse(label) {
        if version.major.max(version.minor).max(version.patch) > i32::MAX as u64 {
            return None;
        }
        return Some(version.pre.is_empty());
    }
    let (first, revision) = label.rsplit_once('.')?;
    let (base, 3) = numeric_pin(first)? else {
        return None;
    };
    let (_, 1) = numeric_pin(revision)? else {
        return None;
    };
    (tool || base < *current).then_some(false)
}

fn inline_page<'a>(data: &'a Value, url: &str) -> Option<&'a Value> {
    let [page] = data.get("items")?.as_array()?.as_slice() else {
        return None;
    };
    if data.get("@id")? != url || data.get("count")? != 1 || page.get("parent")? != url {
        return None;
    }
    Some(page)
}

impl NugetV3Registration {
    pub(crate) fn catalog(
        self,
        name: &str,
        pin: &str,
        tool: bool,
        now: u64,
    ) -> Option<BTreeMap<String, u64>> {
        let Observation {
            observed_at,
            query,
            responses: Unique(pages),
        } = self.0;
        let (current, 3) = numeric_pin(pin)? else {
            return None;
        };
        if query.package_name != name
            || query.registry_url != INDEX
            || observed_at > now
            || now > 253_402_300_799
            || pages.as_object()?.len() != 3
        {
            return None;
        }
        let index = pages.get(INDEX)?;
        if index.get("version")? != "3.0.0" {
            return None;
        }
        service(index, "RegistrationsBaseUrl/3.6.0", REG)?;
        service(index, "PackageBaseAddress/3.0.0", FLAT)?;
        let id = name.to_ascii_lowercase();
        let url = format!("{REG}{id}/index.json");
        let page = inline_page(pages.get(&url)?, &url)?;
        let rows = page.get("items")?.as_array()?;
        if page.get("count")?.as_u64()? != rows.len() as u64 {
            return None;
        }
        let mut seen = BTreeSet::new();
        let mut stable = BTreeMap::new();
        let mut latest = None;
        for (i, row) in rows.iter().enumerate() {
            let entry = row.get("catalogEntry")?;
            let raw = entry.get("version")?.as_str()?;
            let label = if let Some((base, _)) = raw.split_once('+') {
                let _version = Version::parse(raw).ok()?;
                base
            } else {
                raw
            };
            if entry.get("id")? != name
                || row.get("registration")?.as_str()? != url
                || row.get("@id")?.as_str()? != format!("{REG}{id}/{label}.json")
                || (i == 0 && page.get("lower")? != label)
                || (i + 1 == rows.len() && page.get("upper")? != label)
                || !seen.insert(label)
            {
                return None;
            }
            let date = entry.get("published")?.as_str()?;
            if !entry.get("listed")?.as_bool()? {
                if date != "1900-01-01T00:00:00+00:00"
                    || entry.pointer("/deprecation/reasons/0")? != "Legacy"
                {
                    return None;
                }
                continue;
            }
            let stamp = published(date)?;
            if stamp <= 946_684_800 || stamp > observed_at || entry.get("deprecation").is_some() {
                return None;
            }
            if classify(label, &current, tool)? {
                let v = Version::parse(label).ok()?;
                if latest.as_ref().is_none_or(|last| &v > last) {
                    latest = Some(v);
                }
                stable.insert(label.to_owned(), stamp);
            }
        }
        let label = latest?.to_string();
        let xml = pages
            .get(format!("{FLAT}{id}/{label}/{id}.nuspec"))?
            .as_str()?;
        nuspec(xml, name, &label)?;
        stable.contains_key(pin).then_some(stable)
    }
}
