use renovo::planner::operations::abandonment::{Request, inspect};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const YEAR: u64 = 31_557_600_000;
const NOW: u64 = 1_700_000_000_000;
const MANIFEST: &str = r#"{"dependencies":{"widget":"^1.0.0","lodash":"1.0.0","@types/eslint":"1.0.0","eslint-plugin-no-only-tests":"1.0.0","alias":"npm:lodash@~1.0.0"}}"#;

fn request(config: &str) -> Value {
    let base = "a".repeat(40);
    let digest = |value: &str| format!("{:x}", Sha256::digest(value.as_bytes()));
    let declarations = vec![
        json!({"dep_type":"dependencies","dep_name":"widget","package_name":"widget","current":"^1.0.0","most_recent_ms":NOW-YEAR}),
        json!({"dep_type":"dependencies","dep_name":"lodash","package_name":"lodash","current":"1.0.0","most_recent_ms":NOW-6*YEAR-1}),
        json!({"dep_type":"dependencies","dep_name":"@types/eslint","package_name":"@types/eslint","current":"1.0.0","most_recent_ms":NOW-7*YEAR}),
        json!({"dep_type":"dependencies","dep_name":"eslint-plugin-no-only-tests","package_name":"eslint-plugin-no-only-tests","current":"1.0.0","most_recent_ms":null}),
        json!({"dep_type":"dependencies","dep_name":"alias","package_name":"lodash","current":"~1.0.0","most_recent_ms":NOW+1}),
    ];
    json!({"schema":1,"base":base,"profile":{"base":base,"config":config,"config_sha256":digest(config),
        "manifest":MANIFEST,"manifest_sha256":digest(MANIFEST)},"observed":{"base":base,"now_ms":NOW,"declarations":declarations}})
}

fn run(input: &Value) -> Result<Value, String> {
    let request: Request = serde_json::from_value(input.clone()).map_err(|_| "invalid request")?;
    serde_json::to_value(inspect(request)?).map_err(|_| "invalid report".into())
}

#[test]
fn pinned_wildcard_overrides_root_but_later_named_rules_win() -> Result<(), String> {
    let original = run(&request("{extends:['config:best-practices']}"))?;
    for root in [
        "abandonmentThreshold:'2 years'",
        "abandonmentThreshold:null",
    ] {
        let config = format!("{{extends:['config:best-practices'],{root}}}");
        assert_eq!(run(&request(&config))?, original);
    }
    let decisions = original["decisions"].as_array().unwrap();
    assert_eq!(
        decisions[0],
        json!({"threshold_ms":YEAR,"status":"not_abandoned","is_abandoned":false,"future_timestamp":false})
    );
    assert_eq!(decisions[1]["threshold_ms"], 6 * YEAR);
    assert_eq!(decisions[1]["status"], "abandoned");
    assert_eq!(decisions[2]["status"], "disabled");
    assert_eq!(decisions[2]["is_abandoned"], Value::Null);
    assert_eq!(decisions[3]["threshold_ms"], 5 * YEAR);
    assert_eq!(decisions[3]["status"], "missing_timestamp");
    assert_eq!(decisions[4]["threshold_ms"], 6 * YEAR);
    assert_eq!(decisions[4]["future_timestamp"], true);
    assert_eq!(decisions[4]["is_abandoned"], false);
    assert_eq!(original["dashboard_write"], false);
    assert_eq!(original["executable"], false);

    let config = "{extends:['config:best-practices'],packageRules:[{matchPackageNames:['lodash'],abandonmentThreshold:null},{matchDepNames:['alias'],abandonmentThreshold:'2 years'}]}";
    let report = run(&request(config))?;
    assert_eq!(report["decisions"][1]["status"], "disabled");
    assert_eq!(report["decisions"][4]["threshold_ms"], 2 * YEAR);
    Ok(())
}

#[test]
fn timestamp_scope_and_missing_facts_fail_closed() -> Result<(), String> {
    let state = request("{extends:['config:best-practices']}");
    assert_eq!(run(&state)?["checked"], 5);
    for (section, key, bad) in [
        ("profile", "base", json!("b".repeat(40))),
        ("profile", "manifest_sha256", json!("0".repeat(64))),
        ("profile", "config_sha256", json!("0".repeat(64))),
        ("observed", "base", json!("b".repeat(40))),
        ("observed", "now_ms", json!(u64::MAX)),
    ] {
        let mut copy = state.clone();
        copy[section][key] = bad;
        assert!(run(&copy).is_err());
    }
    for (field, bad) in [
        ("current", json!("1.0.0")),
        ("package_name", json!("other")),
        ("dep_name", json!("other")),
        ("most_recent_ms", json!(u64::MAX)),
    ] {
        let mut copy = state.clone();
        copy["observed"]["declarations"][0][field] = bad;
        assert!(run(&copy).is_err());
    }
    let mut copy = state.clone();
    copy["observed"]["declarations"][3]
        .as_object_mut()
        .unwrap()
        .remove("most_recent_ms");
    assert!(run(&copy).is_err());
    let mut copy = state.clone();
    let duplicate = copy["observed"]["declarations"][0].clone();
    copy["observed"]["declarations"]
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    assert!(run(&copy).is_err());
    for bad in [
        "{extends:['config:best-practices'],abandonmentThreshold:'1 year 2 days'}",
        "{extends:['config:best-practices'],abandonmentThreshold:1}",
        "{extends:['config:best-practices'],packageRules:[{matchPackageNames:['widget'],matchUpdateTypes:['patch'],abandonmentThreshold:'2 years'}]}",
    ] {
        assert!(run(&request(bad)).is_err());
    }
    Ok(())
}
