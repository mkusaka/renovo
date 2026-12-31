//! Explicit, offline whole-workspace proposals. The supervisor supplies the
//! original literal roster and authenticates all inputs at one revision.
use super::{
    Archive, BAD, DEDUPE, Files, Graph, Group, LOCK, Leaf, Leaves, MANIFEST, OPTIONAL, PREFIX,
    RESOLUTION, Release, key, lock_header, lock_records, publish, stable,
};
use crate::lockfile::{parse, shared};
use semver::{Version, VersionReq};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const MARKER: &str = "pnpm-workspace.yaml";
const LIMIT: usize = 1024 * 1024;
type Documents<'a> = BTreeMap<&'a str, (&'a str, Value)>;
type Importers<'a> = BTreeMap<&'a str, Leaves<'a>>;
type RecordKey<'a> = (&'a str, &'a str);
type Records<'a> = BTreeMap<RecordKey<'a>, Leaf<'a>>;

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

// Each distinct package/version record owns its integrity and optional
// status. Importer declarations remain indexed by the bare name.
fn collect<'a>(docs: &'a Documents<'_>) -> Result<(Importers<'a>, Records<'a>), String> {
    let mut names = BTreeMap::new();
    let mut packages = Records::new();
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
            if names.contains_key(name) {
                return Err(BAD.into());
            }
            merge_record(&mut packages, name, leaf);
        }
        importers.insert(dir, dependencies);
    }
    Ok((importers, packages))
}

fn merge_record<'a>(records: &mut Records<'a>, name: &'a str, leaf: Leaf<'a>) {
    let record = records.entry((name, leaf.version)).or_insert(leaf);
    // A snapshot is optional only when every user of this exact record
    // uses the optional section.
    if record.section == OPTIONAL {
        record.section = leaf.section;
    }
}

fn order<'a>(records: &Records<'a>) -> Vec<RecordKey<'a>> {
    let mut keys: Vec<_> = records.keys().copied().collect();
    keys.sort_unstable_by(|(a, av), (b, bv)| {
        a.bytes()
            .chain(*b"@")
            .chain(av.bytes())
            .cmp(b.bytes().chain(*b"@").chain(bv.bytes()))
    });
    keys
}

struct SharedGraph<'a> {
    records: Records<'a>,
    record_order: Vec<RecordKey<'a>>,
    dedupe: bool,
}

impl<'a> SharedGraph<'a> {
    fn capture(mut records: Records<'a>, lock: &'a str) -> Result<Self, String> {
        if records.is_empty() {
            return Err(BAD.into());
        }
        let mut digests = lock
            .lines()
            .filter_map(|row| row.strip_prefix(RESOLUTION)?.strip_suffix('}'));
        let record_order = order(&records);
        for &key in &record_order {
            let (name, version) = key;
            let record = records.get_mut(&key).ok_or(BAD)?;
            let digest = digests.next().ok_or(BAD)?;
            let basename = name.rsplit('/').next().ok_or(BAD)?;
            let resolved = format!("https://registry.npmjs.org/{name}/-/{basename}-{version}.tgz");
            if !crate::lockfile::provenance(&resolved, digest) {
                return Err(BAD.into());
            }
            record.integrity = digest;
        }
        if digests.next().is_some() {
            return Err(BAD.into());
        }
        Ok(Self {
            records,
            record_order,
            dedupe: lock
                .strip_prefix(PREFIX)
                .is_some_and(|s| s.starts_with(DEDUPE)),
        })
    }

    fn render(&self, importers: &Importers<'_>) -> String {
        let mut out = lock_header(self.dedupe);
        for (dir, leaves) in importers {
            Graph::importer(&mut out, dir, leaves);
        }
        lock_records(
            out,
            self.record_order
                .iter()
                .map(|key| (key.0, self.records[key])),
        )
    }
}

pub(crate) fn propose(
    group: &Group,
    snapshot: &Files,
    trusted: &[Release],
    archives: &[Archive],
) -> Result<Files, String> {
    let lock = snapshot.get(LOCK).filter(|s| s.len() <= LIMIT).ok_or(BAD)?;
    let docs = documents(snapshot)?;
    let (mut importers, records) = collect(&docs)?;
    let graph = SharedGraph::capture(records, lock)?;
    if graph.render(&importers) != *lock {
        return Err(BAD.into());
    }
    shared::verify_archives(group, trusted, archives)?;
    let directories = docs
        .iter()
        .map(|(&dir, &(file, _))| (file, dir))
        .collect::<BTreeMap<_, _>>();
    let mut users = BTreeSet::new();
    let mut updates = BTreeMap::<RecordKey<'_>, (&str, &str)>::new();
    let mut integrities: BTreeMap<_, _> = graph
        .records
        .iter()
        .map(|(&key, leaf)| (key, leaf.integrity))
        .collect();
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
        let dir = directories.get(file.as_str()).ok_or(BAD)?;
        let leaf = importers[*dir].get(package.as_str()).ok_or(BAD)?;
        if leaf.link_target.is_some() {
            return Err(BAD.into());
        }
        let key = (package.as_str(), leaf.version);
        let old = graph.records.get(&key).ok_or(BAD)?;
        if stable(version)? <= stable(leaf.version)? || old.integrity == integrity {
            return Err(BAD.into());
        }
        // An already installed target must agree with the independent
        // receipt. Never rewrite the integrity of an unchanged record.
        let target = (version.as_str(), integrity.as_str());
        if integrities
            .insert((package.as_str(), target.0), target.1)
            .is_some_and(|previous| previous != target.1)
            || updates
                .insert(key, target)
                .is_some_and(|previous| previous != target)
            || !users.insert((file.as_str(), package.as_str()))
        {
            return Err(BAD.into());
        }
    }
    let mut patch = publish::reconstruct(group, snapshot)?;
    let mut remaining = LIMIT;
    let mut records = Records::new();
    for (dir, dependencies) in &mut importers {
        let (file, original) = &docs[dir];
        let mut expected = None;
        for (&name, leaf) in dependencies.iter_mut() {
            if leaf.link_target.is_some() {
                continue;
            }
            // Moving an exact record still requires all its users. Users
            // of another installed version are independent and untouched.
            if let Some(&(next, _)) = updates.get(&(name, leaf.version)) {
                if !users.remove(&(*file, name)) {
                    return Err(BAD.into());
                }
                expected.get_or_insert_with(|| original.clone())[leaf.section][name] = next.into();
                leaf.version = next;
            }
            let mut record = *leaf;
            record.integrity = *integrities.get(&(name, leaf.version)).ok_or(BAD)?;
            merge_record(&mut records, name, record);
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
    let next_lock = SharedGraph {
        record_order: order(&records),
        records,
        dedupe: graph.dedupe,
    }
    .render(&importers);
    if !users.is_empty() || next_lock.len() > LIMIT {
        return Err(BAD.into());
    }
    patch.insert(LOCK.to_owned(), next_lock);
    Ok(patch)
}
