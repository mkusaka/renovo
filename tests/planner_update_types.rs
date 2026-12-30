//! Update-type alternation uses the same case-insensitive glob grammar as file rules.
use renovo::{planner, providers};
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn update_type_alternatives_keep_negation_and_literal_affixes() -> Result<(), String> {
    let deps = providers::extract("package.json", r#"{"dependencies":{"tool":"1.0.0"}}"#)?;
    for (patterns, excluded) in [
        (json!("@(MINOR|patch)"), [false, true, true]),
        (json!(["!@(minor|patch)"]), [true, false, false]),
        (json!(["m@(aj|in)or", "!minor"]), [true, false, false]),
        (json!(["/^m(aj|in)or$/"]), [true, true, false]),
    ] {
        let config = json!({
            "packageRules": [{"matchUpdateTypes": patterns, "enabled": false}]
        });
        for (version, blocked) in ["2.0.0", "1.1.0", "1.0.1"].into_iter().zip(excluded) {
            let releases = BTreeMap::from([("npm:tool".into(), vec![version.into()])]);
            let groups = planner::plan(&config.to_string(), &deps, &releases)?;
            assert_eq!(groups.is_empty(), blocked, "{patterns} {version}");
        }
    }
    Ok(())
}

#[test]
fn unsupported_update_alternatives_fail_before_lookup() {
    for pattern in ["@(minor|)", "@(m*|patch)", "@(major|@(minor|patch))"] {
        let config = json!({
            "packageRules": [{"matchUpdateTypes": [pattern], "enabled": false}]
        });
        assert!(planner::plan(&config.to_string(), &[], &BTreeMap::new()).is_err());
    }
}
