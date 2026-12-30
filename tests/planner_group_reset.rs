//! Pinned branchifyUpgrades groups for synthetic patch releases.
use renovo::{planner::plan, providers};
use std::collections::BTreeMap;

#[test]
fn literal_empty_labels_reset_like_null_without_trimming() -> Result<(), String> {
    let deps = providers::extract(
        "package.json",
        r#"{"dependencies":{"a":"1.0.0","b":"1.0.0","c":"1.0.0","d":"1.0.0"}}"#,
    )?;
    let releases = deps
        .iter()
        .map(|dep| (format!("npm:{}", dep.name), vec!["1.0.1".to_string()]))
        .collect::<BTreeMap<_, _>>();
    for (config, expected) in [
        ("{groupName:''}", vec!["a", "b", "c", "d"]),
        (
            "{groupName:'weekly',patch:{groupName:''}}",
            vec!["a", "b", "c", "d"],
        ),
        (
            "{groupName:'weekly',groupSlug:'slug',patch:{groupName:''}}",
            vec!["a", "b", "c", "d"],
        ),
        (
            "{groupName:'weekly',packageRules:[{matchPackageNames:['a','b'],groupName:''}]}",
            vec!["a", "b", "cd"],
        ),
        (
            "{groupName:'weekly',groupSlug:'w',packageRules:[{matchPackageNames:['a','b'],groupName:''}]}",
            vec!["a", "b", "cd"],
        ),
        (
            "{extends:['group:allNonMajor'],packageRules:[{matchPackageNames:['a','b'],groupName:''}]}",
            vec!["a", "b", "cd"],
        ),
        (
            "{groupName:'weekly',packageRules:[{matchPackageNames:['a','b'],groupName:''},{matchPackageNames:['b'],groupName:'other'}]}",
            vec!["a", "b", "cd"],
        ),
    ] {
        let groups = plan(config, &deps, &releases)?;
        assert_eq!(
            groups,
            plan(&config.replace("''", "null"), &deps, &releases)?
        );
        assert!(groups.iter().all(|g| !g.name.is_empty()));
        let mut partitions: Vec<String> = groups
            .iter()
            .map(|g| g.updates.iter().map(|u| u.dep.name.as_str()).collect())
            .collect();
        partitions.sort();
        assert_eq!(partitions, expected, "{config}");
    }
    for label in [" ", "{{manager}}"] {
        let groups = plan(&format!("{{groupName:'{label}'}}"), &deps, &releases)?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].updates.len(), 4);
    }
    for config in [
        "{groupName:'',groupName:null}",
        "{patch:{groupName:'',groupName:'weekly'}}",
        "{packageRules:[{matchManagers:['npm'],groupName:'old',groupName:''}]}",
        "{groupName:'',groupSlug:'still-needs-label'}",
    ] {
        assert!(plan(config, &deps, &releases).is_err());
    }
    Ok(())
}

#[test]
fn standalone_preset_slugs_participate_before_label_rendering() -> Result<(), String> {
    let deps = providers::extract(
        "package.json",
        r#"{"dependencies":{"a":"1.0.0","b":"1.0.0"}}"#,
    )?;
    let releases = deps
        .iter()
        .map(|dep| (format!("npm:{}", dep.name), vec!["1.0.1".to_owned()]))
        .collect();
    for (preset, title, slug) in [
        ("group:all", "all dependencies", "all"),
        (
            "group:allNonMajor",
            "all non-major dependencies",
            "all-minor-patch",
        ),
    ] {
        let run = |extra: &str| {
            let config = format!(
                "{{extends:['{preset}'],packageRules:[{{matchPackageNames:['a'],{extra}}}]}}"
            );
            plan(&config, &deps, &releases)
        };
        let short = run("enabled:true")?;
        assert_eq!(short.len(), 1);
        assert_eq!(short[0].name, title);
        let shared = run(&format!("groupSlug:'{slug}'"))?;
        assert_eq!(shared.len(), 1);
        assert_eq!(shared[0].name, format!("{title} [{slug}]"));
        assert_eq!(shared[0].updates.len(), 2);
        let split = run(&format!("groupName:'{title}'"))?;
        assert_eq!(split.len(), 2);
        assert_eq!(split[0].name, title);
        assert_eq!(split[1].name, shared[0].name);
        assert_eq!(split[0].updates[0].dep.name, "a");
        assert_eq!(split[1].updates[0].dep.name, "b");
    }
    Ok(())
}

#[test]
fn slug_only_override_leaves_release_types_outside_the_preset_ungrouped() -> Result<(), String> {
    let deps = providers::extract(
        "package.json",
        r#"{"dependencies":{"a":"1.0.0","b":"1.0.0"}}"#,
    )?;
    let releases = deps
        .iter()
        .map(|dep| {
            (
                format!("npm:{}", dep.name),
                vec!["1.0.1".into(), "2.0.0".into()],
            )
        })
        .collect();
    let rule = "packageRules:[{matchPackageNames:['a'],groupSlug:'all-minor-patch'}]";
    let config = format!("{{extends:['group:allNonMajor'],{rule}}}");
    let groups = plan(&config, &deps, &releases)?;
    let mut partitions: Vec<String> = groups
        .iter()
        .map(|group| {
            group
                .updates
                .iter()
                .map(|update| update.dep.name.as_str())
                .collect()
        })
        .collect();
    partitions.sort();
    assert_eq!(partitions, ["a", "ab", "b"]);
    for orphan in [
        format!("{{{rule}}}"),
        r#"{
            extends:["group:allNonMajor"],
            packageRules:[{
                matchPackageNames:["a"], matchUpdateTypes:["major"],
                groupSlug:"all-minor-patch"
            }]
        }"#
        .into(),
    ] {
        assert_eq!(
            plan(&orphan, &deps, &releases).unwrap_err(),
            "groupSlug requires a nonempty groupName"
        );
    }
    Ok(())
}

#[test]
fn reset_collision_qualifies_only_the_affected_release_line() -> Result<(), String> {
    let deps = providers::extract(
        "package.json",
        r#"{"dependencies":{"a":"1.0.0","b":"1.0.0"}}"#,
    )?;
    let releases = BTreeMap::from([
        ("npm:a".into(), vec!["1.0.1".into(), "2.0.0".into()]),
        (
            "npm:b".into(),
            vec!["1.0.1".into(), "2.0.0".into(), "3.0.0".into()],
        ),
    ]);
    let config = r#"{
        extends:["group:all"],
        separateMajorMinor:true, separateMultipleMajor:true,
        packageRules:[{
            matchPackageNames:["a"], matchUpdateTypes:["major"],
            groupName:"all dependencies"
        }]
    }"#;
    let groups = plan(config, &deps, &releases)?;
    let summary: BTreeMap<_, _> = groups
        .iter()
        .map(|group| {
            (
                group.name.as_str(),
                group
                    .updates
                    .iter()
                    .map(|u| u.dep.name.as_str())
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        BTreeMap::from([
            ("all dependencies", vec!["a", "b"]),
            ("all dependencies (major) 2.x", vec!["a"]),
            ("all dependencies [all] (major) 2.x", vec!["b"]),
            ("all dependencies (major) 3.x", vec!["b"]),
        ])
    );
    Ok(())
}
