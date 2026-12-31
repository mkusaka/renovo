//! Offline structural audit of the single-root Bun text lock v2 subset.
//! Optional package records remain in the graph regardless of host platform.
pub mod leaf;
pub mod mirror;
use super::{package_name, parse};
use semver::{Version, VersionReq};
use serde::Serialize;
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Read,
};

type Object = Map<String, Value>;
const BAD: &str = "invalid or unsupported Bun graph";

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Report {
    pub schema: u8,
    pub direct: usize,
    pub root_peers: usize,
    pub records: usize,
    pub nested: usize,
    pub edges: usize,
    pub optional_edges: usize,
    pub peer_edges: usize,
    pub absent_optional_peers: usize,
    pub install_script_flags: usize,
    pub sha512_fields: usize,
}

// Permit a trailing comma after a complete JSON value. All other syntax
// and duplicate-key checks stay in the shared strict JSON decoder.
fn document(text: &str) -> Option<Value> {
    let mut raw = text.as_bytes().to_vec();
    let mut string = false;
    let mut escape = false;
    let mut prev = None;
    for i in 0..raw.len() {
        let b = raw[i];
        if string {
            if escape {
                escape = false
            } else if b == b'\\' {
                escape = true
            } else if b == b'"' {
                string = false;
                prev = Some(i)
            }
            continue;
        }
        if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
            continue;
        }
        if b == b',' && prev.is_none_or(|j| matches!(raw[j], b'[' | b'{' | b',' | b':')) {
            return None;
        }
        if b == b'"' {
            string = true;
        }
        if matches!(b, b'}' | b']')
            && let Some(j) = prev
            && raw[j] == b','
        {
            raw[j] = b' ';
        }
        prev = Some(i);
    }
    parse(std::str::from_utf8(&raw).ok()?).ok()
}

fn stable(pin: &str) -> Option<Version> {
    let v = Version::parse(pin).ok()?;
    (v.pre.is_empty() && v.build.is_empty()).then_some(v)
}

// Only the observed stable npm subset. Check every OR arm even when the
// first arm matches, and validate absent optional peer syntax as well.
fn matches_range(pin: &str, v: Option<&Version>) -> Option<bool> {
    if pin == "*" {
        return Some(true);
    }
    if pin.len() > 128 {
        return None;
    }
    let mut matched = false;
    for arm in pin.split(" || ") {
        if let Some(ver) = stable(arm) {
            matched |= v == Some(&ver);
            continue;
        }
        let valid = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit() || c == b'.');
        let req = if let Some(s) = arm.strip_prefix(">=") {
            let mut parts = s.split(" <");
            if !valid(parts.next()?)
                || parts.next().is_some_and(|x| !valid(x))
                || parts.next().is_some()
            {
                return None;
            }
            VersionReq::parse(&arm.replace(" <", ", <")).ok()?
        } else if arm.bytes().all(|c| c.is_ascii_digit()) && !arm.is_empty()
            || arm.strip_prefix(['^', '~']).is_some_and(valid)
        {
            VersionReq::parse(arm).ok()?
        } else {
            return None;
        };
        matched |= v.is_some_and(|x| req.matches(x));
    }
    Some(matched)
}

fn optional_peers(data: &Object) -> Option<BTreeSet<&str>> {
    let mut names = BTreeSet::new();
    if let Some(entries) = data.get("optionalPeers") {
        for item in entries.as_array()? {
            let name = item.as_str()?;
            if !data
                .get("peerDependencies")?
                .as_object()?
                .contains_key(name)
                || !names.insert(name)
            {
                return None;
            }
        }
    }
    Some(names)
}

fn roots<'a>(manifest: &Value, root: &'a Object) -> Option<Vec<&'a str>> {
    let fields = manifest.as_object()?;
    if fields.keys().any(|k| {
        !matches!(
            k.as_str(),
            "name"
                | "version"
                | "private"
                | "description"
                | "type"
                | "author"
                | "license"
                | "repository"
                | "files"
                | "keywords"
                | "engines"
                | "scripts"
                | "pi"
                | "bin"
                | "os"
                | "packageManager"
                | "dependencies"
                | "devDependencies"
                | "peerDependencies"
                | "peerDependenciesMeta"
        )
    }) || root.keys().any(|k| {
        !matches!(
            k.as_str(),
            "name" | "dependencies" | "devDependencies" | "peerDependencies" | "optionalPeers"
        )
    }) || !package_name(root.get("name")?.as_str()?)
        || root.get("name") != fields.get("name")
    {
        return None;
    }
    if let Some(tool) = fields.get("packageManager") {
        stable(tool.as_str()?.strip_prefix("bun@")?)?;
    }
    let mut keys = BTreeSet::new();
    for section in ["dependencies", "devDependencies", "peerDependencies"] {
        if root.get(section) != fields.get(section) {
            return None;
        }
        if let Some(entries) = root.get(section) {
            for (name, pin) in entries.as_object()? {
                if !package_name(name) {
                    return None;
                }
                if section == "peerDependencies" {
                    if pin != "*" || !root.get("devDependencies")?.as_object()?.contains_key(name) {
                        return None;
                    }
                } else if !keys.insert(name.as_str()) {
                    return None;
                }
            }
        }
    }
    let mut expected = BTreeSet::new();
    if let Some(meta) = fields.get("peerDependenciesMeta") {
        for (name, flag) in meta.as_object()? {
            let field = flag.as_object()?;
            if field.len() != 1 || field.get("optional")?.as_bool() != Some(true) {
                return None;
            }
            expected.insert(name.as_str());
        }
    }
    if optional_peers(root)? != expected || keys.is_empty() || keys.len() > 4096 {
        return None;
    }
    Some(keys.into_iter().collect())
}

struct Record<'a> {
    parent: &'a str,
    version: Version,
    fields: &'a Object,
}

fn records(packages: &Object) -> Option<BTreeMap<&str, Record<'_>>> {
    let mut result = BTreeMap::new();
    let mut identities = BTreeMap::new();
    for (key, raw) in packages {
        let [id, origin, meta, integrity] = raw.as_array()?.as_slice() else {
            return None;
        };
        let (name, version) = id.as_str()?.rsplit_once('@')?;
        if !package_name(name)
            || origin != ""
            || key.len() > 1024
            || key.matches('/').count() > 15
            || identities
                .insert(id.as_str()?, raw)
                .is_some_and(|prev| prev != raw)
        {
            return None;
        }
        let parent = if name == key {
            ""
        } else {
            key.strip_suffix(name)?
                .strip_suffix('/')
                .filter(|s| !s.is_empty() && packages.contains_key(*s))?
        };
        let fields = meta.as_object()?;
        for (k, v) in fields {
            match k.as_str() {
                "dependencies" | "optionalDependencies" | "peerDependencies" | "optionalPeers" => {}
                "bin" if v.as_object()?.values().all(Value::is_string) => {}
                "os" | "cpu" | "libc" if v.is_string() => {}
                "hasInstallScript" if v.is_boolean() => {}
                _ => return None,
            }
        }
        let encoded = integrity.as_str()?.strip_prefix("sha512-")?;
        let mut buf = [0; 64];
        use base64::{Engine, engine::general_purpose::STANDARD};
        if STANDARD.decode_slice(encoded, &mut buf).ok()? != 64 {
            return None;
        }
        result.insert(
            key.as_str(),
            Record {
                parent,
                version: stable(version)?,
                fields,
            },
        );
    }
    Some(result)
}

fn resolve<'a>(
    lookup: &BTreeMap<&'a str, Record<'a>>,
    mut scope: &'a str,
    name: &str,
) -> Option<&'a str> {
    while !scope.is_empty() {
        if let Some((&key, _)) = lookup.get_key_value(format!("{scope}/{name}").as_str()) {
            return Some(key);
        }
        scope = lookup.get(scope)?.parent;
    }
    lookup.get_key_value(name).map(|(&key, _)| key)
}

fn audit(manifest: &Value, lock: &Value) -> Option<Report> {
    let data = lock.as_object()?;
    if data.len() != 4
        || data.get("lockfileVersion")?.as_u64() != Some(2)
        || data.get("configVersion")?.as_u64() != Some(1)
    {
        return None;
    }
    let workspaces = data.get("workspaces")?.as_object()?;
    let packages = data.get("packages")?.as_object()?;
    if workspaces.len() != 1 || packages.len() > 16384 {
        return None;
    }
    let root = workspaces.get("")?.as_object()?;
    let mut todo = roots(manifest, root)?;
    let registry = records(packages)?;
    for &name in &todo {
        let pin = root
            .get("dependencies")
            .and_then(|s| s.get(name))
            .or_else(|| root.get("devDependencies")?.get(name))?;
        if !matches_range(pin.as_str()?, Some(&registry.get(name)?.version))? {
            return None;
        }
    }
    let mut report = Report {
        schema: 1,
        direct: todo.len(),
        root_peers: root
            .get("peerDependencies")
            .and_then(Value::as_object)
            .map_or(0, Object::len),
        records: registry.len(),
        nested: 0,
        edges: 0,
        optional_edges: 0,
        peer_edges: 0,
        absent_optional_peers: 0,
        install_script_flags: 0,
        sha512_fields: registry.len(),
    };
    let mut seen = BTreeSet::new();
    while let Some(key) = todo.pop() {
        if !seen.insert(key) {
            continue;
        }
        let entry = registry.get(key)?;
        let data = entry.fields;
        report.nested += usize::from(!entry.parent.is_empty());
        report.install_script_flags +=
            usize::from(data.get("hasInstallScript").is_some_and(|v| v == true));
        let optional = optional_peers(data)?;
        let mut names = BTreeSet::new();
        for kind in ["dependencies", "optionalDependencies", "peerDependencies"] {
            let Some(group) = data.get(kind) else {
                continue;
            };
            for (name, range) in group.as_object()? {
                if !package_name(name)
                    || !names.insert(name)
                    || report.edges + report.optional_edges + report.peer_edges >= 65536
                {
                    return None;
                }
                let peer = kind == "peerDependencies";
                match kind {
                    "dependencies" => report.edges += 1,
                    "optionalDependencies" => report.optional_edges += 1,
                    _ => report.peer_edges += 1,
                }
                let scope = if peer { entry.parent } else { key };
                let target = resolve(&registry, scope, name);
                let matched = matches_range(
                    range.as_str()?,
                    target.and_then(|k| registry.get(k)).map(|e| &e.version),
                )?;
                match target {
                    Some(k) if matched => todo.push(k),
                    None if peer && optional.contains(name.as_str()) => {
                        report.absent_optional_peers += 1
                    }
                    _ => return None,
                }
            }
        }
    }
    (seen.len() == registry.len()).then_some(report)
}

pub fn verify(manifest: &str, lock: &str) -> Result<Report, &'static str> {
    if manifest.len() > 1024 * 1024 || lock.len() > 8 * 1024 * 1024 {
        return Err(BAD);
    }
    audit(
        &parse(manifest).map_err(|_| BAD)?,
        &document(lock).ok_or(BAD)?,
    )
    .ok_or(BAD)
}
pub fn read_report(input: impl Read) -> Result<Report, &'static str> {
    let (manifest, lock) = super::graph::read(input).ok_or(BAD)?;
    verify(&manifest, &lock)
}
