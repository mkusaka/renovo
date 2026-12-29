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
