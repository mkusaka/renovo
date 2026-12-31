use renovo::{custom::CustomManagers, planner::migrate::migrate};
use serde_json::{Value, json};

#[test]
fn legacy_migration_is_ordered_and_idempotent() -> Result<(), String> {
    let input = r#"{
        enabledManagers:['regex','yarn'],
        packages:[{packagePattern:'^tools-',excludePackageNames:['tools-old'],stabilityDays:1},
            {packageName:'a',matchManagers:['regex'],matchDatasources:['node'],stabilityDays:0}],
        separateMajorReleases:false,customObject:{packageName:"keep"},stabilityDays:3,
    }"#;
    let output = migrate(input)?;
    let doc: Value = serde_json::from_str(&output).map_err(|e| e.to_string())?;
    assert_eq!(doc["enabledManagers"], json!(["custom.regex", "npm"]));
    assert_eq!(
        doc["packageRules"][0]["matchPackageNames"],
        json!(["/^tools-/", "!tools-old"])
    );
    assert_eq!(doc["packageRules"][1]["matchPackageNames"], json!(["a"]));
    assert_eq!(
        doc["packageRules"][1]["matchDatasources"],
        json!(["node-version"])
    );
    assert_eq!(doc["packageRules"][0]["minimumReleaseAge"], "1 day");
    assert!(doc["packageRules"][1]["minimumReleaseAge"].is_null());
    assert_eq!(doc["minimumReleaseAge"], "3 days");
    assert_eq!(doc["customObject"], json!({"packageName":"keep"}));
    assert_eq!(output, migrate(&output)?);
    Ok(())
}

#[test]
fn legacy_regex_migrates_to_executable_manager() -> Result<(), String> {
    let input = r#"{regexManagers:[{fileMatch:'^versions$',matchStrings:['pkg=(?<currentValue>[0-9.]+)'],datasourceTemplate:'npm',depNameTemplate:'pkg'}]}"#;
    let manager = CustomManagers::parse(&migrate(input)?)?;
    assert_eq!(manager.extract("versions", "pkg=1.2.3")?.len(), 1);
    assert!(manager.extract("other", "pkg=1.2.3")?.is_empty());
    Ok(())
}

#[test]
fn fails_closed_on_conflicts_or_invalid_types() {
    for config in [
        "{stabilityDays:1,minimumReleaseAge:'2 days'}",
        "{packageRules:[{packageName:'old',matchPackageNames:['new']}]}",
        "{regexManagers:[],customManagers:[]}",
        "{regexManagers:[{fileMatch:'a',managerFilePatterns:['a']}]}",
        "{stabilityDays:-1}",
        "{packages:[null]}",
        "{matchManagers:[42]}",
        "[]",
    ] {
        assert!(migrate(config).is_err());
    }
}

#[test]
fn duplicate_options_and_non_finite_numbers_do_not_disappear() {
    for input in [
        "{enabled:true,enabled:false}",
        "{packageRules:[{enabled:false,enabled:true}]}",
        "{foo:NaN}",
        "{foo:Infinity}",
    ] {
        assert!(migrate(input).is_err());
    }
}

#[test]
fn legacy_manager_and_datasource_arrays_use_current_rule_keys() -> Result<(), String> {
    let input = "{packages:[{managers:['regex'],datasources:['node'],groupName:'tools'},{managers:['npm'],datasources:['npm'],groupName:'npm'}]}";
    let output = migrate(input)?;
    let doc: Value = serde_json::from_str(&output).map_err(|err| err.to_string())?;
    assert_eq!(
        doc,
        json!({"packageRules":[
            {"matchManagers":["custom.regex"],"matchDatasources":["node-version"],"groupName":"tools"},
            {"matchManagers":["npm"],"matchDatasources":["npm"],"groupName":"npm"}
        ]})
    );
    assert_eq!(migrate(&output)?, output);
    for invalid in [
        "{packageRules:[{managers:['npm'],matchManagers:['npm']}]}",
        "{packageRules:[{datasources:['npm'],matchDatasources:['npm']}]}",
        "{packageRules:[{managers:'npm'}]}",
        "{packageRules:[{datasources:[null]}]}",
    ] {
        assert!(migrate(invalid).is_err(), "{invalid}");
    }
    Ok(())
}
