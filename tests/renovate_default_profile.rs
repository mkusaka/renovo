//! Raw-config default projection is explicitly opt-in and read-only.
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn cli(command: &str, request: &Value) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .arg(command)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(request).unwrap())
        .unwrap();
    child.wait_with_output().unwrap()
}
fn run(command: &str, request: &Value) -> Value {
    let out = cli(command, request);
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn omitted_npm_strategy_projects_auto_without_changing_the_legacy_entrypoint() {
    let request = json!({"config":"{}", "files":{"package.json":"{\"dependencies\":{\"demo\":\"^1.2.3\"}}"},
        "releases":{"npm:demo":["1.3.0"]}});
    assert_eq!(run("plan", &request)["groups"].as_array().unwrap().len(), 1);
    let profile = run("plan-renovate-defaults", &request);
    assert_eq!(profile["scope"], "npm_auto_and_release_age_buffer");
    assert_eq!(profile["groups"], json!([]));
    assert_eq!(profile["complete"], true);
    for policy in [
        "{rangeStrategy:'bump'}",
        "{npm:{rangeStrategy:'bump'}}",
        "{packageRules:[{matchPackageNames:['demo'],rangeStrategy:'bump'}]}",
    ] {
        let mut explicit = request.clone();
        explicit["config"] = json!(policy);
        let report = run("plan-renovate-defaults", &explicit);
        assert_eq!(
            report["groups"][0]["jobs"][0]["updates"][0]["next"],
            "^1.3.0"
        );
    }
}

#[test]
fn omitted_age_buffer_is_30_minutes_and_explicit_null_remains_zero() {
    let mut request = json!({"config":"{minimumReleaseAge:'1 day'}", "files":{"package.json":"{\"dependencies\":{\"demo\":\"1.0.0\"}}"},
        "releases":{"npm:demo":["1.1.0"]}, "time":{"now":100000, "published":{"npm:demo":{"1.1.0":11801}}}});
    assert_eq!(run("plan", &request)["groups"].as_array().unwrap().len(), 1);
    assert_eq!(run("plan-renovate-defaults", &request)["groups"], json!([]));
    request["time"]["published"]["npm:demo"]["1.1.0"] = json!(11800);
    assert_eq!(
        run("plan-renovate-defaults", &request)["groups"][0]["jobs"][0]["updates"][0]["next"],
        "1.1.0"
    );
    request["time"]["published"]["npm:demo"]["1.1.0"] = json!(13600);
    for config in [
        "{minimumReleaseAge:'1 day',minimumReleaseAgeBuffer:null}",
        "{minimumReleaseAge:'1 day',npm:{minimumReleaseAgeBuffer:'0 seconds'}}",
        "{minimumReleaseAge:'1 day',packageRules:[{matchPackageNames:['demo'],minimumReleaseAgeBuffer:null}]}",
    ] {
        request["config"] = json!(config);
        assert_eq!(
            run("plan-renovate-defaults", &request)["groups"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }
}

#[test]
fn projection_never_accepts_unsupported_full_policy_or_grants_write_permission() {
    let snapshot =
        json!({"config":"{extends:['config:best-practices']}", "files":{},"releases":{}});
    let out = cli("plan-renovate-defaults", &snapshot);
    assert!(!out.status.success() && out.stdout.is_empty());
    assert_eq!(out.stderr, b"renovo: invalid or unsupported config\n");
}
