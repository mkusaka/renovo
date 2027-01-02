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

#[test]
fn repeated_workflow_literals_keep_all_other_capture_positions() -> Result<(), String> {
    let config = workflow_config().replace("TOOL_VERSION", "[A-Z]+_VERSION");
    let manager = CustomManagers::parse(&config)?;
    let one = annotation("");
    let two = annotation(" packageName=tool").replace("TOOL_VERSION", "SECOND_VERSION");
    let unrelated = one.replace("depName=tool", "depName=other");
    let text = format!("{one}{unrelated}{two}# unchanged 1.2.3\n");
    let deps = manager.extract(FILE, &text)?;
    assert_eq!(deps.len(), 3);
    let releases = BTreeMap::from([
        ("npm:tool".into(), vec!["10.20.30".into()]),
        ("npm:other".into(), vec!["1.2.3".into()]),
    ]);
    let groups = planner::plan(&config, &deps, &releases)?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].updates.len(), 1);
    let update = &groups[0].updates[0];
    let edited = manager.edit(&text, update)?;
    assert_eq!(
        edited,
        format!(
            "{}{unrelated}{}# unchanged 1.2.3\n",
            one.replace("1.2.3", "10.20.30"),
            two.replace("1.2.3", "10.20.30")
        )
    );
    assert!(manager.edit(&edited, update).is_err());
    assert!(
        manager
            .edit(&text.replacen("1.2.3", "10.20.30", 1), update)
            .is_err()
    );
    assert!(planner::plan(&config, &manager.extract(FILE, &edited)?, &releases)?.is_empty());
    Ok(())
}

#[test]
fn repeated_pins_require_one_direct_expression_and_distinct_lines() -> Result<(), String> {
    let direct = r#"{customManagers:[{customType:'regex',managerFilePatterns:['*.env'],
        matchStrings:['(?<datasource>[a-z]+):(?<depName>[a-z]+)=(?<currentValue>[0-9.]+)']}]}"#;
    let line = "npm:tool=1.2.3";
    let update = Update {
        dep: custom::extract("x.env", line, direct)?.remove(0),
        next: "1.3.0".into(),
    };
    let text = format!("{line}\n{line}");
    assert!(custom::edit(&text, &update, direct).is_ok());
    assert!(custom::edit(&format!("{line} {line}"), &update, direct).is_err());
    let more = direct.replace(
        "matchStrings:[",
        "matchStrings:['ignored (?<datasource>npm):(?<depName>other)=(?<currentValue>[0-9.]+)',",
    );
    assert!(custom::edit(&text, &update, &more).is_err());
    let template = direct.replace("matchStrings:", "depNameTemplate:'tool',matchStrings:");
    assert!(custom::edit(&text, &update, &template).is_err());
    Ok(())
}

#[test]
fn substitution_cannot_hide_an_unrelated_custom_match() -> Result<(), String> {
    let config = r#"{customManagers:[{customType:'regex',managerFilePatterns:['*.env'],
      matchStrings:[
        '(?<datasource>npm):(?<depName>one)=(?<currentValue>[0-9.]+)',
        '1[.]2[.]3 (?<datasource>npm):(?<depName>two)=(?<currentValue>[0-9.]+)'
      ]}]}"#;
    let text = "npm:one=1.2.3 npm:two=1.0.0";
    let deps = custom::extract("x.env", text, config)?;
    assert_eq!(deps.len(), 2);
    let update = Update {
        dep: deps[0].clone(),
        next: "1.2.4".into(),
    };
    assert!(custom::edit(text, &update, config).is_err());
    Ok(())
}

#[test]
fn fixed_source_combination_regex_ordinary_lifecycle() -> Result<(), String> {
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    let raw = include_str!("../fixtures/custom-regex-combination.reference.json");
    assert_eq!(
        format!("{:x}", Sha256::digest(raw.as_bytes())),
        "3663f9bf740893259fbd1a7c2ea2c4f824d15fd24f34bb7c12ab8800a8751811"
    );
    let source: Value = serde_json::from_str(raw).unwrap();
    let text = |v: &Value| v.as_str().expect("fixed text").to_owned();
    let inputs = source["inputs"].as_array().unwrap();
    let outputs = source["source"]["rows"].as_array().unwrap();
    assert_eq!(inputs.len(), outputs.len());
    let mut stats = (0, 0, 0);
    for (c, row) in inputs.iter().zip(outputs) {
        assert_eq!(c["label"], row["label"]);
        let config =
            json!({"customManagers":[c["manager"].clone()],"enabledManagers":["custom.regex"]})
                .to_string();
        let manager = CustomManagers::parse(&config)?;
        let file = text(&c["file"]);
        let content = text(&c["content"]);
        if row["held"] == true {
            assert!(manager.extract(&file, &content).is_err());
            stats.2 += 1;
            continue;
        }
        let check = |deps: &[renovo::Dependency], obs: &Value| {
            assert_eq!(deps.len(), 1);
            let d = &deps[0];
            assert_eq!(d.manager, "custom.regex");
            assert_eq!(d.file, file);
            assert_eq!(d.name, text(&obs["name"]));
            assert_eq!(d.datasource, text(&obs["datasource"]));
            assert_eq!(d.current, text(&obs["current"]));
        };
        let deps = manager.extract(&file, &content)?;
        check(&deps, &row["first"]);
        let key = format!("{}:{}", text(&c["datasource"]), text(&c["package"]));
        let current = text(&c["current"]);
        let target = text(&c["target"]);
        let releases = BTreeMap::from([(
            key,
            if current == target {
                vec![current]
            } else {
                vec![current, target]
            },
        )]);
        let plan = planner::plan(&config, &deps, &releases)?;
        let updates: Vec<_> = plan.iter().flat_map(|g| &g.updates).collect();
        let expected: Vec<_> = row["first"]["updates"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|u| {
                u["pending"] == false
                    && u["lockOnly"] == false
                    && u["value"] != row["first"]["current"]
            })
            .collect();
        assert_eq!(updates.len(), expected.len());
        let expected_after = text(&row["after"]);
        if let [update] = updates.as_slice() {
            assert_eq!(update.dep, deps[0]);
            assert_eq!(update.next, text(&expected[0]["value"]));
            assert_eq!(manager.edit(&content, update)?, expected_after);
            stats.1 += 1;
        } else {
            assert_eq!(content, expected_after);
        }
        let fresh = manager.extract(&file, &expected_after)?;
        check(&fresh, &row["fresh"]);
        assert!(planner::plan(&config, &fresh, &releases)?.is_empty());
        stats.0 += 1;
    }
    assert_eq!(stats, (6, 5, 1));
    Ok(())
}

#[test]
fn combination_ordinary_requires_unique_complete_separate_matches() -> Result<(), String> {
    let config = r#"{customManagers:[{customType:'regex',managerFilePatterns:['*.env'],matchStringsStrategy:'combination',
        datasourceTemplate:'npm',matchStrings:['NAME=(?<depName>[a-z]+)','VERSION=(?<currentValue>[0-9.]+)']}]}"#;
    let manager = CustomManagers::parse(config)?;
    assert!(
        manager
            .extract("other.txt", "NAME=tool\nVERSION=1.2.3")?
            .is_empty()
    );
    assert!(manager.extract("tools.env", "COMMENT=ordinary")?.is_empty());
    assert!(manager.extract("tools.env", "NAME=tool").is_err());
    assert!(
        manager
            .extract("tools.env", "NAME=tool\nVERSION=1.2.3\nVERSION=1.2.4")
            .is_err()
    );
    let overlapping = config.replace(
        "NAME=(?<depName>[a-z]+)",
        "NAME=(?<depName>[a-z]+) VERSION=[0-9.]+",
    );
    assert!(custom::extract("tools.env", "NAME=tool VERSION=1.2.3", &overlapping).is_err());
    let duplicate = config.replace(
        "'VERSION=(?<currentValue>[0-9.]+)'",
        "'VERSION=(?<currentValue>[0-9.]+)','OTHER=(?<currentValue>[0-9.]+)'",
    );
    assert!(CustomManagers::parse(&duplicate).is_err());
    Ok(())
}
