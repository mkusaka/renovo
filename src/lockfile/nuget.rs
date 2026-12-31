//! Offline verification of a reviewed, single-project NuGet leaf proposal.
//! The read-only proposal neither evaluates MSBuild nor grants publication rights.
//! A distinct local branch command also verifies its complete tracked layout.
pub mod cpm;
pub mod graph;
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
const MAX_PROPS: usize = 8;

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
    #[serde(deserialize_with = "files::<10, _>")]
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

#[derive(Default)]
struct Settings {
    framework: Option<String>,
    // The bounded grammar allows enabling lockfiles only.
    restore_lock: bool,
    // An explicit empty value resets the inherited lock location.
    lock: Option<String>,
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

fn property_group(group: Node<'_, '_>, settings: &mut Settings) -> Result<(), &'static str> {
    if !tag(group, "PropertyGroup") || group.attributes().len() != 0 || !plain_children(group) {
        return Err(BAD);
    }
    for property in group.children().filter(Node::is_element) {
        if tag(property, "NuGetLockFilePath") {
            let value = if property.attributes().len() == 0 && property.first_child().is_none() {
                ""
            } else {
                scalar(property)?
            };
            if value.len() > 512 || settings.lock.replace(value.to_owned()).is_some() {
                return Err(BAD);
            }
            continue;
        }
        let value = scalar(property)?;
        if tag(property, "TargetFramework") && framework(value) && settings.framework.is_none() {
            settings.framework = Some(value.to_owned());
        } else if tag(property, "RestorePackagesWithLockFile")
            && value == "true"
            && !settings.restore_lock
        {
            settings.restore_lock = true;
        } else {
            return Err(BAD);
        }
    }
    Ok(())
}

fn document(source: &str) -> Result<Document<'_>, &'static str> {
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
    if !plain_children(document.root()) {
        return Err(BAD);
    }
    Ok(document)
}

fn props(source: &str) -> Result<Settings, &'static str> {
    let document = document(source)?;
    let root = document.root_element();
    if !tag(root, "Project") || root.attributes().len() != 0 || !plain_children(root) {
        return Err(BAD);
    }
    let mut settings = Settings::default();
    for child in root.children().filter(Node::is_element) {
        // In particular, no explicit parent import, arbitrary import,
        // PackageReference or target is interpreted.
        property_group(child, &mut settings)?;
    }
    Ok(settings)
}

fn directory(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

fn project_filename(path: &str) -> Option<(&str, &str)> {
    let name = path.rsplit('/').next()?;
    let stem = name.strip_suffix(".csproj").filter(|stem| id(stem))?;
    relative(path).then_some((name, stem))
}

fn ancestor_props(path: &str, project: &str) -> bool {
    path == "Directory.Build.props"
        || relative(path)
            && path
                .strip_suffix("/Directory.Build.props")
                .is_some_and(|dir| {
                    project
                        .strip_prefix(dir)
                        .is_some_and(|tail| tail.starts_with('/'))
                })
}

fn relative_directory(from: &str, to: &str) -> String {
    let mut from = from.split('/').filter(|v| !v.is_empty()).peekable();
    let mut to = to.split('/').filter(|v| !v.is_empty()).peekable();
    while from.peek().is_some() && from.peek() == to.peek() {
        from.next();
        to.next();
    }
    let parts = from.map(|_| "..").chain(to).collect::<Vec<_>>();
    if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    }
}

fn resolve_lock(value: &str, defining: &str, project: &str) -> Result<String, &'static str> {
    let (name, stem) = project_filename(project).ok_or(BAD)?;
    let dir = directory(project);
    if value.is_empty() {
        return Ok(if dir.is_empty() {
            "packages.lock.json".to_owned()
        } else {
            format!("{dir}/packages.lock.json")
        });
    }
    // Model only the four reviewed path substitutions. All intermediate
    // paths are relative to the project directory; no OS or MSBuild lookup.
    if value.len() > 512 || !value.is_ascii() || value.starts_with(['/', '\\']) {
        return Err(BAD);
    }
    let defining_dir = format!("{}/", relative_directory(dir, directory(defining)));
    let mut remaining = value;
    let mut expanded = String::new();
    while let Some(start) = remaining.find('$') {
        expanded.push_str(&remaining[..start]);
        let (property, tail) = remaining[start..]
            .strip_prefix("$(")
            .and_then(|rest| rest.split_once(')'))
            .ok_or(BAD)?;
        let resolved = match property.to_ascii_lowercase().as_str() {
            "msbuildthisfiledirectory" => defining_dir.as_str(),
            "msbuildprojectdirectory" => ".",
            "msbuildprojectname" => stem,
            "msbuildprojectfile" => name,
            _ => return Err(BAD),
        };
        expanded.push_str(resolved);
        if expanded.len() > 1024 {
            return Err(BAD);
        }
        remaining = tail;
    }
    expanded.push_str(remaining);
    let expanded = expanded.replace('\\', "/");
    if expanded.len() > 1024 || expanded.starts_with('/') {
        return Err(BAD);
    }
    let joined = if dir.is_empty() {
        expanded
    } else {
        format!("{dir}/{expanded}")
    };
    let mut parts = Vec::new();
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop().ok_or(BAD)?;
            }
            _ if relative(part) => parts.push(part),
            _ => return Err(BAD),
        }
    }
    let path = parts.join("/");
    if !relative(&path) || !path.ends_with(".json") {
        return Err(BAD);
    }
    Ok(path)
}

fn project(
    source: &str,
    file: &str,
    inherited: Option<(&str, &Settings)>,
) -> Result<Project, &'static str> {
    let document = document(source)?;
    let root = document.root_element();
    if !tag(root, "Project")
        || root.attributes().len() != 1
        || root.attribute("Sdk") != Some("Microsoft.NET.Sdk")
        || !plain_children(root)
    {
        return Err(BAD);
    }
    let mut settings = Settings::default();
    let mut packages = BTreeMap::new();
    for child in root.children().filter(Node::is_element) {
        if child.attributes().len() != 0 || !plain_children(child) {
            return Err(BAD);
        }
        if tag(child, "PropertyGroup") {
            property_group(child, &mut settings)?;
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
    if !(settings.restore_lock || inherited.is_some_and(|(_, settings)| settings.restore_lock))
        || packages.is_empty()
    {
        return Err(BAD);
    }
    let lock = match (settings.lock.as_deref(), inherited) {
        (Some(value), _) => resolve_lock(value, file, file)?,
        (None, Some((path, inherited))) => {
            resolve_lock(inherited.lock.as_deref().unwrap_or(""), path, file)?
        }
        (None, None) => resolve_lock("", file, file)?,
    };
    Ok(Project {
        framework: settings
            .framework
            .or_else(|| inherited.and_then(|(_, settings)| settings.framework.clone()))
            .ok_or(BAD)?,
        lock,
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

struct Reviewed<'a> {
    file: &'a String,
    manifest: &'a String,
    nearest: Option<(&'a str, Settings)>,
    project: Project,
    lock: &'a String,
}

fn reviewed(files: &Files) -> Result<Reviewed<'_>, &'static str> {
    if !(2..=MAX_PROPS + 2).contains(&files.len()) {
        return Err(BAD);
    }
    let mut candidates = files
        .iter()
        .filter(|(path, _)| project_filename(path).is_some());
    let (file, manifest) = candidates.next().ok_or(BAD)?;
    if candidates.next().is_some() {
        return Err(BAD);
    }
    let mut nearest = None::<(&str, Settings)>;
    let mut props_count = 0;
    for (path, source) in files {
        if ancestor_props(path, file) {
            props_count += 1;
            let settings = props(source)?;
            if let Some(value) = settings.lock.as_deref() {
                resolve_lock(value, path, file)?;
            }
            // The nearest props is the implicit import. Other supplied
            // ancestor controls are still parsed and may not contain imports.
            if nearest
                .as_ref()
                .is_none_or(|(prior, _)| prior.len() < path.len())
            {
                nearest = Some((path.as_str(), settings));
            }
        }
    }
    if props_count > MAX_PROPS || files.len() != props_count + 2 {
        return Err(BAD);
    }
    let inherited = nearest.as_ref().map(|(path, settings)| (*path, settings));
    let expected = project(manifest, file, inherited)?;
    let lock = files.get(&expected.lock).ok_or(BAD)?;
    Ok(Reviewed {
        file,
        manifest,
        nearest,
        project: expected,
        lock,
    })
}

fn approved_archives(receipts: &[Archive]) -> Result<BTreeMap<&str, &Archive>, &'static str> {
    let mut remaining = 12 * 1024 * 1024usize;
    let mut archives = BTreeMap::new();
    for archive in receipts {
        remaining = remaining
            .checked_sub(archive.nupkg_base64.len())
            .ok_or(BAD)?;
        if !id(&archive.package) || archives.insert(archive.package.as_str(), archive).is_some() {
            return Err(BAD);
        }
    }
    Ok(archives)
}

/// Opaque checked leaf material. Only the exact existing receipt verifier can
/// construct it; the publisher cannot accept a raw caller-supplied patch.
pub(crate) struct LeafProposal {
    project: String,
    lock: String,
    originals: Files,
    changes: Files,
}

impl LeafProposal {
    pub(crate) fn project(&self) -> &str {
        &self.project
    }
    pub(crate) fn lock(&self) -> &str {
        &self.lock
    }
    pub(crate) fn originals(&self) -> &Files {
        &self.originals
    }
    pub(crate) fn changes(&self) -> &Files {
        &self.changes
    }
}

fn checked_leaf(input: &[u8], name: &str, base: &str) -> Result<LeafProposal, &'static str> {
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
        || !(2..=MAX_PROPS + 2).contains(&request.files.len())
        || request.group.updates.is_empty()
        || request.group.updates.len() != request.trusted.len()
        || request.group.updates.len() != request.archives.len()
    {
        return Err(BAD);
    }
    let Reviewed {
        file,
        manifest,
        nearest,
        project: mut expected,
        lock,
    } = reviewed(&request.files)?;
    let inherited = nearest.as_ref().map(|(path, settings)| (*path, settings));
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
    let mut archives = approved_archives(&request.archives)?;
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
    if !trusted.is_empty() || !archives.is_empty() || project(&edited, file, inherited)? != expected
    {
        return Err(BAD);
    }
    let project = file.clone();
    let lock = expected.lock.clone();
    let changes = Files::from([
        (project.clone(), edited),
        (lock.clone(), render(&expected.framework, &records)?),
    ]);
    Ok(LeafProposal {
        project,
        lock,
        originals: request.files,
        changes,
    })
}

/// Read-only verification of one project, its supplied ancestor props and
/// exact selected lock. The supervisor remains responsible for provenance.
pub fn verify(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    serde_json::to_value(checked_leaf(input, name, base)?.changes).map_err(|_| BAD)
}

/// The reviewed leaf proposal is necessary but not sufficient for a local
/// branch. The Git publisher additionally checks the closed tracked layout
/// and every original blob before its content-addressed create-only CAS.
pub fn branch(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "NuGet leaf branch publication failed";
    let proposal = checked_leaf(input, name, base)?;
    let published = crate::git::create_nuget_leaf_branch(base, &proposal).map_err(|_| ERROR)?;
    serde_json::to_value(published).map_err(|_| ERROR)
}

/// Restore only the exact recovered local candidate whose complete original
/// leaf receipt is independently rechecked. The generic restoration path
/// remains held for these artifacts, and no remote stage is authorized.
pub fn restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "NuGet leaf restoration failed";
    let proposal = checked_leaf(input, name, base)?;
    crate::git::restore_nuget_leaf(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

/// Read-only inspection of a live local candidate against the complete
/// receipt. This is deliberately not an approval for generic remote stage.
pub fn stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "NuGet reviewed local stage check failed";
    let proposal = checked_leaf(input, name, base)?;
    let files =
        crate::git::check_nuget_leaf_stage(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(
        serde_json::json!({"files":files,"tree":tree,"commit":commit,"revision":base,
        "reviewed_only":true,"remote_stage":false}),
    )
}
