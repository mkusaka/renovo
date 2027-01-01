//! Original supplied-file review (three ESLint and four Pi files only).
//! This intentionally does not treat the complete repository as observed.
#[path = "support/ordinary_review_cli.rs"]
mod cli;

use serde_json::{Value, json};
use std::collections::BTreeSet;

const ORIGINAL: &[u8] = include_bytes!("support/original_complete_tree_cases.json");
const OBSERVED: &[u8] = include_bytes!("support/original_joint_source_cases.json");

fn digest(v: &Value) -> String {
    cli::sha(serde_json::to_vec(v).unwrap())
}

fn request(fixed: &Value, project: &str, scenario: &Value) -> Value {
    let source = &fixed["projects"][project];
    let mut profile = source["profile"].clone();
    profile["recommended_groups"] = fixed["recommended_groups"].clone();
    let workflow = &source["workflow"];
    let workflow_sha = workflow.get("sha256").cloned().unwrap_or(Value::Null);
    let q = json!({
        "schema":1,"profile":profile,"workflow":workflow,
        "observed":{"basis":profile["basis"],"workflow_sha256":workflow_sha,"now":scenario["now"],
                    "origin":"synthetic_finite","responses":scenario["responses"]},
        "trusted":{"policy":source["trusted"]["policy"], "workflow_sha256":workflow_sha,
                   "max_response_age_seconds":source["trusted"]["max_response_age_seconds"]}
    });
    assert_eq!(digest(&q), scenario["input_sha256"]);
    q
}

fn check_inventory(q: &Value, expected: &Value, actual: &Value, pi: bool) -> usize {
    let inventory = actual["inventory"].as_array().unwrap();
    assert_eq!(inventory.len(), if pi { 13 } else { 17 });
    let expected_rows = expected.as_array().unwrap();
    assert_eq!(inventory.len(), expected_rows.len());
    let mut keys = BTreeSet::new();
    let mut skips = Vec::new();
    for (got, want) in inventory.iter().zip(expected_rows) {
        for (k, v) in want.as_object().unwrap() {
            assert_eq!(got.get(k), Some(v), "{k}");
        }
        if got["extraction_skip"].is_null() {
            let key = json!({"datasource":got["datasource"],"package_name":got["package_name"]});
            assert_eq!(got["response_key"], key);
            keys.insert(key.to_string());
        } else {
            assert_eq!(got["response_key"], Value::Null);
            skips.push(json!([
                got["dep_type"],
                got["name"],
                got["extraction_skip"],
                got["extraction_skip_stage"]
            ]));
        }
    }
    if pi {
        assert_eq!(
            Value::Array(skips),
            json!([
                ["github-runner", "ubuntu", "invalid-version", null],
                ["uses-with", "node", "unspecified-version", "extract"]
            ])
        );
    } else {
        assert!(skips.is_empty());
    }
    let responses = actual["responses"].as_array().unwrap();
    assert_eq!(keys.len(), if pi { 10 } else { 14 });
    assert_eq!(responses.len(), keys.len());
    for response in responses {
        assert!(keys.remove(&response["key"].to_string()));
        assert_eq!(response["status"], "reviewed_finite");
        assert_eq!(response["source_status"], "observed_present");
        let supplied = q["observed"]["responses"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["key"] == response["key"])
            .unwrap();
        assert_eq!(response["source_url"], supplied["source"]["url"]);
        assert_eq!(response["response_sha256"].as_str().unwrap().len(), 64);
        assert_eq!(response["age_seconds"], 10);
        assert_eq!(
            response["observed_at"],
            q["observed"]["now"].as_u64().unwrap() - 10
        );
        assert_eq!(response["actual_registry_verified"], false);
    }
    assert!(keys.is_empty());
    responses.len()
}

fn member_key(member: &Value) -> Value {
    json!([
        member["manager"],
        member["file"],
        member["dep_type"],
        member["name"],
        member["type"],
        member["release"],
        member["value"],
        member["digest"]
    ])
}

fn branch_rows(report: &Value, case: &Value) -> [usize; 4] {
    let flat = report["flattened"].as_array().unwrap();
    assert_eq!(digest(&report["flattened"]), case["flattened_sha256"]);
    let mut seen = BTreeSet::new();
    let mut observed = Vec::new();
    let columns = case["member_fields"].as_array().unwrap();
    for b in report["branches"].as_array().unwrap() {
        assert_eq!(b["finite_membership_complete"], true);
        assert_eq!(b["executable"], false);
        assert_eq!(b["merge_authorized"], false);
        let mut members = Vec::new();
        for id in b["member_indices"].as_array().unwrap() {
            let i = usize::try_from(id.as_u64().unwrap()).unwrap();
            assert!(seen.insert(i));
            let mut row = json!({});
            for k in columns {
                let field = k.as_str().unwrap();
                row[field] = flat[i].get(field).unwrap().clone();
            }
            members.push(row);
        }
        assert!(!members.is_empty());
        let mut summary = json!({"members":members});
        for name in [
            "name",
            "group",
            "slug",
            "auto",
            "platform",
            "mode",
            "minimum_group_size",
            "pending",
            "node_runtime_constraint",
        ] {
            summary[name] = b.get(name).unwrap().clone();
        }
        observed.push(summary);
    }
    let counts = [
        flat.len(),
        observed.len(),
        seen.len(),
        report["membership_drops"].as_array().unwrap().len(),
    ];
    assert_eq!(json!(counts), case["counts"]);
    assert_eq!(digest(&Value::Array(observed)), case["branches_sha256"]);
    let mut discarded = Vec::new();
    for drop in report["membership_drops"].as_array().unwrap() {
        let i = usize::try_from(drop["discard_index"].as_u64().unwrap()).unwrap();
        assert!(seen.insert(i));
        let winner = drop["winner_index"]
            .as_u64()
            .map(|n| member_key(&flat[usize::try_from(n).unwrap()]));
        discarded.push(json!({
            "branch":drop["branch"],"reason":drop["reason"],
            "winner":winner,"discard":member_key(&flat[i])
        }));
    }
    assert_eq!(Value::Array(discarded), case["drops"]);
    assert_eq!(seen.len(), flat.len());
    counts
}

fn review_project(project: &str, pi: bool) -> [usize; 5] {
    assert_eq!(
        cli::sha(ORIGINAL),
        "4f72665824c4bf9e4e8e48d26111c7bf287465559c50997bb408dd764243b0f9"
    );
    assert_eq!(
        cli::sha(OBSERVED),
        "820b47f286f98765eb9532a2c1238ea04536394d46325fef0cd0d928f54024e8"
    );
    let fixed: Value = serde_json::from_slice(ORIGINAL).unwrap();
    let source: Value = serde_json::from_slice(OBSERVED).unwrap();
    assert_eq!(
        source["revision"],
        "f9ee0f07010bbb1d12c10a3119d24c4d916ff114"
    );
    assert_eq!(
        source["supplied_source_sha256"],
        "3e3533e1b1914a6da70b269bd16c41a05f0607f1b8c338d38f16b9ddcfe869da"
    );
    assert_eq!(source["fixed_sha256"], cli::sha(ORIGINAL));
    let mut totals = [0_usize; 5];
    let p = &source["projects"][project];
    let scenarios = p["cases"].as_array().unwrap();
    let names: BTreeSet<_> = scenarios
        .iter()
        .map(|v| v["scenario"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        BTreeSet::from([
            "current_only",
            "all_ready",
            "mixed_ready_pending",
            "all_pending",
            "latest_deprecation"
        ])
    );
    assert_eq!(scenarios.len(), names.len());
    for case in scenarios {
        let q = request(&fixed, project, case);
        let r = cli::inspect("inspect-best-practices-original-source-joint", &q);
        assert_eq!(r["scope"], "original_supplied_source_joint_review");
        assert_eq!(r["basis"], q["profile"]["basis"]);
        for k in ["now", "origin", "workflow_sha256"] {
            assert_eq!(r[k], q["observed"][k]);
        }
        assert_eq!(
            r["finite_original_supplied_source_scope_complete"], true,
            "{project}/{}",
            case["scenario"]
        );
        for k in [
            "actual_registry_verified",
            "full_config_supported",
            "full_repository_plan",
            "artifact_complete",
            "executable",
        ] {
            assert_eq!(r[k], false, "{k}");
        }
        totals[4] += check_inventory(&q, &p["inventory"], &r, pi);
        for (total, value) in totals.iter_mut().zip(branch_rows(&r, case)) {
            *total += value;
        }
    }
    totals
}

// In order: flattened, branches, retained, discarded, unique response
// observations. Two separate tests keep a profile mismatch attributable.
#[test]
fn eslint_shares_direct_and_peer_observations_across_five_scenarios() {
    assert_eq!(
        review_project("eslint-plugin-with-tsc-error", false),
        [124, 52, 112, 12, 70]
    );
}

#[test]
fn pi_combines_npm_and_action_candidates_without_inventing_runner_or_tool_releases() {
    assert_eq!(review_project("pi-speed-mode", true), [97, 51, 83, 14, 50]);
}
