use renovo::reconcile::lifecycle::{Intent, Report, evaluate};
use serde_json::{Value, json};

fn group(name: &str) -> Value {
    json!({"name":name,"updates":[{"dep":{"manager":"npm","datasource":"npm","name":"widget","current":"1.0.0","file":"package.json"},"next":"1.1.0"}]})
}

fn snapshot() -> Value {
    let base = "a".repeat(40);
    let head = "b".repeat(40);
    json!({
        "base":base,"complete":true,"desired":[group("tool")],
        "open":[{"number":3,"group":group("tool"),"head":head,"manually_edited":false,"bot_owned":true}],
        "policy":{"dependencyDashboard":true,"automerge":true,"rebaseWhenBehind":true},
        "checks":[{"number":3,"head":head,"base":base,"behind":false,
            "required_checks_passed":true,"mergeable":true,"reviews_satisfied":true,"draft":false}]
    })
}

fn run(state: &Value) -> Result<Report, String> {
    evaluate(state.to_string().as_bytes())
}

#[test]
fn only_exact_trusted_green_checks_allow_merge() -> Result<(), String> {
    let state = snapshot();
    assert_eq!(run(&state)?.decisions[0].action, Intent::Automerge);
    for (field, bad) in [
        ("base", json!("c".repeat(40))),
        ("head", json!("c".repeat(40))),
        ("draft", json!(true)),
        ("required_checks_passed", json!(false)),
        ("reviews_satisfied", json!(false)),
        ("mergeable", json!(false)),
    ] {
        let mut changed = state.clone();
        changed["checks"][0][field] = bad;
        assert_eq!(run(&changed)?.decisions[0].action, Intent::HoldChecks);
    }
    let mut missing = state.clone();
    missing["checks"] = json!([]);
    assert_eq!(run(&missing)?.decisions[0].action, Intent::HoldChecks);
    let mut duplicate = state.clone();
    duplicate["checks"] = json!([state["checks"][0], state["checks"][0]]);
    assert!(run(&duplicate).is_err());
    Ok(())
}

#[test]
fn one_object_format_and_distinct_commits_for_merge_or_rebase() -> Result<(), String> {
    for width in [40, 64] {
        let mut state = snapshot();
        let base = "a".repeat(width);
        state["base"] = json!(base);
        state["checks"][0]["base"] = json!(base);
        for (behind, expected) in [(false, Intent::Automerge), (true, Intent::Rebase)] {
            state["checks"][0]["behind"] = json!(behind);
            let mut with_head = |head: &str| {
                state["open"][0]["head"] = json!(head);
                state["checks"][0]["head"] = json!(head);
                run(&state)
            };
            assert_eq!(with_head(&"b".repeat(width))?.decisions[0].action, expected);
            assert_eq!(with_head(&base)?.decisions[0].action, Intent::HoldChecks);
            assert_eq!(
                with_head(&base.to_ascii_uppercase())?.decisions[0].action,
                Intent::HoldChecks
            );
            let other_width = if width == 40 { 64 } else { 40 };
            assert!(with_head(&"b".repeat(other_width)).is_err());
        }
    }
    Ok(())
}

#[test]
fn rebase_precedes_merge_and_pending_operations_converge() -> Result<(), String> {
    let mut state = snapshot();
    state["checks"][0]["behind"] = json!(true);
    assert_eq!(run(&state)?.decisions[0].action, Intent::Rebase);
    state["checks"][0]["rebase_pending"] = json!(true);
    assert_eq!(run(&state)?.decisions[0].action, Intent::Unchanged);
    state["open"][0]["manually_edited"] = json!(true);
    assert_eq!(run(&state)?.decisions[0].action, Intent::HoldManual);
    state["complete"] = json!(false);
    let output = run(&state)?;
    assert_eq!(output.decisions[0].action, Intent::HoldIncomplete);
    assert!(output.dashboard_update.is_none());
    Ok(())
}

#[test]
fn approval_bound_to_exact_group_and_dashboard_is_idempotent() -> Result<(), String> {
    let mut state = snapshot();
    state["open"] = json!([]);
    state["policy"]["dependencyDashboardApproval"] = json!(true);
    let initial = run(&state)?;
    assert_eq!(initial.decisions[0].action, Intent::RequestApproval);
    state["dashboard"] = json!(initial.dashboard_update);
    assert!(run(&state)?.dashboard_update.is_none());
    state["approvals"] = json!([{"base":state["base"],"group":group("tool")}]);
    assert_eq!(run(&state)?.decisions[0].action, Intent::Create);
    state["desired"][0]["updates"][0]["next"] = json!("1.1.1");
    assert_eq!(run(&state)?.decisions[0].action, Intent::RequestApproval);
    state["desired"][0] = group("tool");
    state["base"] = json!("c".repeat(40));
    assert_eq!(run(&state)?.decisions[0].action, Intent::RequestApproval);
    Ok(())
}

#[test]
fn quota_applies_to_new_work_only_and_reserves_slots_in_sorted_order() -> Result<(), String> {
    let mut state = snapshot();
    state["desired"] = json!([group("z"), group("tool"), group("a")]);
    state["policy"]["prConcurrentLimit"] = json!(2);
    state["policy"]["prHourlyLimit"] = json!(3);
    let unknown = run(&state)?;
    assert_eq!(unknown.decisions[0].action, Intent::HoldQuota);
    state["created_last_hour"] = json!(0);
    let output = run(&state)?;
    assert_eq!(output.decisions[0].action, Intent::Create);
    assert_eq!(output.decisions[1].action, Intent::Automerge);
    assert_eq!(output.decisions[2].action, Intent::HoldQuota);
    state["created_last_hour"] = json!(3);
    assert_eq!(run(&state)?.decisions[0].action, Intent::HoldQuota);
    Ok(())
}

#[test]
fn github_run_identity_and_completeness_gate_merge() -> Result<(), String> {
    let mut state = snapshot();
    let policy = json!({"app_id":9,"name":"test"});
    state["policy"]["requiredGithubChecks"] = json!([policy]);
    assert_eq!(run(&state)?.decisions[0].action, Intent::HoldChecks);
    let row = json!({"id":42,"app":{"id":9},"name":"test","head_sha":"b".repeat(40),
        "status":"completed","conclusion":"success"});
    state["checks"][0]["github_runs"] = json!({"total_count":1,"check_runs":[row]});
    assert_eq!(run(&state)?.decisions[0].action, Intent::Automerge);
    for (key, bad) in [
        ("app", json!({"id":8})),
        ("name", json!("other")),
        ("head_sha", json!("c".repeat(40))),
        ("status", json!("in_progress")),
        ("conclusion", json!("skipped")),
        ("conclusion", Value::Null),
        ("conclusion", json!("failure")),
    ] {
        let mut copy = state.clone();
        copy["checks"][0]["github_runs"]["check_runs"][0][key] = bad;
        assert_eq!(run(&copy)?.decisions[0].action, Intent::HoldChecks);
    }
    state["checks"][0]["github_runs"]["total_count"] = json!(2);
    assert_eq!(run(&state)?.decisions[0].action, Intent::HoldChecks);
    state["checks"][0]["github_runs"]["check_runs"] = json!([row, row]);
    assert_eq!(run(&state)?.decisions[0].action, Intent::HoldChecks);
    state["policy"]["requiredGithubChecks"] = json!([policy, policy]);
    assert!(run(&state).is_err());
    Ok(())
}

#[test]
fn major_approval_applies_to_the_whole_mixed_group() -> Result<(), String> {
    let mut state = snapshot();
    state["open"] = json!([]);
    state["policy"] =
        json!({"extends":[":approveMajorUpdates"],"dependencyDashboardApproval":false});
    assert_eq!(run(&state)?.decisions[0].action, Intent::Create);
    let mut major = group("extra")["updates"][0].clone();
    major["dep"]["name"] = json!("extra");
    major["next"] = json!("2.0.0");
    state["desired"][0]["updates"]
        .as_array_mut()
        .unwrap()
        .push(major);
    let pending = run(&state)?;
    assert_eq!(pending.decisions[0].action, Intent::RequestApproval);
    assert!(pending.dashboard_update.unwrap()[0].approval_required);
    state["approvals"] = json!([{"base":state["base"],"group":state["desired"][0]}]);
    assert_eq!(run(&state)?.decisions[0].action, Intent::Create);
    state["desired"][0]["updates"][0]["next"] = json!("1.2.0");
    assert_eq!(run(&state)?.decisions[0].action, Intent::RequestApproval);
    for invalid in ["^1.2.0", "1.2.0-alpha.1", "1.2.0+build", "1.0.0", "0.9.9"] {
        state["desired"][0]["updates"][0]["next"] = json!(invalid);
        assert!(run(&state).is_err());
    }
    state["desired"][0]["updates"][0]["next"] = json!("1.2.0");
    state["desired"][0]["updates"][0]["dep"]["manager"] = json!("custom.regex");
    assert!(run(&state).is_err());
    Ok(())
}

#[test]
fn lifecycle_presets_are_ordered_then_overridden_by_explicit_values() -> Result<(), String> {
    let mut state = snapshot();
    state["open"] = json!([]);
    state["policy"] = json!({"extends":[":dependencyDashboard",":disableDependencyDashboard"]});
    assert!(run(&state)?.dashboard_update.is_none());
    state["policy"] = json!({"extends":[":disableDependencyDashboard",":prHourlyLimit4",":prHourlyLimit1"],
        "dependencyDashboard":{"enabled":true}});
    state["created_last_hour"] = json!(1);
    let result = run(&state)?;
    assert_eq!(result.decisions[0].action, Intent::HoldQuota);
    assert!(result.dashboard_update.unwrap()[0].waiting_for_quota);
    state["policy"]["prHourlyLimit"] = json!(0);
    assert_eq!(run(&state)?.decisions[0].action, Intent::Create);
    state["policy"] = json!({"extends":[":dependencyDashboardApproval"]});
    let result = run(&state)?;
    assert_eq!(result.decisions[0].action, Intent::RequestApproval);
    assert!(result.dashboard_update.unwrap()[0].approval_required);
    Ok(())
}

#[test]
fn malformed_or_unimplemented_policy_presets_are_rejected() {
    let mut state = snapshot();
    for policy in [
        json!({"extends":["config:recommended"]}),
        json!({"extends":[":disableRateLimiting"]}),
        json!({"extends":[":prHourlyLimit3"]}),
        json!({"extends":[":approveMajorUpdates",":disableDependencyDashboard"]}),
        json!({"extends":[":dependencyDashboardApproval"],"dependencyDashboard":{"enabled":false}}),
        json!({"dependencyDashboard":null}),
        json!({"dependencyDashboard":{"enabled":true,"title":"other"}}),
        json!({"dependencyDashboardApproval":true}),
        json!({"prHourlyLimit":null}),
        json!({"extends":[":dependencyDashboardApproval"],"dependencyDashboardApproval":null}),
        json!({"extends":vec![":dependencyDashboard";129]}),
    ] {
        state["policy"] = policy;
        assert!(run(&state).is_err());
    }
}
