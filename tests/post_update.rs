use renovo::planner::operations::post_update::{Request, inspect};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

fn input(config: &str, manifest: &str) -> Value {
    let base = "a".repeat(40);
    let updates:Vec<_>=["tool-b","tool-a"].into_iter().map(|name|json!({
        "dep":{"file":"package.json","manager":"npm","datasource":"npm","name":name,"current":"1.0.0"},"next":"1.0.1"})).collect();
    let observed: Vec<_> = updates
        .iter()
        .rev()
        .map(|update| json!({"update":update,"current_version":"1.0.0","new_version":"1.0.1"}))
        .collect();
    let lock = "# yarn lockfile v1\n";
    json!({"scope":{"schema":1,"base":base,"profile":{"base":base,"config":config,"config_sha256":digest(config),
        "manifest":manifest,"manifest_sha256":digest(manifest)},"group":{"name":"sample","updates":updates},
        "observed":{"base":base,"group":"sample","members":observed}},
        "lock":{"base":base,"path":"yarn.lock","contents":lock,"sha256":digest(lock)},
        "trusted":{"base":base,"runtime":"yarn_classic","runtime_version":"1.22.22","allowed_options":[]}})
}

fn run(value: &Value) -> Result<Value, String> {
    let request: Request = serde_json::from_value(value.clone()).map_err(|_| "invalid request")?;
    serde_json::to_value(inspect(request)?).map_err(|_| "invalid report".into())
}

const MANIFEST: &str = r#"{"dependencies":{"tool-a":"1.0.0","tool-b":"1.0.0"}}"#;

#[test]
fn root_options_are_a_set_and_neither_config_nor_allowlist_can_execute_worker() -> Result<(), String>
{
    let mut state = input(
        "{extends:['config:best-practices'],postUpdateOptions:['yarnDedupeHighest','yarnDedupeHighest']}",
        MANIFEST,
    );
    let report = run(&state)?;
    assert_eq!(report["branch_options"], json!(["yarnDedupeHighest"]));
    assert_eq!(
        report["member_options"],
        json!([["yarnDedupeHighest"], ["yarnDedupeHighest"]])
    );
    assert_eq!(report["outcome"], "held");
    assert_eq!(
        report["effects"],
        json!([{"option":"yarnDedupeHighest","status":"held_by_trusted_policy"}])
    );
    assert_eq!(report["executable"], false);
    state["trusted"]["allowed_options"] = json!(["yarnDedupeHighest"]);
    let allowed = run(&state)?;
    assert_eq!(
        allowed["effects"],
        json!([{"option":"yarnDedupeHighest","status":"worker_unimplemented"}])
    );
    assert_eq!(allowed["executable"], false);
    state["trusted"]["allowed_options"] = json!(["yarnDedupeHighest", "yarnDedupeHighest"]);
    assert!(run(&state).is_err());
    Ok(())
}

#[test]
fn first_member_observation_is_fixed_but_mixed_options_are_never_union_authority()
-> Result<(), String> {
    for (name, branch) in [
        ("tool-a", json!(["yarnDedupeHighest"])),
        ("tool-b", json!([])),
    ] {
        let config = format!(
            "{{extends:['config:best-practices'],packageRules:[{{matchPackageNames:['{name}'],postUpdateOptions:['yarnDedupeHighest']}}]}}"
        );
        let mut state = input(&config, MANIFEST);
        state["trusted"]["allowed_options"] = json!(["yarnDedupeHighest"]);
        let report = run(&state)?;
        assert_eq!(report["branch_options"], branch);
        assert_eq!(report["outcome"], "mixed_member_options");
        assert_eq!(report["effects"], json!([]));
        assert_eq!(report["executable"], false);
    }
    let merged = input(
        "{extends:['config:best-practices'],postUpdateOptions:['yarnDedupeHighest'],packageRules:[{matchPackageNames:['tool-a'],postUpdateOptions:['yarnDedupeFewer']}]}",
        MANIFEST,
    );
    let report = run(&merged)?;
    assert_eq!(
        report["branch_options"],
        json!(["yarnDedupeFewer", "yarnDedupeHighest"])
    );
    assert_eq!(
        report["member_options"],
        json!([
            ["yarnDedupeFewer", "yarnDedupeHighest"],
            ["yarnDedupeHighest"]
        ])
    );
    assert_eq!(report["outcome"], "mixed_member_options");
    Ok(())
}

#[test]
fn independent_runtime_and_lock_scope_must_match_exact_base_and_manifest() -> Result<(), String> {
    let mut state = input(
        "{extends:['config:best-practices'],postUpdateOptions:['pnpmDedupe']}",
        MANIFEST,
    );
    state["trusted"]["allowed_options"] = json!(["pnpmDedupe"]);
    assert_eq!(
        run(&state)?["effects"],
        json!([{"option":"pnpmDedupe","status":"not_applicable_to_runtime"}])
    );
    let mut pnpm = input(
        "{extends:['config:best-practices'],postUpdateOptions:['pnpmDedupe']}",
        r#"{"dependencies":{"tool-a":"1.0.0","tool-b":"1.0.0"},"packageManager":"pnpm@12.26.0"}"#,
    );
    let contents = "---\nlockfileVersion: '9.0'\n";
    pnpm["lock"]["contents"] = json!(contents);
    pnpm["lock"]["sha256"] = json!(digest(contents));
    pnpm["lock"]["path"] = json!("pnpm-lock.yaml");
    pnpm["trusted"]["runtime"] = json!("pnpm");
    pnpm["trusted"]["runtime_version"] = json!("12.26.0");
    pnpm["trusted"]["allowed_options"] = json!(["pnpmDedupe"]);
    let report = run(&pnpm)?;
    assert_eq!(
        report["effects"],
        json!([{"option":"pnpmDedupe","status":"worker_unimplemented"}])
    );
    assert_eq!(report["executable"], false);
    for (section, field, bad) in [
        ("lock", "base", json!("b".repeat(40))),
        ("trusted", "base", json!("b".repeat(40))),
        ("lock", "sha256", json!("0".repeat(64))),
        ("lock", "path", json!("yarn.lock")),
        ("trusted", "runtime_version", json!("12.25.0")),
        ("trusted", "runtime", json!("yarn_classic")),
    ] {
        let mut copy = pnpm.clone();
        copy[section][field] = bad;
        assert!(run(&copy).is_err());
    }
    let mut copy = pnpm.clone();
    copy["lock"]["contents"] = json!("---\n---\nlockfileVersion: '9.0'\n");
    copy["lock"]["sha256"] = json!(digest("---\n---\nlockfileVersion: '9.0'\n"));
    assert!(run(&copy).is_err());
    let mut copy = pnpm.clone();
    copy["lock"]["contents"] = json!("lockfileVersion: '8.0'\n");
    copy["lock"]["sha256"] = json!(digest("lockfileVersion: '8.0'\n"));
    assert!(run(&copy).is_err());
    Ok(())
}

#[test]
fn no_options_and_invalid_config_remain_distinct() -> Result<(), String> {
    let state = input("{extends:['config:best-practices']}", MANIFEST);
    let report = run(&state)?;
    assert_eq!(report["outcome"], "no_options");
    assert_eq!(report["branch_options"], json!([]));
    assert_eq!(report["executable"], false);
    for config in [
        "{extends:['config:best-practices'],postUpdateOptions:['arbitrary command']}",
        "{extends:['config:best-practices'],postUpdateOptions:'yarnDedupeHighest'}",
        "{extends:['config:best-practices'],packageRules:[{matchSourceUrls:['https://example.invalid/repo'],postUpdateOptions:['yarnDedupeHighest']}]}",
    ] {
        assert!(run(&input(config, MANIFEST)).is_err());
    }
    let mut copy = state.clone();
    copy["scope"]["observed"]["members"][0]["current_version"] = json!("0.9.0");
    assert!(run(&copy).is_err());
    Ok(())
}
