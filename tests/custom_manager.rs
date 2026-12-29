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

fn workflow_config() -> String {
    serde_json::json!({
        "customManagers": [{
            "customType": "regex",
            "managerFilePatterns": ["/^\\.github/workflows/.+\\.ya?ml$/"],
            "matchStrings": [concat!(
                r"# renovate: datasource=(?<datasource>\S+) depName=(?<depName>\S+)",
                r"(?: (?:lookupName|packageName)=(?<packageName>\S+))?",
                r"(?: versioning=(?<versioning>\S*))?",
                r"(?: extractVersion=(?<extractVersion>\S*))?",
                r"(?: registryUrl=(?<registryUrl>\S*))?",
                r"\s+TOOL_VERSION:\s+'(?<currentValue>[^']+)'"
            )]
        }]
    })
    .to_string()
}

const FILE: &str = ".github/workflows/build.yml";

fn annotation(options: &str) -> String {
    format!("# renovate: datasource=npm depName=tool{options}\r\n  TOOL_VERSION: '1.2.3'\r\n")
}

#[test]
fn optional_annotation_metadata_round_trips_only_literal_semver() -> Result<(), String> {
    let config = workflow_config();
    let manager = CustomManagers::parse(&config)?;
    let releases = BTreeMap::from([("npm:tool".into(), vec!["1.2.4".into()])]);
    for options in [
        "",
        " lookupName=tool",
        " packageName=tool versioning=semver",
    ] {
        let source = annotation(options);
        let deps = manager.extract(FILE, &source)?;
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].name, "tool");
        let groups = planner::plan(&config, &deps, &releases)?;
        let output = manager.edit(&source, &groups[0].updates[0])?;
        assert_eq!(output, source.replace("1.2.3", "1.2.4"));
        assert!(planner::plan(&config, &manager.extract(FILE, &output)?, &releases)?.is_empty());
    }
    Ok(())
}

#[test]
fn unsupported_annotation_holds_the_whole_file_without_echoing_metadata() -> Result<(), String> {
    let manager = CustomManagers::parse(&workflow_config())?;
    let valid = annotation("");
    let update = Update {
        dep: manager.extract(FILE, &valid)?.remove(0),
        next: "1.2.4".into(),
    };
    for options in [
        " registryUrl=https://example.invalid/path",
        " registryUrl=",
        " versioning=semver extractVersion=custom",
        " extractVersion=",
        " versioning=loose",
        " versioning=",
        " packageName=other",
    ] {
        let mixed = format!("{valid}{}", annotation(options));
        let error = manager.extract(FILE, &mixed).unwrap_err();
        assert!(matches!(
            error.as_str(),
            "unsupported custom match metadata"
                | "distinct package and dependency names unsupported"
        ));
        assert_eq!(manager.edit(&mixed, &update).unwrap_err(), error);
    }
    Ok(())
}

const NESTED: &str = r#"{customManagers:[{customType:'regex',matchStringsStrategy:'recursive',
 managerFilePatterns:['*.env'],datasourceTemplate:'npm',depNameTemplate:'{{scope}}/{{tool}}',
 matchStrings:['BEGIN (?<scope>[a-z]+) [^;]+;', '(?<tool>[a-z]+)=(?<currentValue>[0-9.]+)']} ]}"#;

#[test]
fn recursive_templates_retain_context_and_exact_byte_offsets() -> Result<(), String> {
    let manager = CustomManagers::parse(NESTED)?;
    let text = "界 unused=3.0.0 BEGIN one a=1.0.0 b=2.0.0; BEGIN two a=1.0.0;";
    let deps = manager.extract("x.env", text)?;
    assert_eq!(
        deps.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(),
        ["one/a", "one/b", "two/a"]
    );
    let update = Update {
        dep: deps[2].clone(),
        next: "12.1.0".into(),
    };
    let edited = manager.edit(text, &update)?;
    assert_eq!(
        edited,
        "界 unused=3.0.0 BEGIN one a=1.0.0 b=2.0.0; BEGIN two a=12.1.0;"
    );
    assert!(manager.edit(&edited, &update).is_err());
    Ok(())
}

#[test]
fn recursive_filters_reject_shadowing_early_versions_and_empty_matches() {
    for key in ["currentValue", "currentDigest", "tool"] {
        assert!(
            CustomManagers::parse(&NESTED.replace("BEGIN ", &format!("(?<{key}>BEGIN) "))).is_err()
        );
    }
    let empty = NESTED.replace("BEGIN (?<scope>[a-z]+) [^;]+;", "(?<scope>.*)");
    assert!(custom::extract("x.env", "", &empty).is_err());
    let many = NESTED.replace("BEGIN (?<scope>[a-z]+) [^;]+;", "(?<scope>a)");
    assert!(custom::extract("x.env", &"a".repeat(8193), &many).is_err());
}
