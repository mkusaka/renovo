use renovo::{
    Update,
    custom::{self, CustomManagers},
    planner,
};
use std::collections::BTreeMap;

const CONFIG: &str = r#"{
    customManagers:[{
        customType:'regex',
        managerFilePatterns:['/^config\\.txt$/i'],
        matchStrings:['(?<vendor>[a-z]+)/(?<tool>[a-z]+)=(?<currentValue>v[0-9.]+)'],
        depNameTemplate:'{{{vendor}}}/{{tool}}',
        datasourceTemplate:'github-tags',
        versioningTemplate:'semver',
    }],
    packageRules:[{matchManagers:['custom.regex'], groupName:'manual'}],
}"#;

#[test]
fn custom_round_trip_and_planner() -> Result<(), String> {
    let config = CustomManagers::parse(CONFIG)?;
    let source = "before\r\nacme/run=v1.0.0\r\nafter";
    assert!(config.extract("ignored.txt", source)?.is_empty());
    let deps = config.extract("CONFIG.TXT", source)?;
    assert_eq!(deps.len(), 1);
    let releases = BTreeMap::from([("github-tags:acme/run".into(), vec!["1.1.0".into()])]);
    let plan = planner::plan(CONFIG, &deps, &releases)?;
    assert_eq!(plan[0].name, "manual");
    assert_eq!(
        config.edit(source, &plan[0].updates[0])?,
        "before\r\nacme/run=v1.1.0\r\nafter"
    );
    Ok(())
}

#[test]
fn direct_capture_and_inherited_managers() -> Result<(), String> {
    let base = r#"{customManagers:[{customType:'regex',managerFilePatterns:['*.env'],
        matchStrings:['(?<datasource>[a-z]+):(?<packageName>[a-z]+)=(?<currentValue>[0-9.]+)']}]}"#;
    let config = CustomManagers::parse_layers(
        &["{extends:['org:base']}", CONFIG],
        &BTreeMap::from([("org:base".into(), base.into())]),
    )?;
    let deps = config.extract("a.env", "npm:tool=1.0.0")?;
    assert_eq!(deps[0].name, "tool");
    assert_eq!(deps[0].datasource, "npm");
    assert_eq!(config.extract("config.txt", "org/tool=v1.0.0")?.len(), 1);
    Ok(())
}

#[test]
fn unsupported_templates_strategies_and_captures_fail_early() {
    for config in [
        CONFIG.replace("{{tool}}", "{{missing}}"),
        CONFIG.replace("customType:'regex'", "customType:'jsonata'"),
        CONFIG.replace(
            "customType:'regex'",
            "customType:'regex',matchStringsStrategy:'recursive'",
        ),
        CONFIG.replace("currentValue", "unknown"),
        CONFIG.replace("versioningTemplate", "extra"),
    ] {
        assert!(planner::plan(&config, &[], &BTreeMap::new()).is_err());
    }
}

#[test]
fn ambiguous_stale_and_nonversion_edits_are_rejected() -> Result<(), String> {
    let input = "a/b=v1.0.0";
    let dep = custom::extract("config.txt", input, CONFIG)?.remove(0);
    let mut update = Update {
        dep,
        next: "v1.1.0".into(),
    };
    assert!(custom::edit(&format!("{input} {input}"), &update, CONFIG).is_err());
    assert!(custom::edit("a/b=v1.2.0", &update, CONFIG).is_err());
    for next in ["v0.9.0", "v2.0.0\nextra", "2.0.0"] {
        update.next = next.into();
        assert!(custom::edit(input, &update, CONFIG).is_err());
    }
    Ok(())
}
