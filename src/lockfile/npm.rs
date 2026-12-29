//! Single-root, flat npm v3 graphs with unchanged dependency edges.
use super::{batch::Release, package_name, parse, provenance, yarn::permits};
use crate::{Group, publish};
use semver::Version;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
};
const BAD: &str = "invalid or unsupported npm graph";
const MANIFEST: &str = "package.json";
const LOCK: &str = "package-lock.json";
type Files = BTreeMap<String, String>;
fn stable(value: &str) -> Option<Version> {
    let version = Version::parse(value).ok()?;
    (version.pre.is_empty() && version.build.is_empty()).then_some(version)
}

fn graph(manifest: &Value, lock: &Value) -> Option<Value> {
    if !manifest.is_object()
        || lock["lockfileVersion"] != 3
        || lock["requires"] != true
        || lock.as_object()?.keys().any(|k| {
            !matches!(
                k.as_str(),
                "version" | "name" | "packages" | "requires" | "lockfileVersion"
            )
        })
        || [
            "overrides",
            "workspaces",
            "optionalDependencies",
            "peerDependencies",
            "peerDependenciesMeta",
            "bundleDependencies",
            "bundledDependencies",
        ]
        .iter()
        .any(|k| manifest.get(*k).is_some())
        || manifest
            .get("packageManager")
            .is_some_and(|m| !m.as_str().is_some_and(|s| s.starts_with("npm@")))
    {
        return None;
    }
    let packages = lock["packages"].as_object()?;
    if !(2..=16385).contains(&packages.len()) {
        return None;
    }
    let root = packages.get("")?;
    if root.as_object()?.keys().any(|k| {
        !matches!(
            k.as_str(),
            "name"
                | "version"
                | "license"
                | "engines"
                | "dependencies"
                | "devDependencies"
                | "bin"
                | "funding"
        )
    }) || ["name", "version"]
        .iter()
        .any(|key| manifest.get(*key) != lock.get(*key) || manifest.get(*key) != root.get(*key))
        || ["dependencies", "devDependencies"]
            .iter()
            .any(|key| manifest.get(*key) != root.get(*key))
    {
        return None;
    }
    let mut versions = BTreeMap::new();
    for (path, node) in packages {
        if path.is_empty() {
            continue;
        }
        let name = path.strip_prefix("node_modules/")?;
        let version = node["version"].as_str()?;
        let resolved = node["resolved"].as_str()?;
        let basename = name.rsplit('/').next()?;
        if !package_name(name)
            || resolved != format!("https://registry.npmjs.org/{name}/-/{basename}-{version}.tgz")
            || !provenance(resolved, node["integrity"].as_str()?)
            || node.as_object()?.keys().any(|k| {
                !matches!(
                    k.as_str(),
                    "version"
                        | "resolved"
                        | "integrity"
                        | "license"
                        | "engines"
                        | "dependencies"
                        | "dev"
                        | "funding"
                        | "bin"
                )
            })
            || node.get("dev").is_some_and(|v| v != true)
        {
            return None;
        }
        versions.insert(name, stable(version)?);
    }
    let mut roots = BTreeSet::new();
    let mut visited = BTreeSet::new();
    let mut queue = vec![root];
    let mut edges = 0;
    while let Some(node) = queue.pop() {
        let is_root = std::ptr::eq(root, node);
        for section in ["dependencies", "devDependencies"] {
            let Some(decls) = node.get(section) else {
                continue;
            };
            for (name, spec) in decls.as_object()? {
                if !permits(spec.as_str()?, versions.get(name.as_str())?) {
                    return None;
                }
                if is_root {
                    if !roots.insert(name) {
                        return None;
                    }
                } else {
                    edges += 1;
                }
                if visited.insert(name) {
                    queue.push(packages.get(&format!("node_modules/{name}"))?);
                }
            }
        }
    }
    if visited.len() != versions.len() {
        return None;
    }
    Some(json!({"schema":1,"records":versions.len(),"direct":roots.len(),"edges":edges}))
}
pub fn read_report(input: impl Read) -> Result<Value, &'static str> {
    let (manifest, lock) = super::graph::read(input).ok_or(BAD)?;
    graph(
        &parse(&manifest).map_err(|_| BAD)?,
        &parse(&lock).map_err(|_| BAD)?,
    )
    .ok_or(BAD)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Evidence {
    node: Value,
    script_free: bool,
    tgz_base64: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    package: String,
    old: Evidence,
    new: Evidence,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    revision: String,
    files: Files,
    group: Group,
    trusted: Vec<Approval>,
}
fn propose(req: &Request) -> Option<Files> {
    let mut old = parse(req.files.get(MANIFEST)?).ok()?;
    let mut lock = parse(req.files.get(LOCK)?).ok()?;
    graph(&old, &lock)?;
    let mut approvals: BTreeMap<_, _> = req
        .trusted
        .iter()
        .map(|pair| (pair.package.as_str(), pair))
        .collect();
    if req.files.len() != 2
        || !(1..=256).contains(&req.trusted.len())
        || req.trusted.len() != req.group.updates.len()
    {
        return None;
    }
    let mut specs = BTreeMap::new();
    let mut releases = Vec::new();
    let mut remaining = 12 * 1024 * 1024usize;
    for update in &req.group.updates {
        let dep = &update.dep;
        let name = dep.name.as_str();
        let pair = approvals.remove(name)?;
        let section = ["dependencies", "devDependencies"]
            .into_iter()
            .find(|s| old[*s][name] == dep.current)?;
        let target = &mut lock["packages"][format!("node_modules/{name}")];
        let from = dep.current.trim_start_matches(['^', '~']);
        let next = update.next.trim_start_matches(['^', '~']);
        if dep.manager != "npm"
            || dep.datasource != "npm"
            || dep.file != MANIFEST
            || dep.current.strip_suffix(from)? != update.next.strip_suffix(next)?
            || dep.current.len() - from.len() > 1
            || stable(from)? >= stable(next)?
            || stable(target["version"].as_str()?)? >= stable(next)?
            || pair.old.node != *target
            || pair.new.node["version"] != next
            || pair.old.node["integrity"] == pair.new.node["integrity"]
        {
            return None;
        }
        for evidence in [&pair.old, &pair.new] {
            remaining = remaining.checked_sub(evidence.tgz_base64.len())?;
            if !evidence.script_free {
                return None;
            }
            super::shared::verify_archive(
                &evidence.tgz_base64,
                evidence.node["integrity"].as_str()?,
            )
            .ok()?;
        }
        for field in ["version", "resolved", "integrity"] {
            target[field] = pair.new.node[field].clone();
        }
        if *target != pair.new.node {
            return None;
        }
        releases.push(Release::Npm {
            file: MANIFEST.into(),
            package: name.into(),
            version: next.into(),
            resolved: target["resolved"].as_str()?.into(),
            integrity: target["integrity"].as_str()?.into(),
        });
        specs.insert(name, update.next.as_str());
        old[section][name] = update.next.as_str().into();
        lock["packages"][""][section][name] = update.next.as_str().into();
    }
    graph(&old, &lock)?;
    let mut patch = publish::reconstruct(&req.group, &req.files).ok()?;
    patch.extend(super::native::npm_specs(&req.files, &releases, Some(&specs)).ok()?);
    if parse(patch.get(MANIFEST)?).ok()? != old || parse(patch.get(LOCK)?).ok()? != lock {
        return None;
    }
    Some(patch)
}
pub(crate) fn checked(
    bytes: &[u8],
    name: &str,
    base: &str,
) -> Result<(Files, Files), &'static str> {
    if bytes.len() > 16 * 1024 * 1024
        || name.trim().is_empty()
        || !matches!(base.len(), 40 | 64)
        || base.bytes().all(|b| b == b'0')
        || !base
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err(BAD);
    }
    let super::Strict(raw) = serde_json::from_slice(bytes).map_err(|_| BAD)?;
    let req: Request = serde_json::from_value(raw).map_err(|_| BAD)?;
    if req.revision != base || req.group.name != name {
        return Err(BAD);
    }
    let patch = propose(&req).ok_or(BAD)?;
    Ok((req.files, patch))
}
