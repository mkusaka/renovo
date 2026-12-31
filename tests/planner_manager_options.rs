//! Scoped policies never authorize new managers or network access.
use renovo::planner::inspect::{Report, inspect};
use renovo::{planner, providers};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[path = "../src/planner/config/managers.rs"]
mod managers;

#[test]
fn every_scoped_manager_can_filter_its_own_manifest() -> Result<(), String> {
    let matrix: Value = serde_json::from_str(include_str!("../fixtures/provider-matrix.json"))
        .map_err(|e| e.to_string())?;
    let mut records = BTreeMap::new();
    for (path, body) in matrix["files"].as_object().unwrap() {
        let mut deps = providers::extract(path, body.as_str().unwrap())?;
        assert_eq!(deps.len(), 1);
        let dep = deps.remove(0);
        assert!(records.insert(dep.manager.clone(), dep).is_none());
    }
    assert_eq!(managers::IDS.len(), 117);
    assert!(managers::IDS.windows(2).all(|pair| pair[0] < pair[1]));
    for &manager in managers::IDS {
        let dep = &records[manager];
        // The reviewed Elm compiler uses the package lookup identity
        // elm/compiler and the distinct declaration name elm. The original
        // compiler manifest is required to resolve the local alias.
        let elm_files = BTreeMap::from([(
            dep.file.clone(),
            matrix["files"][&dep.file].as_str().unwrap().to_owned(),
        )]);
        let run = |options: Value| {
            let config = json!({"ignorePaths":["**"], (manager):options}).to_string();
            assert_eq!(inspect(&config), Report::default());
            if manager == "elm" {
                planner::plan_with_files(
                    &[&config],
                    &BTreeMap::new(),
                    std::slice::from_ref(dep),
                    &BTreeMap::new(),
                    None,
                    None,
                    Some(&elm_files),
                )
            } else {
                planner::plan_with_diagnostics(&config, std::slice::from_ref(dep), &BTreeMap::new())
            }
        };
        assert!(!run(json!({"ignorePaths":[]}))?.1.is_empty(), "{manager}");
        assert!(
            !run(json!({"ignorePaths":[], "enabled":true}))?.1.is_empty(),
            "{manager}"
        );
        for filtered in [
            json!({"ignorePaths":[], "enabled":false}),
            json!({"ignorePaths":[dep.file]}),
            json!({"ignorePaths":[], "includePaths":["absent/**"]}),
            json!({"ignorePaths":[], "ignoreDeps":[if manager == "elm" { "elm" } else { dep.name.as_str() }]}),
        ] {
            let (groups, warnings) = run(filtered)?;
            assert!(groups.is_empty() && warnings.is_empty(), "{manager}");
        }
        if manager == "elm" {
            assert!(
                !run(json!({"ignorePaths":[], "ignoreDeps":["elm/compiler"]}))?
                    .1
                    .is_empty()
            );
            assert!(
                planner::plan_with_diagnostics(
                    r#"{"elm":{"ignoreDeps":["elm"]}}"#,
                    std::slice::from_ref(dep),
                    &BTreeMap::new(),
                )
                .is_err()
            );
        }
    }
    Ok(())
}

#[test]
fn scoped_cargo_ignores_the_local_alias_across_layers() -> Result<(), String> {
    let body = "[dependencies]\nlocal = { package = 'library', version = '1.0.0' }\n";
    let files = BTreeMap::from([("Cargo.toml".into(), body.into())]);
    let deps = providers::extract("Cargo.toml", body)?;
    let run = |layers: &[&str]| {
        planner::plan_with_files(
            layers,
            &BTreeMap::new(),
            &deps,
            &BTreeMap::new(),
            None,
            None,
            Some(&files),
        )
    };
    let base = "{cargo:{ignoreDeps:['local']}}";
    assert!(run(&[base, "{cargo:{ignoreDeps:[]}}"])?.1.is_empty());
    for other in [
        "{cargo:{ignoreDeps:['library']}}",
        "{npm:{ignoreDeps:['local']}}",
    ] {
        assert_eq!(run(&[other])?.1, ["crate:library: missing releases"]);
    }
    Ok(())
}

#[test]
fn unknown_managers_and_unsupported_options_cannot_enter_through_inspection() {
    for unknown in ["managers", "Cargo", "custom.regex", "sbt-version"] {
        let config = json!({(unknown): {}}).to_string();
        assert_eq!(inspect(&config).unsupported_root_keys, 1);
        assert!(planner::plan(&config, &[], &BTreeMap::new()).is_err());
    }
    for bad in [
        "{cargo:{rangeStrategy:'bump'}}",
        "{'github-actions':{enabled:1}}",
        "{npm:{ignorePaths:null}}",
        "{cargo:{ignoreDeps:[]},cargo:{}}",
        "{nuget:{ignoreDeps:[false]}}",
    ] {
        assert_eq!(inspect(bad).malformed_config, 1);
        assert!(planner::plan(bad, &[], &BTreeMap::new()).is_err());
    }
    let rule = "{packageRules:[{matchManagers:['cargo'],cargo:{}}]}";
    assert_eq!(inspect(rule).unsupported_rule_keys, 1);
    assert!(planner::plan(rule, &[], &BTreeMap::new()).is_err());
}
