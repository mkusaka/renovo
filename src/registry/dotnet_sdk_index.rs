//! Offline SDK metadata only. Index URLs identify the *supplied* pages;
//! they never authorize a request, artifact or a new public channel.
use super::{identity, metadata::utc_timestamp};
use crate::planner::numeric_pin;
use crate::unique_json::{Unique, object};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const BASE: &str = "https://dotnetcli.blob.core.windows.net/dotnet/release-metadata";
const INDEX: &str =
    "https://dotnetcli.blob.core.windows.net/dotnet/release-metadata/releases-index.json";

#[derive(Deserialize)]
#[serde(transparent)]
pub struct DotnetSdkIndex(#[serde(deserialize_with = "object")] Observation);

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

fn channel<'a>(entry: &Value, pages: &'a Value) -> Option<&'a Value> {
    let id = entry.get("channel-version")?.as_str()?;
    let (version, 2) = numeric_pin(id)? else {
        return None;
    };
    if version.major == 0 || version.major.max(version.minor) > u64::from(u16::MAX) {
        return None;
    }
    let url = entry.get("releases.json")?.as_str()?;
    if url != format!("{BASE}/{id}/releases.json") {
        return None;
    }
    let page = pages.get(url)?;
    // Reuse the single-channel identity and SemVer checks. Runtime
    // versions are checked for membership but are never candidates.
    identity::dotnet_sdk(id, page).ok()?;
    Some(page)
}

fn release_date(row: &Value, observed_at: u64) -> Option<u64> {
    let day = row.get("release-date")?.as_str()?;
    let _notes = row.get("release-notes")?.as_str()?;
    utc_timestamp(&format!("{day}T00:00:00Z")).filter(|&t| t > 946_684_800 && t <= observed_at)
}

impl DotnetSdkIndex {
    pub(crate) fn catalog(self, now: u64) -> Option<BTreeMap<String, u64>> {
        let Observation {
            observed_at,
            query,
            responses: Unique(pages),
        } = self.0;
        if query.package_name != "dotnet-sdk"
            || query.registry_url != INDEX
            || observed_at > now
            || now > 253_402_300_799
        {
            return None;
        }
        let entries = pages.get(INDEX)?.get("releases-index")?.as_array()?;
        if entries.len() != 4 || pages.as_object()?.len() != entries.len() + 1 {
            return None;
        }
        let mut seen = BTreeSet::new();
        let mut stable = BTreeMap::new();
        for entry in entries {
            let page = channel(entry, &pages)?;
            let rows = page.get("releases")?.as_array()?;
            if rows.is_empty() {
                return None;
            }
            for row in rows {
                let published = release_date(row, observed_at)?;
                let sdks = row.get("sdks")?.as_array()?;
                if sdks.is_empty() {
                    return None;
                }
                // Each release can carry several feature bands with the
                // same UTC day. Never substitute latest-sdk or runtime.
                for sdk in sdks {
                    let label = sdk.get("version")?.as_str()?;
                    if !seen.insert(label) || label.contains('+') {
                        return None;
                    }
                    if let Some((_, kind)) = label.split_once('-') {
                        if kind.starts_with("preview") || kind.starts_with("rc.") {
                            continue;
                        }
                        return None;
                    }
                    let (pin, 3) = numeric_pin(label)? else {
                        return None;
                    };
                    if pin.patch >= 1_u64 << 53 {
                        return None;
                    }
                    stable.insert(label.to_owned(), published);
                }
            }
        }
        Some(stable)
    }
}
