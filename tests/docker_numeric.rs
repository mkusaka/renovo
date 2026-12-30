use renovo::{Update, planner, providers};
use std::collections::BTreeMap;
const CONFIG: &str = "{versioning:'docker',separateMajorMinor:false}";

#[test]
fn exact_observed_spelling_survives_extended_numeric_ordering() -> Result<(), String> {
    for (old, new) in [
        ("01", "02"),
        ("1.2.3.4.9", "1.2.3.4.010"),
        ("1.2.3.4.9.10-prod", "1.2.3.5.0.0-prod"),
        ("v1.2", "1.3"),
        ("1.2", "V1.3"),
        ("V2.2.01", "v2.2.02"),
        ("1.2.3.9-prod", "v1.2.3.12-prod"),
        ("1.2rc1", "1.2rc2"),
        ("1.2rc1", "1.2rC1"),
        ("1.2rC1", "1.2Rc1"),
        ("1.2Rc1", "1.2RC1"),
        ("1.2RC1", "1.2rc2"),
        ("1.2RC10", "1.2RC2"),
        ("1.2.0.1PRE2", "1.2.0.1RC1"),
        ("1.2RC1-slim", "1.2-slim"),
        ("1.2rc_1", "1.2rc1"),
        ("1.2_next1", "1.2_next2"),
        ("1.2test1", "1.2test2"),
        ("1.2x2a", "1.2x2B"),
        ("1.2rc1", "1.2"),
        ("01.2", "01.03"),
        ("2.01", "02.06"),
        ("2.4", "02.06"),
        ("01.02.03", "01.02.04"),
        ("1.2.3.4", "1.2.3.5"),
        ("v1.2.3.009-slim", "v1.2.3.010-slim"),
    ] {
        let text = format!("FROM org/image:{old} AS demo\nFROM org/image:{old}\n");
        let deps = providers::extract("Dockerfile", &text)?;
        assert_eq!(deps.len(), 1);
        let versions = vec![old.to_owned(), new.to_owned()];
        let releases = BTreeMap::from([("docker:org/image".into(), versions)]);
        let groups = planner::plan(CONFIG, &deps, &releases)?;
        let [group] = groups.as_slice() else {
            return Err("expected one group".into());
        };
        let update = &group.updates[0];
        assert_eq!(update.next, new);
        let patched = providers::edit(&text, update)?;
        assert_eq!(patched, text.replace(old, new));
        assert!(
            planner::plan(
                CONFIG,
                &providers::extract("Dockerfile", &patched)?,
                &releases
            )?
            .is_empty()
        );
    }
    Ok(())
}

#[test]
fn fourth_component_requires_exact_compatibility_and_uses_patch_policy() -> Result<(), String> {
    let input = "FROM org/image:1.2.3.9-prod\n";
    let deps = providers::extract("Dockerfile", input)?;
    let key = String::from("docker:org/image");
    let invalid = [
        "1.2.3.09-prod",
        "1.2.3.8-prod",
        "1.2.3.12",
        "1.2.3.12-Prod",
        "vv1.2.3.12-prod",
        "1.2.3.12-prod@sha256:bad",
        "2.0.0-prod",
        "2.0.0.0.0-prod",
        "1.2.18446744073709551616.4-Prod",
    ];
    for candidate in invalid {
        assert!(
            providers::edit(
                input,
                &Update {
                    dep: deps[0].clone(),
                    next: candidate.into()
                }
            )
            .is_err()
        );
    }
    let mut list = invalid.map(String::from).to_vec();
    list.extend(["1.2.3.11-prod", "1.2.3.10-prod", "1.2.3.011-prod"].map(String::from));
    for expected in ["1.2.3.011-prod", "1.2.3.11-prod"] {
        let releases = BTreeMap::from([(key.clone(), list.clone())]);
        let groups = planner::plan(CONFIG, &deps, &releases)?;
        assert_eq!(groups[0].updates[0].next, expected);
        assert!(
            planner::plan(
                "{versioning:'docker',patch:{enabled:false}}",
                &deps,
                &releases
            )?
            .is_empty()
        );
        for cfg in ["{}", "{versioning:'loose'}"] {
            let (groups, warnings) = planner::plan_with_diagnostics(cfg, &deps, &releases)?;
            assert!(groups.is_empty() && !warnings.is_empty());
        }
        assert!(
            planner::plan(
                "{versioning:'docker',allowedVersions:'<2'}",
                &deps,
                &releases
            )
            .is_err()
        );
        assert!(
            planner::plan(
                "{versioning:'docker',packageRules:[{matchCurrentVersion:'<2',groupName:'x'}]}",
                &deps,
                &releases
            )
            .is_err()
        );
        list.reverse();
    }
    Ok(())
}

#[test]
fn docker_marker_policy_is_independent_of_flavor() -> Result<(), String> {
    let text = "FROM org/image:1.2.3-slim\n";
    let deps = providers::extract("Dockerfile", text)?;
    let releases = BTreeMap::from([(
        "docker:org/image".into(),
        [
            "1.2.4rc1-slim",
            "1.2.4rc2-other",
            "1.2.5-rc2-slim",
            "1.2.6test1-slim",
            "1.2.7RC1-slim",
            "1.2.8rc_1-slim",
        ]
        .map(String::from)
        .to_vec(),
    )]);
    assert!(planner::plan(CONFIG, &deps, &releases)?.is_empty());
    let groups = planner::plan(
        "{versioning:'docker',ignoreUnstable:false}",
        &deps,
        &releases,
    )?;
    assert_eq!(groups[0].updates[0].next, "1.2.8rc_1-slim");
    for cfg in [
        "{ignoreUnstable:false}",
        "{versioning:'loose',ignoreUnstable:false}",
    ] {
        assert!(planner::plan(cfg, &deps, &releases)?.is_empty());
    }
    Ok(())
}

#[test]
fn docker_marker_bounds_and_constraints() -> Result<(), String> {
    let input = "FROM org/image:1\n";
    let deps = providers::extract("Dockerfile", input)?;
    let cfg = "{versioning:'docker',ignoreUnstable:false}";
    for tag in ["123abcd", "2rc.1", "2α", "2+meta", "2rc_1-"] {
        let releases = BTreeMap::from([("docker:org/image".into(), vec![tag.into()])]);
        assert!(planner::plan(cfg, &deps, &releases)?.is_empty());
        let update = Update {
            dep: deps[0].clone(),
            next: tag.into(),
        };
        assert!(providers::edit(input, &update).is_err());
    }
    let deps = providers::extract("Dockerfile", "FROM org/image:1.2.3rc_1\n")?;
    let releases = BTreeMap::from([("docker:org/image".into(), vec!["1.2.3rc_2".into()])]);
    let allowed = "{versioning:'docker',allowedVersions:'=1.2.3-rc-2'}";
    assert!(planner::plan(allowed, &deps, &releases)?.is_empty());
    let rule = "{versioning:'docker',packageRules:[{matchCurrentVersion:'<2',groupName:'x'}]}";
    assert!(planner::plan(rule, &deps, &releases).is_err());
    Ok(())
}

#[test]
fn prefix_change_is_observed_in_compose_and_registry_modules() -> Result<(), String> {
    let releases = BTreeMap::from([(
        "docker:example.org/team/app".into(),
        vec!["V2.3-slim".into()],
    )]);
    for (file, text) in [
        (
            "compose.yaml",
            "services:\n  web:\n    image: example.org/team/app:v2.1-slim\n",
        ),
        (
            "app.bicep",
            "module app 'br:example.org/team/app:v2.1-slim' = {\n  name: 'app'\n}\n",
        ),
    ] {
        let deps = providers::extract(file, text)?;
        let groups = planner::plan(CONFIG, &deps, &releases)?;
        let edited = providers::edit(text, &groups[0].updates[0])?;
        assert_eq!(edited, text.replace("v2.1", "V2.3"));
        let after = providers::extract(file, &edited)?;
        assert_eq!(after[0].current, "V2.3-slim");
        assert!(planner::plan(CONFIG, &after, &releases)?.is_empty());
        assert!(planner::plan("{versioning:'loose'}", &deps, &releases)?.is_empty());
    }
    Ok(())
}

#[test]
fn revision_precedes_marker_in_planning_and_edits() -> Result<(), String> {
    let input = "FROM org/image:1.2.3.5pre1-ubi\n";
    let deps = providers::extract("Dockerfile", input)?;
    let [dep] = deps.as_slice() else {
        return Err("expected four-part image".into());
    };
    let mut tags = [
        "1.2.3.4-ubi",
        "1.2.3.5pre10-ubi",
        "1.2.3.5pre2-ubi",
        "1.2.3.6alpha1-ubi",
        "1.2.3.7rc1-alpine",
        "1.2.4.1alpha1-ubi",
    ]
    .map(String::from);
    for _ in 0..2 {
        let releases = BTreeMap::from([("docker:org/image".into(), tags.to_vec())]);
        for (config, expected) in [
            (CONFIG, "1.2.3.6alpha1-ubi"),
            (
                "{versioning:'docker',ignoreUnstable:false}",
                "1.2.4.1alpha1-ubi",
            ),
        ] {
            let groups = planner::plan(config, &deps, &releases)?;
            let update = &groups[0].updates[0];
            assert_eq!(update.next, expected);
            let output = providers::edit(input, update)?;
            assert_eq!(output, input.replace(&dep.current, expected));
            assert!(
                planner::plan(
                    config,
                    &providers::extract("Dockerfile", &output)?,
                    &releases
                )?
                .is_empty()
            );
        }
        tags.reverse();
    }
    for earlier in ["1.2.3.4-ubi", "1.2.3.5beta9-ubi", "1.2.3.5pre1-ubi"] {
        assert!(
            providers::edit(
                input,
                &Update {
                    dep: dep.clone(),
                    next: earlier.into()
                }
            )
            .is_err()
        );
    }
    Ok(())
}

#[test]
fn docker_ties_use_last_eligible_observation_without_changing_equal_pins() -> Result<(), String> {
    let source = "FROM org/image:1.2\n";
    let deps = providers::extract("Dockerfile", source)?;
    for (first, last) in [("v1.3", "1.03"), ("1.03", "v1.3"), ("1.3", "01.03")] {
        let tags = [first, "1.2", last, "V1.3-other", "1.4RC1"].map(String::from);
        let releases = BTreeMap::from([("docker:org/image".into(), tags.to_vec())]);
        let groups = planner::plan(CONFIG, &deps, &releases)?;
        let update = &groups[0].updates[0];
        assert_eq!(update.next, last);
        let edited = providers::edit(source, update)?;
        let after = providers::extract("Dockerfile", &edited)?;
        assert!(planner::plan(CONFIG, &after, &releases)?.is_empty());
    }
    Ok(())
}

#[test]
fn allowed_patterns_filter_raw_tags_before_ranking() -> Result<(), String> {
    for (pin, first, second, pattern) in [
        ("1.2", "v1.03", "1.4", "/^v1[.]03$/"),
        ("1.2", "v1.03", "1.4", "!/^1[.]4$/"),
        ("1.2-slim", "1.3-slim", "1.4-slim", "/^1[.]3-slim$/"),
        ("1.2.3.4", "1.2.3.5", "1.2.3.6", "/[.]5$/"),
        ("1.2rc_1", "1.2rc_2", "1.2rc_3", "/RC_2$/i"),
    ] {
        let body = format!("FROM org/image:{pin}\n");
        let deps = providers::extract("Dockerfile", &body)?;
        let tags = vec![first.to_owned(), second.to_owned()];
        let releases = BTreeMap::from([("docker:org/image".into(), tags)]);
        let config = format!("{{versioning:'docker',allowedVersions:'{pattern}'}}");
        let groups = planner::plan(&config, &deps, &releases)?;
        let update = &groups[0].updates[0];
        assert_eq!(update.next, first);
        let edited = providers::edit(&body, update)?;
        let deps = providers::extract("Dockerfile", &edited)?;
        assert!(planner::plan(&config, &deps, &releases)?.is_empty());
    }
    Ok(())
}

#[test]
fn current_tag_patterns_distinguish_observed_and_normalized_values() -> Result<(), String> {
    for (pin, pattern, target, disabled) in [
        ("v1.02-slim", "/^v1[.]02-slim$/", "1.3-slim", true),
        ("v1.02-slim", "/^1[.]2[.]0$/", "1.3-slim", false),
        ("1.2.3.4", "/[.]4$/", "1.2.3.5", true),
        ("1.2rc_1", "!/RC_1$/i", "1.2rc_2", false),
    ] {
        let body = format!("FROM org/image:{pin}\n");
        let deps = providers::extract("Dockerfile", &body)?;
        let releases = BTreeMap::from([("docker:org/image".into(), vec![target.into()])]);
        let config = format!(
            "{{versioning:'docker',packageRules:[{{matchCurrentVersion:'{pattern}',enabled:false}}]}}"
        );
        let groups = planner::plan(&config, &deps, &releases)?;
        assert_eq!(groups.is_empty(), disabled);
    }
    Ok(())
}

#[test]
fn missing_catalog_entry_does_not_turn_stable_tag_into_prerelease() -> Result<(), String> {
    let deps = providers::extract("Dockerfile", "FROM org/image:1.2.3.5\n")?;
    let mut tags = vec![String::from("1.2.3.6alpha1")];
    for _ in 0..2 {
        let releases = BTreeMap::from([("docker:org/image".into(), tags.clone())]);
        assert!(planner::plan(CONFIG, &deps, &releases)?.is_empty());
        tags.push("1.2.3.5".into());
    }
    Ok(())
}

#[test]
fn long_revisions_compare_significant_digits_before_markers() -> Result<(), String> {
    let old = "1.2.3.18446744073709551616-prod";
    let next = "1.2.3.018446744073709551617-prod";
    let text = format!("FROM org/image:{old}\n");
    let deps = providers::extract("Dockerfile", &text)?;
    assert_eq!(deps.len(), 1);
    let tags = [
        "1.2.3.18446744073709551617rc9-prod",
        next,
        "1.2.3.00018446744073709551616-prod",
        "1.2.3.9999999999999999999-prod",
        "1.2.3.18446744073709551618-other",
    ];
    let releases = BTreeMap::from([("docker:org/image".into(), tags.map(String::from).to_vec())]);
    let cfg = "{versioning:'docker',ignoreUnstable:false}";
    let groups = planner::plan(cfg, &deps, &releases)?;
    let update = &groups[0].updates[0];
    assert_eq!(update.next, next);
    let edited = providers::edit(&text, update)?;
    assert_eq!(edited, text.replace(old, next));
    let after = providers::extract("Dockerfile", &edited)?;
    assert_eq!(after.len(), 1);
    assert!(planner::plan(CONFIG, &after, &releases)?.is_empty());
    for tag in [old, "1.2.3.18446744073709551617-prod"] {
        let rollback = Update {
            dep: after[0].clone(),
            next: tag.into(),
        };
        assert!(providers::edit(&edited, &rollback).is_err());
    }
    Ok(())
}

#[test]
fn extended_tail_precedence_is_numeric_and_requires_each_component() -> Result<(), String> {
    let text = "FROM org/image:1.2.3.4.008-prod\n";
    let deps = providers::extract("Dockerfile", text)?;
    assert_eq!(deps.len(), 1);
    let tags = [
        "1.2.3.4.8-prod",
        "1.2.3.5.-prod",
        "1.2.3..10-prod",
        "1.2.3.9..3-prod",
        "2.0.0.0-prod",
        "2.0.0.0.0.0-prod",
        "1.2.3.4.010-prod",
        "1.2.3.4.9-prod",
    ];
    let releases = BTreeMap::from([("docker:org/image".into(), tags.map(String::from).to_vec())]);
    let range = "{versioning:'docker',allowedVersions:'<2'}";
    assert!(planner::plan(range, &deps, &releases).is_err());
    let groups = planner::plan(CONFIG, &deps, &releases)?;
    assert_eq!(groups[0].updates[0].next, "1.2.3.4.010-prod");
    Ok(())
}

#[test]
fn adjacent_integers_around_the_binary64_boundary_remain_distinct() -> Result<(), String> {
    // The first three fields use SemVer integers. Every later field uses
    // borrowed digits. None may lose the low bit at 2^53 + 1.
    for prefix in ["", "1.", "1.2.", "1.2.3.", "1.2.3.4."] {
        let boundary = 1_u64 << 53;
        let [before, low, high, after] =
            [boundary - 1, boundary, boundary + 1, boundary + 2].map(|n| format!("{prefix}{n}"));
        let padded = format!("{prefix}0{}", boundary + 1);
        for (current, tags, winner) in [
            (&before, vec![&low], Some(&low)),
            (&low, vec![&high], Some(&high)),
            (&before, vec![&high, &low], Some(&high)),
            (&before, vec![&low, &high], Some(&high)),
            (&high, vec![&after], Some(&after)),
            (&low, vec![&high, &padded], Some(&padded)),
            (&high, vec![&low, &padded], None),
        ] {
            let text = format!("FROM org/image:{current}\n");
            let deps = providers::extract("Dockerfile", &text)?;
            assert_eq!(deps.len(), 1);
            let tags = tags.into_iter().cloned().collect();
            let releases = BTreeMap::from([("docker:org/image".into(), tags)]);
            let groups = planner::plan(CONFIG, &deps, &releases)?;
            let Some(expected) = winner else {
                assert!(groups.is_empty());
                continue;
            };
            let update = &groups[0].updates[0];
            assert_eq!(&update.next, expected);
            let patched = providers::edit(&text, update)?;
            assert_eq!(patched, format!("FROM org/image:{expected}\n"));
            let after = providers::extract("Dockerfile", &patched)?;
            assert!(planner::plan(CONFIG, &after, &releases)?.is_empty());
        }
    }
    Ok(())
}

#[test]
fn wide_components_advance_but_overlong_tags_do_not_hide_valid_releases() -> Result<(), String> {
    for prefix in ["", "1.", "1.2.", "1.2.3.", "1.2.3.4."] {
        let text = format!("FROM org/image:{prefix}1-prod\n");
        let deps = providers::extract("Dockerfile", &text)?;
        assert_eq!(deps.len(), 1);
        let fallback = format!("{prefix}2-prod");
        let maximum = format!("{prefix}{}-prod", u64::MAX);
        let overflow = format!("{prefix}18446744073709551616-prod");
        let zeros = "0".repeat(128 - "v2-prod".len() - prefix.len());
        let limit = format!("v{prefix}{zeros}2-prod");
        let excess = format!("v{prefix}{zeros}03-prod");
        assert_eq!((limit.len(), excess.len()), (128, 129));
        for (tags, expected) in [
            (vec![&maximum], Some(&maximum)),
            (vec![&fallback, &overflow], Some(&overflow)),
            (vec![&limit], Some(&limit)),
            (vec![&excess], None),
            (vec![&excess, &limit], Some(&limit)),
        ] {
            let tags = tags.into_iter().cloned().collect();
            let releases = BTreeMap::from([("docker:org/image".into(), tags)]);
            let groups = planner::plan(CONFIG, &deps, &releases)?;
            let mut updates = groups.iter().flat_map(|group| &group.updates);
            assert_eq!(updates.next().map(|u| &u.next), expected);
            assert!(updates.next().is_none());
        }
    }
    Ok(())
}

#[test]
fn rounded_migration_orders_valid_advances_and_never_downgrades() -> Result<(), String> {
    let config = "{versioning:'docker-rounded', separateMajorMinor:false}";
    for prefix in ["", "1.", "1.2.", "1.2.3.", "1.2.3.4."] {
        let before = format!("{prefix}9007199254740991");
        let low = format!("{prefix}9007199254740992");
        let high = format!("{prefix}9007199254740993");
        let text = format!("FROM org/image:{before}\n");
        let deps = providers::extract("Dockerfile", &text)?;
        for (first, last) in [(&low, &high), (&high, &low)] {
            let releases =
                BTreeMap::from([("docker:org/image".into(), vec![first.clone(), last.clone()])]);
            let groups = planner::plan(config, &deps, &releases)?;
            let update = &groups[0].updates[0];
            assert_eq!(&update.next, last);
            let patched = providers::edit(&text, update)?;
            assert_eq!(patched, format!("FROM org/image:{last}\n"));
            let after = providers::extract("Dockerfile", &patched)?;
            assert!(planner::plan(config, &after, &releases)?.is_empty());
        }
        // Binary64 compares the first two differing fields as equal,
        // so the following component alone would promote an older tag.
        let old = format!("FROM org/image:{high}.1\n");
        let deps = providers::extract("Dockerfile", &old)?;
        assert_eq!(deps.len(), 1);
        let releases = BTreeMap::from([("docker:org/image".into(), vec![format!("{low}.2")])]);
        assert!(planner::plan(config, &deps, &releases)?.is_empty());
        let fallback = format!("{high}.2");
        let downgrade = format!("{low}.3");
        for (first, last) in [(&fallback, &downgrade), (&downgrade, &fallback)] {
            let releases =
                BTreeMap::from([("docker:org/image".into(), vec![first.clone(), last.clone()])]);
            let groups = planner::plan(config, &deps, &releases)?;
            let update = &groups[0].updates[0];
            assert_eq!(update.next, fallback);
            let patched = providers::edit(&old, update)?;
            assert_eq!(patched, format!("FROM org/image:{fallback}\n"));
            let after = providers::extract("Dockerfile", &patched)?;
            assert!(planner::plan(config, &after, &releases)?.is_empty());
        }
    }
    let npm = providers::extract("package.json", r#"{"dependencies":{"demo":"1.0.0"}}"#)?;
    assert!(planner::plan(config, &npm, &BTreeMap::new()).is_err());
    Ok(())
}

#[test]
fn wide_fields_keep_exact_update_kinds_and_guard_numeric_policies() -> Result<(), String> {
    for (prefix, kind) in [("", "major"), ("1.", "minor"), ("1.2.", "patch")] {
        let old = format!("{prefix}18446744073709551616");
        let next = format!("{prefix}18446744073709551617");
        let text = format!("FROM org/image:{old}\n");
        let deps = providers::extract("Dockerfile", &text)?;
        assert_eq!(deps.len(), 1);
        let releases = BTreeMap::from([("docker:org/image".into(), vec![next.clone()])]);
        let groups = planner::plan(CONFIG, &deps, &releases)?;
        let update = &groups[0].updates[0];
        assert_eq!(update.next, next);
        let patched = providers::edit(&text, update)?;
        assert_eq!(patched, format!("FROM org/image:{next}\n"));
        let after = providers::extract("Dockerfile", &patched)?;
        assert!(planner::plan(CONFIG, &after, &releases)?.is_empty());
        assert!(
            providers::edit(
                &patched,
                &Update {
                    dep: after[0].clone(),
                    next: old
                }
            )
            .is_err()
        );
        let disabled = format!("{{versioning:'docker',{kind}:{{enabled:false}}}}");
        for config in [disabled.as_str(), "{versioning:'docker-rounded'}"] {
            assert!(planner::plan(config, &deps, &releases)?.is_empty());
        }
        for config in [
            "{versioning:'docker',allowedVersions:'>=1'}",
            "{versioning:'docker',packageRules:[{matchCurrentVersion:'<2',enabled:false}]}",
        ] {
            assert!(planner::plan(config, &deps, &releases).is_err());
        }
    }
    let text = "FROM org/image:1\n";
    let deps = providers::extract("Dockerfile", text)?;
    let releases = BTreeMap::from([(
        "docker:org/image".into(),
        vec!["2".into(), "18446744073709551616".into()],
    )]);
    for config in [
        "{versioning:'docker',allowedVersions:'>=1'}",
        "{versioning:'docker',separateMultipleMajor:true}",
    ] {
        let groups = planner::plan(config, &deps, &releases)?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].updates[0].next, "2");
    }
    Ok(())
}

#[test]
fn workflow_and_compose_share_exact_tag_order_and_length_limit() -> Result<(), String> {
    for (file, layout) in [
        (
            ".github/workflows/test.yml",
            "jobs:\n  test:\n    container: 'IMAGE'\n    services:\n      db:\n        image: IMAGE\n    steps:\n      - uses: docker://IMAGE\n",
        ),
        (
            "compose.yaml",
            "services:\n  db:\n    image: 'IMAGE' # keep\n",
        ),
    ] {
        let body = |tag: &str| {
            layout
                .replace("IMAGE", &format!("registry.example:5000/team/db:{tag}"))
                .replace('\n', "\r\n")
        };
        let oversized = "3".repeat(129);
        assert!(providers::extract(file, &body(&oversized))?.is_empty());
        for (old, next) in [
            ("1".to_owned(), "18446744073709551616".to_owned()),
            (
                "V1.18446744073709551616-ubi".into(),
                "1.18446744073709555712-ubi".into(),
            ),
            (
                "1.2.18446744073709551616".into(),
                "1.2.18446744073709555712".into(),
            ),
            ("1".repeat(128), "2".repeat(128)),
        ] {
            let text = body(&old);
            let deps = providers::extract(file, &text)?;
            assert_eq!(deps.len(), 1);
            let releases = BTreeMap::from([(
                "docker:registry.example:5000/team/db".into(),
                vec![next.clone(), oversized.clone()],
            )]);
            let groups = planner::plan(CONFIG, &deps, &releases)?;
            let update = &groups[0].updates[0];
            let edited = providers::edit(&text, update)?;
            assert_eq!(edited, body(&next));
            assert!(providers::edit(&edited, update).is_err());
            let invalid = Update {
                dep: deps[0].clone(),
                next: oversized.clone(),
            };
            assert!(providers::edit(&text, &invalid).is_err());
            let after = providers::extract(file, &edited)?;
            assert_eq!(after.len(), 1);
            assert!(planner::plan(CONFIG, &after, &releases)?.is_empty());
        }
    }
    Ok(())
}
