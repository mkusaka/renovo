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
