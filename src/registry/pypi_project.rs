//! Project JSON used by the pinned PyPI lookup. This is deliberately
//! separate from the inventory API: an installable version can have a
//! yanked file and therefore be deprecated for upgrades.
use crate::unique_json::{Unique, object};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

const INVALID: &str = "unsupported PyPI project snapshot";

#[derive(Deserialize)]
#[serde(transparent)]
pub struct PypiProject(#[serde(deserialize_with = "object")] Observation);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    observed_at: u64,
    #[serde(deserialize_with = "object")]
    query: Query,
    // The complete response includes unrelated project and file metadata.
    // Decode unique keys before reading just the fields used by selection.
    body: Unique<true>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Query {
    package_name: String,
    url: String,
}

pub(crate) struct Release {
    pub(crate) published: u64,
    pub(crate) deprecated: bool,
}

fn release(files: &Value, observed_at: u64) -> Result<Release, &'static str> {
    let files = files.as_array().filter(|f| !f.is_empty()).ok_or(INVALID)?;
    let mut earliest = u64::MAX;
    let mut deprecated = false;
    for file in files {
        if file.get("requires_python").is_some_and(|v| !v.is_null()) {
            return Err(INVALID);
        }
        if let Some(yanked) = file.get("yanked") {
            deprecated |= yanked.as_bool().ok_or(INVALID)?;
        }
        // The project fixtures use timezone-less UTC seconds, not the
        // fractional upload_time_iso_8601 field. File order isn't temporal.
        let raw = file
            .get("upload_time")
            .and_then(Value::as_str)
            .ok_or(INVALID)?;
        if raw.len() != 19 {
            return Err(INVALID);
        }
        let date = super::metadata::utc_timestamp(&format!("{raw}Z")).ok_or(INVALID)?;
        if date <= 946_684_800 || date > observed_at {
            return Err(INVALID);
        }
        earliest = earliest.min(date);
    }
    Ok(Release {
        published: earliest,
        deprecated,
    })
}

impl PypiProject {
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
        let project = data
            .get("info")
            .and_then(|v| v.get("name"))
            .and_then(Value::as_str)
            .ok_or(INVALID)?;
        if name.len() > 512
            || !name.split('-').all(|part| {
                !part.is_empty()
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            })
            || !super::matches_python_project(name, project)
            || query.package_name != name
            || query.url != format!("https://pypi.org/pypi/{name}/json")
            || observed_at > now
            || now > 253_402_300_799
        {
            return Err(INVALID);
        }
        data.get("releases")
            .and_then(Value::as_object)
            .ok_or(INVALID)?
            .iter()
            .map(|(version, files)| Ok((version.clone(), release(files, observed_at)?)))
            .collect()
    }
}
