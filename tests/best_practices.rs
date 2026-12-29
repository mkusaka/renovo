use serde_json::{Value, json};
use std::io::{Seek, Write};
use std::process::{Command, Output};

fn invoke(command: &str, data: &[u8]) -> Output {
    let mut input = tempfile::tempfile().unwrap();
    input.write_all(data).unwrap();
    input.rewind().unwrap();
    Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .arg(command)
        .stdin(input)
        .output()
        .unwrap()
}

#[test]
fn operations_are_visible_without_returning_rules_or_enabling_writes() {
    let policy = r#"{
        extends:['config:best-practices'],
        automerge:true,
        platformAutomerge:false,
        packageRules:[{matchManagers:['npm'],groupName:'synthetic-private',
                       automergeType:'pr',automerge:true}]
    }"#;
    let actual = invoke("inspect-best-practices", policy.as_bytes());
    assert!(actual.status.success() && actual.stderr.is_empty());
    let report: Value = serde_json::from_slice(&actual.stdout).unwrap();
    assert_eq!(
        report,
        json!({"schema":1,"root_overrides":2,"rule_overrides":2,
        "custom_managers":0,"full_config_supported":false,
        "holds":["automerge","best_practices"]})
    );
    let snapshot = json!({"config":policy,"files":{"package.json":"{}"},"releases":{}});
    let plan = invoke("plan", &serde_json::to_vec(&snapshot).unwrap());
    assert!(!plan.status.success() && plan.stdout.is_empty());
    assert_eq!(plan.stderr, b"renovo: invalid or unsupported config\n");
}

#[test]
fn operational_inspection_fails_closed_on_ambiguous_or_untrusted_inputs() {
    for raw in [
        b"{extends:['config:best-practices'],automerge:true,automerge:false}".as_slice(),
        b"{extends:['config:best-practices'],automerge:'synthetic-private'}",
        b"{extends:['config:best-practices'],extraPrivateSetting:true}",
        b"{extends:['config:best-practices','local>synthetic-private']}",
        b"{extends:['config:best-practices'],postUpdateTasks:{commands:['synthetic-private']}}",
        b"{extends:['config:best-practices'],packageRules:[{automerge:1}]}",
        b"{}",
        b"\xff",
        &vec![b' '; 1_048_577],
    ] {
        for command in ["inspect-best-practices", "inspect-best-practices-ages"] {
            let output = invoke(command, raw);
            assert_eq!(output.status.code(), Some(1));
            assert!(output.stdout.is_empty());
            assert_eq!(
                output.stderr,
                b"renovo: invalid or unsupported best practices configuration\n"
            );
        }
    }
}
