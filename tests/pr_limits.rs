//! Public policy inspection cannot change normal planner admission.
use serde_json::{Value, json};
use std::{
    io::{Seek, Write},
    process::{Command, Output},
};

fn invoke(args: &[&str], payload: &Value) -> Output {
    let mut input = tempfile::tempfile().unwrap();
    input
        .write_all(&serde_json::to_vec(payload).unwrap())
        .unwrap();
    input.rewind().unwrap();
    Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .args(args)
        .stdin(input)
        .output()
        .unwrap()
}

#[test]
fn cap_assessment_can_open_without_usage_when_both_limits_are_zero() {
    let policy = concat!(
        "{extends:['config:best-practices','group:definitelyTyped'],",
        "prConcurrentLimit:0,prHourlyLimit:0,postUpdateOptions:['yarnDedupeHighest']}"
    );
    let usage = json!({"schema":1,"config":policy,"now":5400});
    let output = invoke(&["inspect-best-practices", "--pr-limits"], &usage);
    assert!(output.status.success() && output.stderr.is_empty());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        report,
        json!({
            "schema":1,
            "full_config_supported":false,
            "holds":["best_practices","post_update","pr_limits"],
            "concurrent_limit":0,
            "hourly_limit":0,
            "open_prs":null,
            "created_this_hour":null,
            "remaining_prs":null,
            "outcome":"opening_fits",
        })
    );

    for config in [policy, "{prConcurrentLimit:0,prHourlyLimit:0}"] {
        let snapshot = json!({"config":config,"files":{},"releases":{}});
        let rejected = invoke(&["plan"], &snapshot);
        assert_eq!(rejected.status.code(), Some(1));
        assert!(rejected.stdout.is_empty());
        assert_eq!(rejected.stderr, b"renovo: invalid or unsupported config\n");
    }
}

#[test]
fn malformed_usage_and_unknown_fields_are_rejected_by_the_cli() {
    let config = "{extends:['config:best-practices']}";
    for usage in [
        json!({"schema":1,"config":config,"now":5400,"created_prs":[5401]}),
        json!({"schema":1,"config":config,"now":5400,"open_prs":-1}),
        json!({"schema":1,"config":config,"now":5400,"complete":false}),
    ] {
        let output = invoke(&["inspect-best-practices", "--pr-limits"], &usage);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        assert_eq!(
            output.stderr,
            b"renovo: invalid or unsupported best practices configuration\n"
        );
    }
}
