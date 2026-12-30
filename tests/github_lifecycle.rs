use renovo::reconcile::lifecycle::github::{Status, inspect};
use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};

fn fixture() -> Value {
    serde_json::from_str(include_str!("../fixtures/github-lifecycle.json")).unwrap()
}
fn state(v: &Value) -> Status {
    inspect(v.to_string().as_bytes()).unwrap().status
}

#[test]
fn approval_cannot_cross_pull_receipts_even_when_both_reads_agree() {
    let mut input = fixture();
    for scope in ["/expected", "/observed/scope", "/approval/scope"] {
        input.pointer_mut(scope).unwrap()["pull_id"] = json!(87);
    }
    for side in ["before", "after"] {
        input["observed"][side]["id"] = json!(87);
    }
    assert_eq!(state(&input), Status::ChecksPassed);
    let mut changed = input.clone();
    for side in ["before", "after"] {
        changed["observed"][side]["id"] = json!(88);
    }
    assert_eq!(state(&changed), Status::HoldChanged);
    for side in ["before", "after"] {
        changed["observed"][side]
            .as_object_mut()
            .unwrap()
            .remove("id");
    }
    assert_eq!(state(&changed), Status::HoldChanged);
    for (path, hold) in [
        ("/approval/scope", Status::HoldApproval),
        ("/observed/scope", Status::HoldChanged),
    ] {
        let mut stale = input.clone();
        stale.pointer_mut(path).unwrap()["pull_id"] = json!(88);
        assert_eq!(state(&stale), hold);
        stale
            .pointer_mut(path)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove("pull_id");
        assert_eq!(state(&stale), hold);
    }
    for invalid in [Value::Null, json!(0), json!("87")] {
        input["expected"]["pull_id"] = invalid;
        assert!(inspect(input.to_string().as_bytes()).is_err());
    }
}

#[test]
fn exact_scope_includes_the_full_update_set_in_any_order() {
    let mut v = fixture();
    assert_eq!(state(&v), Status::ChecksPassed);
    let mut item = v["expected"]["group"]["updates"][0].clone();
    item["dep"]["name"] = json!("second");
    for path in [
        "/expected/group/updates",
        "/approval/scope/group/updates",
        "/observed/scope/group/updates",
    ] {
        v.pointer_mut(path)
            .unwrap()
            .as_array_mut()
            .unwrap()
            .push(item.clone());
    }
    v["approval"]["scope"]["group"]["updates"]
        .as_array_mut()
        .unwrap()
        .reverse();
    assert_eq!(state(&v), Status::ChecksPassed);
    for (path, status) in [
        ("/approval/scope", Status::HoldApproval),
        ("/observed/scope", Status::HoldChanged),
    ] {
        for (suffix, value) in [
            ("/repository_id", json!(8)),
            ("/number", json!(1)),
            ("/branch", json!("renovo/other")),
            ("/head", json!("c".repeat(40))),
            ("/base", json!("dev")),
            ("/base_sha", json!("d".repeat(40))),
            ("/group/name", json!("other")),
            ("/group/updates/0/next", json!("4.0.0")),
            ("/group/updates/0/dep/file", json!("lib/package.json")),
        ] {
            let mut input = v.clone();
            *input.pointer_mut(&format!("{path}{suffix}")).unwrap() = value;
            assert_eq!(state(&input), status);
        }
    }
}

#[test]
fn independent_pull_observations_hold_on_forks_changed_identity_or_uncertain_merge_state() {
    for (field, value, expected) in [
        ("/id", json!(0), Status::HoldChanged),
        ("/user/id", json!(99), Status::HoldChanged),
        (
            "/closed_at",
            json!("2025-01-01T00:00:00Z"),
            Status::HoldPullRequest,
        ),
        (
            "/merged_at",
            json!("2025-01-01T00:00:00Z"),
            Status::HoldPullRequest,
        ),
        ("/merged_by", json!({"id": 11}), Status::HoldPullRequest),
        ("/head/repo/id", json!(100), Status::HoldChanged),
        ("/base/repo/id", json!(100), Status::HoldChanged),
        ("/head/ref", json!("renovo/fork"), Status::HoldChanged),
        ("/base/sha", json!("c".repeat(40)), Status::HoldChanged),
        ("/head/sha", json!("d".repeat(40)), Status::HoldChanged),
        ("/mergeable", Value::Null, Status::HoldPullRequest),
        ("/draft", json!(true), Status::HoldPullRequest),
        (
            "/mergeable_state",
            json!("blocked"),
            Status::HoldPullRequest,
        ),
        (
            "/auto_merge",
            json!({"enabled_by":{"id":1}}),
            Status::HoldPullRequest,
        ),
    ] {
        let mut v = fixture();
        *v.pointer_mut(&format!("/observed/after{field}")).unwrap() = value.clone();
        assert_eq!(state(&v), Status::HoldChanged);
        *v.pointer_mut(&format!("/observed/before{field}")).unwrap() = value;
        assert_eq!(state(&v), expected);
    }
}

#[test]
fn projected_metadata_distinguishes_omissions_from_conflicting_values() {
    let mut input = fixture();
    for side in ["before", "after"] {
        let row = input["observed"][side].as_object_mut().unwrap();
        row.remove("id");
        row.insert("merge_commit_sha".into(), json!("d".repeat(40)));
    }
    let reviewer = &mut input["observed"]["review_pages"][0][0]["user"];
    reviewer.as_object_mut().unwrap().remove("type");
    assert_eq!(state(&input), Status::ChecksPassed);
    input["observed"]["before"]["id"] = json!(87);
    assert_eq!(state(&input), Status::HoldChanged);
    input["observed"]["after"]["id"] = json!(88);
    assert_eq!(state(&input), Status::HoldChanged);
    for path in [
        "/observed/before/id",
        "/observed/review_pages/0/0/user/type",
    ] {
        let mut invalid = fixture();
        *invalid.pointer_mut(path).unwrap() = Value::Null;
        assert!(inspect(invalid.to_string().as_bytes()).is_err());
    }
    for kind in ["Bot", "Organization", "", "user"] {
        let mut changed = fixture();
        changed["observed"]["review_pages"][0][0]["user"]["type"] = json!(kind);
        assert_eq!(state(&changed), Status::HoldReviews);
    }
}

#[test]
fn incomplete_runs_or_reviews_never_establish_current_readiness() {
    for (path, value, expected) in [
        ("/observed/complete", json!(false), Status::HoldIncomplete),
        ("/approval", Value::Null, Status::HoldApproval),
        ("/approval/actor_id", json!(99), Status::HoldApproval),
        ("/observed/runs/total_count", json!(2), Status::HoldChecks),
        (
            "/observed/runs/check_runs/0/app/id",
            json!(1),
            Status::HoldChecks,
        ),
        (
            "/observed/runs/check_runs/0/status",
            json!("queued"),
            Status::HoldChecks,
        ),
        (
            "/observed/runs/check_runs/0/conclusion",
            Value::Null,
            Status::HoldChecks,
        ),
        (
            "/observed/runs/check_runs/0/head_sha",
            json!("b".repeat(40)),
            Status::HoldChecks,
        ),
        (
            "/observed/review_pages/0/0/user/id",
            json!(10),
            Status::HoldReviews,
        ),
        (
            "/observed/review_pages/0/0/state",
            json!("CHANGES_REQUESTED"),
            Status::HoldReviews,
        ),
        (
            "/observed/review_pages/0/0/commit_id",
            json!("b".repeat(40)),
            Status::HoldReviews,
        ),
        ("/observed/review_pages", json!([[]]), Status::HoldReviews),
    ] {
        let mut input = fixture();
        *input.pointer_mut(path).unwrap() = value;
        assert_eq!(state(&input), expected);
    }
    let mut v = fixture();
    v["observed"]["review_pages"].as_array_mut().unwrap().pop();
    assert_eq!(state(&v), Status::HoldReviews);
    let mut v = fixture();
    let mut duplicate = v["observed"]["review_pages"][0][0].clone();
    duplicate["id"] = json!(66);
    v["observed"]["review_pages"][0]
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    assert_eq!(state(&v), Status::HoldReviews);
}

#[test]
fn strict_policy_and_bounded_input() {
    for (path, value) in [
        ("/required_checks", json!([])),
        ("/required_reviewers", json!([])),
        ("/authorized_approvers", json!([10, 10])),
        ("/required_reviewers", json!([4])),
        ("/expected/branch", json!("other")),
        ("/expected/head", json!("0".repeat(40))),
    ] {
        let mut v = fixture();
        *v.pointer_mut(path).unwrap() = value;
        assert!(inspect(v.to_string().as_bytes()).is_err());
    }
    assert!(inspect(std::io::repeat(b' ')).is_err());
}

#[test]
fn cli_returns_only_the_inspection_and_bound_refs() -> std::io::Result<()> {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_renovo"));
    cmd.env_clear();
    if let Some(path) = std::env::var_os("LLVM_PROFILE_FILE") {
        cmd.env("LLVM_PROFILE_FILE", path);
    }
    let mut child = cmd
        .arg("github-lifecycle")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let mut v = fixture();
    v["observed"]["before"]["body"] = json!("do not echo");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(v.to_string().as_bytes())?;
    let out = child.wait_with_output()?;
    assert!(out.status.success() && out.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&out.stdout)?,
        json!({"repository_id":7,"number":2,"expected_base":"b".repeat(40),"expected_head":"a".repeat(40),"status":"checks_passed"})
    );
    Ok(())
}

#[test]
fn github_object_format_is_uniform_across_the_ledger_and_all_observations() {
    let input = fixture()
        .to_string()
        .replace(&"a".repeat(40), &"a".repeat(64))
        .replace(&"b".repeat(40), &"b".repeat(64));
    let v: Value = serde_json::from_str(&input).unwrap();
    assert_eq!(state(&v), Status::ChecksPassed);
    for field in ["head", "base_sha"] {
        for invalid in ["a".repeat(40), "A".repeat(64), "0".repeat(64)] {
            let mut changed = v.clone();
            changed["expected"][field] = json!(invalid);
            assert!(inspect(changed.to_string().as_bytes()).is_err());
        }
    }
    for path in [
        "/approval/scope/head",
        "/observed/scope/head",
        "/observed/before/head/sha",
        "/observed/after/head/sha",
        "/observed/runs/check_runs/0/head_sha",
        "/observed/review_pages/0/0/commit_id",
    ] {
        let mut changed = v.clone();
        *changed.pointer_mut(path).unwrap() = json!("a".repeat(40));
        assert_ne!(state(&changed), Status::ChecksPassed, "{path}");
    }
}
