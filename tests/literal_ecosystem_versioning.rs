//! Explicit independently compared literal comparator modes do not widen lock authority.
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

fn request(mode: &str, current: &str, versions: &[&str]) -> Value {
    let (file, source, lookup) = match mode {
        "helm" => (
            "Chart.yaml",
            format!(
                "dependencies:\n  - name: fixture\n    version: \"{current}\"\n    repository: https://charts.example.invalid\n"
            ),
            "helm:fixture",
        ),
        "hashicorp" => (
            "main.tf",
            format!(
                "terraform {{\n  required_providers {{\n    fixture = {{\n      source = \"example/demo\"\n      version = \"{current}\"\n    }}\n  }}\n}}\n"
            ),
            "terraform-provider:example/demo",
        ),
        "nuget" => (
            "App.csproj",
            format!(
                "<Project Sdk=\"Microsoft.NET.Sdk\"><ItemGroup><PackageReference Include=\"Fixture\" Version=\"{current}\" /></ItemGroup></Project>"
            ),
            "nuget:Fixture",
        ),
        _ => panic!("fixture mode"),
    };
    json!({"config":format!("{{versioning:'{mode}'}}"),"files":{(file):source},"releases":{(lookup):versions}})
}
fn invoke_as(input: &Value, command: &str) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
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
        .write_all(&serde_json::to_vec(input).unwrap())
        .unwrap();
    child.wait_with_output().unwrap()
}
fn invoke(input: &Value) -> std::process::Output {
    invoke_as(input, "plan-evidence")
}
fn success(input: &Value) -> Value {
    let out = invoke(input);
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
fn updates(report: &Value) -> Vec<String> {
    let mut result = Vec::new();
    for group in report["groups"].as_array().unwrap() {
        for job in group["jobs"].as_array().unwrap() {
            for update in job["updates"].as_array().unwrap() {
                result.push(update["next"].as_str().unwrap().to_owned());
            }
        }
    }
    result.sort_unstable();
    result
}

#[test]
fn helm_and_hashicorp_exact_literals_keep_observed_minor_and_major() {
    for mode in ["helm", "hashicorp"] {
        let report = success(&request(mode, "1.2.3", &["1.2.4", "1.3.0", "2.0.0"]));
        assert_eq!(report["dependencies"], 1);
        assert_eq!(updates(&report), ["1.3.0", "2.0.0"]);
        assert_eq!(report["complete"], true);
    }
}

#[test]
fn unlocked_nuget_bare_minimum_never_forces_a_manifest_edit() {
    let input = request("nuget", "1.2.3", &["1.2.4", "1.3.0", "2.0.0"]);
    let report = success(&input);
    assert_eq!(report["dependencies"], 1);
    assert!(updates(&report).is_empty());
    assert_eq!(report["complete"], true);
    let mut locked = input;
    locked["files"]["packages.lock.json"] = json!("{}");
    let result = invoke(&locked);
    assert!(!result.status.success() && result.stdout.is_empty());
    assert_eq!(result.stderr, b"renovo: invalid or unsupported config\n");
}

#[test]
fn restricted_modes_hold_incomplete_or_unclassifiable_catalogs() {
    for mode in ["helm", "hashicorp", "nuget"] {
        let report = success(&request(mode, "1.2.3", &[]));
        assert_eq!(report["complete"], false);
        assert_eq!(report["warnings"].as_array().unwrap().len(), 1);
        for bad in ["2.0.0-rc.1", "2.0", "02.0.0", "9007199254740992.0.0"] {
            let result = invoke(&request(mode, "1.2.3", &["2.0.0", bad]));
            assert!(
                !result.status.success() && result.stdout.is_empty(),
                "{mode}: {bad}"
            );
        }
    }
}

#[test]
fn raw_projection_adopts_only_unconfigured_ecosystem_defaults() {
    let mut input = request("nuget", "1.2.3", &["1.3.0", "2.0.0"]);
    for config in [
        "{}",
        "{versioning:'semver'}",
        "{packageRules:[{matchManagers:['nuget'],versioning:'semver'}]}",
    ] {
        input["config"] = json!(config);
        let result = invoke_as(&input, "plan-renovate-defaults");
        assert!(result.status.success() && result.stderr.is_empty());
        let report: Value = serde_json::from_slice(&result.stdout).unwrap();
        assert_eq!(
            report["additional_supported_default_versionings"],
            json!([
                "helm",
                "hashicorp",
                "nuget",
                "cargo",
                "ruby",
                "pep440",
                "maven",
                "gradle",
                "github-actions",
                "composer",
                "bazel-module",
                "devbox",
                "elm",
                "hex"
            ])
        );
        assert_eq!(updates(&report).is_empty(), config == "{}");
    }
}
