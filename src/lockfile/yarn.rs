//! Read-only structural consistency check for a bounded Yarn Classic v1 graph.
//! Registry locators and digest fields are claims, never archive verification.
pub mod dedupe;
pub mod leaf;
pub(crate) mod original_range;
pub mod pins;
pub(crate) mod workspace;
use super::{package_name, parse};
use base64::{Engine, engine::general_purpose::STANDARD};
use semver::Version;
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
};

const BAD: &str = "invalid or unsupported Yarn Classic graph";
type Selector<'a> = (&'a str, &'a str);

#[derive(Serialize, Debug, PartialEq, Eq)]
pub struct Report {
    pub schema: u8,
    pub direct: usize,
    pub wildcard_peers: usize,
    pub records: usize,
    pub selectors: usize,
    pub edges: usize,
    pub sha512_fields: usize,
    pub legacy_sha1_fields: usize,
}

fn quoted(text: &str) -> Option<&str> {
    text.strip_prefix('"')?.strip_suffix('"')
}

fn version(value: &str) -> Option<Version> {
    let v = Version::parse(value).ok()?;
    (v.pre.is_empty() && v.build.is_empty()).then_some(v)
}

pub(super) fn permits(range: &str, locked: &Version) -> bool {
    if range == "*" {
        return true;
    }
    if range.bytes().all(|b| b.is_ascii_digit()) {
        return (range.len() == 1 || !range.starts_with('0')) && range.parse() == Ok(locked.major);
    }
    let Some(floor) = version(range.strip_prefix(['^', '~']).unwrap_or(range)) else {
        return false;
    };
    if !range.starts_with(['^', '~']) {
        return floor == *locked;
    }
    if locked < &floor || locked.major != floor.major {
        return false;
    }
    if range.starts_with('~') {
        return locked.minor == floor.minor;
    }
    floor.major != 0
        || (locked.minor == floor.minor && (floor.minor != 0 || locked.patch == floor.patch))
}

fn package(value: &str) -> Option<&str> {
    let name = quoted(value).unwrap_or(value);
    (package_name(name) && name.starts_with('@') == value.starts_with('"')).then_some(name)
}

fn descriptor(raw: &str) -> Option<Selector<'_>> {
    let value = quoted(raw).unwrap_or(raw);
    let (name, pin) = value.rsplit_once('@')?;
    (package_name(name) && raw.starts_with('"') == name.starts_with('@')).then_some((name, pin))
}

fn provenance(name: &str, number: &str, resolved: &str, integrity: &str) -> Option<bool> {
    let base = name.rsplit('/').next()?;
    let (url, fragment) = resolved.split_once('#')?;
    if url != format!("https://registry.yarnpkg.com/{name}/-/{base}-{number}.tgz")
        || fragment.len() != 40
        || !fragment
            .bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    {
        return None;
    }
    let (algorithm, encoded) = integrity.split_once('-')?;
    let mut decoded = [0u8; 64];
    let len = STANDARD.decode_slice(encoded, &mut decoded).ok()?;
    match (algorithm, len) {
        ("sha512", 64) => Some(true),
        ("sha1", 20)
            if fragment
                .as_bytes()
                .as_chunks::<2>()
                .0
                .iter()
                .zip(decoded)
                .all(|(pair, byte)| {
                    let hex = b"0123456789abcdef";
                    *pair == [hex[(byte >> 4) as usize], hex[(byte & 15) as usize]]
                }) =>
        {
            Some(false)
        }
        _ => None,
    }
}

fn audit(manifest: &serde_json::Value, lock: &str) -> Option<Report> {
    walk(manifest, lock, |_, _, _| {})
}

// The visitor only builds a temporary index. Nothing escapes before the
// complete descriptor graph passes reachability and provenance checks.
pub(super) fn direct_ranges(
    manifest: &str,
    lock: &str,
) -> Option<BTreeMap<String, (String, String)>> {
    if manifest.len() > 1024 * 1024 || lock.len() > 8 * 1024 * 1024 {
        return None;
    }
    let mut labels = BTreeMap::new();
    walk(
        &parse(manifest).ok()?,
        lock,
        |roots, (name, spec), number| {
            if spec.starts_with(['^', '~']) && roots.get(name) == Some(&spec) {
                labels.insert(name.to_owned(), (spec.to_owned(), number.to_owned()));
            }
        },
    )?;
    Some(labels)
}

fn walk(
    manifest: &serde_json::Value,
    lock: &str,
    mut visit: impl FnMut(&BTreeMap<&str, &str>, Selector<'_>, &str),
) -> Option<Report> {
    let fields = manifest.as_object()?;
    if fields.keys().any(|name| {
        !matches!(
            name.as_str(),
            "name"
                | "version"
                | "private"
                | "license"
                | "description"
                | "author"
                | "bugs"
                | "files"
                | "homepage"
                | "main"
                | "prettier"
                | "repository"
                | "scripts"
                | "dependencies"
                | "devDependencies"
                | "peerDependencies"
        )
    }) {
        return None;
    }
    let mut roots = BTreeMap::new();
    for field in ["dependencies", "devDependencies"] {
        if let Some(declarations) = fields.get(field) {
            for (name, range) in declarations.as_object()? {
                if !package_name(name)
                    || roots.len() >= 4096
                    || roots.insert(name.as_str(), range.as_str()?).is_some()
                {
                    return None;
                }
            }
        }
    }
    let mut peers = 0;
    if let Some(declarations) = fields.get("peerDependencies") {
        for (name, pin) in declarations.as_object()? {
            if pin != "*"
                || !fields
                    .get("devDependencies")?
                    .as_object()?
                    .contains_key(name)
            {
                return None;
            }
            peers += 1;
        }
    }
    let mut lines = lock.lines().peekable();
    if roots.is_empty()
        || !lines.next()?.starts_with("# ")
        || lines.next()? != "# yarn lockfile v1"
        || !lines.next()?.is_empty()
    {
        return None;
    }
    let mut selectors = BTreeMap::new();
    let mut identities = BTreeSet::new();
    let mut records = Vec::new();
    let mut sha512 = 0;
    let mut edges = 0;
    while let Some(line) = lines.next() {
        if line.is_empty() {
            continue;
        }
        let header = line.strip_suffix(':')?;
        let number = quoted(lines.next()?.strip_prefix("  version ")?)?;
        let locked = version(number)?;
        let resolved = quoted(lines.next()?.strip_prefix("  resolved ")?)?;
        let integrity = lines.next()?.strip_prefix("  integrity ")?;
        let (name, _) = descriptor(header.split(", ").next()?)?;
        if records.len() >= 16384 || !identities.insert((name, number)) {
            return None;
        }
        sha512 += usize::from(provenance(name, number, resolved, integrity)?);
        for item in header.split(", ") {
            let key = descriptor(item)?;
            if key.0 != name
                || !permits(key.1, &locked)
                || selectors.len() >= 65536
                || selectors.insert(key, records.len()).is_some()
            {
                return None;
            }
            visit(&roots, key, number);
        }
        let mut deps = BTreeMap::new();
        if lines.next_if_eq(&"  dependencies:").is_some() {
            while let Some(line) = lines.next_if(|s| s.starts_with("    ")) {
                let (child, pin) = line[4..].split_once(' ')?;
                if edges >= 65536 || deps.insert(package(child)?, quoted(pin)?).is_some() {
                    return None;
                }
                edges += 1;
            }
            if deps.is_empty() {
                return None;
            }
        }
        if lines.peek().is_some_and(|s| !s.is_empty()) {
            return None;
        }
        records.push(deps);
    }
    // Resolve descriptors separately from records. Multiple descriptors may
    // lead to the same block. Expand its outgoing edges only on the first visit.
    let mut todo = roots.iter().map(|(&n, &v)| (n, v)).collect::<Vec<_>>();
    let mut used = BTreeSet::new();
    let mut expanded = vec![false; records.len()];
    while let Some(key) = todo.pop() {
        if used.insert(key) {
            let idx = *selectors.get(&key)?;
            if !std::mem::replace(&mut expanded[idx], true) {
                todo.extend(records[idx].iter().map(|(&n, &v)| (n, v)));
            }
        }
    }
    if used.len() != selectors.len() {
        return None;
    }
    Some(Report {
        schema: 1,
        direct: roots.len(),
        wildcard_peers: peers,
        records: records.len(),
        selectors: used.len(),
        edges,
        sha512_fields: sha512,
        legacy_sha1_fields: records.len() - sha512,
    })
}

pub fn verify(manifest: &str, lock: &str) -> Result<Report, &'static str> {
    if manifest.len() > 1024 * 1024 || lock.len() > 8 * 1024 * 1024 {
        return Err(BAD);
    }
    audit(&parse(manifest).map_err(|_| BAD)?, lock).ok_or(BAD)
}

pub fn read_report(input: impl Read) -> Result<Report, &'static str> {
    let (manifest, lock) = super::graph::read(input).ok_or(BAD)?;
    verify(&manifest, &lock)
}
