use renovo::{Update, custom::CustomManagers, planner, publish};
use std::collections::BTreeMap;

const CONFIG: &str = r#"{customManagers:[{
    customType:'jsonata',fileFormat:'json',managerFilePatterns:['tools.json'],
    matchStrings:['tools.packages.{ "depName": name, "currentValue": pin.version, "datasource": "npm" }']
}],packageRules:[{matchManagers:['custom.jsonata'],groupName:'tools'}]}"#;

#[test]
fn array_projection_groups_and_edits_exact_spans() -> Result<(), String> {
    let cfg = CustomManagers::parse(CONFIG)?;
    let content = r#"{"note":"é and 1.0.0", "tools":{"packages":[
        {"name":"first", "pin":{"version":"1.0.0"}},
        {"name":"second", "pin":{"version":"1.0.0"}}
    ]}}"#;
    let deps = cfg.extract("tools.json", content)?;
    assert_eq!(deps.len(), 2);
    assert!(cfg.extract("other.json", content)?.is_empty());
    let releases = BTreeMap::from([
        ("npm:first".into(), vec!["1.2.0".into()]),
        ("npm:second".into(), vec!["1.1.0".into()]),
    ]);
    let groups = planner::plan(CONFIG, &deps, &releases)?;
    assert_eq!(groups[0].name, "tools");
    let files = BTreeMap::from([("tools.json".into(), content.into())]);
    let patched = publish::reconstruct_with(&groups[0], &files, &cfg)?;
    assert_eq!(
        patched["tools.json"],
        content
            .replacen("\"1.0.0\"", "\"1.2.0\"", 1)
            .replacen("\"1.0.0\"", "\"1.1.0\"", 1)
    );
    Ok(())
}

#[test]
fn root_projection_literal_templates_and_manager_filters() -> Result<(), String> {
    let config = r#"{customManagers:[
        {customType:'jsonata',fileFormat:'json',managerFilePatterns:['*.json'],
        matchStrings:['{"currentValue": pinned}'],depNameTemplate:'example/action',datasourceTemplate:'github-tags'},
        {customType:'regex',managerFilePatterns:['*.json'],matchStrings:['(?<currentValue>v[0-9.]+)'],depNameTemplate:'example/action',datasourceTemplate:'github-tags'}
    ]}"#;
    let content = r#"{"pinned":"v1.0.0"}"#;
    assert!(
        CustomManagers::parse(config)?
            .extract("pins.json", content)
            .is_err()
    );
    for id in ["custom.regex", "custom.jsonata"] {
        let filter = format!("{{enabledManagers:['{id}']}}");
        let cfg = CustomManagers::parse_layers(&[config, &filter], &BTreeMap::new())?;
        let deps = cfg.extract("pins.json", content)?;
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].manager, id);
        let update = Update {
            dep: deps[0].clone(),
            next: "v1.1.0".into(),
        };
        assert_eq!(cfg.edit(content, &update)?, r#"{"pinned":"v1.1.0"}"#);
    }
    Ok(())
}

#[test]
fn reject_ambiguous_or_unwritable_documents() -> Result<(), String> {
    let cfg = CustomManagers::parse(CONFIG)?;
    for content in [
        r#"{"tools":{},"tools":{}}"#,
        r#"{"tools":{},"\u0074ools":{}}"#,
        r#"{"tools":{"packages":[{"name":"a","pin":{"version":"\u0031.0.0"}}]}}"#,
        r#"{"tools":{"packages":[{"name":"a","pin":{"version":123}}]}}"#,
        r#"{"tools":{"packages":[{}]}}"#,
        r#"{"tools":{"packages":true}}"#,
        r#"{'tools':{}}"#,
    ] {
        assert!(cfg.extract("tools.json", content).is_err());
    }
    assert!(cfg.extract("tools.json", "{}")?.is_empty());
    Ok(())
}

#[test]
fn rejects_query_language_outside_subset() {
    for config in [
        CONFIG.replace("fileFormat:'json'", "fileFormat:'yaml'"),
        CONFIG.replace("tools.packages.", "$eval(tools)."),
        CONFIG.replace("tools.packages.", "tools.packages[0].pins."),
        CONFIG.replace("tools.packages.", "*."),
        CONFIG.replace("pin.version", "$string(pin.version)"),
        CONFIG.replace("pin.version", "\"1.0.0\""),
        CONFIG.replace("pin.version", "pin.version, \"depName\": other"),
        CONFIG.replace("currentValue", "currentDigest"),
    ] {
        assert!(CustomManagers::parse(&config).is_err());
    }
}

#[test]
fn nested_array_paths_preserve_row_order_and_original_spans() -> Result<(), String> {
    let cfg = CustomManagers::parse(CONFIG)?;
    let original = r#"{"tools":[{"packages":[{"name":"one","pin":{"version":"1.0.0"}}]}, {}, {"packages":[]}, {"packages":{"name":"two","pin":{"version":"1.0.0"}}}]}"#;
    let deps = cfg.extract("tools.json", original)?;
    assert_eq!(
        deps.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(),
        ["one", "two"]
    );
    let update = Update {
        dep: deps[1].clone(),
        next: "1.2.0".into(),
    };
    let edited = cfg.edit(original, &update)?;
    assert!(edited.ends_with(r#""two","pin":{"version":"1.2.0"}}}]}"#));
    assert_eq!(edited.replace("1.2.0", "1.0.0"), original);
    assert!(
        cfg.extract("tools.json", r#"{"tools":[{},{"packages":[{}]}]}"#)
            .is_err()
    );
    Ok(())
}
