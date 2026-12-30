//! Opt-in, single-root npm workspace admission. This API grants no publication rights.
use super::{batch::Release, exact_version, package_name, parse, provenance};
use crate::{Group, publish};
use semver::Version;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Files = BTreeMap<String, String>;
const INVALID: &str = "unsupported npm workspace";
const MISMATCH: &str = "npm workspace lock does not match the complete plan";
const MAX_MEMBERS: usize = u128::BITS as usize;

/// All fields are supervisor inputs, supplied independently of the worker.
/// Paths are repository-relative manifest paths. Members exclude the root.
/// Snapshot contains exactly those manifests and the single original lock.
pub struct Review<'a> {
    pub root: &'a str,
    pub members: &'a BTreeSet<String>,
    pub snapshot: &'a Files,
    pub revision: &'a str,
}

fn path(path: &str) -> bool {
    path.len() <= 512
        && path.split('/').all(|part| {
            part != "node_modules"
                && part
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_alphanumeric)
                && !part.ends_with('.')
                && part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
        })
}

fn only(value: &Value, fields: &[&str]) -> Result<(), String> {
    if value
        .as_object()
        .is_some_and(|v| v.keys().all(|key| fields.contains(&key.as_str())))
    {
        Ok(())
    } else {
        Err(INVALID.into())
    }
}

fn stable(s: &str) -> Result<Version, String> {
    let v = exact_version(s)?;
    if !v.pre.is_empty() || !v.build.is_empty() {
        return Err(INVALID.into());
    }
    Ok(v)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target<'a> {
    version: &'a str,
    resolved: &'a str,
    integrity: &'a str,
}

fn archive(package: &str, target: Target<'_>) -> Result<(), String> {
    let leaf = package.rsplit('/').next().ok_or(INVALID)?;
    if !package_name(package)
        || !provenance(target.resolved, target.integrity)
        || target.resolved
            != format!(
                "https://registry.npmjs.org/{package}/-/{leaf}-{}.tgz",
                target.version
            )
    {
        return Err("invalid npm workspace provenance".into());
    }
    stable(target.version)?;
    Ok(())
}

struct Approvals<'a> {
    targets: BTreeMap<&'a str, Target<'a>>,
    users: BTreeMap<&'a str, BTreeSet<&'a str>>,
}

fn approvals<'a>(group: &Group, trusted: &'a [Release]) -> Result<Approvals<'a>, String> {
    if !(1..=256).contains(&trusted.len()) || trusted.len() != group.updates.len() {
        return Err(MISMATCH.into());
    }
    let mut targets = BTreeMap::new();
    let mut users = BTreeMap::<&str, BTreeSet<&str>>::new();
    for release in trusted {
        let Release::Npm {
            file,
            package,
            version,
            resolved,
            integrity,
        } = release
        else {
            return Err(MISMATCH.into());
        };
        let target = Target {
            version,
            resolved,
            integrity,
        };
        archive(package, target)?;
        if !users.entry(file).or_default().insert(package)
            || targets
                .insert(package.as_str(), target)
                .is_some_and(|previous| previous != target)
        {
            return Err("conflicting npm workspace approvals".into());
        }
    }
    let mut planned = BTreeSet::new();
    for update in &group.updates {
        let dep = &update.dep;
        if !planned.insert((&dep.file, &dep.name))
            || dep.manager != "npm"
            || dep.datasource != "npm"
            || !users
                .get(dep.file.as_str())
                .is_some_and(|packages| packages.contains(dep.name.as_str()))
            || targets[dep.name.as_str()].version != update.next
        {
            return Err(MISMATCH.into());
        }
    }
    Ok(Approvals { targets, users })
}

fn membership(
    review: &Review<'_>,
    prefix: &str,
    root: &Value,
) -> Result<BTreeMap<String, String>, String> {
    let declaration = &root["workspaces"];
    let paths = match declaration {
        Value::Object(fields) if fields.len() == 1 => declaration["packages"].as_array(),
        _ => declaration.as_array(),
    }
    .ok_or(INVALID)?;
    if root["private"] != true
        || !(1..=MAX_MEMBERS).contains(&paths.len())
        || paths.len() != review.members.len()
        || review.snapshot.len() != paths.len() + 2
    {
        return Err(INVALID.into());
    }
    let mut members = BTreeMap::new();
    for item in paths {
        let dir = item.as_str().ok_or(INVALID)?;
        let file = format!("{prefix}{dir}/package.json");
        if !path(dir)
            || matches!(
                dir.split('/').next(),
                Some("package.json" | "package-lock.json")
            )
            || !review.members.contains(&file)
            || !review.snapshot.contains_key(&file)
            || members.insert(dir.to_owned(), file).is_some()
        {
            return Err("incomplete npm workspace review".into());
        }
    }
    for dir in members.keys() {
        if dir
            .match_indices('/')
            .any(|(i, _)| members.contains_key(&dir[..i]))
        {
            return Err("nested npm workspace".into());
        }
    }
    members.insert(String::new(), review.root.to_owned());
    Ok(members)
}

#[derive(Default)]
struct Graph {
    // Only members are linked. The private root cannot satisfy an edge.
    names: BTreeMap<String, Option<(String, usize)>>,
    // One bit per linked member, one mask per consumer. No root row.
    links: Vec<u128>,
    leaves: BTreeMap<String, String>,
    production: BTreeSet<String>,
}

impl Graph {
    // Repeatedly remove sinks. At most 128 passes over 128 masks,
    // without recursion, reverse adjacency lists or per-edge allocations.
    fn acyclic(links: &[u128]) -> bool {
        let mut done = 0u128;
        loop {
            let prior = done;
            for (index, &dependencies) in links.iter().enumerate() {
                if dependencies & !done == 0 {
                    done |= 1u128 << index;
                }
            }
            if prior == done {
                return done.count_ones() as usize == links.len();
            }
        }
    }

    // Index the declared member nodes only, before walking any edges.
    // Each manifest must still agree with its lock node in member().
    fn index(members: &BTreeMap<String, String>, packages: &Value) -> Result<Self, String> {
        let mut graph = Self {
            links: Vec::with_capacity(members.len().saturating_sub(1)),
            ..Self::default()
        };
        for dir in members.keys() {
            let node = packages.get(dir).ok_or(INVALID)?;
            let name = match node.get("name") {
                Some(value) => value.as_str(),
                None => dir.rsplit('/').next(),
            }
            .ok_or(INVALID)?;
            let version = node["version"].as_str().ok_or(INVALID)?;
            stable(version)?;
            let linked = (!dir.is_empty()).then(|| {
                let index = graph.links.len();
                graph.links.push(0);
                (version.to_owned(), index)
            });
            if !package_name(name) || graph.names.insert(name.to_owned(), linked).is_some() {
                return Err(INVALID.into());
            }
            if !dir.is_empty()
                && packages.get(format!("node_modules/{name}"))
                    != Some(&json!({"resolved":dir,"link":true}))
            {
                return Err("invalid npm workspace link".into());
            }
        }
        Ok(graph)
    }

    fn member(
        &mut self,
        dir: &str,
        file: &str,
        original: &str,
        edited: Option<&String>,
        packages: &mut Value,
        approved: &mut Approvals<'_>,
    ) -> Result<(), String> {
        let mut manifest = parse(original)?;
        only(
            &manifest,
            &[
                "name",
                "version",
                "private",
                "license",
                "description",
                "dependencies",
                "devDependencies",
                "workspaces",
            ],
        )?;
        if (!dir.is_empty() && manifest.get("workspaces").is_some())
            || manifest.get("private").is_some_and(|v| !v.is_boolean())
            || ["license", "description"]
                .iter()
                .any(|key| manifest.get(*key).is_some_and(|v| !v.is_string()))
        {
            return Err(INVALID.into());
        }
        let name = manifest["name"].as_str().ok_or(INVALID)?;
        let node = packages.get_mut(dir).ok_or(INVALID)?;
        only(
            node,
            &[
                "name",
                "version",
                "license",
                "dependencies",
                "devDependencies",
                "workspaces",
            ],
        )?;
        if node
            .get("name")
            .map_or_else(|| dir.rsplit('/').next() != Some(name), |n| n != name)
            || [
                "version",
                "license",
                "workspaces",
                "dependencies",
                "devDependencies",
            ]
            .iter()
            .any(|k| manifest.get(*k) != node.get(*k))
        {
            return Err(MISMATCH.into());
        }
        let consumer = self
            .names
            .get(name)
            .ok_or(INVALID)?
            .as_ref()
            .map(|(_, index)| *index);
        let mut seen = BTreeSet::new();
        for section in ["dependencies", "devDependencies"] {
            let Some(entries) = manifest.get_mut(section) else {
                continue;
            };
            for (package, current) in entries.as_object_mut().ok_or(INVALID)? {
                let old = current.as_str().ok_or(INVALID)?;
                if !package_name(package) || !seen.insert(package.clone()) {
                    return Err(INVALID.into());
                }
                if let Some(Some((local, target))) = self.names.get(package) {
                    // A local edge can use the member version literally or
                    // as its exact caret floor. Never choose another version
                    // from a range or apply this rule to a registry leaf.
                    let floor = old.strip_prefix('^').unwrap_or(old);
                    let version = stable(floor)?;
                    if floor != local
                        || approved.targets.contains_key(package.as_str())
                        || version.major.max(version.minor).max(version.patch) >= 1 << 53
                    {
                        return Err(INVALID.into());
                    }
                    if let Some(index) = consumer {
                        self.links[index] |= 1u128 << target;
                    }
                    continue;
                }
                let version = stable(old)?;
                if self
                    .leaves
                    .insert(package.clone(), old.to_owned())
                    .is_some_and(|prev| prev != old)
                {
                    return Err(INVALID.into());
                }
                if section == "dependencies" {
                    self.production.insert(package.clone());
                }
                if let Some(target) = approved.targets.get(package.as_str()) {
                    if !approved
                        .users
                        .get_mut(file)
                        .is_some_and(|packages| packages.remove(package.as_str()))
                        || stable(target.version)? <= version
                    {
                        return Err("all users must approve the same npm upgrade".into());
                    }
                    *current = target.version.into();
                    node[section][package.as_str()] = target.version.into();
                }
            }
        }
        if manifest != parse(edited.map_or(original, String::as_str))? {
            return Err(MISMATCH.into());
        }
        Ok(())
    }

    fn verify_leaves(self, packages: &mut Value, approved: Approvals<'_>) -> Result<(), String> {
        // Every member has one manifest node and one link, except the root.
        let total = 2 * self.names.len() - 1 + self.leaves.len();
        if !Self::acyclic(&self.links)
            || approved.users.values().any(|packages| !packages.is_empty())
            || packages.as_object().ok_or(INVALID)?.len() != total
        {
            return Err(MISMATCH.into());
        }
        for (name, version) in self.leaves {
            if self.names.contains_key(&name) {
                return Err(INVALID.into());
            }
            let entry = packages
                .get_mut(format!("node_modules/{name}"))
                .ok_or(INVALID)?;
            only(
                entry,
                &["name", "version", "integrity", "resolved", "license", "dev"],
            )?;
            if entry["version"] != version
                || entry.get("name").is_some_and(|n| n != &name)
                || entry.get("license").is_some_and(|v| !v.is_string())
                || entry.get("dev").map_or(Some(false), Value::as_bool)
                    != Some(!self.production.contains(&name))
            {
                return Err(MISMATCH.into());
            }
            archive(
                &name,
                Target {
                    version: &version,
                    resolved: entry["resolved"].as_str().ok_or(INVALID)?,
                    integrity: entry["integrity"].as_str().ok_or(INVALID)?,
                },
            )?;
            if let Some(target) = approved.targets.get(name.as_str()) {
                entry["version"] = target.version.into();
                entry["resolved"] = target.resolved.into();
                entry["integrity"] = target.integrity.into();
            }
        }
        Ok(())
    }
}

/// Compare a single proposed root lock to a reconstruction based exclusively
/// on reviewed files, verified manifest edits and independent per-user receipts.
pub fn validate(
    review: &Review<'_>,
    group: &Group,
    candidates: &Files,
    trusted: &[Release],
    manifests: &publish::VerifiedPatch,
) -> Result<(), String> {
    if review.revision != manifests.revision()
        || !path(review.root)
        || review.root.rsplit('/').next() != Some("package.json")
        || candidates.len() != 1
        || review.snapshot.len() > MAX_MEMBERS + 2
        || review.snapshot.values().map(String::len).sum::<usize>() > 32 * 1024 * 1024
    {
        return Err(INVALID.into());
    }
    let prefix = review.root.strip_suffix("package.json").ok_or(INVALID)?;
    let lock = format!("{prefix}package-lock.json");
    let root = parse(review.snapshot.get(review.root).ok_or(INVALID)?)?;
    let members = membership(review, prefix, &root)?;
    let mut approved = approvals(group, trusted)?;
    if publish::reconstruct(group, review.snapshot)? != *manifests.files() {
        return Err(MISMATCH.into());
    }
    let mut expected = parse(review.snapshot.get(&lock).ok_or(INVALID)?)?;
    only(
        &expected,
        &["name", "version", "lockfileVersion", "requires", "packages"],
    )?;
    if expected["lockfileVersion"].as_u64() != Some(3)
        || expected["requires"] != true
        || expected["name"] != root["name"]
        || expected["version"] != root["version"]
    {
        return Err(INVALID.into());
    }
    let packages = expected
        .get_mut("packages")
        .filter(|p| p.is_object())
        .ok_or(INVALID)?;
    let mut graph = Graph::index(&members, packages)?;
    for (dir, file) in &members {
        graph.member(
            dir,
            file,
            &review.snapshot[file],
            manifests.files().get(file),
            packages,
            &mut approved,
        )?;
    }
    graph.verify_leaves(packages, approved)?;
    if expected != parse(candidates.get(&lock).ok_or(MISMATCH)?)? {
        return Err(MISMATCH.into());
    }
    Ok(())
}

/// One compressed tarball per unique package in the reviewed group.
/// No path, URL, or digest is accepted from this source.
#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Archive {
    pub package: String,
    pub tgz_base64: String,
}

/// Verify local compressed bytes against the same independent npm receipts
/// used by [validate]. This does not unpack files or assess their contents.
pub fn verify_archives(
    group: &Group,
    trusted: &[Release],
    archives: &[Archive],
) -> Result<(), String> {
    const ERROR: &str = "invalid npm workspace archive";
    let mut pending = approvals(group, trusted)?.targets;
    if pending.len() != archives.len() {
        return Err(ERROR.into());
    }
    let mut remaining = 12 * 1024 * 1024usize;
    for archive in archives {
        let target = pending.remove(archive.package.as_str()).ok_or(ERROR)?;
        remaining = remaining
            .checked_sub(archive.tgz_base64.len())
            .ok_or(ERROR)?;
        verify_archive(&archive.tgz_base64, target.integrity)?;
    }
    Ok(())
}

pub(super) fn verify_archive(encoded: &str, integrity: &str) -> Result<(), String> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    use sha2::{Digest, Sha512};

    const ERROR: &str = "invalid npm workspace archive";
    const MAX: usize = 8 * 1024 * 1024;
    if encoded.len() > MAX.div_ceil(3) * 4 {
        return Err(ERROR.into());
    }
    // Each full encoded block maps to 3 KiB. Padding is legal only
    // in the final block. Never allocate a second copy of the tarball.
    let mut buffer = [0; 3072];
    let mut chunks = encoded.as_bytes().chunks(4096).peekable();
    let mut hasher = Sha512::new();
    let mut size = 0;
    while let Some(chunk) = chunks.next() {
        let len = STANDARD
            .decode_slice(chunk, &mut buffer)
            .map_err(|_| ERROR)?;
        if (chunks.peek().is_some() && len != buffer.len())
            || (size == 0 && !buffer[..len].starts_with(&[0x1f, 0x8b, 0x08]))
        {
            return Err(ERROR.into());
        }
        size += len;
        hasher.update(&buffer[..len]);
    }
    if !(1..=MAX).contains(&size) {
        return Err(ERROR.into());
    }
    let digest = hasher.finalize();
    if integrity.strip_prefix("sha512-").ok_or(ERROR)? != STANDARD.encode(digest) {
        return Err(ERROR.into());
    }
    Ok(())
}
