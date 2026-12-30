//! Schedule filtering must survive reusing a plan in lifecycle reconciliation.
use renovo::{planner, providers, reconcile::lifecycle};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{Seek, Write},
    process::Command,
};

const MANIFEST: &str = r#"{"dependencies":{"tool":"1.0.0"}}"#;
const SCHEDULE: &str = "{npm:{schedule:'* 1 * * MON'}}";
const MONDAY: u64 = 1_704_067_200;

fn cli(command: &str, request: &Value) -> Value {
    let mut input = tempfile::tempfile().unwrap();
    input
        .write_all(&serde_json::to_vec(request).unwrap())
        .unwrap();
    input.rewind().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .arg(command)
        .stdin(input)
        .output()
        .unwrap();
    assert!(output.status.success() && output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn snapshot(config: &str, now: u64) -> Value {
    json!({
        "config":config,
        "files":{"package.json":MANIFEST},
        "releases":{"npm:tool":["1.0.1"]},
        "time":{"now":now,"published":{}}
    })
}

fn existing_pr(complete: Value) -> Value {
    json!({
        "desired":[],
        "open":[{
            "number":1,"head":"a".repeat(40),"bot_owned":true,"manually_edited":false,
            "group":{"name":"npm:tool","updates":[{
                "dep":{"file":"package.json","name":"tool","manager":"npm",
                       "datasource":"npm","current":"1.0.0"},
                "next":"1.0.1"
            }]}
        }],
        "base":"b".repeat(40),
        "complete":complete
    })
}

#[test]
fn schedule_filtered_plan_holds_existing_pr_instead_of_closing_it() -> Result<(), String> {
    let input = snapshot(SCHEDULE, MONDAY + 3599);
    let legacy = cli("plan", &input);
    assert_eq!(legacy["groups"], json!([]));
    assert_eq!(legacy["warnings"], json!([]));
    let mut evidence = cli("plan-evidence", &input);
    let fields = evidence.as_object_mut().unwrap();
    let complete = fields.remove("complete").unwrap();
    assert_eq!(complete, json!(false));
    assert_eq!(fields.remove("schedule_filtered").unwrap(), json!(true));
    assert_eq!(fields.remove("unusable_catalog").unwrap(), json!(false));
    assert_eq!(evidence, legacy);

    let mut state = existing_pr(complete);
    let held = lifecycle::evaluate(&serde_json::to_vec(&state).unwrap())?;
    assert_eq!(held.decisions[0].action, lifecycle::Intent::HoldIncomplete);
    state["complete"] = json!(true);
    let stale = lifecycle::evaluate(&serde_json::to_vec(&state).unwrap())?;
    assert_eq!(stale.decisions[0].action, lifecycle::Intent::Close);
    Ok(())
}

#[test]
fn open_and_disabled_windows_keep_legacy_plan_and_completeness() {
    let disabled =
        "{npm:{schedule:'* 1 * * MON'},packageRules:[{matchManagers:['npm'],enabled:false}]}";
    for (input, expected_groups) in [
        (snapshot("{}", MONDAY), 1),
        (snapshot(SCHEDULE, MONDAY + 3600), 1),
        (snapshot(disabled, MONDAY), 0),
        (
            snapshot("{npm:{schedule:'* 1 * * MON',enabled:false}}", MONDAY),
            0,
        ),
        (
            snapshot(
                "{enabledManagers:['cargo'],npm:{schedule:'* 1 * * MON'}}",
                MONDAY,
            ),
            0,
        ),
    ] {
        let legacy = cli("plan", &input);
        let mut evidence = cli("plan-evidence", &input);
        let fields = evidence.as_object_mut().unwrap();
        assert_eq!(fields.remove("complete").unwrap(), json!(true));
        assert_eq!(fields.remove("schedule_filtered").unwrap(), json!(false));
        assert_eq!(fields.remove("unusable_catalog").unwrap(), json!(false));
        assert_eq!(evidence, legacy);
        assert_eq!(legacy["groups"].as_array().unwrap().len(), expected_groups);
    }

    let mut missing = snapshot("{}", MONDAY);
    missing["releases"] = json!({});
    let report = cli("plan-evidence", &missing);
    assert_eq!(report["complete"], json!(false));
    assert_eq!(report["schedule_filtered"], json!(false));
    assert_eq!(report["unusable_catalog"], json!(false));
    assert_eq!(report["warnings"], json!(["npm:tool: missing releases"]));
}

#[test]
fn public_preflight_preserves_schedule_evidence_after_filtering() -> Result<(), String> {
    let (config, _) = planner::prepare(&[SCHEDULE], &BTreeMap::new())?;
    let files = BTreeMap::from([("package.json".into(), MANIFEST.into())]);
    let deps = providers::extract_in_snapshot("package.json", &files)?;
    let time = planner::TimeContext {
        now: MONDAY,
        published: BTreeMap::new(),
    };
    let scoped = config
        .workspace(deps, &files)?
        .public_scope(Some(&time), None)?;
    assert!(scoped.dependencies().is_empty());

    let (report, _, evidence) =
        scoped.plan_with_completeness(&BTreeMap::new(), Some(&time), None)?;
    assert!(report.groups.is_empty() && report.warnings.is_empty());
    assert!(evidence.schedule_filtered && !evidence.unusable_catalog && !evidence.complete);
    Ok(())
}

#[test]
fn empty_and_unusable_pages_hold_prs_without_changing_the_plan() -> Result<(), String> {
    for versions in [vec![], vec!["invalid"], vec!["invalid"; 32]] {
        let mut input = snapshot("{}", MONDAY);
        input["releases"]["npm:tool"] = json!(versions);

        let legacy = cli("plan", &input);
        assert_eq!(legacy["groups"], json!([]));
        assert_eq!(legacy["warnings"], json!([]));
        let mut evidence = cli("plan-evidence", &input);
        let fields = evidence.as_object_mut().unwrap();
        let complete = fields.remove("complete").unwrap();
        assert_eq!(complete, json!(false));
        assert_eq!(fields.remove("unusable_catalog").unwrap(), json!(true));
        assert_eq!(fields.remove("schedule_filtered").unwrap(), json!(false));
        assert_eq!(evidence, legacy);

        let state = existing_pr(complete);
        let held = lifecycle::evaluate(&serde_json::to_vec(&state).unwrap())?;
        assert_eq!(held.decisions[0].action, lifecycle::Intent::HoldIncomplete);
    }
    Ok(())
}

#[test]
fn usable_releases_need_not_advance_or_be_eligible() {
    for versions in [vec!["0.9.0"], vec!["1.0.1-alpha.1"; 32], vec!["1.0.0"; 32]] {
        let mut input = snapshot("{}", MONDAY);
        input["releases"]["npm:tool"] = json!(versions);
        let evidence = cli("plan-evidence", &input);
        assert_eq!(evidence["groups"], json!([]));
        assert_eq!(evidence["warnings"], json!([]));
        assert_eq!(evidence["complete"], json!(true));
        assert_eq!(evidence["unusable_catalog"], json!(false));
    }
    let mut input = snapshot("{npm:{enabled:false}}", MONDAY);
    input["releases"]["npm:tool"] = json!([]);
    let evidence = cli("plan-evidence", &input);
    assert_eq!(evidence["complete"], json!(true));
    assert_eq!(evidence["unusable_catalog"], json!(false));
}

#[test]
fn existing_catalog_base_and_non_semver_decoders_preserve_coverage() {
    let mut locked = snapshot("{rangeStrategy:'bump'}", MONDAY);
    locked["files"]["package.json"] = json!(r#"{"dependencies":{"tool":"^1.0.0"}}"#);
    locked["files"]["package-lock.json"] = json!(concat!(
        r#"{"lockfileVersion":3,"packages":{"":{"dependencies":{"tool":"^1.0.0"}},"#,
        r#""node_modules/tool":{"version":"1.0.0"}}}"#
    ));
    locked["releases"]["npm:tool"] = json!(["invalid"]);
    let incomplete = cli("plan-evidence", &locked);
    assert_eq!(incomplete["unusable_catalog"], json!(true));
    assert_eq!(incomplete["complete"], json!(false));
    assert_eq!(incomplete["warnings"], json!([]));

    // A parsed version outside the locked range cannot serve as a bump
    // baseline, but the page still contains recognized release evidence.
    locked["releases"]["npm:tool"] = json!(["2.0.0"]);
    let outside_range = cli("plan-evidence", &locked);
    assert_eq!(outside_range["groups"], json!([]));
    assert_eq!(outside_range["complete"], json!(true));
    assert_eq!(outside_range["unusable_catalog"], json!(false));

    for fixture in [
        json!({
            "config":"{versioning:'docker'}",
            "files":{"Dockerfile":"FROM alpine:3.18\n"},
            "releases":{"docker:alpine":["3.18"]},
        }),
        json!({
            "config":"{}",
            "files":{"Gemfile":"gem 'leaf', '~> 5'\n"},
            "releases":{"rubygems:leaf":["5.2"]},
        }),
        json!({
            "config":"{}",
            "files":{"Cargo.toml":"[package]\nname = \"coverage-fixture\"\nversion = \"0.1.0\"\n[dependencies]\nleaf = \"1.0\"\n"},
            "releases":{"crate:leaf":["1.1.0"]},
        }),
    ] {
        let evidence = cli("plan-evidence", &fixture);
        assert_eq!(evidence["dependencies"], json!(1));
        assert_eq!(evidence["groups"], json!([]));
        assert_eq!(evidence["warnings"], json!([]));
        assert_eq!(evidence["complete"], json!(true));
        assert_eq!(evidence["unusable_catalog"], json!(false));
    }
}
