//! Bind an offline Cargo result to its root and the requested direct crates.
//! Full graph verification and independent checksums remain publication gates.
use crate::{
    Update,
    lockfile::cargo::{SOURCE, checksum},
};
use semver::{Version, VersionReq};
use std::collections::BTreeMap;
use toml_edit::ImDocument;

struct Target<'a> {
    requirement: VersionReq,
    edge: Option<&'a str>,
    resolved: bool,
}

fn requirement(update: &Update) -> Option<VersionReq> {
    // The editor preserves the existing operator when an update supplies
    // only the new digits. Bare Cargo versions have implicit caret semantics.
    let current = &update.dep.current;
    let next = &update.next;
    if current.starts_with(['=', '~', '^']) && !next.starts_with(&current[..1]) {
        VersionReq::parse(&format!("{}{next}", &current[..1])).ok()
    } else {
        VersionReq::parse(next).ok()
    }
}

fn binds(content: &str, manifest: &str, updates: &[Update]) -> Option<()> {
    let source = ImDocument::parse(manifest).ok()?;
    let project = source.get("package")?.as_table()?;
    let root = project.get("name")?.as_str()?;
    let version = match project.get("version") {
        Some(value) => value.as_str()?,
        None => "0.0.0",
    };
    let mut targets = BTreeMap::new();
    for update in updates {
        let name = update.dep.name.as_str();
        let target = Target {
            requirement: requirement(update)?,
            edge: None,
            resolved: false,
        };
        if name == root || targets.insert(name, target).is_some() {
            return None;
        }
    }

    let lock = ImDocument::parse(content).ok()?;
    if !matches!(lock.get("version")?.as_integer()?, 3 | 4) {
        return None;
    }
    let packages = lock.get("package")?.as_array_of_tables()?;
    let mut roots = packages
        .iter()
        .filter(|p| p.get("name").and_then(|n| n.as_str()) == Some(root));
    let package = roots.next()?;
    if roots.next().is_some()
        || package.get("version")?.as_str()? != version
        || package.contains_key("source")
        || package.contains_key("checksum")
    {
        return None;
    }
    // A version-qualified edge permits unrelated transitive versions.
    // Unqualified edges must identify a unique matching package.
    for edge in package.get("dependencies")?.as_array()? {
        let text = edge.as_str()?;
        let (name, id) = match text.split_once(' ') {
            Some((_, "")) => return None,
            Some(pair) => pair,
            None => (text, ""),
        };
        if let Some(target) = targets.get_mut(name)
            && target.edge.replace(id).is_some()
        {
            return None;
        }
    }
    for entry in packages {
        let Some(target) = targets.get_mut(entry.get("name")?.as_str()?) else {
            continue;
        };
        let selected = target.edge?;
        let observed = entry.get("version")?.as_str()?;
        if !selected.is_empty() && selected != observed {
            continue;
        }
        if target.resolved
            || entry.get("source")?.as_str()? != SOURCE
            || !checksum(entry.get("checksum")?.as_str()?)
            || !target.requirement.matches(&Version::parse(observed).ok()?)
        {
            return None;
        }
        target.resolved = true;
    }
    targets.values().all(|target| target.resolved).then_some(())
}

pub(super) fn recognizes(content: &str, manifest: &str, updates: &[Update]) -> bool {
    !updates.is_empty() && binds(content, manifest, updates).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers;

    const MANIFEST: &str =
        "[package]\nname='probe'\nversion='0.1.0'\n[dependencies]\ndemo='=1.0.0'\n";
    const LOCK: &str = "version=4
[[package]]
name='demo'
version='1.1.0'
source='registry+https://github.com/rust-lang/crates.io-index'
checksum='0000000000000000000000000000000000000000000000000000000000000001'
[[package]]
name='probe'
version='0.1.0'
dependencies=['demo']
";

    fn planned(manifest: &str, next: &str) -> Update {
        let mut deps = providers::extract("Cargo.toml", manifest).unwrap();
        let dep = deps.remove(0);
        Update {
            dep,
            next: next.into(),
        }
    }

    #[test]
    fn exact_pin_requires_one_matching_direct_registry_entry() {
        let updates = [planned(MANIFEST, "1.1.0")];
        let accepted = |lock: &str| recognizes(lock, MANIFEST, &updates);
        assert!(accepted(LOCK));
        assert!(accepted(&LOCK.replace("version=4", "version=3")));
        for (before, after) in [
            ("version=4", "version=2"),
            ("'probe'", "'other'"),
            ("'0.1.0'", "'2.0.0'"),
            ("'1.1.0'", "'1.0.0'"),
            ("'1.1.0'", "'1.1.1'"),
            ("['demo']", "[]"),
            ("['demo']", "['demo', 'demo']"),
            ("['demo']", "['demo 1.0.0']"),
            ("['demo']", "['demo ']"),
            ("github.com", "other.invalid"),
            ("checksum=", "untrusted="),
            ("00000001'", "0000000G'"),
        ] {
            assert!(!accepted(&LOCK.replace(before, after)));
        }
    }

    #[test]
    fn aliases_and_version_qualified_edges_preserve_cargo_range_semantics() {
        let declaration = "alias={package='demo',version='1.0.0'}";
        let manifest = MANIFEST.replace("demo='=1.0.0'", declaration);
        let updates = [planned(&manifest, "1.1.0")];
        let accepted = |lock: &str| recognizes(lock, &manifest, &updates);
        assert!(accepted(&LOCK.replace("1.1.0", "1.3.0")));
        assert!(!accepted(&LOCK.replace("1.1.0", "2.0.0")));
        let transitive = LOCK.split("\n[[package]]").nth(1).unwrap();
        let extra = transitive.replace("1.1.0", "0.8.0");
        let ambiguous = format!("{LOCK}[[package]]{extra}\n");
        assert!(!accepted(&ambiguous));
        assert!(accepted(&ambiguous.replace("['demo']", "['demo 1.1.0']")));
        assert!(!accepted(&ambiguous.replace("['demo']", "['demo 0.8.0']")));
    }
}
