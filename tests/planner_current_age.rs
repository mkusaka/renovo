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
