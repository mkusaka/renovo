//! Offline verification of a reviewed, single-project NuGet leaf proposal.
//! This operation neither evaluates MSBuild nor grants publication rights.
use super::review::{files, group, objects};
use crate::{Group, providers, unique_json};
use base64::{Engine, engine::general_purpose::STANDARD};
use roxmltree::{Document, Node, ParsingOptions};
use semver::Version;
use serde::{Deserialize, Serialize, Serializer, ser::SerializeMap};
use sha2::{Digest, Sha512};
use std::collections::{BTreeMap, BTreeSet};

type Files = BTreeMap<String, String>;
const BAD: &str = "invalid NuGet leaf transaction";
const MANIFEST_LIMIT: usize = 256 * 1024;
const LOCK_LIMIT: usize = 1024 * 1024;
const ARCHIVE_LIMIT: usize = 8 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    file: String,
    package: String,
    version: String,
    content_hash: String,
    // Independently attested by the supervisor. A matching archive hash
    // identifies the bytes but does not inspect MSBuild tasks or metadata.
    leaf: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Archive {
    package: String,
    version: String,
    nupkg_base64: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    revision: String,
    #[serde(deserialize_with = "group")]
    group: Group,
    #[serde(deserialize_with = "files::<2, _>")]
    files: Files,
    #[serde(deserialize_with = "objects")]
    trusted: Vec<Receipt>,
    #[serde(deserialize_with = "objects")]
    archives: Vec<Archive>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Package {
    name: String,
    version: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Project {
    framework: String,
    lock: String,
    // NuGet package IDs compare case-insensitively. Retain the observed
    // spelling and sort on lowercase ASCII, matching the reviewed restore.
    packages: BTreeMap<String, Package>,
}

fn stable(value: &str) -> Result<Version, &'static str> {
    super::exact_version(value)
        .ok()
        .filter(|v| {
            v.pre.is_empty()
                && v.build.is_empty()
                && [v.major, v.minor, v.patch]
                    .iter()
                    .all(|&part| part <= i32::MAX as u64)
        })
        .ok_or(BAD)
}

fn id(value: &str) -> bool {
    (1..=100).contains(&value.len())
        && value.as_bytes()[0].is_ascii_alphanumeric()
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn relative(path: &str) -> bool {
    path.len() <= 512
        && crate::git::valid_path(path)
        && path.split('/').all(|part| {
            !part.ends_with('.')
                && part
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_alphanumeric)
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}

fn framework(value: &str) -> bool {
    let Some((major, minor)) = value.strip_prefix("net").and_then(|v| v.split_once('.')) else {
        return false;
    };
    !major.is_empty()
        && !minor.is_empty()
        && major.len() <= 2
        && minor.len() <= 2
        && !major.starts_with('0')
        && (minor.len() == 1 || !minor.starts_with('0'))
        && major.bytes().all(|b| b.is_ascii_digit())
        && minor.bytes().all(|b| b.is_ascii_digit())
}

fn tag(node: Node<'_, '_>, name: &str) -> bool {
    node.is_element() && node.tag_name().namespace().is_none() && node.tag_name().name() == name
}

fn plain_children(node: Node<'_, '_>) -> bool {
    node.children().all(|child| {
        child.is_element()
            || child.is_comment()
            || child.is_text() && child.text().is_some_and(|text| text.trim().is_empty())
    })
}

fn scalar<'a, 'input>(node: Node<'a, 'input>) -> Result<&'a str, &'static str> {
    let text = node.first_child().filter(Node::is_text).ok_or(BAD)?;
    if node.attributes().len() != 0 || text.next_sibling().is_some() {
        return Err(BAD);
    }
    let value = text.text().ok_or(BAD)?;
    if value.trim() != value {
        return Err(BAD);
    }
    Ok(value)
}

fn project(source: &str) -> Result<Project, &'static str> {
    if source.len() > MANIFEST_LIMIT {
        return Err(BAD);
    }
    let document = Document::parse_with_options(
        source,
        ParsingOptions {
            nodes_limit: 8192,
            ..Default::default()
        },
    )
    .map_err(|_| BAD)?;
    let root = document.root_element();
    if !plain_children(document.root())
        || !tag(root, "Project")
        || root.attributes().len() != 1
        || root.attribute("Sdk") != Some("Microsoft.NET.Sdk")
        || !plain_children(root)
    {
        return Err(BAD);
    }
    let mut selected_framework = None;
    let mut lock = None;
    let mut restore_lock = false;
    let mut packages = BTreeMap::new();
    for child in root.children().filter(Node::is_element) {
        if child.attributes().len() != 0 || !plain_children(child) {
            return Err(BAD);
        }
        if tag(child, "PropertyGroup") {
            for property in child.children().filter(Node::is_element) {
                let value = scalar(property)?;
                if tag(property, "TargetFramework")
                    && framework(value)
                    && selected_framework.is_none()
                {
                    selected_framework = Some(value.to_owned());
                } else if tag(property, "RestorePackagesWithLockFile")
                    && value == "true"
                    && !restore_lock
                {
                    restore_lock = true;
                } else if tag(property, "NuGetLockFilePath")
                    && lock.is_none()
                    && value.ends_with(".json")
                    && relative(value)
                {
                    lock = Some(value.to_owned());
                } else {
                    return Err(BAD);
                }
            }
        } else if tag(child, "ItemGroup") {
            for item in child.children().filter(Node::is_element) {
                if !tag(item, "PackageReference")
                    || !plain_children(item)
                    || item.attributes().len() != 2
                    || item.children().any(|node| node.is_element())
                {
                    return Err(BAD);
                }
                let name = item
                    .attribute("Include")
                    .filter(|value| id(value))
                    .ok_or(BAD)?;
                let version = item.attribute("Version").ok_or(BAD)?;
                stable(version)?;
                if packages.len() >= 256
                    || packages
                        .insert(
                            name.to_ascii_lowercase(),
                            Package {
                                name: name.to_owned(),
                                version: version.to_owned(),
                            },
                        )
                        .is_some()
                {
                    return Err(BAD);
                }
            }
        } else {
            return Err(BAD);
        }
    }
    if !restore_lock || packages.is_empty() {
        return Err(BAD);
    }
    Ok(Project {
        framework: selected_framework.ok_or(BAD)?,
        lock: lock.unwrap_or_else(|| "packages.lock.json".to_owned()),
        packages,
    })
}

fn valid_hash(hash: &str) -> bool {
    if hash.len() != 88 {
        return false;
    }
    let mut bytes = [0u8; 66];
    STANDARD
        .decode_slice(hash, &mut bytes)
        .is_ok_and(|size| size == 64 && STANDARD.encode(&bytes[..size]) == hash)
}

fn archive_matches(encoded: &str, expected: &str) -> bool {
    // NuGet's v1 contentHash is the SHA-512 of the complete NUPKG bytes.
    // Read bounded base64 blocks, not a second full archive allocation.
    if !valid_hash(expected) || encoded.len() > ARCHIVE_LIMIT.div_ceil(3) * 4 {
        return false;
    }
    let mut hasher = Sha512::new();
    let mut chunks = encoded.as_bytes().chunks(4096).peekable();
    let mut buffer = [0u8; 3072];
    let mut size = 0;
    while let Some(chunk) = chunks.next() {
        let Ok(len) = STANDARD.decode_slice(chunk, &mut buffer) else {
            return false;
        };
        if (chunks.peek().is_some() && len != buffer.len())
            || (size == 0 && !buffer[..len].starts_with(b"PK\x03\x04"))
        {
            return false;
        }
        size += len;
        if size > ARCHIVE_LIMIT {
            return false;
        }
        hasher.update(&buffer[..len]);
    }
    size != 0 && STANDARD.encode(hasher.finalize()) == expected
}

#[derive(Serialize)]
struct LockRow {
    #[serde(rename = "type")]
    kind: &'static str,
    requested: String,
    resolved: String,
    #[serde(rename = "contentHash")]
    content_hash: String,
}

impl LockRow {
    fn new(version: &str, hash: String) -> Self {
        Self {
            kind: "Direct",
            requested: format!("[{version}, )"),
            resolved: version.to_owned(),
            content_hash: hash,
        }
    }
}

type Records = BTreeMap<String, (String, LockRow)>;

struct Ordered<'a>(&'a Records);

impl Serialize for Ordered<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (name, row) in self.0.values() {
            map.serialize_entry(name, row)?;
        }
        map.end()
    }
}

fn render(framework: &str, records: &Records) -> Result<String, &'static str> {
    #[derive(Serialize)]
    struct Lock<'a> {
        version: u8,
        dependencies: BTreeMap<&'a str, Ordered<'a>>,
    }
    let lock = serde_json::to_string_pretty(&Lock {
        version: 1,
        dependencies: BTreeMap::from([(framework, Ordered(records))]),
    })
    .map_err(|_| BAD)?;
    if lock.len() > LOCK_LIMIT {
        return Err(BAD);
    }
    Ok(lock)
}

fn original_lock(project: &Project, source: &str) -> Result<Records, &'static str> {
    if source.len() > LOCK_LIMIT {
        return Err(BAD);
    }
    let data = super::parse(source).map_err(|_| BAD)?;
    let fields = data.as_object().ok_or(BAD)?;
    let frameworks = data["dependencies"].as_object().ok_or(BAD)?;
    if fields.len() != 2 || data["version"].as_u64() != Some(1) || frameworks.len() != 1 {
        return Err(BAD);
    }
    let entries = frameworks
        .get(&project.framework)
        .and_then(serde_json::Value::as_object)
        .ok_or(BAD)?;
    if entries.len() != project.packages.len() {
        return Err(BAD);
    }
    let mut records = Records::new();
    for (key, package) in &project.packages {
        let row = entries
            .get(&package.name)
            .and_then(serde_json::Value::as_object)
            .ok_or(BAD)?;
        let hash = row
            .get("contentHash")
            .and_then(serde_json::Value::as_str)
            .filter(|hash| valid_hash(hash))
            .ok_or(BAD)?;
        let expected = LockRow::new(&package.version, hash.to_owned());
        if row.len() != 4
            || !row.get("type").is_some_and(|v| v == expected.kind)
            || !row
                .get("requested")
                .is_some_and(|v| v == &expected.requested)
            || !row.get("resolved").is_some_and(|v| v == &expected.resolved)
        {
            return Err(BAD);
        }
        records.insert(key.clone(), (package.name.clone(), expected));
    }
    if render(&project.framework, &records)? != source {
        return Err(BAD);
    }
    Ok(records)
}

/// The reviewed input covers one root project and exactly its lock. Other
/// tracked settings, package metadata, and revision provenance must be
/// authenticated by the supervisor. No native branch or worker is enabled.
pub fn verify(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    if input.len() > 16 * 1024 * 1024
        || name.trim().is_empty()
        || !matches!(base.len(), 40 | 64)
        || !base
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        || base.bytes().all(|b| b == b'0')
    {
        return Err(BAD);
    }
    let request: Input = unique_json::from_object(input).map_err(|_| BAD)?;
    if request.revision != base
        || request.group.name != name
        || request.files.len() != 2
        || request.group.updates.is_empty()
        || request.group.updates.len() != request.trusted.len()
        || request.group.updates.len() != request.archives.len()
    {
        return Err(BAD);
    }
    let mut candidates = request
        .files
        .iter()
        .filter(|(path, _)| path.strip_suffix(".csproj").is_some_and(id));
    let (file, manifest) = candidates.next().ok_or(BAD)?;
    if candidates.next().is_some() {
        return Err(BAD);
    }
    let mut expected = project(manifest)?;
    let lock = request.files.get(&expected.lock).ok_or(BAD)?;
    let mut records = original_lock(&expected, lock)?;
    let mut trusted = BTreeMap::new();
    for receipt in &request.trusted {
        if !receipt.leaf
            || receipt.file != *file
            || !id(&receipt.package)
            || trusted.insert(receipt.package.as_str(), receipt).is_some()
        {
            return Err(BAD);
        }
    }
    let mut remaining = 12 * 1024 * 1024usize;
    let mut archives = BTreeMap::new();
    for archive in &request.archives {
        remaining = remaining
            .checked_sub(archive.nupkg_base64.len())
            .ok_or(BAD)?;
        if !id(&archive.package) || archives.insert(archive.package.as_str(), archive).is_some() {
            return Err(BAD);
        }
    }
    let mut updated = BTreeSet::new();
    let mut edited = None;
    for update in &request.group.updates {
        let dep = &update.dep;
        if dep.file != *file
            || dep.manager != "nuget"
            || dep.datasource != "nuget"
            || !updated.insert(dep.name.to_ascii_lowercase())
        {
            return Err(BAD);
        }
        let key = dep.name.to_ascii_lowercase();
        let package = expected.packages.get_mut(&key).ok_or(BAD)?;
        let receipt = trusted.remove(dep.name.as_str()).ok_or(BAD)?;
        let archive = archives.remove(dep.name.as_str()).ok_or(BAD)?;
        let (_, row) = records.get_mut(&key).ok_or(BAD)?;
        if dep.name != package.name
            || dep.current != package.version
            || receipt.version != update.next
            || archive.version != update.next
            || stable(&update.next)? <= stable(&dep.current)?
            || row.content_hash == receipt.content_hash
            || !archive_matches(&archive.nupkg_base64, &receipt.content_hash)
        {
            return Err(BAD);
        }
        let current = edited.as_deref().unwrap_or(manifest.as_str());
        edited = Some(providers::edit(current, update).map_err(|_| BAD)?);
        package.version = update.next.clone();
        *row = LockRow::new(&update.next, receipt.content_hash.clone());
    }
    let edited = edited.ok_or(BAD)?;
    if !trusted.is_empty() || !archives.is_empty() || project(&edited)? != expected {
        return Err(BAD);
    }
    let patch = Files::from([
        (file.clone(), edited),
        (
            expected.lock.clone(),
            render(&expected.framework, &records)?,
        ),
    ]);
    serde_json::to_value(patch).map_err(|_| BAD)
}
