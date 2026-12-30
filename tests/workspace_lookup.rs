//! Discovery is complete even when release lookups are scoped to a sibling.
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

const APP: &str = "project/pkgs/app/package.json";
const LIB: &str = "project/pkgs/lib/package.json";
const WEB: &str = "web/package.json";

fn request(member: &str, config: &str) -> Value {
    let mut input: Value =
        serde_json::from_str(include_str!("../fixtures/public-plan.json")).unwrap();
    let snapshot = &mut input["snapshot"];
    snapshot["files"]["project/package.json"] =
        json!(r#"{"private":true,"workspaces":["pkgs/*"]}"#);
    snapshot["files"][APP] = json!(
        r#"{"name":"app","version":"1.0.0","dependencies":{"paint":"npm:picocolors@1.0.0"}}"#
    );
    snapshot["files"][LIB] = json!(json!({"name":member,"version":"3.0.0"}).to_string());
    snapshot["config"] = json!(config);
    input
}

fn run(args: &[&str], input: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(input).unwrap())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn offline(args: &[&str], input: &Value) -> Value {
    let output = run(args, input);
    assert!(output.status.success(), "{args:?}: {:?}", output.stderr);
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn alias_suppression_survives_cli_inventory_grouping_and_reconstruction() {
    for (member, config, update_app) in [
        ("paint", "{groupName:'weekly'}", false),
        (
            "paint",
            "{groupName:'weekly',updateInternalDeps:true,npm:{updateInternalDeps:false}}",
            false,
        ),
        (
            "paint",
            "{groupName:'weekly',npm:{updateInternalDeps:true}}",
            true,
        ),
        ("picocolors", "{groupName:'weekly'}", true),
    ] {
        let mut snapshot = request(member, config)["snapshot"].take();
        snapshot["releases"] = json!({"npm:picocolors":["1.1.1"]});
        let deps = offline(&["extract"], &snapshot);
        assert_eq!(deps.as_array().unwrap().len(), 2);
        for (index, file) in [APP, WEB].iter().enumerate() {
            assert_eq!(deps[index]["file"], *file);
            assert_eq!(deps[index]["name"], "picocolors");
        }
        let report = offline(&["plan"], &snapshot);
        assert_eq!(report["dependencies"], 2);
        assert_eq!(report["warnings"], json!([]));
        assert_eq!(report["workspaces"][0]["members"], json!([APP, LIB]));
        assert_eq!(
            report["workspaces"][0]["shared_lock"].is_object(),
            update_app
        );
        let files = if update_app {
            json!([APP, WEB])
        } else {
            json!([WEB])
        };
        assert_eq!(report["groups"][0]["checked_files"], files);
        let mut expected = json!({(WEB):r#"{"dependencies":{"picocolors":"1.1.1"}}"#});
        if update_app {
            expected[APP] = json!(
                r#"{"name":"app","version":"1.0.0","dependencies":{"paint":"npm:picocolors@1.1.1"}}"#
            );
        }
        assert_eq!(offline(&["patch", "weekly"], &snapshot), expected);
    }
}

#[test]
fn sibling_lookup_cannot_use_an_internal_alias_permit() {
    let mut input = request("paint", "{}");
    // No permit for the external file. This must fail before any network I/O.
    input["permits"][0]["file"] = json!(APP);
    let output = run(&["plan-public"], &input);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    assert_eq!(output.stderr, b"renovo: public lookup not approved\n");
}
