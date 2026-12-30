//! Scoped exclusions apply while resolving a trusted local preset tree.
use renovo::{
    Dependency,
    planner::{inspect::inspect, operations::assess, plan_layers},
};
use std::collections::BTreeMap;

fn run(layers: &[&str]) -> Result<Vec<String>, String> {
    let catalog = BTreeMap::from([
        (
            "org:bundle".into(),
            "{extends:['group:allNonMajor','schedule:weekly']}".into(),
        ),
        (
            "org:selectors".into(),
            "{extends:['packages:react','packages:vite']}".into(),
        ),
        (
            "org:drop".into(),
            "{extends:['org:selectors'],ignorePresets:['packages:react']}".into(),
        ),
        (
            "org:blocked".into(),
            "{extends:[':disableRenovate']}".into(),
        ),
    ]);
    let deps = ["react", "react-dom", "vite", "@vitejs/plugin-react"].map(|name| Dependency {
        manager: "npm".into(),
        datasource: "npm".into(),
        name: name.into(),
        file: "package.json".into(),
        current: "1.0.0".into(),
    });
    let releases = deps
        .iter()
        .map(|dep| (format!("npm:{}", dep.name), vec!["1.1.0".into()]))
        .collect();
    let (groups, diagnostics) = plan_layers(layers, &catalog, &deps, &releases)?;
    assert!(diagnostics.is_empty());
    Ok(groups.into_iter().map(|g| g.name).collect())
}

#[test]
fn nested_schedules_and_groups_are_omitted_independently() -> Result<(), String> {
    assert_eq!(
        run(&["{extends:['org:bundle'],ignorePresets:'schedule:earlyMondays'}"])?,
        ["all non-major dependencies"]
    );
    assert_eq!(
        run(&["{extends:['org:bundle'],ignorePresets:['group:allNonMajor','schedule:weekly']}"])?
            .len(),
        4
    );
    assert_eq!(
        run(&["{extends:['org:bundle'],ignorePresets:['org:bundle']}"])?.len(),
        4
    );
    assert!(run(&["{extends:['org:bundle'],ignorePresets:['schedule:Weekly']}"]).is_err());
    assert!(run(&["{extends:['org:blocked']}"])?.is_empty());
    assert_eq!(
        run(&["{extends:['org:blocked'],ignorePresets:[':disableRenovate']}"])?.len(),
        4
    );
    Ok(())
}

#[test]
fn first_nonempty_list_wins_and_siblings_do_not_inherit_each_other() -> Result<(), String> {
    let rule = "{packageRules:[{extends:['org:drop'],groupName:'tools'}]}";
    assert_eq!(run(&[rule])?, ["npm:react", "npm:react-dom", "tools"]);
    let root = "{ignorePresets:['packages:vite'],packageRules:[{extends:['org:drop'],ignorePresets:['packages:react'],groupName:'tools'}]}";
    assert_eq!(
        run(&[root])?,
        ["npm:@vitejs/plugin-react", "npm:vite", "tools"]
    );
    let siblings = "{packageRules:[{extends:['org:selectors'],ignorePresets:['packages:vite'],groupName:'a'},{extends:['org:selectors'],ignorePresets:['packages:react'],groupName:'b'}]}";
    assert_eq!(run(&[siblings])?, ["a", "b"]);
    assert_eq!(
        run(&["{ignorePresets:['group:all']}", "{extends:['group:all']}"])?,
        ["all dependencies"]
    );
    assert_eq!(
        run(&["{extends:['group:all']}", "{ignorePresets:['group:all']}"])?,
        ["all dependencies"]
    );
    Ok(())
}

#[test]
fn unsupported_inputs_and_selector_loss_stay_closed() {
    for source in [
        "{ignorePresets:[true]}",
        "{ignorePresets:null}",
        "{ignorePresets:['']}",
        "{ignorePresets:'{{manager}}'}",
        "{extends:['config:recommended'],ignorePresets:['config:recommended']}",
        "{extends:['github>org/private'],ignorePresets:['github>org/private']}",
        "{extends:['group:vite'],ignorePresets:['packages:vite']}",
        "{extends:['group:test'],ignorePresets:['packages:unitTest']}",
        "{packageRules:[{extends:['packages:vite'],ignorePresets:['packages:vite'],enabled:false}]}",
        "{extends:['group:all'],ignorePresets:['group:all'],unsupported:true}",
        "{extends:['renovo:recommendedGroups'],ignorePresets:['group:vite']}",
    ] {
        assert!(run(&[source]).is_err(), "{source}");
    }
    assert!(
        assess("{extends:['config:best-practices'],ignorePresets:['config:best-practices']}")
            .is_err()
    );
    assert_eq!(
        inspect("{extends:['group:all'],ignorePresets:'group:all'}"),
        Default::default()
    );
    assert_eq!(inspect("{ignorePresets:[false]}").malformed_config, 1);
}
