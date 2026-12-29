//! Exact, metadata-free root replacements in a Bun text v2 lock.
use super::{audit, document, parse};
pub use crate::lockfile::leaf::{Evidence, Pair};
use crate::{Group, publish};
use serde_json::Value;
use std::collections::BTreeMap;

type Files = BTreeMap<String, String>;
const BAD: &str = "unsupported Bun leaf transaction";
const MANIFEST: &str = "package.json";
const LOCK: &str = "bun.lock";

fn origin(name: &str, version: &str, url: &str, _: &str) -> bool {
    let base = name.rsplit('/').next().unwrap_or_default();
    url == format!("https://registry.npmjs.org/{name}/-/{base}-{version}.tgz")
}

fn declaration(name: &str, item: &Evidence) -> String {
    format!("        \"{name}\": \"{}\",", item.version)
}

fn record(name: &str, item: &Evidence) -> String {
    format!(
        "    \"{name}\": [\"{name}@{}\", \"\", {{}}, \"{}\"],",
        item.version, item.integrity
    )
}

// Reject any edge naming a target, even when the edge would still be in range
// or be resolved to a nested shadow. No package manager resolution is inferred.
fn replace(lock: &mut Value, source: &str, targets: &BTreeMap<&str, &Pair>) -> Option<String> {
    let packages = lock["packages"].as_object()?;
    for (key, package) in packages {
        let (name, _) = package[0].as_str()?.rsplit_once('@')?;
        if targets.contains_key(name) && name != key {
            return None;
        }
        for section in ["dependencies", "optionalDependencies", "peerDependencies"] {
            if let Some(deps) = package[2].get(section)
                && deps
                    .as_object()?
                    .keys()
                    .any(|k| targets.contains_key(k.as_str()))
            {
                return None;
            }
        }
    }
    let mut rows = BTreeMap::new();
    for (&name, pair) in targets {
        let root = &mut lock["workspaces"][""];
        let section = ["dependencies", "devDependencies"]
            .into_iter()
            .find(|s| root[*s][name] == pair.old.version)?;
        root[section][name] = pair.new.version.as_str().into();
        let package = &mut lock["packages"][name];
        if package[0] != format!("{name}@{}", pair.old.version)
            || !package[2].as_object()?.is_empty()
            || package[3] != pair.old.integrity
        {
            return None;
        }
        package[0] = format!("{name}@{}", pair.new.version).into();
        package[3] = pair.new.integrity.as_str().into();
        rows.insert(declaration(name, &pair.old), declaration(name, &pair.new));
        rows.insert(record(name, &pair.old), record(name, &pair.new));
    }
    let mut output = String::with_capacity(source.len());
    for line in source.lines() {
        if let Some(replacement) = rows.remove(line) {
            output.push_str(&replacement);
        } else {
            output.push_str(line);
        }
        output.push('\n');
    }
    (rows.is_empty() && document(&output).as_ref() == Some(lock)).then_some(output)
}

/// Both trusted receipts must attest default npm origin, no install scripts,
/// dependencies, bins, platform restrictions or other lock metadata.
pub fn propose(group: &Group, snapshot: &Files, trusted: &[Pair]) -> Result<Files, String> {
    let manifest = snapshot.get(MANIFEST).ok_or(BAD)?;
    let source = snapshot.get(LOCK).ok_or(BAD)?;
    if snapshot.len() != 2
        || manifest.len() > 256 * 1024
        || source.len() > 1024 * 1024
        || source.contains('\r')
        || !source.ends_with('\n')
    {
        return Err(BAD.into());
    }
    let mut expected = parse(manifest)?;
    let mut lock = document(source).ok_or(BAD)?;
    let before = audit(&expected, &lock).ok_or(BAD)?;
    if ["scripts", "peerDependencies", "peerDependenciesMeta"]
        .iter()
        .any(|s| expected.get(*s).is_some())
        || before.install_script_flags != 0
        || lock["workspaces"][""].get("optionalPeers").is_some()
    {
        return Err(BAD.into());
    }
    let targets = crate::lockfile::leaf::approvals("bun", group, trusted, &mut expected, origin)?;
    let edited = replace(&mut lock, source, &targets).ok_or(BAD)?;
    let mut patch = publish::reconstruct(group, snapshot).map_err(|_| BAD)?;
    let changed = patch.get(MANIFEST).ok_or(BAD)?;
    if changed.len() > 256 * 1024
        || edited.len() > 1024 * 1024
        || parse(changed)? != expected
        || audit(&expected, &lock) != Some(before)
    {
        return Err(BAD.into());
    }
    patch.insert(LOCK.into(), edited);
    Ok(patch)
}
