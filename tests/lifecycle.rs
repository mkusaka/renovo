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

fn scoped_merge_state() -> Value {
    let mut state = snapshot();
    let second = json!({
        "dep":{"manager":"bundler","datasource":"rubygems","name":"another",
               "current":"2.0.0","file":"Gemfile"},"next":"2.0.1"
    });
    state["desired"][0]["updates"]
        .as_array_mut()
        .unwrap()
        .push(second);
    state["open"][0]["group"] = state["desired"][0].clone();
    let members: Vec<_> = state["desired"][0]["updates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| {
            json!({"file":u["dep"]["file"],"manager":u["dep"]["manager"],
               "datasource":u["dep"]["datasource"],"name":u["dep"]["name"],
               "current":u["dep"]["current"],"next":u["next"],
               "automerge":true,"platform_automerge":false,"automerge_type":"pr"})
        })
        .collect();
    state["group_merge_intents"] = json!([{
        "base":state["base"],"group":"tool","members":members
    }]);
    state
}

#[test]
fn group_merge_intent_intersects_all_members_and_trusted_policy() -> Result<(), String> {
    use renovo::reconcile::lifecycle::{MergeIntentStatus, MergeMode};
    let mut state = scoped_merge_state();
    let passed = run(&state)?;
    assert_eq!(passed.decisions[0].action, Intent::Automerge);
    let intent = passed.decisions[0].merge_intent.unwrap();
    assert_eq!(intent.status, MergeIntentStatus::Requested);
    assert_eq!(intent.mode, Some(MergeMode::RenovoManagedPr));
    state["group_merge_intents"][0]["members"]
        .as_array_mut()
        .unwrap()
        .reverse();
    assert_eq!(run(&state)?, passed);

    for (a, b) in [(false, false), (false, true), (true, false)] {
        let mut blocked = state.clone();
        blocked["group_merge_intents"][0]["members"][0]["automerge"] = json!(a);
        blocked["group_merge_intents"][0]["members"][1]["automerge"] = json!(b);
        let item = &run(&blocked)?.decisions[0];
        assert_eq!(item.action, Intent::Unchanged);
        assert_eq!(
            item.merge_intent.unwrap().status,
            MergeIntentStatus::MemberOptOut
        );
    }
    let mut disabled = state.clone();
    disabled["policy"]["automerge"] = json!(false);
    let item = &run(&disabled)?.decisions[0];
    assert_eq!(item.action, Intent::Unchanged);
    assert_eq!(
        item.merge_intent.unwrap().status,
        MergeIntentStatus::DisabledByTrustedPolicy
    );

    state["group_merge_intents"][0]["members"][0]["platform_automerge"] = json!(true);
    let item = &run(&state)?.decisions[0];
    assert_eq!(item.action, Intent::Unchanged);
    assert_eq!(
        item.merge_intent.unwrap().status,
        MergeIntentStatus::UnsupportedMode
    );
    state["group_merge_intents"][0]["members"][1]["platform_automerge"] = json!(true);
    assert_eq!(
        run(&state)?.decisions[0].merge_intent.unwrap().mode,
        Some(MergeMode::PlatformNativePr)
    );
    for mode in ["branch", "pr-comment", "label"] {
        let mut unsupported = state.clone();
        unsupported["group_merge_intents"][0]["members"][0]["automerge_type"] = json!(mode);
        let item = &run(&unsupported)?.decisions[0];
        assert_eq!(item.action, Intent::Unchanged);
        assert_eq!(
            item.merge_intent.unwrap().status,
            MergeIntentStatus::UnsupportedMode
        );
    }
    Ok(())
}

#[test]
fn scoped_merge_intent_is_not_authority_to_bypass_existing_pr_checks() -> Result<(), String> {
    let base = scoped_merge_state();
    for (pointer, value, expected) in [
        ("/complete", json!(false), Intent::HoldIncomplete),
        ("/open/0/bot_owned", json!(false), Intent::HoldForeign),
        ("/open/0/manually_edited", json!(true), Intent::HoldManual),
        ("/checks/0/head", json!("c".repeat(40)), Intent::HoldChecks),
        ("/checks/0/draft", json!(true), Intent::HoldChecks),
        (
            "/checks/0/reviews_satisfied",
            json!(false),
            Intent::HoldChecks,
        ),
        (
            "/checks/0/required_checks_passed",
            json!(false),
            Intent::HoldChecks,
        ),
    ] {
        let mut stale = base.clone();
        *stale.pointer_mut(pointer).unwrap() = value;
        assert_eq!(run(&stale)?.decisions[0].action, expected);
    }
    let mut changed = base;
    changed["open"][0]["group"]["updates"][0]["next"] = json!("1.0.2");
    assert_eq!(run(&changed)?.decisions[0].action, Intent::Update);
    Ok(())
}

#[test]
fn scoped_merge_observations_require_exact_base_group_and_membership() {
    let state = scoped_merge_state();
    for (pointer, value) in [
        ("/group_merge_intents", Value::Null),
        ("/group_merge_intents", json!([])),
        ("/group_merge_intents/0/base", json!("c".repeat(40))),
        ("/group_merge_intents/0/group", json!("different-group")),
        (
            "/group_merge_intents/0/members/1/file",
            json!("other/Gemfile"),
        ),
        ("/group_merge_intents/0/members/1/manager", json!("npm")),
        ("/group_merge_intents/0/members/1/datasource", json!("npm")),
        (
            "/group_merge_intents/0/members/1/name",
            json!("other-package"),
        ),
        ("/group_merge_intents/0/members/1/current", json!("1.9.0")),
        ("/group_merge_intents/0/members/1/next", json!("2.0.2")),
        (
            "/group_merge_intents/0/members/1/automerge_type",
            json!("unknown"),
        ),
    ] {
        let mut invalid = state.clone();
        *invalid.pointer_mut(pointer).unwrap() = value;
        assert!(run(&invalid).is_err(), "{pointer}");
    }
    let mut ambiguous = state.clone();
    ambiguous["group_merge_intents"][0]["members"][1] =
        ambiguous["group_merge_intents"][0]["members"][0].clone();
    assert!(run(&ambiguous).is_err());
    let mut missing = state.clone();
    missing["group_merge_intents"][0]["members"]
        .as_array_mut()
        .unwrap()
        .pop();
    assert!(run(&missing).is_err());
    let mut duplicate = state.clone();
    duplicate["group_merge_intents"]
        .as_array_mut()
        .unwrap()
        .push(state["group_merge_intents"][0].clone());
    assert!(run(&duplicate).is_err());
    let mut extra = state;
    extra["group_merge_intents"][0]["members"][0]["unexpected"] = json!(true);
    assert!(run(&extra).is_err());
}

#[test]
fn an_existing_group_scope_cannot_supply_intent_to_another_group() -> Result<(), String> {
    use renovo::reconcile::lifecycle::MergeIntentStatus;
    let mut state = scoped_merge_state();
    let mut second = group("other-group");
    second["updates"][0]["dep"]["name"] = json!("different");
    state["desired"]
        .as_array_mut()
        .unwrap()
        .push(second.clone());
    state["open"].as_array_mut().unwrap().push(json!({
        "number":4,"head":"d".repeat(40),"group":second,
        "bot_owned":true,"manually_edited":false
    }));
    state["checks"].as_array_mut().unwrap().push(json!({
        "number":4,"head":"d".repeat(40),"base":"a".repeat(40),"behind":false,
        "required_checks_passed":true,"mergeable":true,"reviews_satisfied":true,"draft":false
    }));
    assert!(run(&state).is_err());
    state["group_merge_intents"]
        .as_array_mut()
        .unwrap()
        .push(json!({
            "base":"a".repeat(40),"group":"other-group","members":[{
                "file":"package.json","manager":"npm","datasource":"npm","name":"different",
                "current":"1.0.0","next":"1.1.0","automerge":false,
                "platform_automerge":false,"automerge_type":"pr"
            }]
        }));
    let report = run(&state)?;
    assert_eq!(report.decisions[0].group, "other-group");
    assert_eq!(report.decisions[0].action, Intent::Unchanged);
    assert_eq!(
        report.decisions[0].merge_intent.unwrap().status,
        MergeIntentStatus::MemberOptOut
    );
    assert_eq!(report.decisions[1].group, "tool");
    assert_eq!(report.decisions[1].action, Intent::Automerge);
    Ok(())
}

fn reviewed_profile(state: &mut Value, config: &str, manifest: &str) {
    use sha2::{Digest, Sha256};
    let digest = |bytes: &str| format!("{:x}", Sha256::digest(bytes.as_bytes()));
    state["repository_merge_profile"] = json!({
        "base": state["base"],
        "config": config,
        "manifest": manifest,
        "config_sha256": digest(config),
        "manifest_sha256": digest(manifest),
    });
}

fn sync_existing(state: &mut Value) {
    state["open"][0]["group"] = state["desired"][0].clone();
}

#[test]
fn merge_profile_derives_the_exact_alias_and_section_without_granting_authority()
-> Result<(), String> {
    use renovo::reconcile::lifecycle::{MergeIntentStatus, MergeMode};
    let mut state = snapshot();
    state["desired"][0]["updates"][0]["dep"]["name"] = json!("remote");
    state["desired"][0]["updates"][0]["dep"]["current"] = json!("^1.0.0");
    state["desired"][0]["updates"][0]["next"] = json!("^1.0.1");
    sync_existing(&mut state);
    let manifest = r#"{"devDependencies":{"friendly":"npm:remote@^1.0.0"}}"#;
    let config = r#"{
        extends:['config:best-practices'],automerge:false,platformAutomerge:false,
        packageRules:[{matchDepNames:['friendly'],matchDepTypes:['devDependencies'],
            matchUpdateTypes:['patch'],automerge:true}]
    }"#;
    reviewed_profile(&mut state, config, manifest);
    let report = run(&state)?;
    assert_eq!(report.decisions[0].action, Intent::Automerge);
    let intent = report.decisions[0].merge_intent.unwrap();
    assert_eq!(intent.status, MergeIntentStatus::Requested);
    assert_eq!(intent.mode, Some(MergeMode::RenovoManagedPr));

    let mut copy = state.clone();
    copy["policy"]["automerge"] = json!(false);
    let report = run(&copy)?;
    assert_eq!(report.decisions[0].action, Intent::Unchanged);
    assert_eq!(
        report.decisions[0].merge_intent.unwrap().status,
        MergeIntentStatus::DisabledByTrustedPolicy
    );

    copy = state.clone();
    copy["checks"][0]["required_checks_passed"] = json!(false);
    assert_eq!(run(&copy)?.decisions[0].action, Intent::HoldChecks);
    copy = state.clone();
    copy["complete"] = json!(false);
    assert_eq!(run(&copy)?.decisions[0].action, Intent::HoldIncomplete);

    // A registry-name match does not become a local alias match, and the
    // caller cannot mislabel a runtime declaration as a dev dependency.
    reviewed_profile(&mut state, &config.replace("friendly", "remote"), manifest);
    let report = run(&state)?;
    assert_eq!(report.decisions[0].action, Intent::Unchanged);
    assert_eq!(
        report.decisions[0].merge_intent.unwrap().status,
        MergeIntentStatus::MemberOptOut
    );
    reviewed_profile(
        &mut state,
        config,
        &manifest.replace("devDependencies", "dependencies"),
    );
    assert_eq!(run(&state)?.decisions[0].action, Intent::Unchanged);
    Ok(())
}

#[test]
fn repository_merge_profile_respects_all_members_and_exact_update_boundaries() -> Result<(), String>
{
    use renovo::reconcile::lifecycle::MergeIntentStatus;
    const CONFIG: &str = "{extends:['config:best-practices'],automerge:true,packageRules:[{matchPackageNames:['other'],automerge:false}]}";
    const MANIFEST: &str = r#"{"dependencies":{"widget":"~1.0.0","other":"1.0.0"}}"#;
    let mut state = snapshot();
    state["desired"][0]["updates"][0]["dep"]["current"] = json!("~1.0.0");
    state["desired"][0]["updates"][0]["next"] = json!("~1.1.0");
    let mut other = group("other")["updates"][0].clone();
    other["dep"]["name"] = json!("other");
    state["desired"][0]["updates"]
        .as_array_mut()
        .unwrap()
        .push(other);
    sync_existing(&mut state);
    reviewed_profile(&mut state, CONFIG, MANIFEST);
    let report = run(&state)?;
    assert_eq!(report.decisions[0].action, Intent::Unchanged);
    assert_eq!(
        report.decisions[0].merge_intent.unwrap().status,
        MergeIntentStatus::MemberOptOut
    );

    for target in [
        "^1.1.0",
        "1.1.0",
        "~1.0.0",
        "~0.9.0",
        "~1.1.0-rc.1",
        "~1.1.0+meta",
        "~1.2",
        ">=1.1.0",
    ] {
        let mut copy = state.clone();
        copy["desired"][0]["updates"][0]["next"] = json!(target);
        sync_existing(&mut copy);
        assert!(run(&copy).is_err());
    }
    for (key, bad) in [
        ("file", "nested/package.json"),
        ("manager", "bun"),
        ("datasource", "custom"),
        ("name", "friendly"),
        ("current", "~1.0.1"),
    ] {
        let mut copy = state.clone();
        copy["desired"][0]["updates"][0]["dep"][key] = json!(bad);
        sync_existing(&mut copy);
        assert!(run(&copy).is_err());
    }
    let mut copy = state.clone();
    let duplicate = copy["desired"][0]["updates"][0].clone();
    copy["desired"][0]["updates"]
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    sync_existing(&mut copy);
    assert!(run(&copy).is_err());
    let mut copy = state.clone();
    let mut group_copy = copy["desired"][0].clone();
    group_copy["name"] = json!("duplicate-other-group");
    copy["desired"].as_array_mut().unwrap().push(group_copy);
    assert!(run(&copy).is_err());
    Ok(())
}

#[test]
fn repository_merge_profile_rejects_drift_ambiguity_and_unsupported_observations()
-> Result<(), String> {
    const CONFIG: &str = "{extends:['config:best-practices'],automerge:true}";
    const MANIFEST: &str = r#"{"dependencies":{"widget":"1.0.0"}}"#;
    let mut state = snapshot();
    reviewed_profile(&mut state, CONFIG, MANIFEST);
    assert_eq!(run(&state)?.decisions[0].action, Intent::Automerge);
    for (field, bad) in [
        ("base", json!("c".repeat(40))),
        ("config", json!(format!("{CONFIG} "))),
        ("manifest", json!(format!("{MANIFEST} "))),
        ("config_sha256", json!("0".repeat(64))),
        ("manifest_sha256", json!("0".repeat(64))),
        ("extra", json!(true)),
    ] {
        let mut copy = state.clone();
        copy["repository_merge_profile"][field] = bad;
        assert!(run(&copy).is_err());
    }
    for field in [
        "base",
        "config",
        "manifest",
        "config_sha256",
        "manifest_sha256",
    ] {
        let mut copy = state.clone();
        copy["repository_merge_profile"]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(run(&copy).is_err());
    }
    let mut copy = state.clone();
    copy["repository_merge_profile"] = Value::Null;
    assert!(run(&copy).is_err());
    let mut copy = state.clone();
    copy["group_merge_intents"] = json!([]);
    assert!(run(&copy).is_err());
    for manifest in [
        r#"{"dependencies":{"widget":"1.0.0","widget":"1.0.0"}}"#,
        r#"{"dependencies":{"widget":"1.0.0"},"devDependencies":{"different":"npm:widget@1.0.0"}}"#,
        r#"{"dependencies":{"one":"npm:widget@1.0.0","two":"npm:widget@1.0.0"}}"#,
        r#"{"dependencies":{"widget":"1.0.0","malformed":"workspace:*"}}"#,
        r#"{"dependencies":{"widget":"1.0.0"},"workspaces":["packages/*"]}"#,
        r#"{"dependencies":{"other":"1.0.0"}}"#,
    ] {
        let mut copy = state.clone();
        reviewed_profile(&mut copy, CONFIG, manifest);
        assert!(run(&copy).is_err());
    }
    for config in [
        "{extends:['config:best-practices'],automerge:true,automerge:false}",
        "{extends:['config:best-practices'],enabled:false,automerge:true}",
        "{extends:['config:best-practices'],enabledManagers:['cargo'],automerge:true}",
        "{extends:['config:best-practices'],ignorePaths:['package.json'],automerge:true}",
        "{extends:['config:best-practices'],versioning:'loose',automerge:true}",
        "{extends:['config:best-practices'],packageRules:[{matchPackageNames:['widget'],enabled:false}]}",
        "{extends:['config:best-practices'],packageRules:[{matchSourceUrls:['https://example.invalid/widget'],automerge:true}]}",
    ] {
        let mut copy = state.clone();
        reviewed_profile(&mut copy, config, MANIFEST);
        assert!(run(&copy).is_err());
    }
    Ok(())
}

fn repository_lifecycle_profile(state: &mut Value, config: &str) {
    use sha2::{Digest, Sha256};
    state["repository_lifecycle_policy"] = json!({
        "base": state["base"],
        "config": config,
        "config_sha256": format!("{:x}", Sha256::digest(config.as_bytes())),
    });
}

#[test]
fn repository_limits_intersect_trusted_quota_and_require_complete_usage() -> Result<(), String> {
    let mut state = snapshot();
    state["open"] = json!([]);
    state["checks"] = json!([]);
    state["policy"] = json!({});
    assert_eq!(run(&state)?.decisions[0].action, Intent::Create);
    repository_lifecycle_profile(&mut state, "{extends:['config:best-practices']}");
    // The repository's pinned default is 10 concurrent and two per hour,
    // even though the legacy trusted scope was otherwise unlimited.
    assert_eq!(run(&state)?.decisions[0].action, Intent::HoldQuota);
    state["created_last_hour"] = json!(1);
    assert_eq!(run(&state)?.decisions[0].action, Intent::Create);
    state["created_last_hour"] = json!(2);
    assert_eq!(run(&state)?.decisions[0].action, Intent::HoldQuota);

    repository_lifecycle_profile(
        &mut state,
        "{extends:['config:best-practices'],prConcurrentLimit:0,prHourlyLimit:0}",
    );
    state.as_object_mut().unwrap().remove("created_last_hour");
    assert_eq!(run(&state)?.decisions[0].action, Intent::Create);
    state["policy"] = json!({"prHourlyLimit":1});
    assert_eq!(run(&state)?.decisions[0].action, Intent::HoldQuota);
    state["created_last_hour"] = json!(0);
    assert_eq!(run(&state)?.decisions[0].action, Intent::Create);

    state["policy"] = json!({"prHourlyLimit":2});
    state["desired"] = json!([group("a"), group("b"), group("c")]);
    repository_lifecycle_profile(
        &mut state,
        "{extends:['config:best-practices'],prConcurrentLimit:1,prHourlyLimit:0}",
    );
    let calls: Vec<_> = run(&state)?
        .decisions
        .into_iter()
        .map(|d| d.action)
        .collect();
    assert_eq!(
        calls,
        [Intent::Create, Intent::HoldQuota, Intent::HoldQuota]
    );
    let open = snapshot()["open"][0].clone();
    state["open"] = json!([open]);
    let report = run(&state)?;
    assert_eq!(
        report
            .decisions
            .iter()
            .find(|d| d.group == "a")
            .unwrap()
            .action,
        Intent::HoldQuota
    );
    Ok(())
}

#[test]
fn repository_dashboard_cannot_grant_visibility_or_erase_trusted_approval() -> Result<(), String> {
    let mut state = snapshot();
    state["open"] = json!([]);
    state["checks"] = json!([]);
    state["created_last_hour"] = json!(0);
    state["policy"] = json!({});
    repository_lifecycle_profile(&mut state, "{extends:['config:best-practices']}");
    assert!(run(&state)?.dashboard_update.is_none());
    state["policy"] = json!({"dependencyDashboard":true});
    assert!(run(&state)?.dashboard_update.is_some());

    repository_lifecycle_profile(
        &mut state,
        "{extends:['config:best-practices'],dependencyDashboard:{enabled:false}}",
    );
    assert_eq!(run(&state)?.decisions[0].action, Intent::Create);
    assert!(run(&state)?.dashboard_update.is_none());
    state["policy"]["dependencyDashboardApproval"] = json!(true);
    assert!(run(&state).is_err());

    repository_lifecycle_profile(
        &mut state,
        "{extends:['config:best-practices'],dependencyDashboardApproval:false}",
    );
    let report = run(&state)?;
    assert_eq!(report.decisions[0].action, Intent::RequestApproval);
    assert!(report.dashboard_update.unwrap()[0].approval_required);

    state["policy"] = json!({"dependencyDashboard":true});
    repository_lifecycle_profile(
        &mut state,
        "{extends:['config:best-practices'],dependencyDashboardApproval:true}",
    );
    let report = run(&state)?;
    assert_eq!(report.decisions[0].action, Intent::RequestApproval);
    assert!(report.dashboard_update.unwrap()[0].approval_required);
    state["approvals"] = json!([{"base":state["base"],"group":state["desired"][0]}]);
    assert_eq!(run(&state)?.decisions[0].action, Intent::Create);
    state["policy"] = json!({"dependencyDashboard":false});
    assert!(run(&state).is_err());
    Ok(())
}

#[test]
fn repository_lifecycle_policy_rejects_stale_or_unsupported_root_scope() -> Result<(), String> {
    const CONFIG: &str = "{extends:['config:best-practices']}";
    let mut state = snapshot();
    repository_lifecycle_profile(&mut state, CONFIG);
    assert_eq!(run(&state)?.decisions[0].action, Intent::Automerge);
    for (field, bad) in [
        ("base", json!("c".repeat(40))),
        ("config", json!(format!("{CONFIG} "))),
        ("config_sha256", json!("0".repeat(64))),
        ("extra", json!("unknown")),
    ] {
        let mut copy = state.clone();
        copy["repository_lifecycle_policy"][field] = bad;
        assert!(run(&copy).is_err());
    }
    for field in ["base", "config", "config_sha256"] {
        let mut copy = state.clone();
        copy["repository_lifecycle_policy"]
            .as_object_mut()
            .unwrap()
            .remove(field);
        assert!(run(&copy).is_err());
    }
    let mut copy = state.clone();
    copy["repository_lifecycle_policy"] = Value::Null;
    assert!(run(&copy).is_err());
    for config in [
        "{extends:['config:best-practices'],enabled:false}",
        "{extends:['config:best-practices'],prConcurrentLimit:null}",
        "{extends:['config:best-practices'],prHourlyLimit:-1}",
        "{extends:['config:best-practices'],prConcurrentLimit:0,prConcurrentLimit:0}",
        "{extends:['config:best-practices'],dependencyDashboardApproval:true,dependencyDashboard:false}",
        "{extends:['config:best-practices'],dependencyDashboardApproval:null}",
        "{extends:['config:best-practices'],dependencyDashboard:{enabled:true,title:'other'}}",
        "{extends:['config:best-practices'],packageRules:[{matchManagers:['npm'],dependencyDashboardApproval:true}]}",
        "{extends:['config:best-practices'],packageRules:[{matchManagers:['npm'],prHourlyLimit:1}]}",
        "{extends:['config:best-practices',':approveMajorUpdates']}",
    ] {
        let mut copy = state.clone();
        repository_lifecycle_profile(&mut copy, config);
        assert!(run(&copy).is_err());
    }
    Ok(())
}

#[test]
fn simultaneous_repository_profiles_must_resolve_the_same_exact_config_bytes() -> Result<(), String>
{
    const CONFIG: &str = "{extends:['config:best-practices'],automerge:true,prHourlyLimit:0,dependencyDashboardApproval:true}";
    const MANIFEST: &str = r#"{"dependencies":{"widget":"1.0.0"}}"#;
    let mut state = snapshot();
    reviewed_profile(&mut state, CONFIG, MANIFEST);
    repository_lifecycle_profile(&mut state, CONFIG);
    assert_eq!(run(&state)?.decisions[0].action, Intent::Automerge);
    let previous = state.clone();
    state["open"] = json!([]);
    state["checks"] = json!([]);
    assert_eq!(run(&state)?.decisions[0].action, Intent::RequestApproval);
    state["approvals"] = json!([{"base":state["base"],"group":state["desired"][0]}]);
    assert_eq!(run(&state)?.decisions[0].action, Intent::Create);
    for raw in [
        format!("{CONFIG} "),
        CONFIG.replace("automerge:true", "automerge:false"),
        CONFIG.replace("prHourlyLimit:0", "prHourlyLimit:1"),
    ] {
        let mut mismatched = previous.clone();
        repository_lifecycle_profile(&mut mismatched, &raw);
        assert!(run(&mismatched).is_err());
    }
    Ok(())
}
