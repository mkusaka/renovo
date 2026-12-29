//! Group admission differs between an unavailable catalog and an observed
//! catalog with no release matching the declared range.
use renovo::{Group, planner, providers};
use std::collections::BTreeMap;

const WEB: &str = "web/package.json";
const LOCK: &str = "web/package-lock.json";
const CONFIG: &str = r#"{
    rangeStrategy: "bump",
    packageRules: [
        {matchPackageNames:["existing","added"], groupName:"weekly"},
        {matchPackageNames:["independent"], groupName:"separate"}
    ]
}"#;

fn plan(added: Option<&[&str]>, file: &str) -> Result<(Vec<Group>, Vec<String>), String> {
    let mut files: BTreeMap<String, String> = BTreeMap::from([
        (LOCK.to_owned(), r#"{"lockfileVersion":3}"#.into()),
        (
            WEB.to_owned(),
            r#"{"dependencies":{"existing":"^1.0.0","independent":"1.0.0"}}"#.into(),
        ),
    ]);
    if file == WEB {
        files.insert(file.into(), r#"{"dependencies":{"existing":"^1.0.0","independent":"1.0.0"},"devDependencies":{"added":"~1.0.0"}}"#.into());
    } else {
        files.insert(
            file.into(),
            r#"{"devDependencies":{"added":"~1.0.0"}}"#.into(),
        );
    }
    let mut deps = Vec::new();
    for (path, body) in &files {
        if path != LOCK {
            deps.extend(providers::extract(path, body)?);
        }
    }
    let mut catalog = BTreeMap::from([
        (
            "npm:existing".to_owned(),
            vec!["1.0.0".to_owned(), "1.1.0".to_owned()],
        ),
        ("npm:independent".to_owned(), vec!["1.0.1".to_owned()]),
    ]);
    if let Some(rows) = added {
        catalog.insert(
            "npm:added".into(),
            rows.iter().map(|s| (*s).to_owned()).collect(),
        );
    }
    planner::plan_with_files(
        &[CONFIG],
        &BTreeMap::new(),
        &deps,
        &catalog,
        None,
        None,
        Some(&files),
    )
}

#[test]
fn unavailable_catalog_holds_the_entire_affected_group() -> Result<(), String> {
    for added in [None, Some([].as_slice())] {
        let (groups, warnings) = plan(added, WEB)?;
        assert_eq!(warnings, ["npm:added: missing releases"]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "separate");
        assert_eq!(groups[0].updates[0].dep.name, "independent");
    }
    Ok(())
}

#[test]
fn observed_catalog_without_a_satisfying_release_skips_only_that_declaration() -> Result<(), String>
{
    for rows in [["0.9.0", "1.1.0"], ["1.1.0", "2.0.0"]] {
        let (groups, warnings) = plan(Some(&rows), WEB)?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), 2);
        let weekly = groups.iter().find(|g| g.name == "weekly").unwrap();
        assert_eq!(weekly.updates.len(), 1);
        assert_eq!(weekly.updates[0].dep.name, "existing");
        assert_eq!(weekly.updates[0].next, "^1.1.0");
    }
    Ok(())
}

#[test]
fn sparse_catalog_semantics_stay_local_to_the_sibling_lock() -> Result<(), String> {
    for file in [
        WEB,
        "api/package.json",
        "web/nested/package.json",
        "web-client/package.json",
    ] {
        let (groups, warnings) = plan(Some(&["1.0.3"]), file)?;
        assert!(warnings.is_empty());
        let weekly = groups.iter().find(|g| g.name == "weekly").unwrap();
        let added = weekly.updates.iter().find(|u| u.dep.name == "added");
        if file == WEB {
            assert!(added.is_none());
        } else {
            let update = added.unwrap();
            assert_eq!(update.dep.file, file);
            assert_eq!(update.next, "~1.0.3");
        }
    }
    Ok(())
}
