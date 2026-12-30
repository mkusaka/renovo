use renovo::{Update, custom::CustomManagers, planner, publish};
use std::collections::BTreeMap;

const FILE: &str = "images.env";
const CONFIG: &str = r#"{customManagers:[{
    customType:'regex', managerFilePatterns:['*.env'],
    datasourceTemplate:'docker', versioningTemplate:'docker',
    matchStrings:['IMAGE=(?<depName>[^: ]+):(?<currentValue>[a-zA-Z0-9._-]+)']
}], packageRules:[{matchManagers:['custom.regex'], groupName:'images'}]}"#;

#[test]
fn docker_regex_uses_observed_tags_in_prepared_and_direct_plans() -> Result<(), String> {
    let body = "IMAGE=org/base:v1.2-slim\r\nIMAGE=org/cache:1.2.3.4\r\n# v1.2-slim\r\n";
    let files = BTreeMap::from([(FILE.into(), body.into())]);
    let releases = BTreeMap::from([
        (
            "docker:org/base".into(),
            vec!["1.03-slim".into(), "1.4-full".into()],
        ),
        ("docker:org/cache".into(), vec!["1.2.3.5".into()]),
    ]);
    let (prepared, custom) = planner::prepare(&[CONFIG], &BTreeMap::new())?;
    let deps = custom.extract(FILE, body)?;
    assert_eq!(deps.len(), 2);
    let report = planner::plan_prepared(prepared, &deps, &releases, None, None, Some(&files))?;
    assert!(report.warnings.is_empty());
    assert_eq!(report.groups, planner::plan(CONFIG, &deps, &releases)?);
    assert_eq!(report.groups.len(), 1);
    let group = &report.groups[0];
    assert_eq!(group.name, "images");
    let patch = publish::reconstruct_with(group, &files, &custom)?;
    let expected = "IMAGE=org/base:1.03-slim\r\nIMAGE=org/cache:1.2.3.5\r\n# v1.2-slim\r\n";
    assert_eq!(patch[FILE], expected);
    let after = custom.extract(FILE, expected)?;
    assert!(planner::plan(CONFIG, &after, &releases)?.is_empty());
    Ok(())
}

#[test]
fn docker_regex_rejects_partial_tags_and_unreviewed_routes() -> Result<(), String> {
    let custom = CustomManagers::parse(CONFIG)?;
    for input in [
        "IMAGE=org/base:1.2@sha256:bad",
        "IMAGE=org/base:1.2+suffix",
        "IMAGE=../base:1.2",
        "IMAGE=other@org/base:1.2",
        "IMAGE=org/base:latest",
    ] {
        assert!(custom.extract(FILE, input).is_err());
    }
    let source = "IMAGE=org/base:1.2-slim";
    let dep = custom.extract(FILE, source)?.remove(0);
    for next in ["1.3", "1.3-full", "1.1-slim", "1.3.0-slim", "1.3-slim@x"] {
        let update = Update {
            dep: dep.clone(),
            next: next.into(),
        };
        assert!(custom.edit(source, &update).is_err());
    }
    for bad in [
        CONFIG.replace("datasourceTemplate:'docker'", "datasourceTemplate:'npm'"),
        CONFIG.replace("IMAGE=", "(?<datasource>docker)="),
        CONFIG.replace("IMAGE=", "(?<versioning>docker)="),
        CONFIG.replace("IMAGE=", "(?<currentDigest>digest)="),
    ] {
        assert!(CustomManagers::parse(&bad).is_err());
    }
    Ok(())
}

#[test]
fn docker_template_cannot_reclassify_another_custom_datasource() -> Result<(), String> {
    let second = "{customType:'regex',managerFilePatterns:['*.txt'],matchStrings:['(?<datasource>[a-z]+):(?<depName>[a-z]+)=(?<currentValue>[0-9.]+)']}";
    let merged = format!("}},{second}], packageRules:");
    let mixed = CONFIG.replace("}], packageRules:", &merged);
    assert!(CustomManagers::parse(&mixed).is_err());
    let literal = mixed.replace("(?<datasource>[a-z]+):", "npm:");
    let scoped = literal.replace(
        "managerFilePatterns:['*.txt']",
        "managerFilePatterns:['*.txt'],datasourceTemplate:'npm'",
    );
    let custom = CustomManagers::parse(&scoped)?;
    assert_eq!(custom.extract("tool.txt", "npm:tool=1.2.3")?.len(), 1);
    assert!(custom.extract("tool.txt", "npm:tool=1.2").is_err());
    Ok(())
}

const JSON: &str = r#"{customManagers:[{
    customType:'jsonata',fileFormat:'json',managerFilePatterns:['images.json'],
    datasourceTemplate:'docker',versioningTemplate:'docker',
    matchStrings:['images.{"depName": image, "currentValue": tag}']
}],packageRules:[{matchManagers:['custom.jsonata'],groupName:'images'}]}"#;

#[test]
fn docker_json_uses_only_selected_tag_spans() -> Result<(), String> {
    let file = "images.json";
    let body = r#"{"note":"v1.2-slim","images":[{"image":"org/base","tag":"v1.2-slim"},{"image":"org/tool","tag":"1.2.3.4"}]}"#;
    let records = JSON.replace(
        r#"images.{"depName": image, "currentValue": tag}"#,
        "images",
    );
    let releases = BTreeMap::from([
        (
            "docker:org/base".into(),
            vec!["1.03-slim".into(), "1.4-full".into()],
        ),
        ("docker:org/tool".into(), vec!["1.2.3.5".into()]),
    ]);
    for (config, text) in [
        (JSON, body.to_owned()),
        (
            records.as_str(),
            body.replace("\"image\"", "\"depName\"")
                .replace("\"tag\"", "\"currentValue\""),
        ),
    ] {
        let custom = CustomManagers::parse(config)?;
        let deps = custom.extract(file, &text)?;
        assert_eq!(deps.len(), 2);
        let groups = planner::plan(config, &deps, &releases)?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "images");
        let files = BTreeMap::from([(file.into(), text.clone())]);
        let patched = publish::reconstruct_with(&groups[0], &files, &custom)?;
        let expected = text
            .replace(":\"v1.2-slim\"}", ":\"1.03-slim\"}")
            .replace("1.2.3.4", "1.2.3.5");
        assert_eq!(patched[file], expected);
        let after = custom.extract(file, &patched[file])?;
        assert!(planner::plan(config, &after, &releases)?.is_empty());
        for tag in ["latest", "1.2@sha256:bad", r#"\u0031.2"#] {
            assert!(custom.extract(file, &text.replace("1.2.3.4", tag)).is_err());
        }
    }
    Ok(())
}

#[test]
fn json_and_regex_docker_modes_do_not_cross_manager_boundaries() -> Result<(), String> {
    let json = "{customType:'jsonata',fileFormat:'json',managerFilePatterns:['tools.json'],matchStrings:['tools']}";
    let mixed =
        |config: &str| config.replacen("customManagers:[", &format!("customManagers:[{json},"), 1);
    assert!(CustomManagers::parse(&mixed(JSON)).is_err());
    let config = mixed(CONFIG);
    let custom = CustomManagers::parse(&config)?;
    let input = r#"{"tools":[{"depName":"org/base","datasource":"docker","currentValue":"1.2"}]}"#;
    assert!(custom.extract("tools.json", input).is_err());
    let deps = custom.extract("tools.json", &input.replace("1.2", "1.2.0"))?;
    let releases = BTreeMap::from([("docker:org/base".into(), vec!["v1.3.0".into()])]);
    assert!(planner::plan(&config, &deps, &releases)?.is_empty());
    Ok(())
}

#[test]
fn registry_port_is_part_of_the_exact_custom_docker_catalog_key() -> Result<(), String> {
    let regex = CONFIG.replace("[^: ]+", "[^ ]+");
    let image = "registry.example:5000/team/base";
    let releases = BTreeMap::from([
        (format!("docker:{image}"), vec!["1.3".into()]),
        (
            "docker:registry.example/team/base".into(),
            vec!["1.4".into()],
        ),
        (
            "docker:registry.example:5001/team/base".into(),
            vec!["1.5".into()],
        ),
    ]);
    for (config, file, text) in [
        (regex.as_str(), FILE, format!("IMAGE={image}:1.2")),
        (
            JSON,
            "images.json",
            format!(r#"{{"images":[{{"image":"{image}","tag":"1.2"}}]}}"#),
        ),
    ] {
        let custom = CustomManagers::parse(config)?;
        let deps = custom.extract(file, &text)?;
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].name, image);
        let groups = planner::plan(config, &deps, &releases)?;
        let patch = custom.edit(&text, &groups[0].updates[0])?;
        assert_eq!(patch, text.replace("1.2", "1.3"));
        assert!(planner::plan(config, &custom.extract(file, &patch)?, &releases)?.is_empty());
        for bad in [
            "registry.example:5000",
            "host:0/a",
            "host:01/a",
            "host:65536/a",
            "host:+1/a",
            "host:1/../a",
            "host:1//a",
            "host/path:1/a",
            "host:1/a:2/b",
            "host:1:2/a",
            "host..example:1/a",
            "user@host:1/a",
            "https://host:1/a",
        ] {
            assert!(
                custom.extract(file, &text.replace(image, bad)).is_err(),
                "{bad}"
            );
        }
    }
    Ok(())
}
