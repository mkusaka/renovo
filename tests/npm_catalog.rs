use renovo::{planner, providers};
use std::collections::BTreeMap;

#[test]
fn compare_bump_to_lowest_available_in_range_for_locked_catalogs() -> Result<(), String> {
    let path = "web/package.json";
    for (range, releases, expected) in [
        ("^1.0.0", vec!["1.4.0"], None),
        ("^1.0.0", vec!["2.0.0"], None),
        ("^1.0.0", vec!["1.4.0-beta.2", "2.0.0"], None),
        ("~1.0.0", vec!["1.1.0"], None),
        ("^1.0.0", vec!["1.4.0", "1.2.0"], Some("^1.4.0")),
        ("^1.0.0", vec!["1.4.0", "1.0.0"], Some("^1.4.0")),
        ("^0.2.0", vec!["0.2.2"], None),
        ("^0.2.0", vec!["0.3.1", "0.2.2"], Some("^0.3.1")),
        ("~1.2.0", vec!["1.2.3", "1.2.3"], None),
        ("~1.2.0", vec!["1.2.3", "1.3.1"], Some("~1.3.1")),
        ("1.0.0", vec!["1.4.0"], Some("1.4.0")),
    ] {
        let source = format!(r#"{{"dependencies":{{"widget":"{range}"}}}}"#);
        let deps = providers::extract(path, &source)?;
        let mut files = BTreeMap::from([
            (path.to_owned(), source),
            ("web/package-lock.json".into(), "{}".into()),
        ]);
        let catalog = BTreeMap::from([(
            "npm:widget".to_owned(),
            releases.into_iter().map(String::from).collect(),
        )]);
        let plan = |files: &BTreeMap<String, String>| {
            planner::plan_with_files(
                &["{rangeStrategy:'bump'}"],
                &BTreeMap::new(),
                &deps,
                &catalog,
                None,
                None,
                Some(files),
            )
        };
        let (groups, warnings) = plan(&files)?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), usize::from(expected.is_some()));
        if let Some(next) = expected {
            assert_eq!(groups[0].updates[0].next, next);
        } else {
            files.remove("web/package-lock.json");
            files.insert("package-lock.json".into(), "{}".into());
            assert_eq!(plan(&files)?.0.len(), 1);
        }
    }
    Ok(())
}
