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
