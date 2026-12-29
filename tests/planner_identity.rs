//! Group partitions compared with the pinned generateBranchName implementation.
//! Local publication still uses immutable tree identities.
use renovo::{
    Dependency,
    planner::{plan, plan_with_diagnostics},
};
use std::collections::BTreeMap;

fn fixture() -> (Vec<Dependency>, BTreeMap<String, Vec<String>>) {
    let deps =
        [("npm", "npm"), ("bun", "npm"), ("dockerfile", "docker")].map(|(manager, datasource)| {
            Dependency {
                manager: manager.into(),
                datasource: datasource.into(),
                name: "widget".into(),
                current: "1.0.0".into(),
                file: format!("{manager}/manifest"),
            }
        });
    let releases = ["npm", "docker"].map(|source| {
        (
            format!("{source}:widget"),
            ["1.0.1", "1.4.0", "2.0.0", "3.0.0"]
                .map(String::from)
                .to_vec(),
        )
    });
    (deps.into(), releases.into())
}

#[test]
fn explicit_slug_and_split_variants_preserve_branch_partitions() -> Result<(), String> {
    let (mut deps, releases) = fixture();
    let config = |slug: &str| {
        format!(
            "{{groupName:'Tooling', {slug} separateMultipleMajor:true,separateMultipleMinor:true,separateMinorPatch:true}}"
        )
    };
    for (slug, prefix) in [
        ("", "Tooling"),
        ("groupSlug:'platform',", "Tooling [platform]"),
    ] {
        let groups = plan(&config(slug), &deps, &releases)?;
        assert_eq!(groups.len(), 4);
        for suffix in [" (major) 2.x", " (major) 3.x", " 1.4.x", " (patch)"] {
            let group = groups
                .iter()
                .find(|g| g.name == format!("{prefix}{suffix}"))
                .unwrap();
            assert_eq!(group.updates.len(), 3);
        }
    }
    let by_manager = config("groupSlug:'{{manager}}',");
    let groups = plan(&by_manager, &deps, &releases)?;
    assert_eq!(groups.len(), 12);
    for group in &groups {
        assert_eq!(group.updates.len(), 1);
        assert!(
            group
                .name
                .starts_with(&format!("Tooling [{}]", group.updates[0].dep.manager))
        );
    }
    deps.reverse();
    assert_eq!(groups, plan(&by_manager, &deps, &releases)?);
    Ok(())
}

#[test]
fn rendered_titles_cannot_merge_with_literal_or_differently_named_groups() {
    let (deps, releases) = fixture();
    for config in [
        "{groupName:'Tools',groupSlug:'worker',packageRules:[{matchManagers:['bun'],groupName:'Tools [worker]'}]}",
        "{groupName:'Tools',groupSlug:'worker',packageRules:[{matchManagers:['bun'],groupName:'Other',groupSlug:'worker'}]}",
        "{groupName:'Tools',packageRules:[{matchManagers:['bun'],groupName:'Tools (major)'}]}",
        "{groupName:'Tools',separateMinorPatch:true,packageRules:[{matchManagers:['bun'],groupName:'Tools (patch)'}]}",
        "{groupSlug:'without-name'}",
        "{groupName:'Tools',groupSlug:'{{packageFile}}'}",
    ] {
        assert!(plan(config, &deps, &releases).is_err(), "{config}");
    }
    for slug in [
        "",
        "../main",
        "Feature",
        "two words",
        "foo--bar",
        "-start",
        "end-",
        &"a".repeat(129),
    ] {
        assert!(
            plan(
                &format!("{{groupName:'Tools',groupSlug:'{slug}'}}"),
                &[],
                &releases
            )
            .is_err()
        );
    }
}

#[test]
fn failed_lookups_block_only_the_matching_slug() -> Result<(), String> {
    let (deps, mut releases) = fixture();
    releases.remove("docker:widget");
    let cfg = "{groupName:'Tooling',groupSlug:'{{datasource}}',separateMajorMinor:false}";
    let (groups, warnings) = plan_with_diagnostics(cfg, &deps, &releases)?;
    assert_eq!(warnings.len(), 1);
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "Tooling [npm]");
    assert_eq!(groups[0].updates.len(), 2);
    Ok(())
}
