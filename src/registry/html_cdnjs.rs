//! A cdnjs library catalog is not evidence that any one asset exists.
//! Bind the actual library and package key before using the label inventory.
use crate::unique_json::{Unique, object};
use semver::Version;
use serde::Deserialize;

const REGISTRY: &str = "https://api.cdnjs.com/";

#[derive(Deserialize)]
#[serde(transparent)]
pub struct HtmlCdnjs(#[serde(deserialize_with = "object")] Observation);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    observed_at: u64,
    #[serde(deserialize_with = "object")]
    query: Query,
    #[serde(deserialize_with = "object")]
    body: Unique<true>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Query {
    package_name: String,
    registry_url: String,
    url: String,
}

impl HtmlCdnjs {
    pub(crate) fn catalog(self, name: &str, now: u64) -> Option<Vec<String>> {
        let Observation {
            observed_at,
            query,
            body: Unique(raw),
        } = self.0;
        let (library, _) = name.split_once('/')?;
        if query.package_name != name
            || query.registry_url != REGISTRY
            || query.url
                != format!("{REGISTRY}libraries/{library}?fields=homepage,repository,versions")
            || observed_at > now
            || now > 253_402_300_799
        {
            return None;
        }
        // This ordinary observation has no per-file integrity or release
        // time data. Do not use a different response as the same evidence.
        let repository = raw.get("repository")?.as_object()?;
        if raw.as_object()?.len() != 3
            || !raw.get("homepage")?.is_string()
            || repository.len() != 2
            || repository.get("type")?.as_str()? != "git"
            || !repository.get("url")?.is_string()
        {
            return None;
        }
        let body = serde_json::to_vec(&raw).ok()?;
        let labels = super::planning_releases_for("cdnjs", name, &body).ok()?;
        if labels.len() != raw.get("versions")?.as_array()?.len() {
            return None;
        }
        for label in &labels {
            if !Version::parse(label).ok()?.build.is_empty() {
                return None;
            }
        }
        Some(labels)
    }
}
