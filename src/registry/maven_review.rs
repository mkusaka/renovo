//! Exact reviewed Maven Central metadata and per-release POM observations.
//! No registry access, release-selection grants or artifact execution occur.
use crate::planner::numeric_pin;
use crate::providers;
use roxmltree::{Document, Node, ParsingOptions};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const INVALID: &str = "invalid reviewed Maven metadata";
const REGISTRY: &str = "https://repo.maven.apache.org/maven2";
const EPOCH_2000: u64 = 946_684_800;
const LAST_NOW: u64 = 253_402_300_799;
const MAX_VERSIONS: usize = 1024;
const MAX_COMPONENT: u64 = (1 << 53) - 1;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    schema: u8,
    base: String,
    #[serde(deserialize_with = "crate::unique_json::object")]
    manifest: Manifest,
    #[serde(deserialize_with = "crate::unique_json::object")]
    metadata: Metadata,
    poms: Vec<Pom>,
    #[serde(deserialize_with = "crate::unique_json::object")]
    trusted: Trusted,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    base: String,
    file: String,
    body: String,
    sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    base: String,
    package: String,
    endpoint: String,
    status: u16,
    body: String,
    sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pom {
    version: String,
    endpoint: String,
    status: u16,
    observed_at: u64,
    last_modified: Option<String>,
    body: String,
    sha256: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trusted {
    base: String,
    manifest_sha256: String,
    metadata_sha256: String,
    pom_observations_sha256: String,
    metadata_observed_at: u64,
    now: u64,
    max_response_age_seconds: u64,
    minimum_release_age_seconds: u64,
    minimum_release_age_buffer_seconds: u64,
    timestamp_required: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    NotUpgrade,
    NotFound,
    UnverifiedPom,
    StaleObservation,
    MissingTimestamp,
    UnsupportedTimestamp,
    FutureRelease,
    ReleaseTooYoung,
    Eligible,
}

#[derive(Serialize)]
struct Row {
    version: String,
    pom_status: u16,
    pom_sha256: String,
    observed_at: u64,
    published_at: Option<u64>,
    status: Status,
    reviewed_eligible: bool,
}

#[derive(Serialize)]
pub struct Report {
    schema: u8,
    base: String,
    package: String,
    manifest_sha256: String,
    metadata_sha256: String,
    pom_observations_sha256: String,
    metadata_observed_at: u64,
    now: u64,
    response_fresh: bool,
    current: String,
    matching_current_labels: usize,
    effective_minimum_release_age_seconds: u64,
    projection_complete: bool,
    full_config_supported: bool,
    artifact_complete: bool,
    executable: bool,
    rows: Vec<Row>,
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

fn coordinate(raw: &str) -> Option<(&str, &str)> {
    let (group, artifact) = raw.split_once(':')?;
    let component = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    (raw.len() <= 256
        && group.split('.').all(component)
        && artifact.split('.').all(component)
        && !group.ends_with(".gradle.plugin")
        && !artifact.ends_with(".gradle.plugin"))
    .then_some((group, artifact))
}

fn pin(raw: &str) -> Option<Version> {
    let (version, _) = numeric_pin(raw)?;
    [version.major, version.minor, version.patch]
        .into_iter()
        .all(|part| part <= MAX_COMPONENT)
        .then_some(version)
}

fn parse(body: &str, limit: usize) -> Result<Document<'_>, String> {
    if body.len() > limit {
        return invalid();
    }
    Document::parse_with_options(
        body,
        ParsingOptions {
            nodes_limit: 100_000,
            ..Default::default()
        },
    )
    .map_err(|_| INVALID.into())
}

fn child<'doc, 'input>(
    parent: Node<'doc, 'input>,
    tag: &str,
) -> Result<Node<'doc, 'input>, String> {
    let mut matches = parent.children().filter(|n| n.has_tag_name(tag));
    let first = matches.next().ok_or(INVALID)?;
    if matches.next().is_some() || first.tag_name().namespace() != parent.tag_name().namespace() {
        return invalid();
    }
    Ok(first)
}

fn leaf_text<'doc>(node: Node<'doc, '_>) -> Result<&'doc str, String> {
    if node.children().any(|n| n.is_element()) {
        return invalid();
    }
    let mut parts = node
        .children()
        .filter_map(|n| n.is_text().then_some(n.text()).flatten());
    let text = parts.next().ok_or(INVALID)?;
    if parts.next().is_some() {
        return invalid();
    }
    Ok(text.trim())
}

fn value<'doc>(parent: Node<'doc, '_>, tag: &str) -> Result<&'doc str, String> {
    leaf_text(child(parent, tag)?)
}

fn versions<'doc>(
    doc: &'doc Document<'_>,
    group: &str,
    artifact: &str,
) -> Result<Vec<&'doc str>, String> {
    let root = doc.root_element();
    if !root.has_tag_name("metadata")
        || root.tag_name().namespace().is_some()
        || value(root, "groupId")? != group
        || value(root, "artifactId")? != artifact
    {
        return invalid();
    }
    let versions = child(child(root, "versioning")?, "versions")?;
    let mut labels = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in versions.children().filter(Node::is_element) {
        if !entry.has_tag_name("version")
            || entry.tag_name().namespace() != versions.tag_name().namespace()
            || entry.children().any(|n| n.is_element())
        {
            return invalid();
        }
        let raw = leaf_text(entry)?;
        if pin(raw).is_none() || !seen.insert(raw) || labels.len() == MAX_VERSIONS {
            return invalid();
        }
        labels.push(raw);
    }
    Ok(labels)
}

fn pom_identity(body: &str, group: &str, artifact: &str, version: &str) -> Result<(), String> {
    let doc = parse(body, 256 * 1024)?;
    let root = doc.root_element();
    if !root.has_tag_name("project")
        || !matches!(
            root.tag_name().namespace(),
            None | Some("http://maven.apache.org/POM/4.0.0")
        )
        || value(root, "groupId")? != group
        || value(root, "artifactId")? != artifact
        || value(root, "version")? != version
    {
        return invalid();
    }
    Ok(())
}

// Only the canonical HTTP IMF-fixdate format is reviewed. In particular,
// alternate date spellings accepted by the upstream timestamp utility are
// not silently interpreted, and an incorrect weekday is held.
fn http_date(raw: &str) -> Option<u64> {
    let bytes = raw.as_bytes();
    if bytes.len() != 29
        || !raw.is_ascii()
        || &bytes[3..5] != b", "
        || bytes[7] != b' '
        || bytes[11] != b' '
        || bytes[16] != b' '
        || bytes[19] != b':'
        || bytes[22] != b':'
        || &bytes[25..] != b" GMT"
    {
        return None;
    }
    let number = |start: usize, end: usize| {
        let value = bytes.get(start..end)?;
        value.iter().all(u8::is_ascii_digit).then_some(())?;
        std::str::from_utf8(value).ok()?.parse::<u64>().ok()
    };
    let month = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .position(|m| *m == &raw[8..11])? as u64
        + 1;
    let time = super::gradle::reviewed_utc_epoch([
        number(12, 16)?,
        month,
        number(5, 7)?,
        number(17, 19)?,
        number(20, 22)?,
        number(23, 25)?,
    ])?;
    let weekday = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
        [usize::try_from((time / 86400 + 4) % 7).ok()?];
    (weekday == &raw[..3]).then_some(time)
}

fn classify(
    pom: &Pom,
    current: &Version,
    version: &Version,
    now: u64,
    max_age: u64,
    minimum: u64,
    timestamp_required: bool,
) -> (Status, Option<u64>, bool) {
    if now
        .checked_sub(pom.observed_at)
        .is_none_or(|age| age > max_age)
    {
        return (Status::StaleObservation, None, false);
    }
    // Actual upstream postprocessing rejects 404; other errors can retain
    // the release. Do not turn that behavior into positive review evidence.
    if pom.status == 404 {
        return (Status::NotFound, None, true);
    }
    if pom.status != 200 {
        return (Status::UnverifiedPom, None, false);
    }
    let date = match pom.last_modified.as_deref() {
        Some(raw) => match http_date(raw) {
            Some(date) if date > EPOCH_2000 && u128::from(date) < u128::from(now) + 86400 => {
                Some(date)
            }
            _ => return (Status::UnsupportedTimestamp, None, false),
        },
        None => None,
    };
    if date.is_some_and(|date| date > pom.observed_at || date > now) {
        return (Status::FutureRelease, date, false);
    }
    if version <= current {
        return (Status::NotUpgrade, date, true);
    }
    match date {
        Some(date) if now - date < minimum => (Status::ReleaseTooYoung, Some(date), true),
        None if minimum > 0 && timestamp_required => (Status::MissingTimestamp, None, false),
        _ => (Status::Eligible, date, true),
    }
}

pub fn inspect(request: Request) -> Result<Report, String> {
    let Request {
        schema,
        base,
        manifest,
        metadata,
        poms,
        trusted,
    } = request;
    if schema != 1
        || !valid_base(&base)
        || manifest.base != base
        || metadata.base != base
        || trusted.base != base
        || manifest.file != "pom.xml"
        || manifest.body.len() > 1_048_576
        || metadata.status != 200
        || metadata.body.len() > 2_097_152
        || poms.len() > MAX_VERSIONS
        || digest(manifest.body.as_bytes()) != manifest.sha256
        || digest(metadata.body.as_bytes()) != metadata.sha256
        || trusted.manifest_sha256 != manifest.sha256
        || trusted.metadata_sha256 != metadata.sha256
        || !(EPOCH_2000..=LAST_NOW).contains(&trusted.now)
        || !(EPOCH_2000..=trusted.now).contains(&trusted.metadata_observed_at)
    {
        return invalid();
    }
    let (group, artifact) = coordinate(&metadata.package).ok_or(INVALID)?;
    let endpoint = format!("{REGISTRY}/{}/{artifact}", group.replace('.', "/"));
    if metadata.endpoint != format!("{endpoint}/maven-metadata.xml") {
        return invalid();
    }
    let dependencies = providers::extract(&manifest.file, &manifest.body)?;
    let [dep] = dependencies.as_slice() else {
        return invalid();
    };
    if dep.manager != "maven" || dep.datasource != "maven" || dep.name != metadata.package {
        return invalid();
    }
    let current = pin(&dep.current).ok_or(INVALID)?;
    let doc = parse(&metadata.body, 2_097_152)?;
    let labels = versions(&doc, group, artifact)?;
    if labels.len() != poms.len() {
        return invalid();
    }
    // Order is the metadata observation's source order, including spellings
    // with equal padded numeric tuples. The receipt binds every field that
    // affects this review, not merely the release labels.
    let roster = poms
        .iter()
        .map(|p| {
            (
                p.version.as_str(),
                p.endpoint.as_str(),
                p.status,
                p.observed_at,
                p.last_modified.as_deref(),
                p.sha256.as_str(),
            )
        })
        .collect::<Vec<_>>();
    if digest(&serde_json::to_vec(&roster).map_err(|_| INVALID)?) != trusted.pom_observations_sha256
    {
        return invalid();
    }
    let minimum = if trusted.minimum_release_age_seconds == 0 {
        0
    } else {
        trusted
            .minimum_release_age_seconds
            .checked_add(trusted.minimum_release_age_buffer_seconds)
            .ok_or(INVALID)?
    };
    let response_fresh =
        trusted.now - trusted.metadata_observed_at <= trusted.max_response_age_seconds;
    let mut projection_complete = response_fresh;
    let mut total = 0_usize;
    let mut matching_current_labels = 0;
    let mut rows = Vec::with_capacity(labels.len());
    for (label, pom) in labels.into_iter().zip(poms) {
        total = total.checked_add(pom.body.len()).ok_or(INVALID)?;
        if pom.version != label
            || pom.endpoint != format!("{endpoint}/{label}/{artifact}-{label}.pom")
            || !matches!(pom.status, 200 | 403 | 404)
            || total > 8 * 1024 * 1024
            || pom.body.len() > 256 * 1024
            || !(EPOCH_2000..=trusted.now).contains(&pom.observed_at)
            || digest(pom.body.as_bytes()) != pom.sha256
            || pom.last_modified.as_ref().is_some_and(|s| s.len() > 128)
        {
            return invalid();
        }
        if pom.status == 200 {
            pom_identity(&pom.body, group, artifact, label)?;
        } else if pom.last_modified.is_some() {
            return invalid();
        }
        let version = pin(label).ok_or(INVALID)?;
        matching_current_labels += usize::from(version == current);
        let (status, published_at, complete) = classify(
            &pom,
            &current,
            &version,
            trusted.now,
            trusted.max_response_age_seconds,
            minimum,
            trusted.timestamp_required,
        );
        projection_complete &= complete;
        rows.push(Row {
            version: pom.version,
            pom_sha256: pom.sha256,
            observed_at: pom.observed_at,
            pom_status: pom.status,
            published_at,
            status,
            reviewed_eligible: false,
        });
    }
    for row in &mut rows {
        row.reviewed_eligible = projection_complete && row.status == Status::Eligible;
    }
    Ok(Report {
        schema,
        base,
        package: metadata.package,
        manifest_sha256: manifest.sha256,
        metadata_sha256: metadata.sha256,
        pom_observations_sha256: trusted.pom_observations_sha256,
        metadata_observed_at: trusted.metadata_observed_at,
        now: trusted.now,
        response_fresh,
        current: dep.current.clone(),
        matching_current_labels,
        effective_minimum_release_age_seconds: minimum,
        projection_complete,
        full_config_supported: false,
        artifact_complete: false,
        executable: false,
        rows,
    })
}

/// A separate ordinary, literal-only projection of the same validated
/// coordinate evidence. Do not treat review flags as an execution grant;
/// use dates/versions only, and keep missing required timestamps pending.
pub(crate) fn ordinary_catalog(
    request: Request,
    body: &str,
    dep: &crate::Dependency,
    now: u64,
    age: u64,
    buffer: u64,
) -> Result<(Vec<String>, BTreeMap<String, u64>), String> {
    if request.manifest.body != body
        || request.metadata.package != dep.name
        || request.trusted.now != now
        || request.trusted.minimum_release_age_seconds != age
        || request.trusted.minimum_release_age_buffer_seconds != buffer
        || !request.trusted.timestamp_required
        || numeric_pin(&dep.current).is_none_or(|(_, count)| count != 3)
    {
        return invalid();
    }
    // Literal root with exactly one direct dependency; do not infer
    // other Maven declarations/settings, inheritance, plugins or ranges.
    let doc = parse(body, 1_048_576)?;
    let root = doc.root_element();
    let direct = |node: Node<'_, '_>, names: &[&str]| -> bool {
        node.attributes().len() == 0
            && node.tag_name().namespace().is_none()
            && node
                .children()
                .filter(Node::is_element)
                .map(|n| n.tag_name().name())
                .eq(names.iter().copied())
    };
    let (group, artifact) = coordinate(&dep.name).ok_or(INVALID)?;
    let dependencies = child(root, "dependencies")?;
    let dependency = child(dependencies, "dependency")?;
    if !root.has_tag_name("project")
        || !direct(
            root,
            &[
                "modelVersion",
                "groupId",
                "artifactId",
                "version",
                "dependencies",
            ],
        )
        || !direct(dependencies, &["dependency"])
        || !direct(dependency, &["groupId", "artifactId", "version"])
        || value(root, "modelVersion")? != "4.0.0"
        || coordinate(&format!(
            "{}:{}",
            value(root, "groupId")?,
            value(root, "artifactId")?
        ))
        .is_none()
        || numeric_pin(value(root, "version")?).is_none_or(|(_, count)| count != 3)
        || value(dependency, "groupId")? != group
        || value(dependency, "artifactId")? != artifact
        || value(dependency, "version")? != dep.current
    {
        return invalid();
    }
    let report = inspect(request)?;
    if !report.response_fresh
        || report.current != dep.current
        || report.matching_current_labels != 1
    {
        return invalid();
    }
    let mut labels = Vec::new();
    let mut dates = BTreeMap::new();
    for row in report.rows {
        if numeric_pin(&row.version).is_none_or(|(_, count)| count != 3) {
            return invalid();
        }
        if row.status == Status::NotFound {
            continue;
        }
        if !matches!(
            row.status,
            Status::NotUpgrade
                | Status::ReleaseTooYoung
                | Status::MissingTimestamp
                | Status::Eligible
        ) {
            return invalid();
        }
        if let Some(date) = row.published_at {
            dates.insert(row.version.clone(), date);
        }
        labels.push(row.version);
    }
    if !dates.contains_key(&dep.current) {
        return invalid();
    }
    Ok((labels, dates))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_http_dates_and_distinct_version_labels() {
        assert_eq!(
            http_date("Fri, 01 Jan 2027 00:00:00 GMT"),
            Some(1_798_761_600)
        );
        for invalid_date in [
            "Thu, 01 Jan 2027 00:00:00 GMT",
            "Wed, 29 Feb 2023 00:00:00 GMT",
            "Fri, 01 Jan 2027 00:00:60 GMT",
            "2027-01-01T00:00:00Z",
            "Fri, 01 Jan 2027 00:00:00 UTC",
        ] {
            assert_eq!(http_date(invalid_date), None);
        }
        assert_eq!(pin("1"), pin("1.0.0"));
        assert!(pin("01.0.0").is_none());
        assert!(pin("9007199254740992.0").is_none());
    }
}
