//! Offline matching of the two exact dependency declarations. The upstream
//! example is synthetic; no Ruby code or project tools are executed.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;
#[path = "support/ordinary_selector.rs"]
mod selector;

use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/rubygems-literal.reference.json");
const MANAGERS: [(&str, &str); 2] = [("bundler", "Gemfile"), ("gemspec", "sample.gemspec")];
const VERSIONS: &str = "https://rubygems.org/api/v1/versions/foobar.json";

fn request(data: &Value, file: &str, case: &Value) -> Value {
    json!({
        "files":{(file):case["manifest"]}, "config":case["config"].to_string(),
        "releases":{}, "time":{"now":case["now"]},
        "rubygems_literal":{
            "observed_at":case["now"],
            "query":{"packageName":data["package_name"],"registryUrl":data["registry"]},
            "responses":data["responses"]
        }
    })
}

fn no_ready(q: &Value) {
    let report = success(&["plan"], q);
    assert_eq!(report["dependencies"], 1);
    assert_eq!(report["groups"], json!([]));
    assert_eq!(report["warnings"], json!([]));
}

#[test]
fn exact_declarations_keep_single_quotes_and_match_fresh_decisions() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "c4b1a4868e5e5187d4af0b8b52f27fb95e6ef3d1d216615f71fdc4513ad9ea31"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    for (manager, file) in MANAGERS {
        let item = &data["managers"][manager];
        let inputs = item["cases"].as_array().unwrap();
        let rows = item["observed"]["rows"].as_array().unwrap();
        assert_eq!((inputs.len(), rows.len()), (6, 6));
        let mut changed = 0;
        for (case, row) in inputs.iter().zip(rows) {
            assert_eq!(case["label"], row["label"]);
            let mut q = request(&data, file, case);
            if row["after"] == case["manifest"] {
                no_ready(&q);
            } else {
                let group = single(&q);
                assert_eq!(group["checked_files"], json!([file]));
                let job = &group["jobs"][0];
                assert_eq!(job["manager"], manager);
                let update = &job["updates"][0];
                assert_eq!(
                    update["dep"],
                    json!({"file":file,"manager":manager,
                    "datasource":"rubygems","name":data["package_name"],"current":case["current"]})
                );
                assert_eq!(update["next"], row["replan"]["current"]);
                let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
                assert_eq!(patch, json!({(file):row["after"]}));
                q["files"][file] = patch[file].clone();
                changed += 1;
            }
            no_ready(&q);
        }
        assert_eq!(changed, 4);
    }
}

#[test]
fn v1_publication_days_select_the_older_ready_release_regardless_of_list_order() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    for (manager, file) in MANAGERS {
        let cases = data["managers"][manager]["cases"].as_array().unwrap();
        let case = cases
            .iter()
            .find(|case| case["label"] == "earlier")
            .unwrap();
        let mut q = request(&data, file, case);
        let rows = q["rubygems_literal"]["responses"][VERSIONS]
            .as_array_mut()
            .unwrap();
        rows.reverse();
        assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "2.0.0");
        q["time"]["now"] = (case["now"].as_u64().unwrap() + 2).into();
        assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "3.0.0");
    }
}

#[test]
fn a_second_declaration_or_partial_version_observation_does_not_offer_a_patch() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    for (manager, file) in MANAGERS {
        let cases = data["managers"][manager]["cases"].as_array().unwrap();
        let case = cases.iter().find(|case| case["label"] == "latest").unwrap();
        let mut q = request(&data, file, case);
        let ready = single(&q);
        let mut sibling = q.clone();
        let (other_manager, other_file) =
            MANAGERS.into_iter().find(|&(m, _)| m != manager).unwrap();
        let other = data["managers"][other_manager]["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["label"] == "latest")
            .unwrap();
        sibling["files"][other_file] = other["manifest"].clone();
        selector::held(&sibling, &ready, "unsupported supplied RubyGems literal");

        let removed = q["rubygems_literal"]["responses"][VERSIONS]
            .as_array_mut()
            .unwrap()
            .pop()
            .unwrap();
        assert_eq!(removed["number"], "3.0.0");
        selector::held(&q, &ready, "unsupported supplied RubyGems metadata");
    }
}
