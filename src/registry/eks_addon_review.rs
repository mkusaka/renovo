//! Finite, caller-attested EKS addon response and exact version review.
//! No AWS SDK, credentials, custom source file edits or execution authority.
use crate::unique_json::{Unique, from_object};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

const INVALID: &str = "invalid reviewed EKS addon metadata";
const OPERATION: &str = "DescribeAddonVersions";
const EPOCH: u64 = 946_684_800;
const LAST_NOW: u64 = 253_402_300_799;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    base: String,
    serialized_filter: String,
    current_value: String,
    #[serde(deserialize_with = "crate::unique_json::object")]
    observation: Observation,
    #[serde(deserialize_with = "crate::unique_json::object")]
    trusted: Trusted,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    base: String,
    serialized_filter: String,
    operation: String,
    observed_at: u64,
    body: String,
    sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trusted {
    base: String,
    serialized_filter: String,
    current_value: String,
    observation_sha256: String,
    now: u64,
    max_response_age_seconds: u64,
    minimum_release_age_seconds: u64,
    minimum_release_age_buffer_seconds: u64,
    timestamp_required: bool,
    separate_major_minor: bool,
    separate_minor_patch: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Rank([u64; 4]);

fn invalid<T>() -> Result<T, String> {
    Err(INVALID.into())
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn valid_base(raw: &str) -> bool {
    matches!(raw.len(), 40 | 64)
        && raw
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && raw.bytes().any(|b| b != b'0')
}
fn number(raw: &str) -> Option<u64> {
    if raw.is_empty()
        || raw.len() > 16
        || (raw.len() > 1 && raw.starts_with('0'))
        || !raw.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    raw.parse::<u64>().ok().filter(|n| *n < 1 << 53)
}
fn rank(raw: &str) -> Option<Rank> {
    if raw.len() > 96 || !raw.is_ascii() {
        return None;
    }
    let raw = raw.strip_prefix('v').unwrap_or(raw);
    let (core, build) = raw.split_once("-eksbuild.")?;
    let mut components = core.split('.');
    let result = Rank([
        number(components.next()?)?,
        number(components.next()?)?,
        number(components.next()?)?,
        number(build)?,
    ]);
    components.next().is_none().then_some(result)
}
fn cluster(raw: &str) -> bool {
    raw.split_once('.')
        .is_some_and(|(a, b)| number(a).is_some() && number(b).is_some())
}
fn addon(raw: &str) -> bool {
    (2..=128).contains(&raw.len())
        && raw
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !raw.starts_with('-')
        && !raw.ends_with('-')
}
fn region(raw: &str) -> bool {
    let Some((prefix, suffix)) = raw.rsplit_once('-') else {
        return false;
    };
    let mut parts = prefix.split('-');
    let Some(first) = parts.next() else {
        return false;
    };
    raw.len() <= 64
        && first.len() == 2
        && first.bytes().all(|b| b.is_ascii_lowercase())
        && parts.clone().next().is_some()
        && parts.all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_lowercase()))
        && number(suffix).is_some_and(|n| n > 0)
}
fn object<'a>(
    input: &'a Value,
    required: &[&str],
    optional: &[&str],
) -> Result<&'a Map<String, Value>, String> {
    let obj = input.as_object().ok_or(INVALID)?;
    if !required.iter().all(|k| obj.contains_key(*k))
        || obj
            .keys()
            .any(|k| !required.contains(&k.as_str()) && !optional.contains(&k.as_str()))
    {
        return invalid();
    }
    Ok(obj)
}
fn string<'a>(obj: &'a Map<String, Value>, field: &str) -> Result<&'a str, String> {
    obj.get(field)
        .and_then(Value::as_str)
        .ok_or_else(|| INVALID.into())
}
fn records<'a>(obj: &'a Map<String, Value>, field: &str) -> Result<&'a [Value], String> {
    obj.get(field)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| INVALID.into())
}

struct Filter {
    addon: String,
    cluster: String,
    region: String,
    default_only: bool,
    default_observed: bool,
}
fn filter(input: &str) -> Result<Filter, String> {
    if input.len() > 1024 {
        return invalid();
    }
    let value: Unique<false> = from_object(input.as_bytes()).map_err(|_| INVALID)?;
    let obj = object(
        &value.0,
        &["addonName", "kubernetesVersion", "region"],
        &["default"],
    )?;
    let name = string(obj, "addonName")?;
    let version = string(obj, "kubernetesVersion")?;
    let locality = string(obj, "region")?;
    if !addon(name) || !cluster(version) || !region(locality) {
        return invalid();
    }
    let default_only = match obj.get("default") {
        None => false,
        Some(v) => v.as_bool().ok_or(INVALID)?,
    };
    Ok(Filter {
        addon: name.into(),
        cluster: version.into(),
        region: locality.into(),
        default_only,
        default_observed: obj.contains_key("default"),
    })
}
struct Release {
    label: String,
    rank: Rank,
    default: bool,
    compatible_with: Option<Vec<String>>,
    requested_cluster_default: Option<bool>,
}
fn decode(input: &str, f: &Filter) -> Result<Vec<Release>, String> {
    let value: Unique<false> = from_object(input.as_bytes()).map_err(|_| INVALID)?;
    // Only the explicitly complete bounded record. A pagination token (even
    // if the source ignores it), multiple addons or unknown fields are held.
    let obj = object(&value.0, &["addons"], &[])?;
    let [entry] = records(obj, "addons")? else {
        return invalid();
    };
    let obj = object(entry, &["addonName", "addonVersions"], &[])?;
    if string(obj, "addonName")? != f.addon {
        return invalid();
    }
    let rows = records(obj, "addonVersions")?;
    if rows.is_empty() || rows.len() > 4096 {
        return invalid();
    }
    let mut seen = BTreeSet::new();
    let mut releases = Vec::with_capacity(rows.len());
    for item in rows {
        let row = object(item, &["addonVersion"], &["compatibilities"])?;
        let label = string(row, "addonVersion")?;
        let r = rank(label).ok_or(INVALID)?;
        if !seen.insert(r) {
            return invalid();
        }
        let mut default = false;
        let mut requested_cluster_default = None;
        let compatible_with = if row.contains_key("compatibilities") {
            let entries = records(row, "compatibilities")?;
            if entries.len() > 64 {
                return invalid();
            }
            let mut versions = Vec::with_capacity(entries.len());
            let mut seen_clusters = BTreeSet::new();
            for item in entries {
                let c = object(item, &["clusterVersion", "defaultVersion"], &[])?;
                let v = string(c, "clusterVersion")?;
                let flag = c
                    .get("defaultVersion")
                    .and_then(Value::as_bool)
                    .ok_or(INVALID)?;
                if !cluster(v) || !seen_clusters.insert(v) {
                    return invalid();
                }
                default |= flag;
                if v == f.cluster {
                    requested_cluster_default = Some(flag);
                }
                versions.push(v.to_owned());
            }
            Some(versions)
        } else {
            None
        };
        releases.push(Release {
            label: label.into(),
            rank: r,
            default,
            compatible_with,
            requested_cluster_default,
        });
    }
    Ok(releases)
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    SourceDefaultFiltered,
    StaleObservation,
    ClusterUnverified,
    DefaultScopeMismatch,
    ScopeHeld,
    NotUpgrade,
    MajorIncrementLimit,
    MissingTimestamp,
    Eligible,
}
#[derive(Serialize)]
struct Row {
    version: String,
    source_default: bool,
    compatible_with: Option<Vec<String>>,
    requested_cluster_default: Option<bool>,
    source_admitted: bool,
    status: Status,
}
#[derive(Serialize)]
struct Candidate {
    selected_version: String,
    new_value: String,
    update_type: &'static str,
}
#[derive(Serialize)]
pub struct Report {
    schema: u8,
    base: String,
    addon_name: String,
    kubernetes_version: String,
    region: String,
    default_observed: bool,
    default_only: bool,
    serialized_filter_sha256: String,
    source_cache_key: String,
    observation_sha256: String,
    response_sha256: String,
    operation: &'static str,
    max_results: u8,
    current_value: String,
    lookup_current: String,
    literal_release_present: bool,
    lookup_release_present: bool,
    response_fresh: bool,
    cluster_scope_consistent: bool,
    default_scope_consistent: bool,
    effective_minimum_release_age_seconds: u64,
    release_timestamp_observed: bool,
    projection_complete: bool,
    full_config_supported: bool,
    manifest_verified: bool,
    actual_cluster_verified: bool,
    artifact_complete: bool,
    executable: bool,
    rows: Vec<Row>,
    candidates: Vec<Candidate>,
}
fn change_type(current: Rank, next: Rank) -> &'static str {
    if current.0[0] != next.0[0] {
        "major"
    } else if current.0[1] != next.0[1] {
        "minor"
    } else {
        "patch"
    }
}
fn bucket(current: Rank, next: Rank, t: &Trusted) -> usize {
    if !t.separate_major_minor {
        0
    } else if current.0[0] != next.0[0] {
        2
    } else if t.separate_minor_patch && current.0[1] != next.0[1] {
        1
    } else {
        0
    }
}
fn literal(current: &str, lookup: &str, next: &str) -> String {
    if lookup.strip_prefix('v') == Some(current) {
        next.strip_prefix('v').unwrap_or(next).to_owned()
    } else {
        next.to_owned()
    }
}
pub fn inspect(request: Request) -> Result<Report, String> {
    let Request {
        schema,
        base,
        serialized_filter,
        current_value,
        observation: o,
        trusted: t,
    } = request;
    if schema != 1
        || !valid_base(&base)
        || t.base != base
        || o.base != base
        || t.serialized_filter != serialized_filter
        || o.serialized_filter != serialized_filter
        || t.current_value != current_value
        || o.operation != OPERATION
        || !(EPOCH..=LAST_NOW).contains(&t.now)
        || o.observed_at < EPOCH
        || o.observed_at > t.now
        || o.body.len() > 2 * 1024 * 1024
        || digest(o.body.as_bytes()) != o.sha256
    {
        return invalid();
    }
    let expected = digest(
        &serde_json::to_vec(&(
            &o.base,
            &o.serialized_filter,
            &o.operation,
            o.observed_at,
            &o.sha256,
        ))
        .map_err(|_| INVALID)?,
    );
    if expected != t.observation_sha256 {
        return invalid();
    }
    let f = filter(&serialized_filter)?;
    let current_rank = rank(&current_value).ok_or(INVALID)?;
    let releases = decode(&o.body, &f)?;
    let admitted = |r: &Release| !f.default_only || r.default;
    let literal_present = releases
        .iter()
        .any(|r| admitted(r) && r.label == current_value);
    let lookup = releases
        .iter()
        .find(|r| admitted(r) && r.rank == current_rank);
    let lookup_current = lookup.map_or(current_value.as_str(), |r| r.label.as_str());
    let fresh = t.now - o.observed_at <= t.max_response_age_seconds;
    let cluster_ok = releases
        .iter()
        .all(|r| r.requested_cluster_default.is_some());
    let default_ok = !f.default_only
        || releases
            .iter()
            .all(|r| r.requested_cluster_default == Some(r.default));
    let effective = if t.minimum_release_age_seconds == 0 {
        0
    } else {
        t.minimum_release_age_seconds
            .checked_add(t.minimum_release_age_buffer_seconds)
            .ok_or(INVALID)?
    };
    let age_ok = effective == 0 && !t.timestamp_required;
    let complete = fresh && cluster_ok && default_ok && age_ok && releases.iter().any(admitted);
    let mut winners = [None::<&Release>; 3];
    let mut rows = Vec::with_capacity(releases.len());
    for r in &releases {
        let source_admitted = admitted(r);
        let status = if !source_admitted {
            Status::SourceDefaultFiltered
        } else if !fresh {
            Status::StaleObservation
        } else if r.requested_cluster_default.is_none() {
            Status::ClusterUnverified
        } else if f.default_only && r.requested_cluster_default != Some(r.default) {
            Status::DefaultScopeMismatch
        } else if !cluster_ok || !default_ok {
            Status::ScopeHeld
        } else if r.rank <= current_rank {
            Status::NotUpgrade
        } else if r.rank.0[0].saturating_sub(current_rank.0[0]) > 500 {
            Status::MajorIncrementLimit
        } else if !age_ok {
            Status::MissingTimestamp
        } else {
            Status::Eligible
        };
        if status == Status::Eligible {
            let slot = &mut winners[bucket(current_rank, r.rank, &t)];
            if slot.is_none_or(|prev| prev.rank < r.rank) {
                *slot = Some(r);
            }
        }
        rows.push(Row {
            version: r.label.clone(),
            source_default: r.default,
            compatible_with: r.compatible_with.clone(),
            requested_cluster_default: r.requested_cluster_default,
            source_admitted,
            status,
        });
    }
    let candidates = if complete {
        winners
            .into_iter()
            .flatten()
            .map(|r| Candidate {
                selected_version: r.label.clone(),
                new_value: literal(&current_value, lookup_current, &r.label),
                update_type: change_type(current_rank, r.rank),
            })
            .collect()
    } else {
        Vec::new()
    };
    Ok(Report {
        schema: 1,
        base,
        addon_name: f.addon,
        kubernetes_version: f.cluster,
        region: f.region,
        default_observed: f.default_observed,
        default_only: f.default_only,
        serialized_filter_sha256: digest(serialized_filter.as_bytes()),
        source_cache_key: format!("getReleases:{serialized_filter}"),
        observation_sha256: expected,
        response_sha256: o.sha256,
        operation: OPERATION,
        max_results: 1,
        current_value: current_value.clone(),
        lookup_current: lookup_current.to_owned(),
        literal_release_present: literal_present,
        lookup_release_present: lookup.is_some(),
        response_fresh: fresh,
        cluster_scope_consistent: cluster_ok,
        default_scope_consistent: default_ok,
        effective_minimum_release_age_seconds: effective,
        release_timestamp_observed: false,
        projection_complete: complete,
        full_config_supported: false,
        manifest_verified: false,
        actual_cluster_verified: false,
        artifact_complete: false,
        executable: false,
        rows,
        candidates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn build_numeric_prefix_and_precision() {
        let old = rank("v1.2.3-eksbuild.1").unwrap();
        let new = rank("1.2.3-eksbuild.10").unwrap();
        assert!(old < new);
        assert_eq!(change_type(old, new), "patch");
        assert_eq!(rank("1.2.3-eksbuild.1"), Some(old));
        assert_eq!(
            literal(
                "1.2.3-eksbuild.1",
                "v1.2.3-eksbuild.1",
                "v1.2.3-eksbuild.10"
            ),
            "1.2.3-eksbuild.10"
        );
        assert_eq!(
            literal("1.2.3-eksbuild.1", "1.2.3-eksbuild.1", "v1.2.3-eksbuild.10"),
            "v1.2.3-eksbuild.10"
        );
        for invalid in [
            "v01.2.3-eksbuild.1",
            "v1.2.3-eksbuild.01",
            "v1.2.3-eksbuild.9007199254740992",
            ">=v1.2.3-eksbuild.1",
            "v1.2.3-eksbuild.1 ",
            "v1.2.3-eksbuild.1-alpha",
            "v1.2.3.4-eksbuild.1",
        ] {
            assert!(rank(invalid).is_none(), "{invalid}");
        }
    }
}
