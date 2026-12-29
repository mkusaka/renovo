//! Compare the bounded long-history path to the ordinary short-history scan.
use renovo::{
    Dependency,
    planner::{TimeContext, plan_at, plan_with_diagnostics},
};
use std::collections::BTreeMap;

fn dep(current: &str, file: &str) -> Dependency {
    Dependency {
        manager: "npm".into(),
        datasource: "npm".into(),
        name: "widget".into(),
        current: current.into(),
        file: file.into(),
    }
}

fn history(count: usize) -> BTreeMap<String, Vec<String>> {
    let values = [
        "0.9.0",
        "1.0.1",
        "1.0.2",
        "1.1.0",
        "v1.4.0",
        "1.4.0+build.1",
        "1.4.0+build.2",
        "1.5.0-pre",
        "2.0.0",
        "2.0.1",
        "3.0.0",
        "4.0.0-beta",
        "invalid",
    ];
    BTreeMap::from([(
        "npm:widget".into(),
        values.repeat(count).into_iter().map(String::from).collect(),
    )])
}

#[test]
fn repeated_history_preserves_all_classes_and_per_file_output() -> Result<(), String> {
    let deps = [
        dep("^1.0.0", "a/package.json"),
        dep("1.0.1", "b/package.json"),
        dep("~1.4.0", "c/package.json"),
        dep("2.0.0", "d/package.json"),
        dep("3.0.0", "e/package.json"),
    ];
    for config in [
        "{}",
        "{separateMajorMinor:false}",
        "{separateMinorPatch:true,groupName:'{{packageFile}} {{updateType}}'}",
        "{packageRules:[{matchFileNames:['b/**'],matchUpdateTypes:['major'],enabled:false}]}",
        "{packageRules:[{matchFileNames:['c/**'],allowedVersions:'<3.0.0'}]}",
        "{packageRules:[{matchFileNames:['b/**'],ignoreUnstable:false}]}",
        "{separateMultipleMajor:true,separateMultipleMinor:true}",
    ] {
        let expected = plan_with_diagnostics(config, &deps, &history(1))?;
        let observed = plan_with_diagnostics(config, &deps, &history(5))?;
        assert_eq!(expected, observed, "{config}");
    }
    Ok(())
}

#[test]
fn constrained_candidates_never_reuse_an_unrestricted_winner() -> Result<(), String> {
    for (manager, datasource, current, config, values) in [
        (
            "npm",
            "npm",
            "1.0.0",
            "{allowedVersions:'<1.2.0'}",
            ["1.1.0", "1.2.0"],
        ),
        (
            "npm",
            "npm",
            "1.0.0",
            "{ignoreUnstable:false}",
            ["1.1.0", "1.2.0-beta"],
        ),
        (
            "npm",
            "npm",
            "1.0.0-alpha",
            "{}",
            ["1.0.0-beta", "1.0.1-beta"],
        ),
        ("gomod", "go", "v0.1.0", "{}", ["1.0.0", "2.0.0"]),
        ("ocb", "go", "v0.1.0", "{}", ["1.0.0", "2.0.0"]),
        (
            "npm",
            "npm",
            "1.0",
            "{versioning:'loose'}",
            ["1.1", "1.2.0"],
        ),
        (
            "dockerfile",
            "docker",
            "1.0.0-alpine",
            "{}",
            ["1.1.0-alpine", "1.2.0-slim"],
        ),
    ] {
        let mut d = dep(current, "a");
        d.manager = manager.into();
        d.datasource = datasource.into();
        let run = |n| {
            plan_with_diagnostics(
                config,
                std::slice::from_ref(&d),
                &BTreeMap::from([(
                    format!("{datasource}:widget"),
                    values.repeat(n).into_iter().map(String::from).collect(),
                )]),
            )
        };
        let expected = run(1)?;
        assert!(!expected.0.is_empty());
        assert_eq!(run(32)?, expected, "{manager} {current}");
    }
    Ok(())
}

#[test]
fn history_with_release_ages_preserves_missing_timestamp_warnings() -> Result<(), String> {
    let deps = [dep("1.0.0", "a/package.json")];
    let time: TimeContext =
        serde_json::from_str(r#"{"now":123456,"published":{"npm:widget":{"3.0.0":0}}}"#).unwrap();
    let run = |n| {
        plan_at(
            &["{minimumReleaseAge:'1 day'}"],
            &BTreeMap::new(),
            &deps,
            &history(n),
            Some(&time),
        )
    };
    let expected = run(1)?;
    assert!(!expected.1.is_empty());
    assert_eq!(expected, run(5)?);
    Ok(())
}

#[test]
fn concurrent_snapshots_keep_independent_sources_versions_and_group_membership() {
    use renovo::planner::plan_with_sources;
    use std::sync::Barrier;

    // More identities than the memoization limit and different winning releases
    // under the same key in every invocation. Compare against direct scans.
    let config = r#"{separateMinorPatch:true,packageRules:[
        {matchSourceUrls:['https://github.com/alpha/**'],groupName:'alpha {{parentDir}}'},
        {matchSourceUrls:['https://github.com/beta/**'],groupName:'beta {{parentDir}}'},
        {matchFileNames:['limited/**'],allowedVersions:'<2.0.0'},
        {matchFileNames:['server/**'],matchUpdateTypes:['major'],enabled:false}
    ]}"#;
    let barrier = Barrier::new(4);
    std::thread::scope(|scope| {
        for worker in 0_usize..4 {
            let barrier = &barrier;
            scope.spawn(move || {
                let mut deps = Vec::new();
                let mut short = BTreeMap::new();
                let mut long = BTreeMap::new();
                let mut sources = BTreeMap::new();
                for i in 0_usize..80 {
                    let name = format!("pkg-{i}");
                    let key = format!("npm:{name}");
                    let org = if (i + worker).is_multiple_of(2) {
                        "alpha"
                    } else {
                        "beta"
                    };
                    sources.insert(
                        key.clone(),
                        Some(format!("https://github.com/{org}/{name}")),
                    );
                    let mut versions = vec![
                        "invalid".to_owned(),
                        "1.0.2".into(),
                        "1.7.2".into(),
                        "2.0.0-pre".into(),
                        format!("{}.0.0", worker + 3),
                    ];
                    short.insert(key.clone(), versions.clone());
                    versions.extend((1..33).map(|patch| format!("1.5.{patch}")));
                    if i.is_multiple_of(2) {
                        versions.reverse();
                    }
                    long.insert(key, versions);
                    for folder in ["client", "server", "limited", "other"] {
                        let mut d = dep("1.0.0", &format!("{folder}/package.json"));
                        d.name.clone_from(&name);
                        deps.push(d);
                    }
                }
                barrier.wait();
                let run = |deps: &[Dependency], map: &BTreeMap<String, Vec<String>>| {
                    plan_with_sources(&[config], &BTreeMap::new(), deps, map, None, Some(&sources))
                        .unwrap()
                };
                let expected = run(&deps, &short);
                assert!(expected.1.is_empty());
                assert_eq!(
                    expected.0.iter().map(|g| g.updates.len()).sum::<usize>(),
                    800
                );
                deps.rotate_left(41 * worker);
                assert_eq!(run(&deps, &long), expected);
                deps.reverse();
                assert_eq!(run(&deps, &long), expected);
            });
        }
    });
}

#[test]
fn cargo_short_requirements_match_pinned_auto_range_strategy() -> Result<(), String> {
    // Synthetic stable release labels supplied to the pinned Cargo manager
    // and versioning provider after extracting the two project manifests.
    for (current, release, expected) in [
        ("0", "0.1.4", None),
        ("0", "1.3.7", Some("1")),
        ("0.0", "0.0.8", None),
        ("0.0", "0.1.4", Some("0.1")),
        ("0.4", "0.4.8", None),
        ("0.4", "0.5.4", Some("0.5")),
        ("0.4", "1.3.7", Some("1.0")),
        ("0.22", "0.23.4", Some("0.23")),
        ("0.10", "0.11.4", Some("0.11")),
        ("0.21", "0.22.4", Some("0.22")),
        ("1", "1.1.4", None),
        ("1", "2.3.7", Some("2")),
        ("1.2", "1.3.4", None),
        ("1.2", "2.3.7", Some("2.0")),
        ("2", "3.3.7", Some("3")),
        ("3", "4.3.7", Some("4")),
    ] {
        let mut dependency = dep(current, "Cargo.toml");
        dependency.manager = "cargo".into();
        dependency.datasource = "crate".into();
        let releases = BTreeMap::from([("crate:widget".into(), vec![release.to_owned(); 40])]);
        let run = |d: &Dependency| plan_with_diagnostics("{}", std::slice::from_ref(d), &releases);
        let (groups, warnings) = run(&dependency)?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), usize::from(expected.is_some()));
        if let Some(next) = expected {
            assert_eq!(groups[0].updates[0].next, next, "{current} -> {release}");
            dependency.current = next.into();
            assert!(run(&dependency)?.0.is_empty());
        }
    }
    Ok(())
}

#[test]
fn cargo_short_range_ignores_partial_or_unstable_catalog_entries() -> Result<(), String> {
    let mut dependency = dep("0.4", "Cargo.toml");
    dependency.manager = "cargo".into();
    dependency.datasource = "crate".into();
    let releases = BTreeMap::from([(
        "crate:widget".into(),
        ["0.5", "1", "v1.2.3", "1.2.3-beta.1", "0.4.9"]
            .map(String::from)
            .to_vec(),
    )]);
    let (groups, warnings) =
        plan_with_diagnostics("{ignoreUnstable:false}", &[dependency], &releases)?;
    assert!(groups.is_empty() && warnings.is_empty());
    Ok(())
}
