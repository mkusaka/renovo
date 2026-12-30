//! Check each updated declaration against its npm v2/v3 root and direct node.
//! A successful result does not authenticate package sources or transitive edges.
mod projection;
use crate::{
    Update,
    lockfile::{npm::range, package_name},
    providers,
};
use semver::Version;
use serde_json::Value;
use std::borrow::Cow;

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

struct Target<'a> {
    local: Cow<'a, str>,
    section: &'static str,
    alias: bool,
    update: &'a Update,
}

fn section(key: &str) -> bool {
    matches!(
        key,
        "dependencies" | "devDependencies" | "optionalDependencies" | "peerDependencies"
    )
}

// Drop the full declaration index before parsing the lock. Only aliases
// require owned names because registry names can borrow the original job.
fn select<'a>(manifest: &str, updates: &'a [Update]) -> Option<Vec<Target<'a>>> {
    let types = providers::npm_dep_types("package.json", manifest).ok()?;
    let mut targets = Vec::with_capacity(updates.len());
    for update in updates {
        let dep = &update.dep;
        let item = types.get(&dep.name, &dep.current)?;
        let local = match &item.alias {
            Some(alias) => Cow::Owned(alias.clone()),
            None => Cow::Borrowed(dep.name.as_str()),
        };
        if !section(item.section) || !package_name(&local) || !package_name(&dep.name) {
            return None;
        }
        targets.push(Target {
            local,
            section: item.section,
            alias: item.alias.is_some(),
            update,
        });
    }
    targets.sort_unstable_by(|a, b| a.local.cmp(&b.local));
    let repeated = targets.windows(2).any(|p| p[0].local == p[1].local);
    if repeated {
        return None;
    }
    Some(targets)
}

fn binds(packages: &Value, targets: &[Target<'_>], pinned: bool) -> Option<()> {
    let root = packages.get("")?.as_object()?;
    let mut path = String::new();
    for item in targets {
        let update = item.update;
        let dep = &update.dep;
        let local = item.local.as_ref();
        path.clear();
        path.push_str("node_modules/");
        path.push_str(local);
        let node = packages.get(path.as_str())?;
        // npm can omit registry locators. If supplied, the projection
        // must have validated this target's archive URL.
        if node.get("link").is_some()
            || node
                .get("resolved")
                .is_some_and(|valid| valid.as_bool() != Some(true))
        {
            return None;
        }
        let raw = root.get(item.section)?.get(local)?.as_str()?;
        let name = node.get("name");
        let requirement = if item.alias {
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
        let version = node.get("version")?.as_str()?;
        if pinned && version != update.requested_release() {
            return None;
        }
        if !matches(requirement, update, version) {
            return None;
        }
    }
    Some(())
}

pub(super) fn recognizes(content: &str, manifest: &str, updates: &[Update], pinned: bool) -> bool {
    let Some(targets) = select(manifest, updates) else {
        return false;
    };
    let Ok(v) = projection::read(content, &targets) else {
        return false;
    };
    let version = v["lockfileVersion"].as_u64();
    matches!(version, Some(2 | 3)) && binds(&v["packages"], &targets, pinned).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn recognizes(content: &str, manifest: &str, updates: &[Update]) -> bool {
        super::recognizes(content, manifest, updates, false)
    }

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
    fn skip_transitive_payloads_but_keep_the_strict_decoding_contract() {
        use crate::lockfile::Strict;
        let source = r#"{"dependencies":{"demo":"1.0.0"}}"#;
        let updates = [planned(source, "1.1.0")];
        let targets = select(source, &updates).unwrap();
        let minimal = json!({"lockfileVersion":3,"packages":{
            "":{"dependencies":{"demo":"1.1.0"}},
            "node_modules/demo":{"version":"1.1.0"}
        }});
        let mut graph = minimal.clone();
        for i in 0..4096 {
            let path = format!("node_modules/demo/node_modules/other{i}");
            graph["packages"][path] = json!({"version":"1.0.0","files":["a","b"]});
        }
        let raw = graph.to_string();
        assert_eq!(projection::read(&raw, &targets).unwrap(), minimal);
        assert!(recognizes(&raw, source, &updates));

        for metadata in [
            r#"{"x":1,"\u0078":2}"#,
            r#"[{"k":"\udfff"}]"#,
            r#"{"x":1.2}"#,
            r#"{"x":1e999}"#,
            r#"{"x":[1,null,"text",false,true,{"k":-3}]}"#,
            r#"1}{}"#,
        ] {
            let input = format!(r#"{{"metadata":{metadata}}}"#);
            let strict = serde_json::from_str::<Strict>(&input).is_ok();
            assert_eq!(projection::read(&input, &targets).is_ok(), strict);
        }
    }

    #[test]
    fn updated_registry_nodes_refuse_source_substitution_but_allow_omitted_locators() {
        let source = r#"{"dependencies":{"demo":"1.0.0"}}"#;
        let updates = [planned(source, "1.1.0")];
        let mut lock = json!({"lockfileVersion":3,"packages":{
            "":{"dependencies":{"demo":"1.1.0"}},
            "node_modules/demo":{"version":"1.1.0"},
            "node_modules/local":{"resolved":"file:../local","link":true}
        }});
        let check = |lock: &Value, expected| {
            let raw = lock.to_string();
            for pinned in [false, true] {
                assert_eq!(super::recognizes(&raw, source, &updates, pinned), expected);
            }
        };
        check(&lock, true);
        for (locator, expected) in [
            (
                json!("https://registry.npmjs.org/demo/-/demo-1.1.0.tgz"),
                true,
            ),
            (
                json!("https://mirror.invalid:8443/npm/demo-1.1.0.tgz"),
                true,
            ),
            (json!("file:../demo"), false),
            (json!("workspace:*"), false),
            (json!("git+https://mirror.invalid/demo.git"), false),
            (json!("https://user@mirror.invalid/demo.tgz"), false),
            (json!("https://mirror.invalid/demo.tgz?marker=1"), false),
            (json!("https://mirror.invalid/demo.tgz#ref"), false),
            (json!("http://mirror.invalid/demo.tgz"), false),
            (json!(null), false),
            (json!(true), false),
            (json!({}), false),
        ] {
            lock["packages"]["node_modules/demo"]["resolved"] = locator;
            check(&lock, expected);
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
        let lock = good.to_string();
        assert!(recognizes(&lock, source, &updates));
        assert!(!super::recognizes(&lock, source, &updates, true));
        let exact = lock.replace("1.2.0", "1.1.0");
        assert!(super::recognizes(&exact, source, &updates, true));
        let mut local = good.clone();
        local["packages"]["node_modules/alias"]["resolved"] = json!("file:../alias.tgz");
        assert!(!recognizes(&local.to_string(), source, &updates));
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
            assert!(!recognizes(
                &good.replace(old, replacement),
                source,
                &updates
            ));
        }
    }
}
