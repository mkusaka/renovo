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
