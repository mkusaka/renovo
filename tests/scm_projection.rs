//! These are supervisor projections, not vendor transport fixtures.
use renovo::{reconcile::Action, scm::decisions};
use serde_json::{Value, json};

const PLATFORMS: [&str; 10] = [
    "github",
    "gitlab",
    "gitea",
    "forgejo",
    "bitbucket",
    "azure",
    "bitbucket-server",
    "codecommit",
    "gerrit",
    "scm-manager",
];

fn tip(input: &mut Value) -> &mut Value {
    let field = match input["platform"].as_str().unwrap() {
        "github" => "/github_base/branch/commit/sha",
        "gitlab" => "/gitlab_base/branch/commit/id",
        "scm-manager" => "/source_refs/1/objectId",
        _ => "/observed_base/sha",
    };
    input.pointer_mut(field).unwrap()
}

fn projected(platform: &str) -> Value {
    let bytes = match platform {
        "github" => include_str!("../fixtures/github-replay.json"),
        "gitlab" => include_str!("../fixtures/gitlab-replay.json"),
        "bitbucket-server" => include_str!("../fixtures/bitbucket-server-replay.json"),
        "codecommit" => include_str!("../fixtures/codecommit-replay.json"),
        "gerrit" => include_str!("../fixtures/gerrit-replay.json"),
        "scm-manager" => include_str!("../fixtures/scm-manager-replay.json"),
        "gitea" => include_str!("../fixtures/gitea-replay.json"),
        "forgejo" => include_str!("../fixtures/forgejo-replay.json"),
        "bitbucket" => include_str!("../fixtures/bitbucket-replay.json"),
        "azure" => include_str!("../fixtures/azure-replay.json"),
        _ => panic!("unknown fixture"),
    };
    let input: Value = serde_json::from_str(bytes).unwrap();
    assert_eq!(input["platform"], platform);
    input
}
fn action(input: &Value) -> Result<Action, &'static str> {
    Ok(decisions(input.to_string().as_bytes())?.remove(0).action)
}

#[test]
fn basic_projection_preserves_one_object_format_across_rows_and_ledger() {
    for (platform, target) in [
        ("gitea", "observed_base"),
        ("forgejo", "observed_base"),
        ("github", "github_base"),
        ("gitlab", "gitlab_base"),
    ] {
        let mut sample = projected(platform);
        sample["desired"] = json!([]);
        for key in ["base_sha", target] {
            sample.as_object_mut().unwrap().remove(key);
        }
        assert_eq!(action(&sample), Ok(Action::Close));
        let mut wide = sample.clone();
        wide["records"][0]["head"] = json!("a".repeat(64));
        assert!(action(&wide).is_err());
        let row = &mut wide["pages"][0][0];
        if platform == "gitlab" {
            row["sha"] = json!("a".repeat(64));
            row["diff_refs"]["head_sha"] = json!("a".repeat(64));
            row["diff_refs"]["base_sha"] = json!("b".repeat(64));
            row["diff_refs"]["start_sha"] = json!("b".repeat(64));
        } else {
            row["base"]["sha"] = json!("b".repeat(64));
            let mut mixed = sample.clone();
            mixed["pages"][0][0]["base"]["sha"] = json!("b".repeat(64));
            assert!(action(&mixed).is_err());
            row["head"]["sha"] = json!("a".repeat(64));
        }
        assert_eq!(action(&wide), Ok(Action::Close));
        wide["records"] = json!([]);
        let mut extra = sample["pages"][0][0].clone();
        extra[if platform == "gitlab" {
            "iid"
        } else {
            "number"
        }] = json!(3);
        wide["pages"].as_array_mut().unwrap().push(json!([extra]));
        assert!(action(&wide).is_err());
        let mut ledger = sample["records"][0].clone();
        ledger["head"] = json!("c".repeat(64));
        ledger["branch"] = json!("renovo/another");
        ledger["number"] = json!(4);
        sample["records"].as_array_mut().unwrap().push(ledger);
        assert!(action(&sample).is_err());
    }
}

#[test]
fn redundant_repository_ids_cannot_contradict_an_observed_target_or_source() {
    for platform in ["gitea", "forgejo"] {
        for strict in [true, false] {
            let mut input = projected(platform);
            if !strict {
                let fields = input.as_object_mut().unwrap();
                fields.remove("base_sha");
                fields.remove("observed_base");
            }
            input["desired"] = json!([]);
            assert_eq!(action(&input), Ok(Action::Close));
            for side in ["head", "base"] {
                let mut evidence = input.clone();
                evidence["pages"][0][0][side]["repo_id"] = json!(7);
                assert_eq!(action(&evidence), Ok(Action::Close));
                for value in [Value::Null, json!(-1), json!(0), json!(9), json!("7")] {
                    evidence["pages"][0][0][side]["repo_id"] = value;
                    assert!(action(&evidence).is_err(), "{side}");
                }
            }

            let row = &mut input["pages"][0][0];
            row["head"]["repo_id"] = json!(9);
            row["head"]["repo"]["id"] = json!(9);
            assert_eq!(action(&input), Ok(Action::HoldForeign));
            input["pages"][0][0]["user"]["id"] = json!(14);
            input["pages"][0][0]["head"]["repo"] = Value::Null;
            assert!(action(&input).is_err());
        }
    }
}

#[test]
fn merge_evidence_on_nominally_open_rows_prevents_closure() {
    for platform in ["gitea", "forgejo"] {
        let mut input = projected(platform);
        input["desired"] = json!([]);
        let row = &mut input["pages"][0][0];
        row["merged"] = json!(false);
        for field in ["closed_at", "merged_at", "merged_by", "merge_commit_sha"] {
            row[field] = Value::Null;
        }
        assert_eq!(action(&input), Ok(Action::Close));
        for (field, value) in [
            ("closed_at", json!("2025-01-01T00:00:00Z")),
            ("merged_at", json!("2025-01-01T00:00:00Z")),
            ("merged_by", json!({"id":4})),
            ("merge_commit_sha", json!("f".repeat(40))),
        ] {
            let mut changed = input.clone();
            changed["pages"][0][0][field] = value;
            assert!(action(&changed).is_err(), "{platform} {field}");
        }
    }
    let mut github = projected("github");
    github["pages"][0][0]["merge_commit_sha"] = json!("f".repeat(40));
    assert_eq!(action(&github), Ok(Action::Unchanged));
}

#[test]
fn target_and_projected_row_each_bind_the_approved_revision() {
    for platform in ["gitea", "forgejo"] {
        let valid = projected(platform);
        assert_eq!(action(&valid), Ok(Action::Unchanged));
        for path in ["/base_sha", "/observed_base/sha", "/pages/0/0/base/sha"] {
            let mut input = valid.clone();
            *input.pointer_mut(path).unwrap() = json!("f".repeat(40));
            assert_eq!(
                action(&input),
                Ok(Action::HoldIncomplete),
                "{platform} {path}"
            );
        }
        let mut empty = valid.clone();
        empty["records"] = json!([]);
        empty["pages"] = json!([[]]);
        assert_eq!(action(&empty), Ok(Action::Create));
        empty["observed_base"]["sha"] = json!("c".repeat(40));
        assert_eq!(action(&empty), Ok(Action::HoldIncomplete));
        let mut fork = valid;
        fork["pages"][0][0]["head"]["repo"]["id"] = json!(8);
        assert_eq!(action(&fork), Ok(Action::HoldForeign));
    }
}

#[test]
fn projection_must_be_complete_and_for_the_right_repository() {
    for platform in ["gitea", "forgejo"] {
        for (path, value) in [
            ("/observed_base", Value::Null),
            ("/base_sha", Value::Null),
            ("/observed_base/branch", json!("release")),
            ("/observed_base/repository_id", json!(8)),
            ("/observed_base/sha", json!("A".repeat(40))),
            ("/pages/0/0/head/sha", json!("f".repeat(64))),
            ("/pages/0/0/base/sha", json!("0".repeat(40))),
            ("/pages/0/0/base/sha", Value::Null),
            ("/platform", json!("github")),
        ] {
            let mut input = projected(platform);
            *input.pointer_mut(path).unwrap() = value;
            assert!(action(&input).is_err(), "{platform} {path}");
        }
        for key in ["base_sha", "observed_base"] {
            let mut partial = projected(platform);
            partial.as_object_mut().unwrap().remove(key);
            assert!(action(&partial).is_err());
        }
        let mut unpinned = projected(platform);
        for key in ["base_sha", "observed_base"] {
            unpinned.as_object_mut().unwrap().remove(key);
        }
        assert_eq!(action(&unpinned), Ok(Action::Unchanged));
    }
}

#[test]
fn independent_cloud_tip_is_required_when_provided_even_on_empty_pages() {
    for (platform, target) in [
        ("azure", "/pages/0/0/lastMergeTargetCommit/commitId"),
        ("bitbucket", "/pages/0/0/destination/commit/hash"),
    ] {
        let original = projected(platform);
        for path in [target, "/observed_base/sha", "/base_sha"] {
            let mut changed = original.clone();
            *changed.pointer_mut(path).unwrap() = json!("f".repeat(40));
            assert_eq!(action(&changed), Ok(Action::HoldIncomplete));
        }
        let mut legacy = original.clone();
        legacy.as_object_mut().unwrap().remove("observed_base");
        assert_eq!(action(&legacy), Ok(Action::Unchanged));
        let mut input = original;
        input["pages"] = json!([[]]);
        input["records"] = json!([]);
        if platform == "azure" {
            input["source_refs"] = json!([]);
        }
        assert_eq!(action(&input), Ok(Action::Create));
        input["observed_base"]["sha"] = json!("d".repeat(40));
        assert_eq!(action(&input), Ok(Action::HoldIncomplete));
        input["observed_base"]["repository_id"] = input["bot_id"].clone();
        assert!(action(&input).is_err());
    }
}

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

fn invoke(command: &str, bytes: &[u8]) -> TestResult<std::process::Output> {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg(command)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .ok_or("missing stdin")?
        .write_all(bytes)?;
    Ok(child.wait_with_output()?)
}

fn cli(command: &str, input: &Value) -> TestResult<Value> {
    let output = invoke(command, &serde_json::to_vec(input)?)?;
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{command}"
    );
    Ok(serde_json::from_slice(&output.stdout)?)
}

#[test]
fn replay_cli_agrees_with_library_and_does_not_echo_input() -> TestResult {
    for platform in PLATFORMS {
        let mut input = projected(platform);
        let row = match platform {
            "scm-manager" => &mut input["pages"][0]["_embedded"]["pullRequests"][0],
            "codecommit" => &mut input["pages"][0][0]["pullRequest"],
            _ => &mut input["pages"][0][0],
        };
        row["title"] = json!("private-synthetic-title");
        for expected in [Some("unchanged"), Some("hold_incomplete"), None] {
            let bytes = serde_json::to_vec(&input)?;
            let output = invoke("scm", &bytes)?;
            if let Some(action) = expected {
                assert!(output.status.success(), "{platform}");
                assert!(output.stderr.is_empty());
                let rows: Value = serde_json::from_slice(&output.stdout)?;
                assert_eq!(rows[0]["action"], action);
                assert_eq!(rows, serde_json::to_value(decisions(&bytes)?)?);
                *tip(&mut input) = if action == "unchanged" {
                    json!("e".repeat(40))
                } else {
                    Value::Null
                };
            } else {
                assert!(!output.status.success());
                assert!(output.stdout.is_empty());
                assert!(
                    !String::from_utf8_lossy(&output.stderr).contains("private-synthetic-title")
                );
                assert!(decisions(&bytes).is_err());
            }
        }
    }
    Ok(())
}

#[test]
fn empty_snapshots_require_a_real_page_complete_history_and_current_target() {
    for platform in PLATFORMS {
        let mut empty = projected(platform);
        empty["pages"] = json!([]);
        assert!(action(&empty).is_err(), "{platform}");
        empty["pages"] = if platform == "scm-manager" {
            json!([{"page":0,"pageTotal":1,"_embedded":{"pullRequests":[]}}])
        } else {
            json!([[]])
        };
        if platform == "codecommit" {
            empty["listed_ids"] = json!([]);
        }
        assert_eq!(
            action(&empty),
            Ok(Action::HoldIncomplete),
            "{platform}: missing tracked row"
        );
        empty["records"] = json!([]);
        if platform == "azure" {
            empty["source_refs"] = json!([]);
        }
        assert_eq!(
            action(&empty),
            Ok(Action::Create),
            "{platform}: verified empty"
        );
        empty["complete"] = json!(false);
        assert_eq!(
            action(&empty),
            Ok(Action::HoldIncomplete),
            "{platform}: partial"
        );
        empty["complete"] = json!(true);
        *tip(&mut empty) = json!("e".repeat(40));
        assert_eq!(
            action(&empty),
            Ok(Action::HoldIncomplete),
            "{platform}: stale target"
        );
        *tip(&mut empty) = json!("0".repeat(40));
        assert!(action(&empty).is_err(), "{platform}: malformed target");
    }
}

/// The fixture supervisor owns the ledger and knows which rows it changed.
/// These are two CLI calls. A decision is never an approval or proof of ownership.
fn transition(input: &Value, expected: &str, owned: bool, approved: bool) -> TestResult {
    let decisions = cli("scm", input)?;
    let record = &input["records"][0];
    let observed = &decisions[0];
    let platform = &input["platform"];
    assert_eq!(decisions.as_array().unwrap().len(), 1);
    assert_eq!(observed["number"], record["number"], "{platform}");
    assert_eq!(observed["group"], record["group"]["name"], "{platform}");
    assert_eq!(observed["action"], expected, "{platform}");
    // The synthetic remote head stays fixed even when the local ledger is stale.
    let original = projected(platform.as_str().ok_or("missing platform")?);
    assert_eq!(
        observed["expected_head"], original["records"][0]["head"],
        "{platform}"
    );
    let manual = observed["expected_head"] != record["head"];
    assert_eq!(manual, expected == "hold_manual", "{platform}");
    let mut policy = json!({
        "base":input["base_sha"], "complete":input["complete"], "desired":input["desired"],
        "open":[{"number":record["number"],"group":record["group"],
            "head":observed["expected_head"],"bot_owned":owned,"manually_edited":manual}],
        "policy":{"dependencyDashboard":true,"dependencyDashboardApproval":true,"automerge":true}
    });
    if approved {
        policy["approvals"] = json!([{"base":input["base_sha"],"group":input["desired"][0]}]);
    }
    let report = cli("lifecycle", &policy)?;
    assert_eq!(report["expected_base"], input["base_sha"]);
    let mut expected_decision = observed.clone();
    if expected == "update" && !approved {
        expected_decision["action"] = json!("request_approval");
        assert_eq!(report["dashboard_update"][0]["approval_required"], true);
    }
    assert_eq!(
        report["decisions"],
        json!([expected_decision]),
        "{platform}"
    );
    if expected == "hold_incomplete" {
        assert!(report["dashboard_update"].is_null());
    }
    Ok(())
}

#[test]
fn recovered_branch_requires_consistent_repository_identity_before_update() -> TestResult {
    for platform in ["gitea", "forgejo"] {
        let mut input = projected(platform);
        input["desired"][0]["updates"][0]["next"] = json!("9.9.9");
        let rows = input["pages"].take();
        input["pages"] = json!([[]]);
        assert_eq!(
            cli("scm", &input)?,
            json!([{"group":input["desired"][0]["name"],"number":null,
                "expected_head":null,"action":"hold_incomplete"}])
        );

        input["pages"] = rows;
        let row = &mut input["pages"][0][0];
        row["base"]["repo_id"] = json!(7);
        row["head"]["repo_id"] = json!(9);
        let rejected = invoke("scm", &serde_json::to_vec(&input)?)?;
        assert!(!rejected.status.success() && rejected.stdout.is_empty());
        assert_eq!(rejected.stderr, b"renovo: invalid SCM snapshot\n");

        input["pages"][0][0]["head"]["repo"]["id"] = json!(9);
        transition(&input, "hold_foreign", false, true)?;
        input["pages"][0][0]["head"]["repo"]["id"] = json!(7);
        input["pages"][0][0]["head"]["repo_id"] = json!(7);
        transition(&input, "update", true, false)?;
        transition(&input, "update", true, true)?;
    }
    Ok(())
}

#[test]
fn existing_pr_updates_preserve_preconditions_across_approval_and_hold_states() -> TestResult {
    for platform in PLATFORMS {
        let mut update = projected(platform);
        update["desired"][0]["updates"][0]["next"] = json!("9.9.9");
        transition(&update, "update", true, false)?;
        transition(&update, "update", true, true)?;

        let mut stale = update.clone();
        stale["records"][0]["head"] = json!("c".repeat(40));
        transition(&stale, "hold_manual", true, true)?;

        let mut foreign = update.clone();
        foreign["records"][0]["branch"] = if platform == "gerrit" {
            json!(format!("I{}", "f".repeat(40)))
        } else {
            json!("renovo/other")
        };
        transition(&foreign, "hold_foreign", false, true)?;

        update["desired"] = json!([]);
        transition(&update, "close", true, false)?;
        update["complete"] = json!(false);
        transition(&update, "hold_incomplete", true, false)?;
    }
    Ok(())
}

#[test]
fn ambiguous_open_request_or_duplicate_group_produces_no_cli_decisions() -> TestResult {
    for platform in PLATFORMS {
        let mut duplicate = projected(platform);
        let page = if platform == "scm-manager" {
            &mut duplicate["pages"][0]["_embedded"]["pullRequests"]
        } else {
            &mut duplicate["pages"][0]
        };
        let rows = page.as_array_mut().ok_or("missing request list")?;
        rows.push(rows[0].clone());

        let mut ambiguous = projected(platform);
        let groups = ambiguous["desired"]
            .as_array_mut()
            .ok_or("missing groups")?;
        groups.push(groups[0].clone());
        for rejected in [duplicate, ambiguous] {
            let output = invoke("scm", &serde_json::to_vec(&rejected)?)?;
            assert!(!output.status.success(), "{platform}");
            assert!(output.stdout.is_empty(), "{platform}");
        }
    }
    Ok(())
}
