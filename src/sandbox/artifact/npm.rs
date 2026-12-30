//! Check each updated declaration against its npm v2/v3 root and direct node.
//! A successful result does not authenticate package sources or transitive edges.
use crate::{
    Update,
    lockfile::{Strict, npm::range, package_name},
    providers,
};
use semver::Version;
use serde_json::Value;
use std::collections::BTreeSet;

fn matches(requirement: &str, update: &Update, version: &str) -> bool {
    let spec = update.dep.current.as_str();
    let prefix = if spec.starts_with(['^', '~', '=', 'v']) {
        &spec[..1]
    } else {
        ""
    };
    let next = update.next.as_str();
    if next.starts_with(prefix) || next.contains(" || ") {
        if requirement != next {
            return false;
        }
    } else if requirement.strip_prefix(prefix) != Some(next) {
        return false;
    }
    let Ok(actual) = Version::parse(version) else {
        return false;
    };
    let cleaned = requirement.strip_prefix(['=', 'v']).unwrap_or(requirement);
    if cleaned.starts_with(['^', '~']) || cleaned.contains(" || ") {
        range(cleaned, Some(&actual)) == Some(true)
    } else {
        cleaned == version
    }
}

fn binds(packages: &Value, manifest: &str, updates: &[Update]) -> Option<()> {
    let root = packages.get("")?.as_object()?;
    let types = providers::npm_dep_types("package.json", manifest).ok()?;
    let mut keys = BTreeSet::new();
    let mut path = String::new();
    for update in updates {
        let dep = &update.dep;
        let item = types.get(&dep.name, &dep.current)?;
        let local = item.alias.as_deref().unwrap_or(&dep.name);
        if !matches!(
            item.section,
            "dependencies" | "devDependencies" | "optionalDependencies" | "peerDependencies"
        ) || !package_name(local)
            || !package_name(&dep.name)
            || !keys.insert(local)
        {
            return None;
        }
        path.clear();
        path.push_str("node_modules/");
        path.push_str(local);
        let node = packages.get(path.as_str())?;
        if node.get("link").is_some() {
            return None;
        }
        let raw = root.get(item.section)?.get(local)?.as_str()?;
        let name = node.get("name");
        let requirement = if item.alias.is_some() {
            if name?.as_str()? != dep.name {
                return None;
            }
            raw.strip_prefix("npm:")?
                .strip_prefix(&dep.name)?
                .strip_prefix('@')?
        } else {
            if name.is_some_and(|n| n.as_str() != Some(dep.name.as_str())) {
                return None;
            }
            raw
        };
        if !matches(requirement, update, node.get("version")?.as_str()?) {
            return None;
        }
    }
    Some(())
}

pub(super) fn recognizes(content: &str, manifest: &str, updates: &[Update]) -> bool {
    let Ok(Strict(v)) = serde_json::from_str(content) else {
        return false;
    };
    matches!(v["lockfileVersion"].as_u64(), Some(2 | 3))
        && binds(&v["packages"], manifest, updates).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn planned(manifest: &str, next: &str) -> Update {
        let dep = providers::extract("package.json", manifest)
            .unwrap()
            .remove(0);
        Update {
            dep,
            next: next.into(),
        }
    }

    #[test]
    fn registry_alias_requires_both_identities_and_a_compatible_installation() {
        let source = r#"{"devDependencies":{"alias":"npm:@org/demo@^1.0.0"}}"#;
        let updates = [planned(source, "1.1.0")];
        let good = json!({"lockfileVersion":3,"packages":{
            "":{"devDependencies":{"alias":"npm:@org/demo@^1.1.0"}},
            "node_modules/alias":{"name":"@org/demo","version":"1.2.0"}
        }});
        assert!(recognizes(&good.to_string(), source, &updates));
        for (path, value) in [
            ("/packages//devDependencies/alias", "npm:@org/demo@^1.0.0"),
            ("/packages//devDependencies/alias", "npm:@org/other@^1.1.0"),
            ("/packages/node_modules~1alias/name", "alias"),
            ("/packages/node_modules~1alias/version", "1.0.0"),
            ("/packages/node_modules~1alias/version", "2.0.0"),
        ] {
            let mut bad = good.clone();
            *bad.pointer_mut(path).unwrap() = json!(value);
            assert!(!recognizes(&bad.to_string(), source, &updates));
        }
    }

    #[test]
    fn exact_pins_refuse_shadow_keys_links_missing_nodes_and_wrong_versions() {
        let source = r#"{"dependencies":{"demo":"1.0.0"}}"#;
        let updates = [planned(source, "1.1.0")];
        let good = r#"{"lockfileVersion":2,"packages":{"":{"dependencies":{"demo":"1.1.0"}},"node_modules/demo":{"version":"1.1.0"}}}"#;
        assert!(recognizes(good, source, &updates));
        for (old, replacement) in [
            ("dependencies", "devDependencies"),
            ("node_modules/demo", "node_modules/other"),
            (r#""version":"1.1.0""#, r#""version":"1.2.0""#),
            (r#""version":"1.1.0""#, r#""link":true,"version":"1.1.0""#),
            (r#""version""#, r#""v\u0065rsion":"0.0.0","version""#),
        ] {
            assert!(!recognizes(&good.replace(old, replacement), source, &updates));
        }
    }
}
