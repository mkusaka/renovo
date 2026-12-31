//! Explicit, offline whole-workspace proposals. The supervisor supplies the
//! original literal roster and authenticates all inputs at one revision.
use super::{
    Archive, BAD, Files, Graph, Group, LOCK, Leaves, MANIFEST, Release, key, publish, stable,
};
use crate::lockfile::{parse, shared};
use semver::{Version, VersionReq};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const MARKER: &str = "pnpm-workspace.yaml";
const LIMIT: usize = 1024 * 1024;
type Documents<'a> = BTreeMap<&'a str, (&'a str, Value)>;
type Importers<'a> = BTreeMap<&'a str, Leaves<'a>>;

// Accept the same three literal list layouts observed during workspace
// discovery. Split only on exact separators. The shared literal parser
// rejects embedded newlines, commas, escapes and surrounding whitespace.
fn roster(marker: &str) -> Option<impl Iterator<Item = &str>> {
    let marker = marker.strip_suffix('\n').unwrap_or(marker);
    let (items, separator) = if let Some(items) = marker.strip_prefix("packages:\n  - ") {
        (items, "\n  - ")
    } else if let Some(items) = marker.strip_prefix("packages:\n- ") {
        (items, "\n- ")
    } else {
        let items = marker.strip_prefix("packages: [")?.strip_suffix(']')?;
        (items.strip_suffix(',').unwrap_or(items), ", ")
    };
    Some(items.split(separator))
}

fn documents(files: &Files) -> Result<Documents<'_>, String> {
    let marker = files.get(MARKER).ok_or(BAD)?;
    if marker.len() > 64 * 1024 || marker.contains('\r') {
        return Err(BAD.into());
    }
    let mut remaining = LIMIT;
    let mut read = |file: &str| {
        let text = files.get(file).ok_or(BAD)?;
        remaining = remaining.checked_sub(text.len()).ok_or(BAD)?;
        if text.len() > 256 * 1024 {
            return Err(BAD.into());
        }
        parse(text)
    };
    let mut docs = BTreeMap::new();
    if files.contains_key(MANIFEST) {
        docs.insert(".", (MANIFEST, read(MANIFEST)?));
    }
    let roots = docs.len();
    for item in roster(marker).ok_or(BAD)? {
        let dir = crate::workspace::pnpm_member_literal(item).ok_or(BAD)?;
        if docs.len() - roots >= 64
            || dir.len() > 499
            || dir
                .split('/')
                .any(|part| !key(part) || part.starts_with('@') || part.ends_with('.'))
        {
            return Err(BAD.into());
        }
        let (file, _) = files
            .get_key_value(&format!("{dir}/{MANIFEST}"))
            .ok_or(BAD)?;
        if docs.insert(dir, (file, read(file)?)).is_some() {
            return Err(BAD.into());
        }
    }
    if docs.len() == roots || files.len() != docs.len() + 2 {
        return Err(BAD.into());
    }
    Ok(docs)
}

// Both endpoints are canonical directories in the verified roster. Compute
// the POSIX path from their components, never from a supplied link string.
pub(super) fn link_parts<'a>(from: &'a str, target: &'a str) -> impl Iterator<Item = &'a str> {
    let mut from = from.split('/').filter(|&part| part != ".").peekable();
    let mut to = target.split('/').filter(|&part| part != ".").peekable();
    while from.peek().is_some() && from.peek() == to.peek() {
        from.next();
        to.next();
    }
    from.map(|_| "..").chain(to)
}

pub(super) fn link_version(from: &str, target: &str) -> String {
    let mut link = String::from("link:");
    for (index, part) in link_parts(from, target).enumerate() {
        if index > 0 {
            link.push('/');
        }
        link.push_str(part);
    }
    link
}

// Shorthands select the local package. A qualified reference must match
// its declared version. A bare version is exact in npm's range grammar.
fn matches_workspace(range: &str, version: &Version) -> bool {
    if matches!(range, "*" | "^" | "~") {
        return true;
    }
    if let Some(floor) = range.strip_prefix(['^', '~']) {
        stable(floor).is_ok() && VersionReq::parse(range).is_ok_and(|req| req.matches(version))
    } else {
        stable(range).is_ok_and(|exact| &exact == version)
    }
}

// There is exactly one version and one integrity field per external
// package, even when different importers use different dependency sections.
fn collect<'a>(docs: &'a Documents<'_>) -> Result<(Importers<'a>, Leaves<'a>), String> {
    let mut names = BTreeMap::new();
    let mut packages = Leaves::new();
    let mut importers = Importers::new();
    let mut total = 0;
    for (&dir, (_, manifest)) in docs {
        let name = manifest["name"].as_str().ok_or(BAD)?;
        let version = stable(manifest["version"].as_str().ok_or(BAD)?)?;
        if !key(name)
            || names.insert(name, (dir, version)).is_some()
            || manifest["private"] != true
            || (dir != "." && manifest.get("packageManager").is_some())
        {
            return Err(BAD.into());
        }
    }
    for (&dir, (_, manifest)) in docs {
        let dependencies = Graph::dependencies(manifest, |name, range| {
            let (target, version) = names.get(name)?;
            (*target != dir && matches_workspace(range, version)).then_some(*target)
        })?;
        total += dependencies.len();
        if total > 256 {
            return Err(BAD.into());
        }
        for (&name, &leaf) in &dependencies {
            if leaf.link_target.is_some() {
                continue;
            }
            let record = packages.entry(name).or_insert(leaf);
            if record.version != leaf.version {
                return Err(BAD.into());
            }
            // Keep per-importer roles intact. The shared snapshot is optional
            // only when every importer uses the optional section.
            if record.section == super::OPTIONAL {
                record.section = leaf.section;
            }
        }
        importers.insert(dir, dependencies);
    }
    if names.keys().any(|name| packages.contains_key(name)) {
        return Err(BAD.into());
    }
    Ok((importers, packages))
}

fn render(graph: &Graph<'_>, importers: &Importers<'_>) -> String {
    let mut out = graph.header();
    for (dir, leaves) in importers {
        Graph::importer(&mut out, dir, leaves);
    }
    graph.records(out)
}

pub(crate) fn propose(
    group: &Group,
    snapshot: &Files,
    trusted: &[Release],
    archives: &[Archive],
) -> Result<Files, String> {
    let lock = snapshot.get(LOCK).filter(|s| s.len() <= LIMIT).ok_or(BAD)?;
    let docs = documents(snapshot)?;
    let (mut importers, leaves) = collect(&docs)?;
    let mut graph = Graph::capture(leaves, lock)?;
    if render(&graph, &importers) != *lock {
        return Err(BAD.into());
    }
    shared::verify_archives(group, trusted, archives)?;
    let mut users = BTreeSet::new();
    let mut updated = BTreeSet::new();
    for release in trusted {
        let Release::Npm {
            package,
            file,
            version,
            integrity,
            ..
        } = release
        else {
            return Err(BAD.into());
        };
        users.insert((file.as_str(), package.as_str()));
        // verify_archives requires identical targets for repeated names.
        if updated.insert(package) {
            let leaf = graph.leaves.get_mut(package.as_str()).ok_or(BAD)?;
            if stable(version)? <= stable(leaf.version)? || leaf.integrity == integrity {
                return Err(BAD.into());
            }
            leaf.version = version;
            leaf.integrity = integrity;
        }
    }
    let mut patch = publish::reconstruct(group, snapshot)?;
    let mut remaining = LIMIT;
    for (dir, dependencies) in &mut importers {
        let (file, original) = &docs[dir];
        let mut expected = None;
        for (&name, leaf) in dependencies.iter_mut() {
            if leaf.link_target.is_some() {
                continue;
            }
            let next = graph.leaves[name].version;
            if leaf.version != next {
                if !users.remove(&(*file, name)) {
                    return Err(BAD.into());
                }
                expected.get_or_insert_with(|| original.clone())[leaf.section][name] = next.into();
                leaf.version = next;
            }
        }
        let text = patch.get(*file).unwrap_or(&snapshot[*file]);
        remaining = remaining.checked_sub(text.len()).ok_or(BAD)?;
        if text.len() > 256 * 1024 || patch.contains_key(*file) != expected.is_some() {
            return Err(BAD.into());
        }
        if let Some(expected) = expected {
            // A peer is backed only by the declaration in this importer.
            // Another user's stronger role cannot satisfy its constraint.
            Graph::check_peers(dependencies, &expected)?;
            if parse(text)? != expected {
                return Err(BAD.into());
            }
        }
    }
    let next_lock = render(&graph, &importers);
    if !users.is_empty() || next_lock.len() > LIMIT {
        return Err(BAD.into());
    }
    patch.insert(LOCK.to_owned(), next_lock);
    Ok(patch)
}
