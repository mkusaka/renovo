//! Selected floating actions tags must exist in the reviewed release catalog.
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};
const FILE: &str = ".github/workflows/fixture.yml";
fn request(current: &str, releases: &[&str], config: &str) -> Value {
    json!({"config":config,"files":{(FILE):format!("jobs:\n  demo:\n    steps:\n      - uses: example/fixture@{current}\n")},
           "releases":{"github-tags:example/fixture":releases}})
}
fn invoke(args: &[&str], request: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .args(args)
        .env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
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
const CONFIG: &str = "{versioning:'github-actions',groupName:'weekly'}";
fn updates(request: &Value) -> Vec<String> {
    let proc = invoke(&["plan"], request);
    assert!(
        proc.status.success() && proc.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&proc.stderr)
    );
    let report: Value = serde_json::from_slice(&proc.stdout).unwrap();
    let mut out = vec![];
    for group in report["groups"].as_array().unwrap() {
        for job in group["jobs"].as_array().unwrap() {
            for update in job["updates"].as_array().unwrap() {
                out.push(update["next"].as_str().unwrap().to_owned());
            }
        }
    }
    out.sort_unstable();
    out
}
#[test]
fn observed_shortest_fallback_is_safe_and_reconstructs_exact_action_ref() {
    assert_eq!(
        updates(&request("v1", &["v1.2.3", "v2", "v2.1", "v2.1.0"], CONFIG)),
        ["v2"]
    );
    assert_eq!(
        updates(&request("v1", &["v1.2.3", "v2.1", "v2.1.0"], CONFIG)),
        ["v2.1"]
    );
    let input = request("v1", &["v1.2.3", "v2.1.0"], CONFIG);
    assert_eq!(updates(&input), ["v2.1.0"]);
    let output = invoke(&["patch", "weekly (major)"], &input);
    assert!(output.status.success() && output.stderr.is_empty());
    let changed: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        changed[FILE],
        json!(
            input["files"][FILE]
                .as_str()
                .unwrap()
                .replace("@v1\n", "@v2.1.0\n")
        )
    );
    assert_eq!(
        updates(&request("v1.2", &["v1.2.3", "v1.3.1", "v2.0.1"], CONFIG)),
        ["v1.3.1", "v2.0.1"]
    );
    assert!(updates(&request("v1", &["v1.3.0"], CONFIG)).is_empty());
    assert!(updates(&request("v1.2", &["v1.2.4"], CONFIG)).is_empty());
    assert_eq!(
        updates(&request("v1.2.3", &["v2", "v2.0.0"], CONFIG)),
        ["v2.0.0"]
    );
}
#[test]
fn precision_reduction_mixed_labels_or_unreviewed_age_hold_everything() {
    for input in [
        request("v1.2", &["v2"], CONFIG),
        request("v1.2.3", &["v2"], CONFIG),
        request("v1.2", &["v1.3", "v2"], CONFIG),
        request("v1", &["2.0.0", "v2"], CONFIG),
        request(
            "v1",
            &["v2"],
            "{versioning:'github-actions',minimumReleaseAge:'1 day'}",
        ),
    ] {
        let proc = invoke(&["plan"], &input);
        assert!(!proc.status.success() && proc.stdout.is_empty());
    }
}
