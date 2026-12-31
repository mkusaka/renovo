//! The explicit Swift proposal is read-only and binds exact independently reviewed inputs.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

const BASE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const BAD: &[u8] = b"renovo: invalid or unsupported Swift exact pin transaction\n";
const ORDINARY: &[u8] = b"renovo: solver companion artifact requires paired verification\n";

fn fixtures() -> Vec<Value> {
    let input: Value = serde_json::from_str(include_str!("support/swift_exact_pins.json")).unwrap();
    input["cases"].as_array().unwrap().clone()
}

fn run(root: &Path, args: &[&str], input: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(root)
        .env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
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

fn proposal(root: &Path, request: &Value) -> Output {
    run(root, &["verify-swift-lock", "weekly", BASE], request)
}

fn accepted(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn held(root: &Path, request: &Value) {
    let output = proposal(root, request);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stderr, BAD);
    assert!(output.stdout.is_empty());
}

fn digest(source: &str) -> String {
    format!("{:x}", Sha256::digest(source.as_bytes()))
}

fn rebind(req: &mut Value, path: &str, before: &str, after: &str) {
    req["files"][path] = json!(before);
    req["source_sha256"][path] = json!(digest(before));
    req["replacement_sha256"][path] = json!(digest(after));
}

#[test]
fn exact_source_and_lock_bytes_match_the_fixed_artifact_projection() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for fixture in fixtures() {
        let req = &fixture["request"];
        let expected = &fixture["expected"];
        if expected.is_null() {
            held(root, req);
            continue;
        }
        assert_eq!(
            accepted(proposal(root, req)),
            *expected,
            "{}",
            fixture["name"]
        );
        assert!(req["files"] != *expected);
        let mut releases: serde_json::Map<String, Value> = fixture["declared"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| {
                (
                    format!("github-tags:{}", row[0].as_str().unwrap()),
                    json!([row[1]]),
                )
            })
            .collect();
        releases.extend(req["group"]["updates"].as_array().unwrap().iter().map(|u| {
            (
                format!(
                    "{}:{}",
                    u["dep"]["datasource"].as_str().unwrap(),
                    u["dep"]["name"].as_str().unwrap()
                ),
                json!([u["next"]]),
            )
        }));
        let snapshot = json!({"config":"{groupName:'weekly', separateMajorMinor:false}","releases":releases,"files":req["files"]});
        let planned = accepted(run(root, &["plan"], &snapshot));
        assert_eq!(planned["groups"].as_array().unwrap().len(), 1);
        let ordinary = run(root, &["patch", "weekly"], &snapshot);
        assert_eq!(ordinary.status.code(), Some(1));
        assert_eq!(ordinary.stderr, ORDINARY);
        assert!(ordinary.stdout.is_empty());
        let replan = json!({"config":"{groupName:'weekly', separateMajorMinor:false}","releases":releases,"files":expected});
        assert_eq!(accepted(run(root, &["plan"], &replan))["groups"], json!([]));
        // An intentionally absent command may exit before consuming stdin;
        // do not turn an architecture-dependent broken pipe into a test failure.
        let branch = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .current_dir(root)
            .env_clear()
            .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
            .args(["branch-swift-lock", "weekly", BASE])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        assert!(!branch.status.success() && branch.stdout.is_empty());
    }
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

#[test]
fn stale_receipts_rosters_revisions_and_digests_are_held() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let f = fixtures().remove(0);
    let original = &f["request"];
    for (path, value) in [
        ("/schema", json!(2)),
        ("/revision", json!("b".repeat(40))),
        ("/group/name", json!("different")),
        (
            "/trusted/0/source",
            json!("https://github.com/other/widget"),
        ),
        ("/trusted/0/package", json!("org/widget")),
        ("/trusted/0/old_version", json!("1.2.2")),
        ("/trusted/0/new_version", json!("2.3.5")),
        ("/trusted/0/old_revision", json!("f".repeat(40))),
        ("/trusted/0/new_revision", json!("0".repeat(40))),
        ("/trusted/0/new_revision", json!("A".repeat(40))),
        ("/trusted/0/new_revision", json!("1".repeat(40))),
        ("/source_sha256/Package.swift", json!("b".repeat(64))),
        (
            "/replacement_sha256/Package.resolved",
            json!("b".repeat(64)),
        ),
        ("/group/updates/0/dep/manager", json!("custom.regex")),
        ("/group/updates/0/dep/current", json!("1.2.2")),
        ("/group/updates/0/next", json!("1.2.2")),
    ] {
        let mut req = original.clone();
        *req.pointer_mut(path).unwrap() = value;
        held(root, &req);
    }
    for extra in [
        "Other/Package.swift",
        "Package.swift.backup",
        "Package@swift-6.0.swift",
        "Other.xcodeproj/project.xcworkspace/xcshareddata/swiftpm/Package.resolved",
        "other/SomePackage.resolved",
        "Package.resolved.",
        "package.resolved",
        ".swiftpm/configuration/mirrors.json",
        "../Package.resolved",
        ".GIT/config",
        "readme.md",
        "README.md/child.txt",
        "Package.swift/child.txt",
        ".GITHUB/other.yml",
        "con/docs.txt",
        "COM0.txt",
    ] {
        let mut req = original.clone();
        req["tracked_paths"]
            .as_array_mut()
            .unwrap()
            .push(json!(extra));
        held(root, &req);
    }
    let mut req = original.clone();
    req["tracked_paths"].as_array_mut().unwrap().remove(1);
    held(root, &req);
    let mut duplicate = original.clone();
    duplicate["trusted"]
        .as_array_mut()
        .unwrap()
        .push(original["trusted"][0].clone());
    duplicate["group"]["updates"]
        .as_array_mut()
        .unwrap()
        .push(original["group"]["updates"][0].clone());
    held(root, &duplicate);
    let mut extra = original.clone();
    extra["files"]["Other/Package.resolved"] = json!("{}");
    held(root, &extra);
    assert_eq!(fs::read_dir(root).unwrap().count(), 0);
}

#[test]
fn unsupported_manifest_grammar_and_pin_semantics_hold_even_with_rebound_digests() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let f = fixtures().remove(0);
    let before = f["request"]["files"]["Package.swift"].as_str().unwrap();
    let after = f["expected"]["Package.swift"].as_str().unwrap();
    for (from, to) in [
        ("exact:", "from:"),
        (
            "https://github.com/Org/Widget.git",
            "https://gitlab.com/Org/Widget.git",
        ),
        (".package(url:", ".package(id:"),
        (
            "\nimport PackageDescription",
            "\nimport Foundation\nimport PackageDescription",
        ),
        ("\n    ]", "\n    ],\n    targets: []"),
        ("\n)\n", "\n)\nprint(\"unmodeled\")\n"),
        (
            "        .package(url: \"https://github.com/org/helper\"",
            "        .package(url: \"https://github.com/Other/widget\"",
        ),
        ("\"),\n        .package", "\")\n        .package"),
    ] {
        let mut req = f["request"].clone();
        let candidate_before = before.replace(from, to);
        let candidate_after = after.replace(from, to);
        assert_ne!(&candidate_before, before, "{from}");
        rebind(
            &mut req,
            "Package.swift",
            &candidate_before,
            &candidate_after,
        );
        held(root, &req);
    }
    let before = f["request"]["files"]["Package.resolved"].as_str().unwrap();
    let after = f["expected"]["Package.resolved"].as_str().unwrap();
    for (from, to) in [
        (
            "\"kind\": \"remoteSourceControl\"",
            "\"kind\": \"registry\"",
        ),
        ("\"identity\": \"widget\"", "\"identity\": \"helper\""),
        ("\"identity\": \"widget\"", "\"identity\": \"\\u0077idget\""),
        (
            "\"identity\": \"widget\"",
            "\"identity\": \"widget\", \"identity\": \"widget\"",
        ),
        (
            "\"location\": \"https://github.com/org/widget\"",
            "\"location\": \"https://github.com/other/widget\"",
        ),
        ("\"version\": 2", "\"version\": 1"),
        ("\"state\": {", "\"state\": { \"branch\": \"main\","),
        ("\"revision\":", "\"other_revision\":"),
    ] {
        let mut req = f["request"].clone();
        let candidate_before = before.replace(from, to);
        let candidate_after = after.replace(from, to);
        assert_ne!(&candidate_before, before, "{from}");
        rebind(
            &mut req,
            "Package.resolved",
            &candidate_before,
            &candidate_after,
        );
        held(root, &req);
    }
    // Add one transitive pin to both candidate rosters; even if the selected
    // exact update is otherwise valid, topology completeness is not attested.
    let mut candidate_before: Value = serde_json::from_str(before).unwrap();
    let mut candidate_after: Value = serde_json::from_str(after).unwrap();
    let extra = json!({"identity":"transitive","kind":"remoteSourceControl","location":"https://github.com/org/transitive","state":{"revision":"9".repeat(40),"version":"1.0.0"}});
    candidate_before["pins"]
        .as_array_mut()
        .unwrap()
        .push(extra.clone());
    candidate_after["pins"].as_array_mut().unwrap().push(extra);
    let mut req = f["request"].clone();
    rebind(
        &mut req,
        "Package.resolved",
        &candidate_before.to_string(),
        &candidate_after.to_string(),
    );
    held(root, &req);
}
