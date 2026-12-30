use renovo::{Update, planner, providers};
use std::collections::BTreeMap;

const CONFIG: &str = "{packageRules:[{matchDatasources:['docker'],matchPackageNames:['cimg/base'],versioning:'docker-calendar'}]}";

#[test]
fn observed_months_preserve_padding_and_round_trip() -> Result<(), String> {
    for (old, new) in [
        ("2022.08", "2022.09"),
        ("2022.09", "2022.10"),
        ("2022.12", "2023.01"),
        ("2023.03", "2025.02"),
    ] {
        let file = ".circleci/config.yml";
        let input = format!(
            "jobs:\r\n  test:\r\n    docker:\r\n      - image: cimg/base:{old}\r\n    steps:\r\n      - run: echo {old}\r\n"
        );
        let deps = providers::extract(file, &input)?;
        assert_eq!(deps.len(), 1);
        let mut candidates = vec![old.to_owned(), new.to_owned()];
        for _ in 0..6 {
            candidates.extend(
                [
                    "2026.1",
                    "2026.00",
                    "2026.13",
                    "2026.09.0",
                    "v2026.01",
                    "2026.03-beta",
                    "2026.09@sha256:bad",
                ]
                .map(String::from),
            );
        }
        let releases = BTreeMap::from([("docker:cimg/base".into(), candidates)]);
        let (groups, warnings) = planner::plan_with_diagnostics(CONFIG, &deps, &releases)?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), 1);
        let update = &groups[0].updates[0];
        assert_eq!(update.next, new);
        let edited = providers::edit(&input, update)?;
        assert_eq!(edited, input.replacen(old, new, 1));
        assert!(providers::edit(&edited, update).is_err());
        assert!(planner::plan(CONFIG, &providers::extract(file, &edited)?, &releases)?.is_empty());
    }
    Ok(())
}

#[test]
fn no_implicit_padding_or_unrelated_calendar_modes() -> Result<(), String> {
    let input = "FROM cimg/base:2022.09\n";
    let deps = providers::extract("Dockerfile", input)?;
    let releases = BTreeMap::from([("docker:cimg/base".into(), vec!["2023.02".into()])]);
    for config in ["{}", "{versioning:'loose'}"] {
        let (groups, warnings) = planner::plan_with_diagnostics(config, &deps, &releases)?;
        assert!(groups.is_empty() && !warnings.is_empty());
    }
    for next in ["2023.2", "2023.00", "2023.13", "v2023.02", "2023.02rc1"] {
        let releases = BTreeMap::from([("docker:cimg/base".into(), vec![next.into()])]);
        let (groups, warnings) = planner::plan_with_diagnostics(CONFIG, &deps, &releases)?;
        assert!(groups.is_empty() && warnings.is_empty());
        let numeric = planner::plan(
            "{versioning:'docker',ignoreUnstable:false}",
            &deps,
            &releases,
        )?;
        assert_eq!(numeric[0].updates[0].next, next);
        assert_eq!(
            providers::edit(input, &numeric[0].updates[0])?,
            input.replace("2022.09", next)
        );
    }
    for next in [
        "2022.08",
        "2022.09",
        "2023.01-slim",
        "2023.02.0",
        "0202.12",
        "2023.03\nextra",
    ] {
        assert!(
            providers::edit(
                input,
                &Update {
                    dep: deps[0].clone(),
                    next: next.into()
                }
            )
            .is_err()
        );
    }
    let unpadded = BTreeMap::from([("docker:cimg/base".into(), vec!["2023.2".into()])]);
    assert!(planner::plan(CONFIG, &deps, &unpadded)?.is_empty());
    let npm = providers::extract("package.json", r#"{"dependencies":{"demo":"1.2.3"}}"#)?;
    assert!(planner::plan("{versioning:'docker-calendar'}", &npm, &BTreeMap::new()).is_err());
    Ok(())
}

#[test]
fn registry_calendar_policy_and_numeric_docker_can_coexist() -> Result<(), String> {
    let input = "FROM cimg/base:2022.08 AS builder\nFROM org/base:2022.08\n";
    let config = r#"{
        versioning:'docker', ignoreUnstable:false, separateMajorMinor:false,
        packageRules:[{
            matchDatasources:['docker'], matchPackageNames:['cimg/base'],
            versioning:'docker-calendar'
        }]
    }"#;
    let deps = providers::extract("Dockerfile", input)?;
    for tag in [
        "2022.9",
        "2022.010",
        "2022.13",
        "2023.00",
        "v2022.09",
        "2022.10rc1",
    ] {
        let tags = vec!["2022.09".to_owned(), tag.to_owned()];
        let releases = BTreeMap::from([
            ("docker:cimg/base".into(), tags.clone()),
            ("docker:org/base".into(), tags),
        ]);
        let (groups, warnings) = planner::plan_with_diagnostics(config, &deps, &releases)?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), 2);
        let mut patched = input.to_owned();
        for group in groups {
            assert_eq!(group.updates.len(), 1);
            patched = providers::edit(&patched, &group.updates[0])?;
        }
        let expected = format!("FROM cimg/base:2022.09 AS builder\nFROM org/base:{tag}\n");
        assert_eq!(patched, expected);
        let after = providers::extract("Dockerfile", &patched)?;
        assert!(planner::plan(config, &after, &releases)?.is_empty());
    }
    Ok(())
}

#[test]
fn docker_filters_preserve_strict_months_on_both_sides() -> Result<(), String> {
    let month = "/^[1-9][0-9]{3}[.](0[1-9]|1[0-2])$/";
    let portable = format!(
        "{{versioning:'docker',ignoreUnstable:false,allowedVersions:'{month}',\
          packageRules:[{{matchCurrentVersion:'!{month}',enabled:false}}]}}"
    );
    for malformed in [
        "2022.9",
        "2022.010",
        "2022.13",
        "2023.00",
        "v2022.09",
        "2022.09rc1",
        "0999.12",
        "10000.01",
    ] {
        for (current, tags, expected) in [
            ("2022.08", vec![malformed], None),
            ("2022.08", vec![malformed, "2022.09"], Some("2022.09")),
            (malformed, vec!["2024.12"], None),
        ] {
            let source = format!("FROM cimg/base:{current}\n");
            let deps = providers::extract("Dockerfile", &source)?;
            assert_eq!(deps.len(), 1);
            let tags = tags.into_iter().map(String::from).collect();
            let releases = BTreeMap::from([("docker:cimg/base".into(), tags)]);
            for config in [CONFIG, &portable] {
                let groups = planner::plan(config, &deps, &releases)?;
                let mut updates = groups.iter().flat_map(|group| &group.updates);
                assert_eq!(updates.next().map(|u| u.next.as_str()), expected);
                assert!(updates.next().is_none());
            }
        }
    }
    Ok(())
}
