//! Paired version-catalog and Gradle verification metadata review.
//! This code never starts a wrapper, contacts a repository or executes a JAR.
pub(crate) mod guard;
use super::review;
use crate::{Group, providers, publish};
use base64::{Engine, engine::general_purpose::STANDARD};
use roxmltree::{Document, Node, ParsingOptions};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

type Files = BTreeMap<String, String>;
pub(crate) const CATALOG: &str = "gradle/libs.versions.toml";
pub(crate) const XML: &str = "gradle/verification-metadata.xml";
const NS: &str = "https://schema.gradle.org/dependency-verification";
const BAD: &str = "unsupported Gradle verification transaction";
const MAX: usize = 1024 * 1024;
fn sha(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn stable(raw: &str) -> Option<Version> {
    Version::parse(raw)
        .ok()
        .filter(|v| v.pre.is_empty() && v.build.is_empty())
}
fn atom(raw: &str) -> bool {
    (1..=160).contains(&raw.len())
        && raw.split('.').all(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        })
}
fn attribute<'a>(
    node: Node<'a, '_>,
    name: &str,
    source: &'a str,
) -> Option<(&'a str, Range<usize>)> {
    let attr = node.attribute_node(name)?;
    let range = attr.range_value();
    let text = source.get(range.clone())?;
    (text == attr.value()).then_some((text, range))
}

struct VerifiedFile {
    filename: Range<usize>,
    digest: Range<usize>,
    origin: Option<Range<usize>>,
}
struct Component {
    version: Range<usize>,
    files: BTreeMap<String, VerifiedFile>,
}

fn metadata(source: &str) -> Option<BTreeMap<String, Component>> {
    let doc = Document::parse_with_options(
        source,
        ParsingOptions {
            nodes_limit: 100_000,
            ..Default::default()
        },
    )
    .ok()?;
    let root = doc.root_element();
    if !root.has_tag_name((NS, "verification-metadata"))
        || root.attributes().any(|attr| {
            attr.namespace() != Some("http://www.w3.org/2001/XMLSchema-instance")
                || attr.name() != "schemaLocation"
                || !["1.0", "1.1", "1.2", "1.3"]
                    .iter()
                    .any(|v| attr.value() == format!("{NS} {NS}/dependency-verification-{v}.xsd"))
        })
    {
        return None;
    }
    for node in doc.descendants() {
        if node.is_pi() || node.is_element() && node.tag_name().namespace() != Some(NS) {
            return None;
        }
        if node.is_text()
            && !node.text()?.trim().is_empty()
            && !matches!(
                node.parent_element()?.tag_name().name(),
                "verify-metadata" | "verify-signatures"
            )
        {
            return None;
        }
    }
    let mut containers = root.children().filter(Node::is_element);
    let config = containers.next()?;
    let components = containers.next()?;
    if containers.next().is_some()
        || !config.has_tag_name("configuration")
        || !components.has_tag_name("components")
        || config.attributes().len() != 0
        || components.attributes().len() != 0
    {
        return None;
    }
    let mut flags = config.children().filter(Node::is_element);
    for (name, text) in [("verify-metadata", "true"), ("verify-signatures", "false")] {
        let node = flags.next()?;
        if !node.has_tag_name(name)
            || node.attributes().len() != 0
            || node.children().count() != 1
            || node.text() != Some(text)
        {
            return None;
        }
    }
    if flags.next().is_some() {
        return None;
    }
    let mut records = BTreeMap::new();
    for node in components.children().filter(Node::is_element) {
        if !node.has_tag_name("component") || node.attributes().len() != 3 || records.len() >= 8192
        {
            return None;
        }
        let (group, _) = attribute(node, "group", source)?;
        let (name, _) = attribute(node, "name", source)?;
        let (ver, version) = attribute(node, "version", source)?;
        if !atom(group) || !atom(name) || !atom(ver) {
            return None;
        }
        let mut files = BTreeMap::new();
        for artifact in node.children().filter(Node::is_element) {
            if !artifact.has_tag_name("artifact")
                || artifact.attributes().len() != 1
                || files.len() >= 64
            {
                return None;
            }
            let (filename, span) = attribute(artifact, "name", source)?;
            if filename.len() > 512
                || !filename
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
            {
                return None;
            }
            let mut hashes = artifact.children().filter(Node::is_element);
            let hash = hashes.next()?;
            if hashes.next().is_some()
                || !hash.has_tag_name("sha256")
                || hash.children().any(|child| child.is_element())
                || hash
                    .attributes()
                    .any(|a| a.namespace().is_some() || !matches!(a.name(), "value" | "origin"))
            {
                return None;
            }
            let (value, digest) = attribute(hash, "value", source)?;
            if value.len() != 64
                || !value
                    .bytes()
                    .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                || files
                    .insert(
                        filename.to_owned(),
                        VerifiedFile {
                            filename: span,
                            digest,
                            origin: hash.attribute_node("origin").map(|a| a.range_value()),
                        },
                    )
                    .is_some()
            {
                return None;
            }
        }
        if files.is_empty()
            || records
                .insert(format!("{group}:{name}"), Component { version, files })
                .is_some()
        {
            return None;
        }
    }
    Some(records)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    filename: String,
    sha256: String,
    data_base64: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    package: String,
    #[serde(deserialize_with = "review::objects_up_to::<2, _, _>")]
    old: Vec<Artifact>,
    #[serde(deserialize_with = "review::objects_up_to::<2, _, _>")]
    new: Vec<Artifact>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Review {
    revision: String,
    #[serde(deserialize_with = "review::group")]
    group: Group,
    #[serde(deserialize_with = "review::files::<2, _>")]
    files: Files,
    #[serde(deserialize_with = "review::files::<2, _>")]
    before: Files,
    #[serde(deserialize_with = "review::files::<2, _>")]
    after: Files,
    #[serde(deserialize_with = "review::objects_up_to::<128, _, _>")]
    trusted: Vec<Approval>,
}

fn pom(bytes: &[u8], group: &str, name: &str, version: &str) -> Option<()> {
    if bytes.len() > MAX {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let doc = Document::parse_with_options(
        text,
        ParsingOptions {
            nodes_limit: 32_768,
            ..Default::default()
        },
    )
    .ok()?;
    let project = doc.root_element();
    let ns = "http://maven.apache.org/POM/4.0.0";
    if !project.has_tag_name((ns, "project")) {
        return None;
    }
    for (key, expected) in [
        ("modelVersion", "4.0.0"),
        ("groupId", group),
        ("artifactId", name),
        ("version", version),
    ] {
        let mut parts = project
            .children()
            .filter(|n| n.is_element() && n.tag_name().name() == key);
        let element = parts.next()?;
        if parts.next().is_some()
            || !element.has_tag_name((ns, key))
            || element.children().count() != 1
            || element.text() != Some(expected)
        {
            return None;
        }
    }
    Some(())
}

impl Artifact {
    fn verify(&self, package: &str, version: &str, budget: &mut usize) -> Option<&str> {
        *budget = budget.checked_sub(self.data_base64.len())?;
        let (group, name) = package.split_once(':')?;
        let kind = self.filename.strip_prefix(&format!("{name}-{version}."))?;
        match kind {
            "jar"
                if super::graph::archive_sha256(&self.data_base64, b"PK\x03\x04", &self.sha256) => {
            }
            "pom" if self.data_base64.len() <= MAX.div_ceil(3) * 4 => {
                let bytes = STANDARD.decode(&self.data_base64).ok()?;
                if sha(&bytes) != self.sha256 {
                    return None;
                }
                pom(&bytes, group, name, version)?;
            }
            _ => return None,
        }
        Some(kind)
    }
}

fn matches(files: &Files, hashes: &Files) -> bool {
    files.len() == 2
        && hashes.len() == 2
        && files
            .iter()
            .all(|(name, body)| hashes.get(name) == Some(&sha(body.as_bytes())))
}

fn propose(req: &Review) -> Option<Files> {
    let source = req.files.get(XML)?;
    let catalog = req.files.get(CATALOG)?;
    if source.len() > 4 * MAX
        || catalog.len() > MAX
        || !matches(&req.files, &req.before)
        || !(1..=128).contains(&req.trusted.len())
        || req.trusted.len() != req.group.updates.len()
    {
        return None;
    }
    let parsed = toml_edit::ImDocument::parse(catalog.as_str()).ok()?;
    let entries = parsed.get("libraries")?.as_table()?;
    let deps = providers::extract(CATALOG, catalog).ok()?;
    if entries.len() != deps.len()
        || deps.iter().map(|d| &d.name).collect::<BTreeSet<_>>().len() != entries.len()
    {
        return None;
    }
    let mut records = metadata(source)?;
    let mut trusted: BTreeMap<_, _> = req
        .trusted
        .iter()
        .map(|r| (r.package.as_str(), r))
        .collect();
    let mut budget = 12 * MAX;
    let mut changes = Vec::new();
    for update in &req.group.updates {
        let dep = &update.dep;
        let name = dep.name.as_str();
        let record = records.remove(name)?;
        let approval = trusted.remove(name)?;
        if dep.file != CATALOG
            || dep.manager != "gradle"
            || dep.datasource != "maven"
            || source[record.version.clone()] != dep.current
            || stable(&dep.current)? >= stable(&update.next)?
            || approval.old.len() != 2
            || approval.new.len() != 2
            || record.files.len() != 2
        {
            return None;
        }
        changes.push((record.version, update.next.as_str()));
        let mut kinds = BTreeSet::new();
        for (old, new) in approval.old.iter().zip(&approval.new) {
            let entry = record.files.get(&old.filename)?;
            let kind = old.verify(name, &dep.current, &mut budget)?;
            if !kinds.insert(kind)
                || new.verify(name, &update.next, &mut budget)? != kind
                || source[entry.digest.clone()] != old.sha256
                || new.sha256 == old.sha256
            {
                return None;
            }
            if let Some(span) = &entry.origin {
                changes.push((span.clone(), "Renovo"));
            }
            changes.push((entry.filename.clone(), new.filename.as_str()));
            changes.push((entry.digest.clone(), new.sha256.as_str()));
        }
    }
    changes.sort_unstable_by_key(|(span, _)| span.start);
    let mut xml = String::with_capacity(source.len());
    let mut cursor = 0;
    for (span, value) in changes {
        xml.push_str(source.get(cursor..span.start)?);
        xml.push_str(value);
        cursor = span.end;
    }
    xml.push_str(source.get(cursor..)?);
    if xml.len() > 4 * MAX {
        return None;
    }
    metadata(&xml)?;
    let mut patch = publish::reconstruct(
        &req.group,
        &Files::from([(CATALOG.into(), catalog.clone())]),
    )
    .ok()?;
    patch.insert(XML.into(), xml);
    matches(&patch, &req.after).then_some(patch)
}

/// Sealed exact reviewed catalog/verification metadata pair. Generic
/// manifest patches cannot construct this independently checked receipt.
pub(crate) struct GradleProposal {
    originals: Files,
    changes: Files,
}

impl GradleProposal {
    pub(crate) fn originals(&self) -> &Files {
        &self.originals
    }
    pub(crate) fn changes(&self) -> &Files {
        &self.changes
    }
}

fn checked_proposal(bytes: &[u8], name: &str, base: &str) -> Result<GradleProposal, &'static str> {
    if bytes.len() > 16 * MAX
        || name.trim().is_empty()
        || !matches!(base.len(), 40 | 64)
        || !base
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        || base.bytes().all(|b| b == b'0')
    {
        return Err(BAD);
    }
    let req: Review = crate::unique_json::from_object(bytes).map_err(|_| BAD)?;
    if req.revision != base || req.group.name != name {
        return Err(BAD);
    }
    let patch = propose(&req).ok_or(BAD)?;
    Ok(GradleProposal {
        originals: req.files,
        changes: patch,
    })
}

pub(crate) fn checked(
    bytes: &[u8],
    name: &str,
    base: &str,
) -> Result<(Files, Files), &'static str> {
    let proposal = checked_proposal(bytes, name, base)?;
    Ok((proposal.originals, proposal.changes))
}

/// Read-only candidate inspection with the same independent exact
/// catalog and verification artifact receipt, not remote authority.
pub fn stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "Gradle reviewed local stage check failed";
    let proposal = checked_proposal(input, name, base)?;
    let files = crate::git::check_gradle_stage(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    if files != 2 {
        return Err(ERROR);
    }
    Ok(
        serde_json::json!({"files":files,"tree":tree,"commit":commit,"revision":base,
                         "reviewed_only":true,"remote_stage":false}),
    )
}

/// Restore only the exact withdrawn locally reviewed catalog/XML pair.
/// The same receipt, known artifact-owner layout and immutable original
/// blobs are rechecked. Neither a solver nor remote stage is authorized.
pub fn restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    const ERROR: &str = "Gradle verification restoration failed";
    let proposal = checked_proposal(input, name, base)?;
    crate::git::restore_gradle_pair(base, tree, commit, &proposal).map_err(|_| ERROR)?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}
