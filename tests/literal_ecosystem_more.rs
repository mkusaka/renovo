//! Keep the independently compared literal profiles fail-closed.
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

fn request(mode: &str, current: &str, releases: &[&str]) -> Value {
    let (file, body, lookup) = match mode {
        "cargo" => (
            "Cargo.toml",
            format!("[dependencies]\nfixture = \"{current}\"\n"),
            "crate:fixture",
        ),
        "ruby" => (
            "Gemfile",
            format!("gem 'fixture', '{current}'\n"),
            "rubygems:fixture",
        ),
        "pep440" => (
            "requirements.txt",
            format!("fixture=={current}\n"),
            "pypi:fixture",
        ),
        "maven" => (
            "pom.xml",
            format!(
                "<project><dependencies><dependency><groupId>example</groupId><artifactId>fixture</artifactId><version>{current}</version></dependency></dependencies></project>"
            ),
            "maven:example:fixture",
        ),
        "gradle" => (
            "build.gradle",
            format!("dependencies {{\n  implementation 'example:fixture:{current}'\n}}\n"),
            "maven:example:fixture",
        ),
        "github-actions" => (
            ".github/workflows/fixture.yml",
            format!("jobs:\n  demo:\n    steps:\n      - uses: example/fixture@{current}\n"),
            "github-tags:example/fixture",
        ),
        "gomod" => (
            "go.mod",
            format!("require example.com/fixture {current}\n"),
            "go:example.com/fixture",
        ),
        _ => panic!("unreviewed fixture"),
    };
    json!({"config":format!("{{versioning:'{mode}'}}"), "files":{(file):body}, "releases":{(lookup):releases}})
}

fn invoke(request: &Value, command: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg(command)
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

fn updates(input: &Value, command: &str) -> Vec<String> {
    let out = invoke(input, command);
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["dependencies"], 1);
    let mut values = Vec::new();
    for group in report["groups"].as_array().unwrap() {
        for job in group["jobs"].as_array().unwrap() {
            for update in job["updates"].as_array().unwrap() {
                values.push(update["next"].as_str().unwrap().to_owned());
            }
        }
    }
    values.sort_unstable();
    values
}

#[test]
fn restricted_literals_and_cargo_default_use_distinct_semantics() {
    for mode in ["ruby", "pep440", "maven", "gradle"] {
        let mut input = request(mode, "1.2.3", &["1.2.4", "1.3.0", "2.0.0"]);
        assert_eq!(updates(&input, "plan-evidence"), ["1.3.0", "2.0.0"]);
        input["config"] = json!("{}");
        assert_eq!(
            updates(&input, "plan-renovate-defaults"),
            ["1.3.0", "2.0.0"]
        );
    }
    let mut cargo = request("cargo", "1.2.3", &["1.2.4", "1.3.0", "2.0.0"]);
    assert_eq!(updates(&cargo, "plan-evidence"), ["2.0.0"]);
    cargo["config"] = json!("{}");
    assert_eq!(updates(&cargo, "plan-renovate-defaults"), ["2.0.0"]);
    cargo["config"] = json!("{versioning:'semver'}");
    assert_eq!(
        updates(&cargo, "plan-renovate-defaults"),
        ["1.3.0", "2.0.0"]
    );
    assert_eq!(
        updates(
            &request("cargo", "0.2.3", &["0.2.4", "0.3.0", "1.0.0"]),
            "plan-evidence"
        ),
        ["0.3.0", "1.0.0"]
    );
    assert_eq!(
        updates(
            &request("cargo", "=1.2.3", &["1.2.4", "1.3.0"]),
            "plan-evidence"
        ),
        ["=1.3.0"]
    );
}

#[test]
fn prefixed_actions_and_module_paths_are_not_silently_coerced() {
    assert_eq!(
        updates(
            &request("github-actions", "v1.2.3", &["v1.3.0", "v2.0.0"]),
            "plan-evidence"
        ),
        ["v1.3.0", "v2.0.0"]
    );
    // The ordinary Go path must never be mapped to the /v2 module identity.
    assert_eq!(
        updates(
            &request("gomod", "v1.2.3", &["v1.3.0", "v2.0.0"]),
            "plan-evidence"
        ),
        ["v1.3.0"]
    );
    for mode in ["github-actions", "gomod"] {
        let input = request(mode, "v1.2.3", &["v1.3.0", "2.0.0"]);
        let output = invoke(&input, "plan-evidence");
        assert!(!output.status.success() && output.stdout.is_empty());
    }
}

#[test]
fn unsupported_catalogs_and_cargo_lock_or_workspace_snapshots_hold() {
    for mode in ["ruby", "pep440", "maven", "gradle", "cargo"] {
        let mut invalid_catalogs = vec!["02.0", "2.0.0-rc.1", "9007199254740992.0.0"];
        if !matches!(mode, "maven" | "gradle") {
            invalid_catalogs.push("2.0");
        }
        for invalid in invalid_catalogs {
            let output = invoke(
                &request(mode, "1.2.3", &["2.0.0", invalid]),
                "plan-evidence",
            );
            assert!(
                !output.status.success() && output.stdout.is_empty(),
                "{mode}: {invalid}"
            );
        }
    }
    let mut cargo = request("cargo", "1.2.3", &["2.0.0"]);
    cargo["files"]["Cargo.lock"] = json!("");
    assert!(!invoke(&cargo, "plan-evidence").status.success());
    cargo["files"].as_object_mut().unwrap().remove("Cargo.lock");
    cargo["files"]["Cargo.toml"] = json!("[workspace]\n[dependencies]\nfixture = \"1.2.3\"\n");
    assert!(!invoke(&cargo, "plan-evidence").status.success());
}
