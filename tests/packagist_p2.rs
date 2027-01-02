//! Ordinary exact Composer archive comparison with the fixed P2 source pages.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;
use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/packagist-p2.reference.json");
const STABLE: &[u8] = include_bytes!("../fixtures/packagist-mailchimp-api.p2.json");
const DEV: &[u8] = include_bytes!("../fixtures/packagist-mailchimp-api-dev.p2.json");
const NAME: &str = "drewm/mailchimp-api";
const REGISTRY: &str = "https://repo.packagist.org";

fn snapshot(c: &Value, body: &str) -> Value {
    let mut config = c["config"].clone();
    config["versioning"] = json!("composer");
    let stable: Value = serde_json::from_slice(STABLE).unwrap();
    let dev: Value = serde_json::from_slice(DEV).unwrap();
    json!({"files":{"composer.json":body},"releases":{},"config":config.to_string(),"time":{"now":c["now"]},
        "packagist_p2":{"observed_at":c["now"],"query":{"packageName":NAME,"registryUrl":REGISTRY,
            "packagesUrl":format!("{REGISTRY}/packages.json"),"stableUrl":format!("{REGISTRY}/p2/{NAME}.json"),
            "devUrl":format!("{REGISTRY}/p2/{NAME}~dev.json")},"registry_meta":{"metadata-url":"/p2/%package%.json"},"stable":stable,"dev":dev}})
}

fn no_ready(input: &Value) {
    let plan = success(&["plan"], input);
    assert_eq!(plan["dependencies"], 1);
    assert_eq!(plan["warnings"], json!([]));
    assert_eq!(plan["groups"], json!([]));
}

#[test]
fn all_fixed_p2_exact_source_and_fresh_literals_match() {
    for (bytes, hash) in [
        (
            SOURCE,
            "4858c1bc132ffd5d83195f5bd30d484d0299e3906aa02f12e75bef17fd31a655",
        ),
        (
            STABLE,
            "dfa3487882f000d9a9793a84c3ce940554d69e86cfb9f142d12d4b7400bb7644",
        ),
        (
            DEV,
            "3096a5c515686b890dbac4fe49a2ae30b87558e6198be33fbb3cc9c49a6b5514",
        ),
    ] {
        assert_eq!(format!("{:x}", Sha256::digest(bytes)), hash);
    }
    let source: Value = serde_json::from_slice(SOURCE).unwrap();
    let cases = source["cases"].as_array().unwrap();
    let rows = source["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (12, 12));
    let mut edits = 0;
    for (case, row) in cases.iter().zip(rows) {
        assert_eq!(case["label"], row["label"]);
        let before = case["manifest"].as_str().unwrap();
        let after = row["after"].as_str().unwrap();
        let q = snapshot(case, before);
        if before == after {
            no_ready(&q);
        } else {
            let group = single(&q);
            assert_eq!(group["checked_files"], json!(["composer.json"]));
            let job = &group["jobs"][0];
            assert_eq!(job["manager"], "composer");
            let update = &job["updates"][0];
            assert_eq!(
                update["dep"],
                json!({"file":"composer.json","manager":"composer","datasource":"packagist","name":NAME,"current":case["current"]})
            );
            assert_eq!(update["next"], row["fresh"]["currentValue"]);
            assert_eq!(
                success(&["patch", group["name"].as_str().unwrap()], &q),
                json!({"composer.json":after})
            );
            edits += 1;
        }
        no_ready(&snapshot(case, after));
    }
    assert_eq!(edits, 8);
}
