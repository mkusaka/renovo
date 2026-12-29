//! Historical slices from public metadata. All tests are strictly offline.
use renovo::{isolation, planner, providers, publish, registry};
use std::collections::BTreeMap;

const CRATE: &[u8] = include_bytes!("../fixtures/registry-projections/crate.json");
const NPM: &[u8] = include_bytes!("../fixtures/registry-projections/npm.json");
const GEM: &[u8] = include_bytes!("../fixtures/registry-projections/rubygems.json");

#[test]
fn registry_slices_pin_three_targets_and_separate_jobs() -> Result<(), String> {
    let mut files = BTreeMap::new();
    let mut releases = BTreeMap::new();
    let mut wanted = BTreeMap::new();
    let mut deps = Vec::new();
    for (file, text, body, expected) in [
        (
            "package.json",
            r#"{"dependencies":{"example-js":"3.0.0"}}"#,
            NPM,
            "3.0.1",
        ),
        (
            "Cargo.toml",
            "[dependencies]\nexample-rs = '1.11.2'\n",
            CRATE,
            "1.12.0",
        ),
        ("Gemfile", "gem 'example-rb', '12.3.2'\n", GEM, "12.3.3"),
    ] {
        let found = providers::extract(file, text)?;
        assert_eq!(found.len(), 1);
        let dep = &found[0];
        let versions = registry::releases_for(&dep.datasource, &dep.name, body)?;
        releases.insert(format!("{}:{}", dep.datasource, dep.name), versions);
        wanted.insert(file.to_owned(), text.replace(&dep.current, expected));
        files.insert(file.to_owned(), text.to_owned());
        deps.extend(found);
    }
    assert_eq!(releases["crate:example-rs"], ["1.11.2", "1.12.0"]);
    assert_eq!(
        releases["rubygems:example-rb"],
        ["12.3.2", "12.3.3", "13.0.0.pre.1"]
    );
    let config = "{groupName:'snapshot'}";
    let groups = planner::plan(config, &deps, &releases)?;
    let [group] = groups.as_slice() else {
        return Err("expected one snapshot group".into());
    };
    assert_eq!(isolation::jobs(group)?.len(), 3);
    let patch = publish::reconstruct(group, &files)?;
    assert_eq!(patch, wanted);
    let mut after = Vec::new();
    for (file, text) in patch {
        after.extend(providers::extract(&file, &text)?);
    }
    assert!(planner::plan(config, &after, &releases)?.is_empty());
    Ok(())
}

#[test]
fn raw_inspection_preserves_deprecated_metadata_and_validates_identity() -> Result<(), String> {
    let retired = include_bytes!("../fixtures/registry-projections/deprecated.json");
    assert_eq!(
        registry::releases_for("npm", "example-retired", retired)?,
        ["1.2.0", "1.3.0"]
    );
    assert!(registry::releases_for("npm", "other", NPM).is_err());
    assert!(registry::releases_for("crate", "other", CRATE).is_err());
    Ok(())
}
