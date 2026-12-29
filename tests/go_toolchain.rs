use renovo::{
    Update, planner,
    providers::{edit, extract},
    registry,
};
use std::collections::BTreeMap;

#[test]
fn go_runtime_and_module_releases_have_separate_identities() -> Result<(), String> {
    let file = "tools/go.mod";
    let src = "module example.org/tool\r\n\r\n\ttoolchain\tgo1.27.3 // preferred\r\ngo 1.26.0\r\nrequire (\r\n\texample.org/lib v1.27.3 // indirect\r\n)\r\n";
    let deps = extract(file, src)?;
    assert_eq!(deps.len(), 2);
    let runtime = deps
        .iter()
        .find(|d| d.datasource == "golang-version")
        .unwrap();
    assert_eq!(runtime.manager, "gomod");
    assert_eq!(runtime.name, "go");
    assert_eq!(runtime.current, "1.27.3");
    let versions = registry::releases_for("golang-version", "go", br#"[{"version":"go1.27.4"}]"#)?;
    let releases = BTreeMap::from([
        ("golang-version:go".to_owned(), versions),
        ("go:example.org/lib".to_owned(), vec!["v1.27.3".to_owned()]),
    ]);
    let groups = planner::plan("{}", &deps, &releases)?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].updates.len(), 1);
    let update = &groups[0].updates[0];
    assert_eq!(&update.dep, runtime);
    let output = edit(src, update)?;
    assert_eq!(output, src.replace("go1.27.3", "go1.27.4"));
    assert!(edit(&output, update).is_err());
    assert!(planner::plan("{}", &extract(file, &output)?, &releases)?.is_empty());
    Ok(())
}

#[test]
fn go_minimum_is_never_changed_by_toolchain_updates() -> Result<(), String> {
    for source in [
        "go 1.25\n",
        "go 1.26.1\ntoolchain default\n",
        "go 1.25\ntoolchain go1.24.9\n",
        "go 1.26rc1\ntoolchain go1.27.0\n",
        "toolchain go1.25\n",
        "toolchain go1.25.3-custom\n",
        "toolchain go1.25.3+local\n",
        "replace (\n  toolchain go1.24.0\n)\n",
        "// toolchain go1.25.3\n",
    ] {
        assert!(extract("go.mod", source)?.is_empty());
    }
    for directive in ["go 1.26", "toolchain go1.26.3"] {
        let text = format!("{directive}\n{directive}\n");
        assert!(extract("go.mod", &text).is_err());
    }
    let source = "go 1.25\ntoolchain go1.25.3\n";
    let dep = extract("go.mod", source)?.remove(0);
    for next in [
        "1.24.9",
        "1.25.3",
        "1.26",
        "1.26.0-rc.1",
        "1.26.0+local",
        "2.0.0",
        "go1.26.0",
    ] {
        assert!(
            edit(
                source,
                &Update {
                    dep: dep.clone(),
                    next: next.to_owned()
                }
            )
            .is_err()
        );
    }
    Ok(())
}

#[test]
fn pseudo_versions_are_exact_pins_when_no_new_release_is_observed() -> Result<(), String> {
    let versions = [
        "v0.0.0-20250102123456-0123456789ab",
        "v1.2.4-0.20250102123456-abcdef012345",
    ];
    let source = format!(
        "require (\n example.org/first {}\n example.org/second {} // indirect\n)\n",
        versions[0], versions[1]
    );
    let deps = extract("go.mod", &source)?;
    assert_eq!(
        deps.iter()
            .map(|dep| dep.current.as_str())
            .collect::<Vec<_>>(),
        versions
    );
    let catalog = deps
        .iter()
        .map(|dep| (format!("go:{}", dep.name), vec![dep.current.clone()]))
        .collect();
    assert!(planner::plan("{}", &deps, &catalog)?.is_empty());
    Ok(())
}

#[test]
fn grouped_go_history_preserves_language_floors_and_pseudo_pins() -> Result<(), String> {
    use renovo::publish;

    // Only the two observed version transitions come from the tftidy and
    // trending history replay. The module paths and contents are synthetic.
    const CONFIG: &str = "{packageRules:[{matchManagers:['gomod'],groupName:'Go tools'}]}";
    const BASE: &str = "1111111111111111111111111111111111111111";
    const ADVANCED: &str = "2222222222222222222222222222222222222222";
    let manifests = |pin: &str| {
        BTreeMap::from([
            (
                "first/go.mod".to_owned(),
                format!(
                    "module example.org/first\n\ngo 1.25.0\n\ntoolchain go{pin}\n\n\
                    require (\n\texample.org/initial v0.0.0-20250201123456-0123456789ab\n\
                    \texample.org/post v1.2.4-0.20250302123456-abcdef012345 // indirect\n)\n"
                ),
            ),
            (
                "second/go.mod".to_owned(),
                format!(
                    "module example.org/second\r\n\r\ngo 1.25.0\r\ntoolchain go{pin} // previous go1.27.2\r\n\
                    require example.org/pre v1.3.0-rc.1.0.20250403123456-fedcba987654\r\n"
                ),
            ),
        ])
    };
    let before = manifests("1.27.2");
    let expected = manifests("1.27.3");
    let catalog = BTreeMap::from([
        (
            "golang-version:go".into(),
            registry::releases_for(
                "golang-version",
                "go",
                br#"[{"version":"go1.27.2"},{"version":"go1.27.3"}]"#,
            )?,
        ),
        (
            "go:example.org/initial".into(),
            vec!["v0.0.0-20250201123456-0123456789ab".into()],
        ),
        (
            "go:example.org/post".into(),
            vec!["v1.2.4-0.20250302123456-abcdef012345".into()],
        ),
        (
            "go:example.org/pre".into(),
            vec!["v1.3.0-rc.1.0.20250403123456-fedcba987654".into()],
        ),
    ]);
    let replan = |files: &BTreeMap<String, String>| {
        let mut deps = Vec::new();
        for (file, body) in files {
            deps.extend(extract(file, body)?);
        }
        assert_eq!(deps.len(), 5);
        let (groups, warnings) = planner::plan_with_diagnostics(CONFIG, &deps, &catalog)?;
        assert!(warnings.is_empty());
        Ok::<_, String>(groups)
    };
    let groups = replan(&before)?;
    assert_eq!(groups.len(), 1);
    let group = &groups[0];
    assert_eq!(group.updates.len(), 2);
    for item in &group.updates {
        assert_eq!(item.dep.datasource, "golang-version");
        assert_eq!(item.dep.current, "1.27.2");
        assert_eq!(item.next, "1.27.3");
    }
    let patch = publish::reconstruct(group, &before)?;
    assert_eq!(patch, expected);
    let checked = publish::validate(group, &before, &patch, BASE, BASE)?;
    assert_eq!(checked.files(), &expected);
    assert!(replan(checked.files())?.is_empty());

    assert!(publish::validate(group, &before, &patch, BASE, ADVANCED).is_err());
    assert!(publish::validate(group, &expected, &patch, BASE, BASE).is_err());
    let mut partial = patch.clone();
    partial.remove("second/go.mod");
    assert!(publish::validate(group, &before, &partial, BASE, BASE).is_err());
    for (file, old, replacement) in [
        ("first/go.mod", "go 1.25.0", "go 1.27.3"),
        ("second/go.mod", "go 1.25.0", "go 1.27.3"),
        ("first/go.mod", "0123456789ab", "0123456789ac"),
        ("first/go.mod", "abcdef012345", "abcdef012346"),
        ("second/go.mod", "fedcba987654", "fedcba987655"),
    ] {
        let mut changed = patch.clone();
        changed.insert(file.into(), patch[file].replace(old, replacement));
        assert!(publish::validate(group, &before, &changed, BASE, BASE).is_err());
    }
    Ok(())
}
