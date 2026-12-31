//! Caller-attested, finite Conan recipe identity and release inventory review.
//! No transport, cache persistence, digest edit, solver or publication authority.
use crate::planner::numeric_pin;
use crate::unique_json::{Unique, unique_map};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

const INVALID: &str = "invalid reviewed Conan registry metadata";
const DEFAULT: &str = "https://center2.conan.io/";
const EPOCH: u64 = 946_684_800;
const LAST_NOW: u64 = 253_402_300_799;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    base: String,
    file: String,
    #[serde(deserialize_with = "unique_map")]
    files: BTreeMap<String, String>,
    #[serde(deserialize_with = "crate::unique_json::object")]
    observation: Observation,
    #[serde(deserialize_with = "crate::unique_json::object")]
    trusted: Trusted,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Observation {
    base: String,
    package_name: String,
    registry: String,
    endpoint: String,
    accept: Option<String>,
    status: u16,
    observed_at: u64,
    body: String,
    sha256: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trusted {
    base: String,
    file: String,
    package_name: String,
    registry: String,
    files_sha256: String,
    observation_sha256: String,
    now: u64,
    max_response_age_seconds: u64,
    minimum_release_age_seconds: u64,
    minimum_release_age_buffer_seconds: u64,
    timestamp_required: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    NotUpgrade,
    StaleObservation,
    MissingCurrentRelease,
    MajorIncrementLimit,
    MissingTimestamp,
    Eligible,
}
#[derive(Serialize)]
struct Row {
    version: String,
    status: Status,
}
#[derive(Serialize)]
struct Candidate {
    version: String,
    update_type: &'static str,
    manifest: String,
    manifest_sha256: String,
    replacement: String,
}
#[derive(Serialize)]
pub struct Report {
    schema: u8,
    base: String,
    file: String,
    dep_name: String,
    package_name: String,
    current_value: String,
    replace_string: String,
    user_channel: String,
    registry: String,
    endpoint: String,
    accept: Option<String>,
    cache_key: String,
    response_format: &'static str,
    files_sha256: String,
    observation_sha256: String,
    response_sha256: String,
    current_release_present: bool,
    response_fresh: bool,
    effective_minimum_release_age_seconds: u64,
    ignored_other_channels: usize,
    projection_complete: bool,
    full_config_supported: bool,
    artifact_complete: bool,
    executable: bool,
    rows: Vec<Row>,
    candidates: Vec<Candidate>,
}
fn invalid<T>() -> Result<T, String> {
    Err(INVALID.into())
}
fn digest(raw: &[u8]) -> String {
    format!("{:x}", Sha256::digest(raw))
}
fn valid_base(raw: &str) -> bool {
    matches!(raw.len(), 40 | 64)
        && raw
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && raw.bytes().any(|b| b != b'0')
}
fn component(raw: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= 128
        && raw
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
}
fn pin(raw: &str) -> Option<Version> {
    let (v, width) = numeric_pin(raw)?;
    (width == 3
        && v.to_string() == raw
        && [v.major, v.minor, v.patch].into_iter().all(|n| n < 1 << 53))
    .then_some(v)
}
struct Recipe<'a> {
    name: &'a str,
    label: &'a str,
    version: Version,
    user: &'a str,
    channel: &'a str,
    value_suffix: &'a str,
}
impl Recipe<'_> {
    fn identity(&self) -> String {
        format!(
            "{}/{}@{}/{}",
            self.name, self.label, self.user, self.channel
        )
    }
    fn channel(&self) -> String {
        format!("{}/{}", self.user, self.channel)
    }
}
fn recipe(raw: &str, explicit_channel: bool) -> Option<Recipe<'_>> {
    let (name, rest) = raw.split_once('/')?;
    if !component(name) {
        return None;
    }
    let (label, user, channel, value_suffix) = match rest.split_once('@') {
        None if !explicit_channel => (rest, "_", "_", ""),
        Some((version, identity)) => {
            let (u, c) = match identity.split_once('/') {
                Some((u, c)) => (u, c),
                None if !explicit_channel => (identity, "_"),
                None => return None,
            };
            if !component(u) || !component(c) {
                return None;
            }
            (version, u, c, &rest[version.len()..])
        }
        None => return None,
    };
    Some(Recipe {
        name,
        label,
        version: pin(label)?,
        user,
        channel,
        value_suffix,
    })
}
struct Decl<'a> {
    recipe: Recipe<'a>,
    raw: &'a str,
    span: Range<usize>,
}
fn declaration(body: &str) -> Result<Decl<'_>, String> {
    if ["def ", "python_requires", "build_require"]
        .into_iter()
        .any(|marker| body.contains(marker))
    {
        return invalid();
    }
    let mut section = false;
    let mut found = None;
    let mut offset = 0usize;
    for line in body.split_inclusive('\n') {
        let raw = line.trim();
        let start = offset + line.len() - line.trim_start().len();
        offset += line.len();
        if raw.is_empty() || raw.starts_with('#') {
            continue;
        }
        if raw == "[requires]" && !section {
            section = true;
            continue;
        }
        if !section || found.is_some() {
            return invalid();
        }
        let r = recipe(raw, false).ok_or(INVALID)?;
        let lo = start + r.name.len() + 1;
        let hi = lo + r.label.len();
        found = Some(Decl {
            recipe: r,
            raw,
            span: lo..hi,
        });
    }
    found.ok_or_else(|| INVALID.into())
}
fn portable_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && path.split('/').all(|p| {
            !p.is_empty()
                && !matches!(p, "." | "..")
                && !p.eq_ignore_ascii_case(".git")
                && !p.ends_with(['.', ' '])
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}
fn scope(files: &BTreeMap<String, String>, file: &str) -> Result<(), String> {
    let mut folded = BTreeMap::new();
    let mut total = 0usize;
    if files.is_empty() || files.len() > 512 || file != "conanfile.txt" {
        return invalid();
    }
    for (path, body) in files {
        total = total.checked_add(body.len()).ok_or(INVALID)?;
        let basename = path.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
        let reserved = basename.starts_with("conan")
            || basename == "remotes.json"
            || basename == "global.conf"
            || basename == "settings.yml"
            || path.split('/').any(|p| p.eq_ignore_ascii_case(".conan2"));
        if total > 4 * 1024 * 1024
            || body.len() > 1024 * 1024
            || !portable_path(path)
            || (reserved && path != file)
        {
            return invalid();
        }
        for (prefix, is_file) in path
            .match_indices('/')
            .map(|(i, _)| (&path[..i], false))
            .chain(std::iter::once((path.as_str(), true)))
        {
            if let Some(last) = folded.insert(prefix.to_ascii_lowercase(), (prefix, is_file))
                && (last != (prefix, false) || is_file)
            {
                return invalid();
            }
        }
    }
    Ok(())
}
fn private_registry(raw: &str) -> bool {
    let candidate = if raw.ends_with('/') {
        raw.to_owned()
    } else {
        format!("{raw}/")
    };
    let Ok(u) = url::Url::parse(&candidate) else {
        return false;
    };
    u.as_str() == candidate
        && u.scheme() == "https"
        && u.host_str().is_some()
        && u.username().is_empty()
        && u.password().is_none()
        && u.query().is_none()
        && u.fragment().is_none()
        && u.path()
            .trim_matches('/')
            .split('/')
            .all(|s| s.is_empty() || component(s))
        && !u.path().contains("//")
        && !u
            .path()
            .split('/')
            .any(|p| p.eq_ignore_ascii_case("artifactory"))
}
fn endpoint(
    registry: &str,
    r: &Recipe<'_>,
) -> Option<(String, Option<&'static str>, &'static str)> {
    if registry == DEFAULT || registry == DEFAULT.trim_end_matches('/') {
        if r.user != "_" || r.channel != "_" {
            return None;
        }
        Some((
            format!(
                "https://api.github.com/repos/conan-io/conan-center-index/contents/recipes/{}/config.yml",
                r.name
            ),
            Some("application/vnd.github.v3.raw"),
            "center_yaml",
        ))
    } else if private_registry(registry) {
        Some((
            format!(
                "{}/v2/conans/search?q={}",
                registry.trim_end_matches('/'),
                r.name
            ),
            None,
            "private_search_json",
        ))
    } else {
        None
    }
}
// Deliberately closed YAML subset: one literal versions mapping and one folder
// scalar per entry. Anchors, aliases, duplicate/unknown fields and arbitrary
// YAML types are held rather than accepted with a lossy parser.
fn center_yaml(raw: &str) -> Result<BTreeSet<String>, String> {
    let mut seen_root = false;
    let mut pending = None;
    let mut versions = BTreeSet::new();
    for line in raw.lines() {
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        if !seen_root && line == "versions:" {
            seen_root = true;
            continue;
        }
        if !seen_root {
            return invalid();
        }
        if let Some(folder) = line.strip_prefix("    folder: ") {
            let label = pending.take().ok_or(INVALID)?;
            if !component(folder) || !versions.insert(label) || versions.len() > 512 {
                return invalid();
            }
            continue;
        }
        if pending.is_some() {
            return invalid();
        }
        let key = line
            .strip_prefix("  ")
            .and_then(|v| v.strip_suffix(':'))
            .ok_or(INVALID)?;
        let key = if key.starts_with('"') {
            key.strip_prefix('"')
                .and_then(|v| v.strip_suffix('"'))
                .ok_or(INVALID)?
        } else if key.starts_with('\'') {
            key.strip_prefix('\'')
                .and_then(|v| v.strip_suffix('\''))
                .ok_or(INVALID)?
        } else {
            key
        };
        pin(key).ok_or(INVALID)?;
        pending = Some(key.to_owned());
    }
    if !seen_root || pending.is_some() || versions.is_empty() {
        return invalid();
    }
    Ok(versions)
}
fn private_search(raw: &str, target: &Recipe<'_>) -> Result<(BTreeSet<String>, usize), String> {
    let Unique(value) = serde_json::from_str::<Unique<true>>(raw).map_err(|_| INVALID)?;
    let object = value.as_object().filter(|o| o.len() == 1).ok_or(INVALID)?;
    let rows = object
        .get("results")
        .and_then(Value::as_array)
        .filter(|a| !a.is_empty() && a.len() <= 1024)
        .ok_or(INVALID)?;
    let mut seen = BTreeSet::new();
    let mut versions = BTreeSet::new();
    let mut ignored = 0;
    for row in rows {
        let raw = row.as_str().ok_or(INVALID)?;
        let r = recipe(raw, true).ok_or(INVALID)?;
        if r.name != target.name || !seen.insert(raw) {
            return invalid();
        }
        if r.user == target.user && r.channel == target.channel {
            versions.insert(r.label.to_owned());
        } else {
            ignored += 1;
        }
    }
    if versions.is_empty() || versions.len() > 512 {
        return invalid();
    }
    Ok((versions, ignored))
}
fn candidate(body: &str, d: &Decl<'_>, version: &Version) -> Candidate {
    let new = version.to_string();
    let mut manifest = body.to_owned();
    manifest.replace_range(d.span.clone(), &new);
    Candidate {
        version: new.clone(),
        update_type: if version.major != d.recipe.version.major {
            "major"
        } else if version.minor != d.recipe.version.minor {
            "minor"
        } else {
            "patch"
        },
        manifest_sha256: digest(manifest.as_bytes()),
        manifest,
        replacement: format!("{}/{}{}", d.recipe.name, new, d.recipe.value_suffix),
    }
}
pub fn inspect(request: Request) -> Result<Report, String> {
    let Request {
        schema,
        base,
        file,
        files,
        observation: o,
        trusted: t,
    } = request;
    if schema != 1
        || !valid_base(&base)
        || t.base != base
        || t.file != file
        || !(EPOCH..=LAST_NOW).contains(&t.now)
    {
        return invalid();
    }
    scope(&files, &file)?;
    let files_hash = digest(&serde_json::to_vec(&files).map_err(|_| INVALID)?);
    if files_hash != t.files_sha256 {
        return invalid();
    }
    let body = files.get(&file).ok_or(INVALID)?;
    let d = declaration(body)?;
    let identity = d.recipe.identity();
    let (endpoint, accept, format) = endpoint(&t.registry, &d.recipe).ok_or(INVALID)?;
    if o.base != base
        || t.package_name != identity
        || o.package_name != identity
        || o.registry != t.registry
        || o.endpoint != endpoint
        || o.accept.as_deref() != accept
        || o.status != 200
        || o.observed_at < EPOCH
        || o.observed_at > t.now
        || o.body.len() > 1024 * 1024
        || digest(o.body.as_bytes()) != o.sha256
    {
        return invalid();
    }
    let obs_hash = digest(
        &serde_json::to_vec(&(
            &o.base,
            &o.package_name,
            &o.registry,
            &o.endpoint,
            &o.accept,
            o.status,
            o.observed_at,
            &o.sha256,
        ))
        .map_err(|_| INVALID)?,
    );
    if obs_hash != t.observation_sha256 {
        return invalid();
    }
    let (labels, ignored) = if format == "center_yaml" {
        (center_yaml(&o.body)?, 0)
    } else {
        private_search(&o.body, &d.recipe)?
    };
    let mut versions = labels
        .into_iter()
        .map(|s| pin(&s).map(|v| (v, s)).ok_or(INVALID))
        .collect::<Result<Vec<_>, _>>()?;
    versions.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    let present = versions.iter().any(|(v, _)| *v == d.recipe.version);
    let fresh = t.now - o.observed_at <= t.max_response_age_seconds;
    let effective = if t.minimum_release_age_seconds == 0 {
        0
    } else {
        t.minimum_release_age_seconds
            .checked_add(t.minimum_release_age_buffer_seconds)
            .ok_or(INVALID)?
    };
    let missing = t.timestamp_required || effective > 0;
    let mut complete = fresh && present;
    let mut winners = [None, None];
    let mut rows = Vec::new();
    for (v, s) in versions {
        let status = if !fresh {
            Status::StaleObservation
        } else if !present {
            Status::MissingCurrentRelease
        } else if v <= d.recipe.version {
            Status::NotUpgrade
        } else if v.major - d.recipe.version.major > 500 {
            Status::MajorIncrementLimit
        } else if missing {
            complete = false;
            Status::MissingTimestamp
        } else {
            Status::Eligible
        };
        if status == Status::Eligible {
            let bucket = usize::from(v.major != d.recipe.version.major);
            winners[bucket] = Some(v);
        }
        rows.push(Row { version: s, status });
    }
    let candidates = winners
        .into_iter()
        .flatten()
        .map(|v| candidate(body, &d, &v))
        .collect();
    Ok(Report {
        schema: 1,
        base,
        file,
        dep_name: d.recipe.name.to_owned(),
        package_name: identity,
        current_value: d.recipe.label.to_owned(),
        replace_string: d.raw.to_owned(),
        user_channel: d.recipe.channel(),
        registry: t.registry.clone(),
        endpoint,
        accept: accept.map(str::to_owned),
        cache_key: format!("getReleases:{}:{}", t.registry, d.recipe.identity()),
        response_format: format,
        files_sha256: files_hash,
        observation_sha256: obs_hash,
        response_sha256: o.sha256,
        current_release_present: present,
        response_fresh: fresh,
        effective_minimum_release_age_seconds: effective,
        ignored_other_channels: ignored,
        projection_complete: complete,
        full_config_supported: false,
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
    fn recipe_identity_and_replacement_preserve_source_suffix() {
        let body = "# comment\r\n[requires]\r\n  widget/1.2.3@alice  \r\n";
        let d = declaration(body).unwrap();
        assert_eq!(d.recipe.identity(), "widget/1.2.3@alice/_");
        let got = candidate(body, &d, &pin("1.4.0").unwrap());
        assert_eq!(got.manifest, body.replace("1.2.3", "1.4.0"));
        assert_eq!(got.replacement, "widget/1.4.0@alice");
        for raw in [
            "widget/1.2.3#abc",
            "widget/[>=1.2.3]",
            "widget/01.2.3",
            "widget/1.2.3@alice/stable/extra",
            "widget/1.2.3@",
        ] {
            assert!(recipe(raw, false).is_none());
        }
    }
    #[test]
    fn yaml_and_private_inventory_reject_ambiguous_roster() {
        assert_eq!(
            center_yaml("versions:\n  '1.2.3':\n    folder: all\n  2.0.0:\n    folder: all\n")
                .unwrap()
                .len(),
            2
        );
        for raw in [
            "versions:\n  1.2.3:\n    folder: all\n  1.2.3:\n    folder: all\n",
            "versions:\n  &x 1.2.3:\n    folder: all\n",
            "versions:\n  1.2.3:\n    folder: all\n    folder: nope\n",
            "versions:\n  1.2.3: {}\n",
        ] {
            assert!(center_yaml(raw).is_err());
        }
        let r = recipe("widget/1.2.3@alice/stable", false).unwrap();
        assert_eq!(
            private_search(
                r#"{"results":["widget/1.2.3@alice/stable","widget/2.0.0@alice/testing"]}"#,
                &r
            )
            .unwrap()
            .1,
            1
        );
        for raw in [
            r#"{"results":["other/2.0.0@alice/stable"]}"#,
            r#"{"results":["widget/2.0.0"]}"#,
            r#"{"results":["widget/2.0.0@alice/stable","widget/2.0.0@alice/stable"]}"#,
        ] {
            assert!(private_search(raw, &r).is_err());
        }
    }
}
