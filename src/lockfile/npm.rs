//! Nested npm v3 inspection, locked range floors and flat artifact changes.
pub mod pins;
use super::{batch::Release, package_name, parse, provenance, review, yarn::permits};
use crate::{Group, publish};
use semver::Version;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeMap, io::Read};
const BAD: &str = "invalid or unsupported npm graph";
const MANIFEST: &str = "package.json";
const LOCK: &str = "package-lock.json";
type Files = BTreeMap<String, String>;

// npm's node-semver limits labels to 256 characters and core numbers to
// JavaScript safe integers. All accepted SemVer characters are ASCII.
fn locked_version(value: &str) -> Option<Version> {
    const MAX_SAFE: u64 = (1 << 53) - 1;
    if value.len() > 256 {
        return None;
    }
    let version = Version::parse(value).ok()?;
    (version.major <= MAX_SAFE && version.minor <= MAX_SAFE && version.patch <= MAX_SAFE)
        .then_some(version)
}

fn stable(value: &str) -> Option<Version> {
    let version = locked_version(value)?;
    (version.pre.is_empty() && version.build.is_empty()).then_some(version)
}

// npm's exact and partial bare ranges differ from Cargo's implicit caret.
// Convert only an explicit grammar. Check even unmatched alternatives.
pub(crate) fn range(spec: &str, version: Option<&Version>) -> Option<bool> {
    if spec.is_empty() || spec.len() > 512 {
        return None;
    }
    let mut matched = false;
    for arm in spec.split(" || ") {
        if arm == "*" {
            matched |= version.is_some_and(|v| v.pre.is_empty());
            continue;
        }
        let numeric = |v: &str| !v.is_empty() && v.bytes().all(|c| c.is_ascii_digit() || c == b'.');
        let req = if let Some(from) = arm.strip_prefix(">=") {
            let (lower, upper) = from
                .split_once(" <")
                .map_or((from, None), |(a, b)| (a, Some(b)));
            let lower = lower.strip_prefix(' ').unwrap_or(lower);
            let lower = if let Some(v) = lower.strip_suffix(".x") {
                if !numeric(v) || v.split('.').count() > 2 {
                    return None;
                }
                v
            } else {
                lower
            };
            if !numeric(lower) && Version::parse(lower).is_err() {
                return None;
            }
            if let Some(upper) = upper {
                let upper = upper.strip_prefix(' ').unwrap_or(upper);
                if !numeric(upper) {
                    return None;
                }
                format!(">={lower}, <{upper}")
            } else {
                format!(">={lower}")
            }
        } else if let Some(value) = arm.strip_prefix(['^', '~']) {
            if !numeric(value) && Version::parse(value).is_err() {
                return None;
            }
            arm.to_owned()
        } else if Version::parse(arm).is_ok() {
            format!("={arm}")
        } else if numeric(arm) && arm.split('.').count() < 3 {
            format!("{arm}.*")
        } else {
            let value = arm.strip_suffix(".x")?;
            if !numeric(value) || value.split('.').count() > 2 {
                return None;
            }
            format!("{value}.*")
        };
        if req.contains('+') {
            return None;
        }
        let test = semver::VersionReq::parse(&req).ok()?;
        matched |= version.is_some_and(|v| test.matches(v));
    }
    Some(matched)
}
const MODULE: &str = "/node_modules/";
fn parent(path: &str) -> &str {
    path.rsplit_once(MODULE).map_or("", |(dir, _)| dir)
}

// A local child shadows a compatible ancestor for every edge. Peer
// placement is checked separately so an invalid child never looks absent.
fn resolve(
    records: &[(&str, Version)],
    nested_names: &[&str],
    path: &str,
    name: &str,
    key: &mut String,
) -> Option<usize> {
    // A name with no nested installation cannot be shadowed. Otherwise
    // retain nearest-ancestor resolution, even for incompatible versions.
    let mut dir =
        if path.is_empty() || nested_names.is_empty() || nested_names.binary_search(&name).is_err()
        {
            ""
        } else {
            path
        };
    loop {
        key.clear();
        key.push_str(dir);
        key.push_str(if dir.is_empty() {
            "node_modules/"
        } else {
            MODULE
        });
        key.push_str(name);
        if let Ok(index) = records.binary_search_by(|(entry, _)| (*entry).cmp(key.as_str())) {
            return Some(index);
        }
        if dir.is_empty() {
            return None;
        }
        dir = parent(dir);
    }
}

// Arborist marks a package devOptional when independent dev and optional
// routes reach it, with no production-only route. Artifact reviews use the
// same traversal to prove that exact optional pins have an ordinary owner.
// Each route visits a record at most once after structural verification.
fn validate_routes(
    packages: &serde_json::Map<String, Value>,
    records: &[(&str, Version)],
    nested_names: &[&str],
    scratch: &mut String,
    require_owner: bool,
) -> Option<()> {
    const PROD: u8 = 1;
    const DEV: u8 = 2;
    const OPTIONAL: u8 = 4;
    let mut routes = vec![0u8; records.len()];
    let mut pending = vec![("", PROD)];
    while let Some((path, route)) = pending.pop() {
        let node = packages.get(path)?;
        for kind in [
            "dependencies",
            "devDependencies",
            "optionalDependencies",
            "peerDependencies",
        ] {
            // Optional or peer edges below the project cannot prove
            // ordinary ownership, even when they install a present record.
            if require_owner && !path.is_empty() && kind != "dependencies" {
                continue;
            }
            let Some(declarations) = node.get(kind) else {
                continue;
            };
            for name in declarations.as_object()?.keys() {
                let optional = kind == "optionalDependencies"
                    || (kind == "peerDependencies"
                        && node["peerDependenciesMeta"][name]["optional"] == true);
                let next = if optional {
                    // A path that requires both dev and optional installations
                    // proves neither of the two independent routes.
                    if route == DEV {
                        continue;
                    }
                    OPTIONAL
                } else if kind == "devDependencies" {
                    DEV
                } else {
                    route
                };
                let Some(index) = resolve(records, nested_names, path, name, scratch) else {
                    // The structural pass already checked optional absences.
                    continue;
                };
                if routes[index] & next == 0 {
                    routes[index] |= next;
                    pending.push((records[index].0, next));
                }
            }
        }
    }
    for ((path, _), route) in records.iter().zip(routes) {
        let node = packages.get(*path)?;
        let marked = node.get("devOptional").is_some();
        if require_owner {
            // No development-only intermediate can establish the required
            // production path, even when an optional also reaches it.
            let production = route & PROD != 0;
            if (route & OPTIONAL != 0 && !production)
                || (production
                    && ["dev", "optional", "peer"]
                        .iter()
                        .any(|key| node.get(*key).is_some()))
            {
                return None;
            }
        }
        if marked != (route == (DEV | OPTIONAL)) {
            return None;
        }
    }
    Some(())
}

// Root optionals are observable and may stay untouched by dev-only pins.
// Explicitly bound floors and artifact reviews can retain independently
// owned exact constraints. Automatic lock inference remains narrower.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GraphMode {
    Inspect,
    DevPins,
    Locked,
    BoundFloor,
    Artifact,
}

fn graph(manifest: &Value, lock: &Value, mode: GraphMode) -> Option<Value> {
    let audit = mode != GraphMode::Artifact;
    let optional = match manifest.get("optionalDependencies") {
        Some(value) if mode != GraphMode::Locked => {
            let declarations = value.as_object()?;
            if declarations.len() > 16_384 {
                return None;
            }
            Some(declarations)
        }
        Some(_) => return None,
        None => None,
    };
    // A project can declare peers for its consumers. Development pins
    // preserve these disjoint constraints and all installed records.
    let root_peers = match manifest.get("peerDependencies") {
        Some(value) if matches!(mode, GraphMode::Inspect | GraphMode::DevPins) => {
            let peers = value.as_object()?;
            if !(1..=16_384).contains(&peers.len()) {
                return None;
            }
            if let Some(meta) = manifest.get("peerDependenciesMeta") {
                for name in meta.as_object()?.keys() {
                    if !peers.contains_key(name) {
                        return None;
                    }
                }
            }
            true
        }
        None if manifest.get("peerDependenciesMeta").is_none() => false,
        _ => return None,
    };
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
    // An optional-only install may have just the root package. A required
    // edge to an absent node still fails in the ordinary traversal below.
    let minimum = if root_peers || optional.is_some_and(|items| !items.is_empty()) {
        1
    } else {
        2
    };
    if !(minimum..=16385).contains(&packages.len()) {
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
                | "optionalDependencies"
                | "peerDependencies"
                | "peerDependenciesMeta"
                | "bin"
                | "funding"
        )
    }) || ["name", "version"]
        .iter()
        .any(|key| manifest.get(*key) != lock.get(*key) || manifest.get(*key) != root.get(*key))
        || [
            "dependencies",
            "devDependencies",
            "optionalDependencies",
            "peerDependencies",
            "peerDependenciesMeta",
        ]
        .iter()
        .any(|key| manifest.get(*key) != root.get(*key))
    {
        return None;
    }
    let mut versions = Vec::with_capacity(packages.len() - 1);
    let mut nested_names = Vec::new();
    let mut scripts = 0;
    let mut mixed = 0;
    for (path, node) in packages {
        if path.is_empty() {
            continue;
        }
        let key = path.strip_prefix("node_modules/")?;
        let name = key.rsplit(MODULE).next()?;
        if key != name {
            if !audit
                || path.len() > 2048
                || key.matches(MODULE).count() > 15
                || !packages.contains_key(parent(path))
            {
                return None;
            }
            nested_names.push(name);
        }
        let version = node["version"].as_str()?;
        let resolved = node["resolved"].as_str()?;
        let basename = name.rsplit('/').next()?;
        if !package_name(name)
            || resolved != format!("https://registry.npmjs.org/{name}/-/{basename}-{version}.tgz")
            || !provenance(resolved, node["integrity"].as_str()?)
        {
            return None;
        }
        for (field, value) in node.as_object()? {
            match field.as_str() {
                "version" | "resolved" | "integrity" | "license" | "engines" | "dependencies"
                | "funding" | "bin" => (),
                "dev" if value == true => (),
                "devOptional"
                    if mode == GraphMode::Inspect
                        && value == true
                        && node.get("dev").is_none()
                        && node.get("optional").is_none() =>
                {
                    mixed += 1
                }
                "optionalDependencies" | "peerDependencies" | "peerDependenciesMeta" if audit => (),
                "optional" | "peer" if audit && value == true => (),
                "os" | "cpu" if audit && value.as_array()?.iter().all(Value::is_string) => (),
                "deprecated" if audit && value.is_string() => (),
                "hasInstallScript" if audit && value == true => scripts += 1,
                _ => return None,
            }
        }
        let v = locked_version(version)?;
        if !v.build.is_empty() || (!audit && !v.pre.is_empty()) {
            return None;
        }
        versions.push((path.as_str(), v));
    }
    // One index serves lookup and visitation. Sort even with an insertion-
    // ordered JSON backend. Strict parsing has already rejected duplicate keys.
    versions.sort_unstable_by_key(|entry| entry.0);
    let nested = nested_names.len();
    nested_names.sort_unstable();
    nested_names.dedup();
    let mut visited = vec![false; versions.len()];
    let mut scratch = String::new();
    let mut queue = vec![""];
    let mut require_owner = false;
    let mut edges = 0;
    let mut direct = 0;
    let mut peers = 0;
    let mut absent = 0;
    while let Some(path) = queue.pop() {
        let node = packages.get(path)?;
        if let Some(meta) = node.get("peerDependenciesMeta") {
            for (name, fields) in meta.as_object()? {
                if !package_name(name)
                    || fields.as_object()?.len() != 1
                    || fields["optional"] != true
                {
                    return None;
                }
            }
        }
        let sections = [
            "dependencies",
            "devDependencies",
            "optionalDependencies",
            "peerDependencies",
        ]
        .map(|key| (key, node.get(key)));
        for (position, &(section, declarations)) in sections.iter().enumerate() {
            let Some(decls) = declarations else {
                continue;
            };
            let peer = section == "peerDependencies";
            let reviewed_optional = path.is_empty()
                && section == "optionalDependencies"
                && matches!(mode, GraphMode::Artifact | GraphMode::BoundFloor);
            for (name, spec) in decls.as_object()? {
                if !package_name(name)
                    || sections[..position]
                        .iter()
                        .any(|(_, prior)| prior.is_some_and(|map| map.get(name).is_some()))
                {
                    return None;
                }
                let spec = spec.as_str()?;
                let Some(index) = resolve(&versions, &nested_names, path, name, &mut scratch)
                else {
                    if !audit
                        || reviewed_optional
                        || !(section == "optionalDependencies"
                            || peer && node["peerDependenciesMeta"][name]["optional"] == true)
                    {
                        return None;
                    }
                    range(spec, None)?;
                    absent += 1;
                    continue;
                };
                let (key, version) = &versions[index];
                // Arborist reports PEER LOCAL even for an optional peer and
                // even when another edge legitimately uses the local copy.
                if peer && !path.is_empty() && parent(key) == path {
                    return None;
                }
                if !(if audit {
                    range(spec, Some(version))?
                } else {
                    permits(spec, version)
                }) {
                    return None;
                }
                // A retained root constraint must not make an otherwise
                // unreachable record reachable in either approved mode.
                if reviewed_optional {
                    if stable(spec).as_ref() != Some(version) {
                        return None;
                    }
                    require_owner = true;
                    continue;
                }
                if path.is_empty() {
                    direct += 1;
                } else {
                    edges += 1;
                }
                if peer {
                    peers += 1;
                }
                if !visited[index] {
                    visited[index] = true;
                    queue.push(*key);
                }
            }
        }
    }
    if visited.contains(&false) {
        return None;
    }
    if mixed != 0 || require_owner {
        validate_routes(
            packages,
            &versions,
            &nested_names,
            &mut scratch,
            require_owner,
        )?;
    }
    let mut report = json!({"schema":1,"records":versions.len(),"direct":direct,"edges":edges});
    for (field, n) in [
        ("nested", nested),
        ("dev_optional", mixed),
        ("install_script_flags", scripts),
        ("peer_edges", peers),
        ("absent_optional", absent),
    ] {
        if n != 0 {
            report[field] = n.into();
        }
    }
    Some(report)
}

/// Single-package observation for the planner. Check the complete graph
/// first. A valid transitive or nested installation is never a direct pin.
pub(crate) fn direct_lock(manifest: &str, lock: &str, package: &str) -> Option<(String, Version)> {
    if !package_name(package) {
        return None;
    }
    let manifest = parse(manifest).ok()?;
    let lock = parse(lock).ok()?;
    graph(&manifest, &lock, GraphMode::Locked)?;
    let requirement = match (
        manifest["dependencies"].get(package),
        manifest["devDependencies"].get(package),
    ) {
        (Some(value), None) | (None, Some(value)) => value.as_str()?,
        _ => return None,
    };
    let node = lock["packages"].get(format!("node_modules/{package}"))?;
    Some((requirement.to_owned(), stable(node["version"].as_str()?)?))
}

/// Stable direct ranges for current-release grouping only. Discard the
/// verified graph before returning so nested nodes never enter the index.
pub(crate) struct DirectRanges(BTreeMap<String, (String, String)>);

impl DirectRanges {
    pub(crate) fn pnpm(manifest: &str, lock: &str) -> Option<Self> {
        super::pnpm::pins::direct_ranges(manifest, lock).map(Self)
    }

    pub(crate) fn pnpm_workspace(
        owner: &crate::workspace::Workspace,
        files: &BTreeMap<String, String>,
    ) -> Option<BTreeMap<String, Self>> {
        let mut manifests = BTreeMap::new();
        if owner.manifest.rsplit('/').next() == Some("package.json") {
            manifests.insert(
                ".",
                (
                    owner.manifest.as_str(),
                    files.get(&owner.manifest)?.as_str(),
                ),
            );
        }
        for member in &owner.members {
            let (directory, _) = member.rsplit_once('/')?;
            let importer = if owner.root == "." {
                directory
            } else {
                directory.strip_prefix(&owner.root)?.strip_prefix('/')?
            };
            if manifests
                .insert(importer, (member.as_str(), files.get(member)?.as_str()))
                .is_some()
            {
                return None;
            }
        }
        super::pnpm::pins::workspace_direct_ranges(files.get(&owner.lockfile)?, manifests).map(
            |ranges| {
                ranges
                    .into_iter()
                    .map(|(path, ranges)| (path, Self(ranges)))
                    .collect()
            },
        )
    }

    pub(crate) fn yarn(manifest: &str, lock: &str) -> Option<Self> {
        super::yarn::direct_ranges(manifest, lock).map(Self)
    }

    pub(crate) fn checked(manifest: &str, lock: &str) -> Option<Self> {
        let manifest = parse(manifest).ok()?;
        let lock = parse(lock).ok()?;
        graph(&manifest, &lock, GraphMode::Locked)?;
        let mut ranges = BTreeMap::new();
        for section in ["dependencies", "devDependencies"] {
            let Some(declarations) = manifest.get(section) else {
                continue;
            };
            for (package, value) in declarations.as_object()? {
                let requirement = value.as_str()?;
                let Some(floor) = requirement.strip_prefix(['^', '~']).and_then(stable) else {
                    continue;
                };
                let node = lock["packages"].get(format!("node_modules/{package}"))?;
                let label = node["version"].as_str()?;
                if stable(label).is_some_and(|locked| locked >= floor) {
                    ranges.insert(package.clone(), (requirement.to_owned(), label.to_owned()));
                }
            }
        }
        Some(Self(ranges))
    }

    pub(crate) fn label(&self, package: &str, requirement: &str) -> Option<&str> {
        let (declared, label) = self.0.get(package)?;
        (declared == requirement).then_some(label.as_str())
    }
}

pub fn read_report(input: impl Read) -> Result<Value, &'static str> {
    let (manifest, lock) = super::graph::read(input).ok_or(BAD)?;
    graph(
        &parse(&manifest).map_err(|_| BAD)?,
        &parse(&lock).map_err(|_| BAD)?,
        GraphMode::Inspect,
    )
    .ok_or(BAD)
}

// Package nodes have an open metadata schema. Preserve duplicate-key
// and integer checks at every depth inside this otherwise typed review.
fn strict_node<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Value, D::Error> {
    super::Strict::deserialize(d).map(|node| node.0)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Evidence {
    #[serde(deserialize_with = "strict_node")]
    node: Value,
    script_free: bool,
    tgz_base64: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    package: String,
    #[serde(deserialize_with = "crate::unique_json::object")]
    old: Evidence,
    #[serde(deserialize_with = "crate::unique_json::object")]
    new: Evidence,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    revision: String,
    #[serde(deserialize_with = "review::files::<2, _>")]
    files: Files,
    #[serde(deserialize_with = "review::group")]
    group: Group,
    #[serde(deserialize_with = "review::objects")]
    trusted: Vec<Approval>,
    locked_only: Option<review::Object<Binding>>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    #[serde(deserialize_with = "review::files::<2, _>")]
    before: Files,
    #[serde(deserialize_with = "review::files::<2, _>")]
    after: Files,
}

fn bound(files: &Files, digests: &Files) -> bool {
    use sha2::{Digest, Sha256};
    files.len() == 2
        && digests.len() == 2
        && files.iter().all(|(path, body)| {
            digests
                .get(path)
                .is_some_and(|digest| digest == &format!("{:x}", Sha256::digest(body.as_bytes())))
        })
}

// The supervisor authorizes exact input and output bytes. No package node,
// locator, archive digest or resolved edge may change in this mode.
fn raise_locked_floors(req: &Request, binding: &Binding) -> Option<Files> {
    if !req.trusted.is_empty()
        || !(1..=256).contains(&req.group.updates.len())
        || !bound(&req.files, &binding.before)
    {
        return None;
    }
    let mut manifest = parse(req.files.get(MANIFEST)?).ok()?;
    let mut lock = parse(req.files.get(LOCK)?).ok()?;
    let observed = graph(&manifest, &lock, GraphMode::BoundFloor)?;
    let mut specs = BTreeMap::new();
    for update in &req.group.updates {
        let dep = &update.dep;
        let name = dep.name.as_str();
        let prefix = dep.current.chars().next()?;
        if dep.manager != "npm"
            || dep.datasource != "npm"
            || dep.file != MANIFEST
            || !matches!(prefix, '^' | '~')
            || specs.insert(name, update.next.as_str()).is_some()
        {
            return None;
        }
        let section = ["dependencies", "devDependencies"]
            .into_iter()
            .find(|key| manifest[*key][name] == dep.current)?;
        let target = update.next.strip_prefix(prefix)?;
        if stable(dep.current.strip_prefix(prefix)?)? >= stable(target)?
            || lock["packages"][format!("node_modules/{name}")]["version"] != target
        {
            return None;
        }
        manifest[section][name] = update.next.as_str().into();
        lock["packages"][""][section][name] = update.next.as_str().into();
    }
    let mut patch = publish::reconstruct(&req.group, &req.files).ok()?;
    patch.insert(
        LOCK.into(),
        super::native::npm_floors(req.files.get(LOCK)?, &specs).ok()?,
    );
    if !bound(&patch, &binding.after)
        || parse(patch.get(MANIFEST)?).ok()? != manifest
        || parse(patch.get(LOCK)?).ok()? != lock
        || graph(&manifest, &lock, GraphMode::BoundFloor)? != observed
    {
        return None;
    }
    Some(patch)
}

fn propose(req: &Request) -> Option<Files> {
    if let Some(review::Object(binding)) = &req.locked_only {
        return raise_locked_floors(req, binding);
    }
    artifact_update(req, false)
}

// A lock-only review is distinct from a locked floor. The selected release
// must advance the installed record within the unchanged direct declaration.
fn artifact_update(req: &Request, lock_only: bool) -> Option<Files> {
    let mut old = parse(req.files.get(MANIFEST)?).ok()?;
    let mut lock = parse(req.files.get(LOCK)?).ok()?;
    let observed = graph(&old, &lock, GraphMode::Artifact)?;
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
        let next_version = stable(next)?;
        let installed = stable(target["version"].as_str()?)?;
        let transition = if lock_only {
            dep.current.starts_with(['^', '~'])
                && dep.current.len() - from.len() == 1
                && stable(from).is_some()
                && update.next == next
                && permits(&dep.current, &installed)
                && permits(&dep.current, &next_version)
        } else {
            dep.current.strip_suffix(from)? == update.next.strip_suffix(next)?
                && dep.current.len() - from.len() <= 1
                && stable(from)? < next_version
        };
        if dep.manager != "npm"
            || dep.datasource != "npm"
            || dep.file != MANIFEST
            || !transition
            || installed >= next_version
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
        if !lock_only {
            specs.insert(name, update.next.as_str());
            old[section][name] = update.next.as_str().into();
            lock["packages"][""][section][name] = update.next.as_str().into();
        }
    }
    let after = graph(&old, &lock, GraphMode::Artifact)?;
    if lock_only {
        // Verify every selected record and all old edges against the new
        // resolution. Return just the changed lock, never a manifest patch.
        if after != observed {
            return None;
        }
        let patch = super::native::npm_lock_only(&req.files, &releases).ok()?;
        if patch.len() != 1 || parse(patch.get(LOCK)?).ok()? != lock {
            return None;
        }
        return Some(patch);
    }
    let mut patch = publish::reconstruct(&req.group, &req.files).ok()?;
    patch.extend(super::native::npm_specs(&req.files, &releases, Some(&specs)).ok()?);
    if parse(patch.get(MANIFEST)?).ok()? != old || parse(patch.get(LOCK)?).ok()? != lock {
        return None;
    }
    Some(patch)
}
fn check_request(bytes: &[u8], name: &str, base: &str) -> Result<Request, &'static str> {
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
    let req: Request = crate::unique_json::from_object(bytes).map_err(|_| BAD)?;
    if req.revision != base || req.group.name != name {
        return Err(BAD);
    }
    Ok(req)
}

pub(crate) fn checked(
    bytes: &[u8],
    name: &str,
    base: &str,
) -> Result<(Files, Files), &'static str> {
    let req = check_request(bytes, name, base)?;
    let patch = propose(&req).ok_or(BAD)?;
    Ok((req.files, patch))
}

/// Produce reviewed lock-only candidate bytes; no branch or worker grant.
pub fn review_lock_only(bytes: &[u8], name: &str, base: &str) -> Result<Files, &'static str> {
    let req = check_request(bytes, name, base)?;
    if req.locked_only.is_some() {
        return Err(BAD);
    }
    artifact_update(&req, true).ok_or(BAD)
}

/// Sealed local-only proposal includes the unchanged manifest in both
/// rosters, even though the existing read-only preview emits only the lock.
pub(crate) struct LockOnlyProposal {
    originals: Files,
    changes: Files,
}

impl LockOnlyProposal {
    pub(crate) fn originals(&self) -> &Files {
        &self.originals
    }
    pub(crate) fn changes(&self) -> &Files {
        &self.changes
    }
}

fn lock_only_proposal(
    bytes: &[u8],
    name: &str,
    base: &str,
) -> Result<LockOnlyProposal, &'static str> {
    let req = check_request(bytes, name, base)?;
    if req.locked_only.is_some() {
        return Err(BAD);
    }
    let mut changes = artifact_update(&req, true).ok_or(BAD)?;
    if changes.len() != 1
        || changes
            .get(LOCK)
            .is_none_or(|lock| req.files.get(LOCK) == Some(lock))
    {
        return Err(BAD);
    }
    changes.insert(MANIFEST.into(), req.files.get(MANIFEST).ok_or(BAD)?.clone());
    Ok(LockOnlyProposal {
        originals: req.files,
        changes,
    })
}

pub fn branch_lock_only(
    bytes: &[u8],
    name: &str,
    base: &str,
) -> Result<crate::git::Published, &'static str> {
    let proposal = lock_only_proposal(bytes, name, base)?;
    crate::git::create_npm_lock_only_branch(base, &proposal)
        .map_err(|_| "npm lock-only publication failed")
}

pub fn stage_check_lock_only(
    bytes: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    let proposal = lock_only_proposal(bytes, name, base)?;
    let files = crate::git::check_npm_lock_only_stage(base, tree, commit, &proposal)
        .map_err(|_| "reviewed local candidate mismatch")?;
    Ok(
        json!({"files":files,"revision":base,"tree":tree,"commit":commit,"publication_authorized":false}),
    )
}

pub fn restore_lock_only(
    bytes: &[u8],
    name: &str,
    base: &str,
    tree: &str,
    commit: &str,
) -> Result<Value, &'static str> {
    let proposal = lock_only_proposal(bytes, name, base)?;
    crate::git::restore_npm_lock_only(base, tree, commit, &proposal)
        .map_err(|_| "reviewed local candidate mismatch")?;
    Ok(json!({"restored":true,"commit":commit}))
}

#[cfg(test)]
mod observation {
    use super::*;

    fn inputs() -> (String, String) {
        let fixture: Value =
            serde_json::from_str(include_str!("../../tests/support/npm_graph.json")).unwrap();
        let files = &fixture["request"]["files"];
        (
            files[MANIFEST].as_str().unwrap().into(),
            files[LOCK].as_str().unwrap().into(),
        )
    }

    #[test]
    fn dev_optional_requires_both_routes_and_never_approves_an_edit() {
        let (manifest, lock) = inputs();
        let manifest = parse(&manifest).unwrap();
        let mut lock = parse(&lock).unwrap();
        let packages = &mut lock["packages"];
        let alpha = &mut packages["node_modules/alpha"];
        alpha["optionalDependencies"] = alpha
            .as_object_mut()
            .unwrap()
            .remove("dependencies")
            .unwrap();
        for name in ["middle", "foundation"] {
            packages[format!("node_modules/{name}")]["devOptional"] = true.into();
        }
        let inspect = |lock: &Value| graph(&manifest, lock, GraphMode::Inspect);
        assert_eq!(inspect(&lock).unwrap()["dev_optional"], 2);
        for mode in [
            GraphMode::DevPins,
            GraphMode::Locked,
            GraphMode::BoundFloor,
            GraphMode::Artifact,
        ] {
            assert!(graph(&manifest, &lock, mode).is_none());
        }
        for (field, value) in [
            ("dev", json!(true)),
            ("optional", json!(true)),
            ("devOptional", json!(false)),
            ("devOptional", json!("true")),
        ] {
            let mut bad = lock.clone();
            bad["packages"]["node_modules/middle"][field] = value;
            assert!(inspect(&bad).is_none());
        }
        let mut chained = lock.clone();
        chained["packages"]["node_modules/foundation"]["dependencies"] = json!({"middle":"1"});
        assert_eq!(inspect(&chained).unwrap()["dev_optional"], 2);
        // A production-only route dominates, even if it is discovered last.
        chained["packages"]["node_modules/alpha"]["dependencies"] = json!({"foundation":"1"});
        assert!(inspect(&chained).is_none());
        let node = &mut lock["packages"]["node_modules/widget"];
        node["optionalDependencies"] = node
            .as_object_mut()
            .unwrap()
            .remove("dependencies")
            .unwrap();
        assert!(inspect(&lock).is_none());
    }

    #[test]
    fn project_peers_may_survive_pins_but_never_authorize_a_floor_or_artifact() {
        let (manifest, lock) = inputs();
        let mut manifest = parse(&manifest).unwrap();
        let mut lock = parse(&lock).unwrap();
        manifest["peerDependencies"] = json!({"middle":"^1"});
        lock["packages"][""]["peerDependencies"] = manifest["peerDependencies"].clone();
        for mode in [GraphMode::Inspect, GraphMode::DevPins] {
            assert!(graph(&manifest, &lock, mode).is_some());
        }
        for mode in [
            GraphMode::Locked,
            GraphMode::BoundFloor,
            GraphMode::Artifact,
        ] {
            assert!(graph(&manifest, &lock, mode).is_none());
        }
    }

    #[test]
    fn missing_root_optionals_are_never_planner_or_artifact_evidence() {
        let (manifest, lock) = inputs();
        let mut manifest = parse(&manifest).unwrap();
        let mut lock = parse(&lock).unwrap();
        manifest["optionalDependencies"] = json!({"addon":"^1"});
        lock["packages"][""]["optionalDependencies"] = manifest["optionalDependencies"].clone();
        for mode in [GraphMode::Inspect, GraphMode::DevPins] {
            assert!(graph(&manifest, &lock, mode).is_some());
        }
        for mode in [GraphMode::Locked, GraphMode::Artifact] {
            assert!(graph(&manifest, &lock, mode).is_none());
        }
        let manifest = manifest.to_string();
        let lock = lock.to_string();
        assert!(direct_lock(&manifest, &lock, "alpha").is_none());
        assert!(DirectRanges::checked(&manifest, &lock).is_none());
    }

    #[test]
    fn optional_constraints_cannot_supply_ownership_for_artifact_updates() {
        let (manifest, lock) = inputs();
        let mut manifest = parse(&manifest).unwrap();
        let mut lock = parse(&lock).unwrap();
        manifest["optionalDependencies"] = json!({"middle":"1.0.0"});
        lock["packages"][""]["optionalDependencies"] = manifest["optionalDependencies"].clone();
        assert!(graph(&manifest, &lock, GraphMode::Artifact).is_some());
        assert!(graph(&manifest, &lock, GraphMode::Locked).is_none());

        // The installed development package still depends on middle. Its
        // requirement cannot stand in for a production owner's constraint.
        for owner in ["alpha", "widget"] {
            lock["packages"][format!("node_modules/{owner}")]["dependencies"] = json!({});
            assert!(graph(&manifest, &lock, GraphMode::Inspect).is_some());
            assert!(graph(&manifest, &lock, GraphMode::Artifact).is_none());
        }
    }

    #[test]
    fn optional_transitive_cycles_cannot_authorize_themselves_through_dev_edges() {
        let (manifest, lock) = inputs();
        let mut manifest = parse(&manifest).unwrap();
        let mut lock = parse(&lock).unwrap();
        manifest["optionalDependencies"] = json!({"middle":"1.0.0","foundation":"1.0.0"});
        lock["packages"][""]["optionalDependencies"] = manifest["optionalDependencies"].clone();
        lock["packages"]["node_modules/foundation"]["dependencies"] = json!({"middle":"1"});
        assert!(graph(&manifest, &lock, GraphMode::Artifact).is_some());
        lock["packages"]["node_modules/alpha"]["dependencies"] = json!({});
        assert!(graph(&manifest, &lock, GraphMode::Inspect).is_some());
        assert!(graph(&manifest, &lock, GraphMode::Artifact).is_none());
    }

    #[test]
    fn approved_floor_requires_an_ordinary_path_even_if_peer_or_optional_edges_resolve() {
        let (manifest, lock) = inputs();
        let mut manifest = parse(&manifest).unwrap();
        let mut lock = parse(&lock).unwrap();
        manifest["optionalDependencies"] = json!({"foundation":"1.0.0"});
        lock["packages"][""]["optionalDependencies"] = manifest["optionalDependencies"].clone();
        assert!(graph(&manifest, &lock, GraphMode::BoundFloor).is_some());
        assert!(graph(&manifest, &lock, GraphMode::Locked).is_none());
        for kind in ["peerDependencies", "optionalDependencies"] {
            let mut changed = lock.clone();
            let middle = &mut changed["packages"]["node_modules/middle"];
            middle[kind] = middle
                .as_object_mut()
                .unwrap()
                .remove("dependencies")
                .unwrap();
            assert!(graph(&manifest, &changed, GraphMode::Inspect).is_some());
            assert!(graph(&manifest, &changed, GraphMode::BoundFloor).is_none());
        }
    }

    #[test]
    fn npm_lock_numbers_fit_the_reference_runtime() {
        for (value, accepted) in [
            ("9007199254740991.0.0", true),
            ("9007199254740992.0.0", false),
            ("1.9007199254740991.0", true),
            ("1.9007199254740992.0", false),
            ("1.0.9007199254740991", true),
            ("1.0.9007199254740992", false),
        ] {
            assert_eq!(stable(value).is_some(), accepted, "{value}");
        }
        let mut label = format!("1.0.1-{}", "a".repeat(250));
        assert!(locked_version(&label).is_some());
        label.push('a');
        assert!(locked_version(&label).is_none());
    }

    #[test]
    fn direct_observation_needs_a_unique_declaration_and_a_stable_root_pin() {
        let (manifest, lock) = inputs();
        for (name, req) in [("alpha", "^1.0.0"), ("widget", "1.0.1")] {
            assert_eq!(
                direct_lock(&manifest, &lock, name),
                Some((req.into(), Version::new(1, 0, 1)))
            );
        }
        for name in [
            "middle",
            "foundation",
            "alpha/node_modules/middle",
            "missing",
        ] {
            assert!(direct_lock(&manifest, &lock, name).is_none());
        }
        let duplicate = |s: &str| s.replace("\"widget\":", "\"alpha\": \"^1.0.0\", \"widget\":");
        assert!(direct_lock(&duplicate(&manifest), &duplicate(&lock), "alpha").is_none());
        let pre = |value: &str| {
            value
                .replace("1.0.1", "1.0.1-beta.1")
                .replace("^1.0.0", "^1.0.1-beta.1")
        };
        let mut beta_lock = parse(&lock).unwrap();
        let mut beta_manifest = parse(&manifest).unwrap();
        for root in [&mut beta_manifest, &mut beta_lock["packages"][""]] {
            root["dependencies"]["alpha"] = pre("^1.0.0").into();
        }
        let alpha = &mut beta_lock["packages"]["node_modules/alpha"];
        for key in ["resolved", "version"] {
            alpha[key] = pre(alpha[key].as_str().unwrap()).into();
        }
        assert!(graph(&beta_manifest, &beta_lock, GraphMode::Locked).is_some());
        assert!(direct_lock(&beta_manifest.to_string(), &beta_lock.to_string(), "alpha").is_none());
    }

    #[test]
    fn direct_observation_holds_stale_duplicate_and_unrelated_graph_errors() {
        let (manifest, lock) = inputs();
        for damaged in [
            lock.replace("probe", "other"),
            lock.replacen('{', "{\"packages\":{},", 1),
            lock.replace("foundation-1.0.0.tgz", "foundation-2.0.0.tgz"),
        ] {
            assert!(direct_lock(&manifest, &damaged, "alpha").is_none());
        }
        let duplicate = manifest.replacen('{', "{\"dependencies\":{},", 1);
        assert!(direct_lock(&duplicate, &lock, "alpha").is_none());
    }
}
