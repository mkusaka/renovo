//! Explicit finite NuGet central-package leaf proposal, schema 2. The
//! versionless project is an unchanged member of the reviewed source roster.
pub mod grouped_package_topology;
pub mod package_graph;
pub mod package_topology;
pub mod project_chain;
pub mod project_fanout;
pub mod project_graph;
pub mod project_package_topology;
pub mod repository;
pub mod roster;
pub mod shared;
use super::{
    Archive, Files, LOCK_LIMIT, LockRow, Ordered, Records, archive_matches, document, framework,
    id, plain_children, scalar, stable, tag, valid_hash,
};
use crate::{Group, providers, unique_json};
use roxmltree::Node;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const PROJECT: &str = "App.csproj";
pub(crate) const PROPS: &str = "Directory.Packages.props";
pub(crate) const LOCK: &str = "packages.lock.json";
const BAD: &str = "invalid NuGet central package transaction";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    package: String,
    version: String,
    content_hash: String,
    leaf: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    revision: String,
    #[serde(deserialize_with = "super::group")]
    group: Group,
    #[serde(deserialize_with = "super::files::<3, _>")]
    files: Files,
    #[serde(deserialize_with = "super::objects")]
    trusted: Vec<Receipt>,
    #[serde(deserialize_with = "super::objects")]
    archives: Vec<Archive>,
}

fn clean(node: Node<'_, '_>, name: &str) -> bool {
    tag(node, name) && node.attributes().len() == 0 && plain_children(node)
}

fn project(source: &str) -> Result<(String, BTreeSet<String>), &'static str> {
    let doc = document(source).map_err(|_| BAD)?;
    let root = doc.root_element();
    if !tag(root, "Project")
        || root.attributes().len() != 1
        || root.attribute("Sdk") != Some("Microsoft.NET.Sdk")
        || !plain_children(root)
    {
        return Err(BAD);
    }
    let mut target = None;
    let mut enabled = false;
    let mut refs = BTreeSet::new();
    let mut folded = BTreeSet::new();
    for child in root.children().filter(Node::is_element) {
        if clean(child, "PropertyGroup") {
            for property in child.children().filter(Node::is_element) {
                let val = scalar(property).map_err(|_| BAD)?;
                if tag(property, "TargetFramework") && target.is_none() && framework(val) {
                    target = Some(val.to_owned());
                } else if tag(property, "RestorePackagesWithLockFile") && val == "true" && !enabled
                {
                    enabled = true;
                } else {
                    return Err(BAD);
                }
            }
        } else if clean(child, "ItemGroup") {
            for item in child.children().filter(Node::is_element) {
                let name = item
                    .attribute("Include")
                    .filter(|name| id(name))
                    .ok_or(BAD)?;
                if !tag(item, "PackageReference")
                    || item.attributes().len() != 1
                    || item.first_child().is_some()
                    || !folded.insert(name.to_ascii_lowercase())
                    || !refs.insert(name.to_owned())
                    || refs.len() > 16
                {
                    return Err(BAD);
                }
            }
        } else {
            return Err(BAD);
        }
    }
    if !enabled || refs.is_empty() {
        return Err(BAD);
    }
    Ok((target.ok_or(BAD)?, refs))
}

fn central(
    source: &str,
    refs: &BTreeSet<String>,
) -> Result<BTreeMap<String, String>, &'static str> {
    let doc = document(source).map_err(|_| BAD)?;
    let root = doc.root_element();
    if !clean(root, "Project") {
        return Err(BAD);
    }
    let mut enabled = false;
    let mut versions = BTreeMap::new();
    for child in root.children().filter(Node::is_element) {
        if clean(child, "PropertyGroup") {
            for property in child.children().filter(Node::is_element) {
                if enabled
                    || !tag(property, "ManagePackageVersionsCentrally")
                    || scalar(property).map_err(|_| BAD)? != "true"
                {
                    return Err(BAD);
                }
                enabled = true;
            }
        } else if clean(child, "ItemGroup") {
            for item in child.children().filter(Node::is_element) {
                let name = item
                    .attribute("Include")
                    .filter(|name| refs.contains(*name))
                    .ok_or(BAD)?;
                let v = item.attribute_node("Version").ok_or(BAD)?;
                if !tag(item, "PackageVersion")
                    || item.attributes().len() != 2
                    || item.first_child().is_some()
                    || v.namespace().is_some()
                    || &source[v.range_value()] != v.value()
                    || stable(v.value()).is_err()
                    || versions
                        .insert(name.to_owned(), v.value().to_owned())
                        .is_some()
                {
                    return Err(BAD);
                }
            }
        } else {
            return Err(BAD);
        }
    }
    if !enabled || versions.len() != refs.len() {
        return Err(BAD);
    }
    Ok(versions)
}

fn render(framework: &str, records: &Records) -> Result<String, &'static str> {
    #[derive(Serialize)]
    struct Lock<'a> {
        version: u8,
        dependencies: BTreeMap<&'a str, Ordered<'a>>,
    }
    let output = serde_json::to_string_pretty(&Lock {
        version: 2,
        dependencies: BTreeMap::from([(framework, Ordered(records))]),
    })
    .map_err(|_| BAD)?;
    if output.len() > LOCK_LIMIT {
        return Err(BAD);
    }
    Ok(output)
}

fn old_records(
    source: &str,
    framework: &str,
    versions: &BTreeMap<String, String>,
) -> Result<Records, &'static str> {
    if source.len() > LOCK_LIMIT {
        return Err(BAD);
    }
    let parsed = super::super::parse(source).map_err(|_| BAD)?;
    let rows = parsed
        .get("dependencies")
        .and_then(|value| value.get(framework))
        .and_then(serde_json::Value::as_object)
        .ok_or(BAD)?;
    if rows.len() != versions.len() {
        return Err(BAD);
    }
    let mut records = Records::new();
    for (name, version) in versions {
        let hash = rows
            .get(name)
            .and_then(|row| row.get("contentHash"))
            .and_then(serde_json::Value::as_str)
            .filter(|hash| valid_hash(hash))
            .ok_or(BAD)?;
        records.insert(
            name.to_ascii_lowercase(),
            (name.clone(), LockRow::new(version, hash.to_owned())),
        );
    }
    // Exact schema-2 whole serialization binds every direct row and rejects
    // unknown fields/frameworks, central transitive records and ordering drift.
    if render(framework, &records)? != source {
        return Err(BAD);
    }
    Ok(records)
}

pub(crate) struct Proposal {
    originals: Files,
    changes: Files,
}
impl Proposal {
    pub(crate) fn originals(&self) -> &Files {
        &self.originals
    }
    pub(crate) fn changes(&self) -> &Files {
        &self.changes
    }
}

fn checked(input: &[u8], name: &str, base: &str) -> Result<Proposal, &'static str> {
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
    let req: Input = unique_json::from_object(input).map_err(|_| BAD)?;
    if req.revision != base
        || req.group.name != name
        || req.group.updates.len() != 1
        || req.files.len() != 3
    {
        return Err(BAD);
    }
    let manifest = req.files.get(PROJECT).ok_or(BAD)?;
    let props = req.files.get(PROPS).ok_or(BAD)?;
    let lock = req.files.get(LOCK).ok_or(BAD)?;
    let (framework, refs) = project(manifest)?;
    let mut versions = central(props, &refs)?;
    let mut records = old_records(lock, &framework, &versions)?;
    let update = &req.group.updates[0];
    let dep = &update.dep;
    if dep.file != PROPS
        || dep.manager != "nuget"
        || dep.datasource != "nuget"
        || versions.get(&dep.name) != Some(&dep.current)
        || stable(&update.next).map_err(|_| BAD)? <= stable(&dep.current).map_err(|_| BAD)?
    {
        return Err(BAD);
    }
    let mut expected = BTreeMap::new();
    for (name, version) in &versions {
        let (_, row) = records.get(&name.to_ascii_lowercase()).ok_or(BAD)?;
        expected.insert(
            (name.as_str(), version.as_str()),
            Some(row.content_hash.as_str()),
        );
    }
    expected.insert((dep.name.as_str(), update.next.as_str()), None);
    if req.trusted.len() != expected.len() || req.archives.len() != expected.len() {
        return Err(BAD);
    }
    let mut archives = BTreeMap::new();
    for archive in &req.archives {
        if archives
            .insert(
                (archive.package.as_str(), archive.version.as_str()),
                archive,
            )
            .is_some()
        {
            return Err(BAD);
        }
    }
    let mut new_hash = None;
    for receipt in &req.trusted {
        let key = (receipt.package.as_str(), receipt.version.as_str());
        let prior = expected.remove(&key).ok_or(BAD)?;
        let archive = archives.remove(&key).ok_or(BAD)?;
        if !receipt.leaf
            || !valid_hash(&receipt.content_hash)
            || prior.is_some_and(|old| old != receipt.content_hash)
            || !archive_matches(&archive.nupkg_base64, &receipt.content_hash)
        {
            return Err(BAD);
        }
        if prior.is_none() {
            new_hash = Some(receipt.content_hash.clone());
        }
    }
    if !expected.is_empty() || !archives.is_empty() {
        return Err(BAD);
    }
    let (_, row) = records.get_mut(&dep.name.to_ascii_lowercase()).ok_or(BAD)?;
    let hash = new_hash.ok_or(BAD)?;
    if row.content_hash == hash {
        return Err(BAD);
    }
    *row = LockRow::new(&update.next, hash);
    versions.insert(dep.name.clone(), update.next.clone());
    let edited = providers::edit(props, update).map_err(|_| BAD)?;
    if central(&edited, &refs)? != versions {
        return Err(BAD);
    }
    Ok(Proposal {
        originals: req.files,
        changes: Files::from([
            (PROPS.to_owned(), edited),
            (LOCK.to_owned(), render(&framework, &records)?),
        ]),
    })
}

pub fn verify(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    serde_json::to_value(checked(input, name, base)?.changes).map_err(|_| BAD)
}
pub fn branch(input: &[u8], name: &str, base: &str) -> Result<serde_json::Value, &'static str> {
    let proposal = checked(input, name, base)?;
    serde_json::to_value(
        crate::git::create_nuget_cpm_branch(base, &proposal)
            .map_err(|_| "NuGet central package branch publication failed")?,
    )
    .map_err(|_| BAD)
}
pub fn stage_check(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    let proposal = checked(input, name, base)?;
    let files = crate::git::check_nuget_cpm_stage(base, tree, commit, &proposal)
        .map_err(|_| "NuGet central package reviewed local stage check failed")?;
    Ok(
        serde_json::json!({"files":files,"tree":tree,"commit":commit,"revision":base,"reviewed_only":true,"remote_stage":false}),
    )
}
pub fn restore(
    input: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<serde_json::Value, &'static str> {
    let proposal = checked(input, name, base)?;
    crate::git::restore_nuget_cpm(base, tree, commit, &proposal)
        .map_err(|_| "NuGet central package restoration failed")?;
    Ok(serde_json::json!({"restored":true,"commit":commit}))
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str =
        include_str!("../../../fixtures/nuget-cpm-source/sdk-10.0.405.reference.json");

    #[test]
    fn exact_central_source_and_old_schema_two_rows() {
        let fixture = serde_json::from_str::<serde_json::Value>(FIXTURE).unwrap();
        for label in ["before", "after"] {
            let files = &fixture[label];
            let project_source = files[PROJECT].as_str().unwrap();
            let props = files[PROPS].as_str().unwrap();
            let source = files[LOCK].as_str().unwrap();
            let (framework, refs) = project(project_source).unwrap();
            let versions = central(props, &refs).unwrap();
            let records = old_records(source, &framework, &versions).unwrap();
            assert_eq!(render(&framework, &records).unwrap(), source);
            assert!(
                old_records(
                    &source.replace("\"version\": 2", "\"version\": 1"),
                    &framework,
                    &versions
                )
                .is_err()
            );
            assert!(
                project(&project_source.replace(
                    "Include=\"Demo.Leaf\"",
                    "Include=\"Demo.Leaf\" Version=\"1.0.0\""
                ))
                .is_err()
            );
            assert!(central(&props.replace("Include=\"aa\"", "Include=\"AA\""), &refs).is_err());
        }
    }
}
