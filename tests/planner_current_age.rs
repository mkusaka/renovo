//! Current-release group selection is distinct from candidate age policy.
use renovo::{
    Group,
    planner::{TimeContext, plan_with_files},
    providers,
};
use serde_json::json;
use std::collections::BTreeMap;

const NOW: u64 = 1_700_000_000;
const RULE: &str =
    r#"{groupName:'recent',packageRules:[{matchCurrentAge:'>= 1 day',groupName:'old'}]}"#;

fn run(config: &str, value: &str, time: Option<&TimeContext>) -> Result<Vec<Group>, String> {
    let body = json!({"dependencies":{"local":value}}).to_string();
    let deps = providers::extract("package.json", &body)?;
    assert_eq!(deps.len(), 1);
    let files = BTreeMap::from([("package.json".into(), body)]);
    let releases = BTreeMap::from([("npm:library".into(), vec!["1.1.0".into()])]);
    let (groups, warnings) = plan_with_files(
        &[config],
        &BTreeMap::new(),
        &deps,
        &releases,
        time,
        None,
        Some(&files),
    )?;
    assert!(warnings.is_empty());
    Ok(groups)
}
fn snapshot(age: u64) -> TimeContext {
    TimeContext {
        now: NOW,
        published: BTreeMap::from([
            (
                "npm:library".into(),
                BTreeMap::from([("1.0.0".into(), NOW - age), ("1.1.0".into(), NOW - 2)]),
            ),
            (
                "npm:local".into(),
                BTreeMap::from([("1.0.0".into(), NOW - 1)]),
            ),
            (
                "crate:library".into(),
                BTreeMap::from([("1.0.0".into(), NOW - 3)]),
            ),
        ]),
    }
}

#[test]
fn installed_age_is_scoped_to_the_registry_target_and_exact_release() -> Result<(), String> {
    let value = "npm:library@1.0.0";
    for (age, label) in [(86399, "recent"), (86400, "old"), (86401, "old")] {
        assert_eq!(run(RULE, value, Some(&snapshot(age)))?[0].name, label);
    }
    let mut clock = snapshot(86400);
    clock
        .published
        .get_mut("npm:library")
        .unwrap()
        .remove("1.0.0");
    assert_eq!(run(RULE, value, Some(&clock))?[0].name, "recent");
    assert!(run(RULE, value, None).is_err());
    assert!(run(RULE, "npm:library@^1.0.0", Some(&clock)).is_err());
    let unrelated = RULE.replace(
        "matchCurrentAge:",
        "matchManagers:['cargo'],matchCurrentAge:",
    );
    assert_eq!(run(&unrelated, value, None)?[0].name, "recent");
    Ok(())
}

#[test]
fn grouping_does_not_bypass_the_candidate_age_hold() -> Result<(), String> {
    let config = RULE.replace(
        "groupName:'recent'",
        "minimumReleaseAge:'3 seconds',minimumReleaseAgeBuffer:null,groupName:'recent'",
    );
    let mut clock = snapshot(86400);
    assert!(run(&config, "npm:library@1.0.0", Some(&clock))?.is_empty());
    clock.now += 1;
    assert_eq!(
        run(&config, "npm:library@1.0.0", Some(&clock))?[0].name,
        "old"
    );
    Ok(())
}

#[test]
fn age_selector_rejects_non_grouping_effects_and_invalid_times() {
    let value = "npm:library@1.0.0";
    for selector in [
        "1 day",
        "= 1 day",
        "> -1 day",
        ">= 2 months",
        ">= 8640000000001 seconds",
    ] {
        assert!(
            run(
                &RULE.replace(">= 1 day", selector),
                value,
                Some(&snapshot(1))
            )
            .is_err()
        );
    }
    for effect in [
        "enabled:false",
        "rangeStrategy:'bump'",
        "minimumReleaseAge:'0 days'",
        "ignoreDeps:['local']",
        "allowedVersions:'<2.0.0'",
    ] {
        assert!(
            run(
                &RULE.replace("groupName:'old'", &format!("groupName:'old',{effect}")),
                value,
                Some(&snapshot(1))
            )
            .is_err()
        );
    }
    let mut bad = snapshot(1);
    bad.now = u64::MAX;
    assert!(run(RULE, value, Some(&bad)).is_err());
}
#[test]
fn canonical_python_pins_use_exact_release_metadata_only() -> Result<(), String> {
    let clock = TimeContext {
        now: NOW,
        published: BTreeMap::from([
            (
                "pypi:demo-name".into(),
                BTreeMap::from([("1.0.0".into(), NOW - 86400), ("1.1.0".into(), NOW)]),
            ),
            (
                "npm:demo-name".into(),
                BTreeMap::from([("1.0.0".into(), NOW)]),
            ),
        ]),
    };
    for (file, body) in [
        ("Pipfile", "[packages]\n'demo-name'='==1.0.0'"),
        ("requirements.txt", "demo-name==1.0.0\n"),
        (
            "pyproject.toml",
            "[project]\ndependencies=['demo-name[docs]==1.0.0']",
        ),
    ] {
        let deps = providers::extract(file, body)?;
        let files = BTreeMap::from([(file.into(), body.into())]);
        let releases = BTreeMap::from([("pypi:demo-name".into(), vec!["1.1.0".into()])]);
        let (groups, warnings) = plan_with_files(
            &[RULE],
            &BTreeMap::new(),
            &deps,
            &releases,
            Some(&clock),
            None,
            Some(&files),
        )?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "old");
        assert_eq!(
            renovo::publish::reconstruct(&groups[0], &files)?[file],
            body.replace("1.0.0", "1.1.0")
        );
        for name in ["Demo-Name", "demo_name", "demo.name", "demo--name"] {
            let body = body.replace("demo-name", name);
            let deps = providers::extract(file, &body)?;
            assert_eq!(deps.len(), 1);
            let files = BTreeMap::from([(file.into(), body)]);
            assert!(
                plan_with_files(
                    &[RULE],
                    &BTreeMap::new(),
                    &deps,
                    &releases,
                    Some(&clock),
                    None,
                    Some(&files)
                )
                .is_err()
            );
        }
    }
    Ok(())
}

#[test]
fn verified_npm_range_uses_only_its_sibling_direct_lock() -> Result<(), String> {
    let manifest = "web/package.json";
    let sibling = "web/package-lock.json";
    let key = "npm:picocolors";
    let spec = "^1.0.0";
    let mut lock: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/npm/base.json"))
            .map_err(|e| e.to_string())?;
    lock["packages"][""]["dependencies"]["picocolors"] = json!(spec);
    let body = lock["packages"][""].to_string();
    let files = BTreeMap::from([
        (manifest.to_string(), body.clone()),
        (sibling.to_string(), lock.to_string()),
    ]);
    let deps = providers::extract(manifest, &body)?;
    let releases = BTreeMap::from([(
        key.into(),
        vec!["1.0.0".into(), "1.1.0".into(), "1.2.0".into()],
    )]);
    let config = RULE.replace(
        "groupName:'recent'",
        "rangeStrategy:'bump',groupName:'recent'",
    );
    let check = |files: &BTreeMap<String, String>, age: u64| -> Result<Vec<Group>, String> {
        let time = TimeContext {
            now: NOW,
            published: BTreeMap::from([(
                key.into(),
                BTreeMap::from([
                    ("1.0.0".into(), NOW - 1),
                    ("1.1.0".into(), NOW - age),
                    ("1.2.0".into(), NOW - 2),
                ]),
            )]),
        };
        let (groups, warnings) = plan_with_files(
            &[&config],
            &BTreeMap::new(),
            &deps,
            &releases,
            Some(&time),
            None,
            Some(files),
        )?;
        assert!(warnings.is_empty());
        Ok(groups)
    };
    assert_eq!(check(&files, 86399)?[0].name, "recent");
    let groups = check(&files, 86400)?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "old");
    assert_eq!(groups[0].updates[0].next, "^1.2.0");
    let mut wrong_scope = files.clone();
    wrong_scope.remove(sibling);
    wrong_scope.insert("package-lock.json".into(), lock.to_string());
    assert!(check(&wrong_scope, 86400).is_err());
    for competing in [
        "web/npm-shrinkwrap.json",
        "web/yarn.lock",
        "web/pnpm-lock.yaml",
        "web/bun.lock",
    ] {
        let mut duplicate = files.clone();
        duplicate.insert(competing.into(), String::new());
        assert!(check(&duplicate, 86400).is_err());
    }
    for broken in [
        lock.to_string()
            .replace("registry.npmjs.org", "registry.invalid"),
        lock.to_string().replace(spec, "~1.0.0"),
        lock.to_string().replace("1.1.0", "2.0.0"),
        lock.to_string()
            .replace("\"lockfileVersion\":3", "\"lockfileVersion\":2"),
    ] {
        let mut stale = files.clone();
        stale.insert(sibling.into(), broken);
        assert!(check(&stale, 86400).is_err());
    }
    Ok(())
}

#[test]
fn ignored_and_disabled_declarations_need_no_timestamp_or_lock() -> Result<(), String> {
    let age = "{matchCurrentAge:'>= 1 day',groupName:'old'}";
    let disable = "{matchDepNames:['local'],enabled:false}";
    let ignore = "{matchManagers:['npm'],ignoreDeps:['local']}";
    let enable = "{matchPackageNames:['library'],enabled:true}";
    let patch = "{matchUpdateTypes:['patch'],enabled:true}";
    for rules in [
        format!("{age},{disable}"),
        format!("{disable},{age}"),
        format!("{age},{ignore},{enable}"),
        format!("{enable},{age},{disable}"),
    ] {
        let config = format!("{{packageRules:[{rules}]}}");
        for value in ["npm:library@1.0.0", "npm:library@^1.0.0"] {
            assert!(run(&config, value, None)?.is_empty());
        }
    }
    for active in [enable, patch] {
        let config = format!("{{packageRules:[{disable},{age},{active}]}}");
        assert!(run(&config, "npm:library@1.0.0", None).is_err());
        assert!(run(&config, "npm:library@^1.0.0", Some(&snapshot(86400))).is_err());
    }
    let config = format!("{{packageRules:[{disable},{age},{enable}]}}");
    assert_eq!(
        run(&config, "npm:library@1.0.0", Some(&snapshot(86400)))?[0].name,
        "old"
    );
    Ok(())
}

#[test]
fn pnpm_workspace_age_uses_each_verified_importer_and_preserves_the_shared_hold()
-> Result<(), String> {
    let lock_path = "pnpm-lock.yaml";
    let api = "apps/api/package.json";
    let web = "apps/web/package.json";
    let integrity = format!("sha512-{}==", "A".repeat(86));
    let lock = format!(
        "lockfileVersion: '9.0'\n\nsettings:\n  autoInstallPeers: true\n  excludeLinksFromLockfile: false\n\nimporters:\n\n  apps/api:\n    devDependencies:\n      demo:\n        specifier: ^1.0.0\n        version: 1.1.0\n\n  apps/web:\n    devDependencies:\n      demo:\n        specifier: ^1.0.0\n        version: 1.0.1\n\npackages:\n\n  demo@1.1.0:\n    resolution: {{integrity: {integrity}}}\n\n  demo@1.0.1:\n    resolution: {{integrity: {integrity}}}\n\nsnapshots:\n\n  demo@1.1.0: {{}}\n\n  demo@1.0.1: {{}}\n"
    );
    let manifest = r#"{"devDependencies":{"demo":"^1.0.0"}}"#;
    let files = BTreeMap::from([
        (
            "pnpm-workspace.yaml".into(),
            "packages: ['apps/*']\n".into(),
        ),
        (api.into(), manifest.into()),
        (web.into(), manifest.into()),
        (lock_path.into(), lock.clone()),
    ]);
    let time = TimeContext {
        now: NOW,
        published: BTreeMap::from([(
            "npm:demo".into(),
            BTreeMap::from([
                ("1.0.0".into(), NOW - 1),
                ("1.0.1".into(), NOW - 1),
                ("1.1.0".into(), NOW - 86400),
                ("1.2.0".into(), NOW),
            ]),
        )]),
    };
    let releases = BTreeMap::from([(
        "npm:demo".into(),
        vec![
            "1.0.0".into(),
            "1.0.1".into(),
            "1.1.0".into(),
            "1.2.0".into(),
        ],
    )]);
    let mut deps = providers::extract(api, manifest)?;
    deps.extend(providers::extract(web, manifest)?);
    let config = RULE.replace(
        "groupName:'recent'",
        "rangeStrategy:'bump',groupName:'recent'",
    );
    let check = |files: &BTreeMap<String, String>| {
        plan_with_files(
            &[&config],
            &BTreeMap::new(),
            &deps,
            &releases,
            Some(&time),
            None,
            Some(files),
        )
    };
    let (groups, warnings) = check(&files)?;
    assert!(warnings.is_empty());
    let group_members = groups
        .iter()
        .map(|group| {
            assert_eq!(group.updates.len(), 1);
            assert_eq!(group.updates[0].next, "^1.2.0");
            (group.name.as_str(), group.updates[0].dep.file.as_str())
        })
        .collect::<BTreeMap<_, _>>();
    assert_eq!(
        group_members,
        BTreeMap::from([("old", api), ("recent", web)])
    );
    let graph = renovo::workspace::discover_for_plan(&files, &groups)?;
    let report = serde_json::to_value(&graph.workspaces[0]).map_err(|err| err.to_string())?;
    assert_eq!(
        report["shared_lock"]["blockers"],
        json!(["shared_resolution_disabled"])
    );
    assert_eq!(
        report["shared_lock"]["affected_groups"],
        json!({"old":[api],"recent":[web]})
    );

    let mut linked = files.clone();
    linked.insert(
        api.into(),
        r#"{"name":"api","devDependencies":{"demo":"^1.0.0","web":"workspace:*"}}"#.into(),
    );
    linked.insert(
        web.into(),
        r#"{"name":"web","devDependencies":{"demo":"^1.0.0"}}"#.into(),
    );
    let linked_lock = lock.replacen(
        "        version: 1.1.0",
        "        version: 1.1.0\n      web:\n        specifier: workspace:*\n        version: link:../web",
        1,
    );
    linked.insert(lock_path.into(), linked_lock.clone());
    let mut linked_releases = releases.clone();
    linked_releases.insert("npm:web".into(), vec!["9.0.0".into()]);
    let check_link = |files: &BTreeMap<String, String>| {
        let mut extracted = providers::extract(api, &files[api])?;
        extracted.extend(providers::extract(web, &files[web])?);
        plan_with_files(
            &[&config],
            &BTreeMap::new(),
            &extracted,
            &linked_releases,
            Some(&time),
            None,
            Some(files),
        )
    };
    assert_eq!(check_link(&linked)?, (groups.clone(), vec![]));
    let mut scoped = linked.clone();
    for path in [api, web] {
        scoped.insert(
            path.into(),
            linked[path].replace(r#""web""#, r#""@scope/web""#),
        );
    }
    let quoted = linked_lock.replace("      web:", "      '@scope/web':");
    scoped.insert(lock_path.into(), quoted.clone());
    assert_eq!(check_link(&scoped)?, (groups.clone(), vec![]));
    scoped.insert(
        lock_path.into(),
        quoted.replace("'@scope/web'", "@scope/web"),
    );
    assert!(check_link(&scoped).is_err());

    for shorthand in ["workspace:^", "workspace:~"] {
        let mut variant = linked.clone();
        variant.insert(api.into(), linked[api].replace("workspace:*", shorthand));
        variant.insert(
            lock_path.into(),
            linked_lock.replace("workspace:*", shorthand),
        );
        assert_eq!(check_link(&variant)?, (groups.clone(), vec![]));
    }
    for unsupported in ["workspace:^1.2.3", "workspace:~1.2.3", "catalog:"] {
        let mut variant = linked.clone();
        variant.insert(api.into(), linked[api].replace("workspace:*", unsupported));
        variant.insert(
            lock_path.into(),
            linked_lock.replace("workspace:*", unsupported),
        );
        assert!(check_link(&variant).is_err(), "specifier {unsupported}");
    }
    let linked_graph = renovo::workspace::discover_for_plan(&linked, &groups)?;
    assert_eq!(
        linked_graph.workspaces[0].shared_lock,
        graph.workspaces[0].shared_lock
    );
    for target in ["./../web", "../api", "../../web", "../elsewhere"] {
        let mut invalid = linked.clone();
        invalid.insert(lock_path.into(), linked_lock.replace("../web", target));
        assert!(check_link(&invalid).is_err(), "link target {target}");
    }
    for target_name in ["api", "another-name"] {
        let mut invalid = linked.clone();
        invalid.insert(
            web.into(),
            linked[web].replace(r#""name":"web""#, &format!(r#""name":"{target_name}""#)),
        );
        assert!(check_link(&invalid).is_err(), "package name {target_name}");
    }
    let mut duplicate_target = linked.clone();
    duplicate_target.insert("apps/extra/package.json".into(), r#"{"name":"web"}"#.into());
    duplicate_target.insert(
        lock_path.into(),
        linked_lock.replace("\n\npackages:", "\n\n  apps/extra: {}\n\npackages:"),
    );
    assert!(check_link(&duplicate_target).is_err());

    let (header, importers) = lock
        .split_once("  apps/api:\n")
        .ok_or("missing fixture API importer")?;
    let (api_importer, remainder) = importers
        .split_once("  apps/web:\n")
        .ok_or("missing fixture web importer")?;
    let (web_importer, packages) = remainder
        .split_once("packages:\n")
        .ok_or("missing fixture package records")?;
    let reordered = format!(
        "{header}  apps/web:\n{web_importer}  apps/api:\n{api_importer}packages:\n{packages}"
    );
    let mut files_with_reordered_importers = files.clone();
    files_with_reordered_importers.insert(lock_path.into(), reordered);
    assert_eq!(
        check(&files_with_reordered_importers)?,
        (groups.clone(), vec![])
    );

    let mut files_with_sibling_lock = files.clone();
    files_with_sibling_lock.insert("apps/other/pnpm-lock.yaml".into(), lock.clone());
    assert_eq!(check(&files_with_sibling_lock)?, (groups, vec![]));

    let mut files_with_ancestor_lock = files.clone();
    files_with_ancestor_lock.insert("apps/pnpm-lock.yaml".into(), lock.clone());
    assert_eq!(
        check(&files_with_ancestor_lock).unwrap_err(),
        "current age requires a verified direct npm range"
    );
    let mut files_without_owner_lock = files.clone();
    files_without_owner_lock.remove(lock_path);
    assert_eq!(
        check(&files_without_owner_lock).unwrap_err(),
        "current age requires a verified direct npm range"
    );

    for broken in [
        lock.replace("apps/web:", "apps/api:"),
        lock.replace("apps/web:", "apps/other:"),
        lock.replace("specifier: ^1.0.0", "specifier: ~1.0.0"),
        lock.replace("1.0.1", "2.0.0"),
        lock.replace(
            &format!("\n\n  demo@1.0.1:\n    resolution: {{integrity: {integrity}}}"),
            "",
        ),
        lock.replace("\n\n  demo@1.0.1: {}", ""),
    ] {
        let mut invalid = files.clone();
        invalid.insert(lock_path.into(), broken);
        assert!(check(&invalid).is_err());
    }
    for companion in [
        "pnpm-workspace.yml",
        "apps/api/pnpm-workspace.yaml",
        "apps/web/PNPM-LOCK.YAML",
        "package-lock.json",
    ] {
        let mut invalid = files.clone();
        invalid.insert(companion.into(), "packages: ['other']\n".into());
        assert!(check(&invalid).is_err(), "companion {companion}");
    }
    Ok(())
}

#[test]
fn nested_standalone_pnpm_age_requires_one_sibling_lock_and_no_claimed_owner() -> Result<(), String>
{
    let manifest = "tools/example/package.json";
    let lock = "tools/example/pnpm-lock.yaml";
    let body = r#"{"name":"example","devDependencies":{"demo":"^1.0.0"}}"#;
    let integrity = format!("sha512-{}==", "A".repeat(86));
    let graph = format!(
        "lockfileVersion: '9.0'\n\nsettings:\n  autoInstallPeers: true\n  excludeLinksFromLockfile: false\n\nimporters:\n\n  .:\n    devDependencies:\n      demo:\n        specifier: ^1.0.0\n        version: 1.1.0\n\npackages:\n\n  demo@1.1.0:\n    resolution: {{integrity: {integrity}}}\n\nsnapshots:\n\n  demo@1.1.0: {{}}\n"
    );
    let files = BTreeMap::from([(manifest.into(), body.into()), (lock.into(), graph.clone())]);
    let deps = providers::extract(manifest, body)?;
    let releases = BTreeMap::from([("npm:demo".into(), vec!["1.2.0".into()])]);
    let clock = TimeContext {
        now: NOW,
        published: BTreeMap::from([(
            "npm:demo".into(),
            BTreeMap::from([("1.0.0".into(), NOW - 86399), ("1.1.0".into(), NOW - 86400)]),
        )]),
    };
    let config = RULE.replace(
        "groupName:'recent'",
        "rangeStrategy:'bump',groupName:'recent'",
    );
    let check = |files: &BTreeMap<String, String>| {
        plan_with_files(
            &[&config],
            &BTreeMap::new(),
            &deps,
            &releases,
            Some(&clock),
            None,
            Some(files),
        )
    };
    let (groups, warnings) = check(&files)?;
    assert!(warnings.is_empty());
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "old");
    assert_eq!(groups[0].updates[0].next, "^1.2.0");
    assert!(
        renovo::workspace::discover_for_plan(&files, &groups)?
            .workspaces
            .is_empty()
    );

    let mut unrelated = files.clone();
    unrelated.insert("tools/other/pnpm-lock.yaml".into(), graph.clone());
    unrelated.insert(
        "package.json".into(),
        r#"{"workspaces":["tools/other"]}"#.into(),
    );
    unrelated.insert(
        "tools/other/package.json".into(),
        r#"{"name":"other"}"#.into(),
    );
    assert_eq!(check(&unrelated)?, (groups, vec![]));
    let hold = "current age requires a verified direct npm range";
    for (path, data) in [
        ("tools/example/PNPM-LOCK.YAML", graph.as_str()),
        ("tools/example/Yarn.lock", ""),
        ("tools/example/Package.json", "{}"),
        ("tools/Package.json", "{}"),
        ("tools/pnpm-lock.yaml", graph.as_str()),
        ("package-lock.json", "{}"),
        ("pnpm-workspace.yml", "packages: ['tools/*']\n"),
        ("package.json", r#"{"workspaces":["tools/*"]}"#),
        ("package.json", r#"{"workspaces":["missing"]}"#),
    ] {
        let mut invalid = files.clone();
        invalid.insert(path.into(), data.into());
        assert_eq!(check(&invalid).unwrap_err(), hold, "input {path}");
    }
    let mut wrong_directory = files;
    wrong_directory.remove(lock);
    wrong_directory.insert("tools/other/pnpm-lock.yaml".into(), graph);
    assert_eq!(check(&wrong_directory).unwrap_err(), hold);
    Ok(())
}
