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

#[test]
fn jsonata_update_kinds_match_the_native_filter_after_classification() -> Result<(), String> {
    let deps = providers::extract("package.json", r#"{"dependencies":{"tool":"1.0.0"}}"#)?;
    for (expressions, kinds) in [
        (json!(["updateType = 'major'"]), json!(["major"])),
        (json!(["isMajor"]), json!(["major"])),
        (
            json!(["isMinor = true or isPatch"]),
            json!(["minor", "patch"]),
        ),
        (
            json!(["isMinor", "updateType='major'"]),
            json!(["minor", "major"]),
        ),
        (
            json!(["updateType in ['minor','patch']"]),
            json!(["minor", "patch"]),
        ),
        (
            json!(["updateType='minor' or updateType='patch'"]),
            json!(["minor", "patch"]),
        ),
        (
            json!(["updateType='patch'", "updateType='major'"]),
            json!(["patch", "major"]),
        ),
    ] {
        let rule = json!({"packageRules":[{"matchManagers":["npm"],"matchJsonata":expressions,"groupName":"selected"}]});
        let native = json!({"packageRules":[{"matchManagers":["npm"],"matchUpdateTypes":kinds,"groupName":"selected"}]});
        for version in ["2.0.0", "1.1.0", "1.0.1"] {
            let releases = BTreeMap::from([("npm:tool".into(), vec![version.into()])]);
            assert_eq!(
                planner::plan(&rule.to_string(), &deps, &releases)?,
                planner::plan(&native.to_string(), &deps, &releases)?
            );
        }
    }
    Ok(())
}

#[test]
fn jsonata_update_filters_reject_mixed_scopes_and_early_policy_effects() {
    for rule in [
        json!({"matchJsonata":["updateType='Major'"]}),
        json!({"matchJsonata":["isMajor=false"]}),
        json!({"matchJsonata":["isMajor and manager='npm' or isPatch and manager='cargo'"]}),
        json!({"matchJsonata":["isMajor and isPatch and manager='npm'"]}),
        json!({"matchJsonata":["isMajor and manager='npm'","isMajor"]}),
        json!({"matchJsonata":["isMinor='true'"]}),
        json!({"matchJsonata":["isUnknown"]}),
        json!({"matchJsonata":["$not(isMajor)"]}),
        json!({"matchJsonata":["updateType='*'"]}),
        json!({"matchJsonata":["updateType='major' or manager='npm'"]}),
        json!({"matchJsonata":["updateType='major'","depName='tool'"]}),
        json!({"matchJsonata":["updateType in ['minor',]"]}),
        json!({"matchJsonata":["updateType='minor'"],"matchUpdateTypes":["major"]}),
        json!({"matchJsonata":["updateType='minor'"],"rangeStrategy":"bump"}),
        json!({"matchJsonata":["updateType='minor'"],"versioning":"npm"}),
        json!({"matchJsonata":["updateType='minor'"],"ignoreDeps":["one"]}),
        json!({"matchJsonata":vec!["updateType='minor'";33]}),
    ] {
        let config = json!({"packageRules":[rule]});
        assert!(
            planner::plan(&config.to_string(), &[], &BTreeMap::new()).is_err(),
            "{config}"
        );
    }
}

#[test]
fn update_type_conjunctions_keep_non_type_conditions_on_the_same_declaration() -> Result<(), String>
{
    let deps = providers::extract(
        "package.json",
        r#"{"dependencies":{"tool":"1.0.0","other":"1.0.0"}}"#,
    )?;
    for (expr, expected) in [
        ("isMajor and packageName='tool'", ["tool", "", ""]),
        (
            "packageName='other' and updateType in ['minor','patch']",
            ["", "other", "other"],
        ),
        (
            "manager='cargo' and isMajor or updateType='major' and depName='other'",
            ["other", "", ""],
        ),
    ] {
        let config = json!({"groupName":"base","separateMajorMinor":false,"packageRules":[{"matchJsonata":[expr],"groupName":"selected"}]});
        for (version, matched) in ["2.0.0", "1.1.0", "1.0.1"].into_iter().zip(expected) {
            let releases = BTreeMap::from([
                ("npm:tool".into(), vec![version.into()]),
                ("npm:other".into(), vec![version.into()]),
            ]);
            let groups = planner::plan(&config.to_string(), &deps, &releases)?;
            let selected = groups.iter().find(|g| g.name == "selected");
            if matched.is_empty() {
                assert!(selected.is_none());
            } else {
                let group = selected.ok_or("missing selected group")?;
                assert_eq!(group.updates.len(), 1);
                assert_eq!(group.updates[0].dep.name, matched);
            }
        }
    }
    Ok(())
}
