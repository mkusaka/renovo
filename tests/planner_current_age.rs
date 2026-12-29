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
