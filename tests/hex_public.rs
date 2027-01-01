//! The independent comparison reads the complete historical Hex body.
//! These tests reconstruct the required fields from its observed catalog.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;
#[path = "support/ordinary_selector.rs"]
mod selector;

use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/hex-public.reference.json");

fn request(data: &Value, case: &Value) -> Value {
    let file = case["packageFile"].as_str().unwrap();
    let url = data["url"].as_str().unwrap();
    let mut config = case["config"].clone();
    config["versioning"] = json!("hex");
    let mut releases = Vec::new();
    let mut retirements = serde_json::Map::new();
    for row in data["observed"]["catalog"]["releases"].as_array().unwrap() {
        let version = row["version"].as_str().unwrap();
        let mut release = json!({"version":version, "url":format!("{url}/releases/{version}")});
        if let Some(stamp) = row.get("releaseTimestamp") {
            release["inserted_at"] = stamp.clone();
        }
        if row["isDeprecated"] == true {
            retirements.insert(
                version.to_owned(),
                json!({"reason":"Not really retired","message":"Used for testing"}),
            );
        }
        releases.push(release);
    }
    assert_eq!(releases.len(), 20);
    assert_eq!(retirements.len(), 1);
    assert!(retirements.contains_key("0.1.1"));
    json!({
        "files":{(file):case["manifest"],"README.md":"unchanged\n"},
        "releases":{}, "config":config.to_string(), "time":{"now":case["now"]},
        "hex_public":{
            "observed_at":case["now"],
            "query":{"packageName":data["name"],"registryUrl":data["registry"],"url":url},
            "body":{"name":data["name"],"repository":"hexpm","url":url,
                    "releases":releases,"retirements":retirements}
        }
    })
}

fn no_ready(input: &Value) {
    let plan = success(&["plan"], input);
    assert_eq!(plan["dependencies"], 1);
    assert_eq!(plan["warnings"], json!([]));
    assert_eq!(plan["groups"], json!([]));
}

#[test]
fn both_managers_match_every_observed_edit_and_replan() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "ea56916c24f224ee8bb84db57b6d64fcc41b1c529310466a002c4f123f47b904"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (20, 20));
    let mut edits = 0;
    for (case, row) in cases.iter().zip(rows) {
        assert_eq!(case["label"], row["label"]);
        let file = case["packageFile"].as_str().unwrap();
        let mut q = request(&data, case);
        if case["manifest"] == row["after"] {
            no_ready(&q);
        } else {
            let group = single(&q);
            assert_eq!(group["checked_files"], json!([file]));
            let job = &group["jobs"][0];
            assert_eq!(job["manager"], case["manager"]);
            let update = &job["updates"][0];
            assert_eq!(update["dep"]["datasource"], "hex");
            assert_eq!(update["dep"]["file"], file);
            assert_eq!(update["dep"]["name"], data["name"]);
            assert_eq!(update["dep"]["current"], case["current"]);
            assert_eq!(update["next"], row["replan"]["currentValue"]);
            let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
            assert_eq!(patch, json!({(file):row["after"]}));
            q["files"][file] = patch[file].clone();
            edits += 1;
        }
        no_ready(&q);
    }
    assert_eq!(edits, 16);
}

#[test]
fn archived_precision_distinguishes_pending_older_and_ready() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    for manager in ["mix", "rebar"] {
        for (suffix, expected) in [
            ("before", None),
            ("older", Some("== 2.5.1")),
            ("after", Some("== 2.5.2")),
            ("zero", Some("== 2.5.2")),
        ] {
            let label = format!("{manager}-{suffix}");
            let case = data["cases"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| c["label"] == label)
                .unwrap();
            let mut q = request(&data, case);
            let latest = q["hex_public"]["body"]["releases"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|r| r["version"] == "2.5.2")
                .unwrap();
            assert_eq!(latest["inserted_at"], "2020-03-04T14:54:16.283Z");
            latest["inserted_at"] = json!("2020-03-04T14:54:16.283323Z");
            if let Some(next) = expected {
                assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], next);
            } else {
                no_ready(&q);
            }
        }
    }
}

fn hex_case(manager: &str, suffix: &str) -> Value {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let label = format!("{manager}-{suffix}");
    let case = data["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["label"] == label)
        .unwrap();
    request(&data, case)
}

#[test]
fn the_unlocked_exact_owner_does_not_absorb_a_second_manifest_or_lock() {
    for (manager, file, lock, contents) in [
        ("mix", "mix.exs", "mix.lock", "%{}\n"),
        ("rebar", "rebar.config", "rebar.lock", "[].\n"),
    ] {
        let original = hex_case(manager, "patch");
        let ready = single(&original);
        assert_eq!(ready["jobs"][0]["updates"][0]["next"], "== 2.5.2");
        let mut q = original.clone();
        q["files"][lock] = contents.into();
        selector::held(&q, &ready, "unsupported supplied Hex declaration");

        let mut q = original.clone();
        q["files"][format!("apps/tools/{file}")] = original["files"][file].clone();
        selector::held(&q, &ready, "unsupported supplied Hex declaration");

        let mut q = original.clone();
        q["files"][file] = original["files"][file]
            .as_str()
            .unwrap()
            .replace("2.5.1", "~> 2.5.1")
            .into();
        selector::held(&q, &ready, "unsupported supplied Hex declaration");
    }
}

#[test]
fn an_undated_newer_hex_release_is_only_eligible_without_an_age_policy() {
    for manager in ["mix", "rebar"] {
        let mut q = hex_case(manager, "after");
        let ready = single(&q);
        let latest = q["hex_public"]["body"]["releases"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .find(|row| row["version"] == "2.5.2")
            .unwrap();
        assert!(
            latest
                .as_object_mut()
                .unwrap()
                .remove("inserted_at")
                .is_some()
        );
        selector::held(&q, &ready, "unsupported supplied Hex declaration");
        q["config"] = json!({"versioning":"hex","separateMajorMinor":false})
            .to_string()
            .into();
        let group = single(&q);
        assert_eq!(group["jobs"][0]["updates"][0]["next"], "== 2.5.2");
        let file = group["checked_files"][0].as_str().unwrap();
        let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
        assert_eq!(
            patch,
            json!({(file):q["files"][file].as_str().unwrap().replace("2.5.1","== 2.5.2")})
        );
        q["files"][file] = patch[file].clone();
        no_ready(&q);
    }
}

#[test]
fn retirement_of_a_newer_release_and_an_older_current_are_distinct() {
    for manager in ["mix", "rebar"] {
        let mut q = hex_case(manager, "retirement");
        let ready = single(&q);
        let update = &ready["jobs"][0]["updates"][0];
        assert_eq!(update["dep"]["current"], "0.1.1");
        assert_eq!(update["next"], "== 2.5.2");
        let notes = &mut q["hex_public"]["body"]["retirements"];
        notes["2.5.2"] = json!({"reason":"other","message":"Retired in this local test"});
        selector::held(&q, &ready, "unsupported supplied Hex declaration");
    }
}
