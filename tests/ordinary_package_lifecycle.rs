//! Routine fixed-source package update through the shipped local CLI.
//! These Rust integration tests exercise the same ordinary immutable source
//! bytes and archive receipts previously verified by independent SDK drivers.
//! No SDK, external repository, package installation or network.
#[path = "support/leaf.rs"]
#[allow(dead_code)]
mod transaction;

use serde_json::{Value, json};
use std::{
    fs,
    io::Write as _,
    path::Path,
    process::{Command, Stdio},
};

fn cli(root: &Path, args: &[&str], request: Option<&Value>) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(root)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|path| ("LLVM_PROFILE_FILE", path)))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    if let Some(value) = request {
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(value).unwrap())
            .unwrap();
    }
    drop(child.stdin.take());
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "ordinary package command {:?}: {}",
        args.first(),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn write_files(root: &Path, files: &Value) {
    for (path, raw) in files.as_object().unwrap() {
        let dest = root.join(path);
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::write(dest, raw.as_str().unwrap()).unwrap();
    }
}

fn cargo_request(source: &Value, multiple: bool) -> Value {
    let parents = if multiple {
        &["fixture-parent", "fixture-second-parent"][..]
    } else {
        &["fixture-parent"][..]
    };
    let updates: Vec<_> = parents.iter().map(|parent| json!({
        "dep":{"manager":"cargo","datasource":"crate","file":"Cargo.toml","name":parent,"current":"1.0.0"},
        "next":"1.1.0"
    })).collect();
    let receipts: Vec<_> = source["recorded_receipts"]
        .as_array()
        .unwrap()
        .iter()
        .cloned()
        .map(|mut row| {
            row["source_complete"] = true.into();
            row["yanked"] = false.into();
            row
        })
        .collect();
    json!({"revision":"","files":{"Cargo.toml":source["before"]["manifest"],"Cargo.lock":source["before"]["lock"]},
           "group":{"name":"weekly","updates":updates},"trusted":receipts})
}

fn cargo_lifecycle(mode: &str, source: &str, multiple: bool) {
    let source: Value = serde_json::from_str(source).unwrap();
    let request = cargo_request(&source, multiple);
    let expected =
        json!({"Cargo.toml":source["after"]["manifest"],"Cargo.lock":source["after"]["lock"]});
    for format in ["sha1", "sha256"] {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        transaction::git(
            root,
            &[
                "init",
                "-q",
                "-b",
                "main",
                &format!("--object-format={format}"),
            ],
        );
        write_files(root, &request["files"]);
        let ordinary =
            json!({"README.md":"ordinary retained project documentation\n","src/lib.rs":""});
        write_files(root, &ordinary);
        transaction::git(root, &["add", "."]);
        transaction::git(root, &["commit", "-qm", "ordinary fixed source"]);
        let base = transaction::git(root, &["rev-parse", "HEAD"])
            .trim()
            .to_owned();
        let mut req = request.clone();
        req["revision"] = base.clone().into();
        let verify = format!("verify-cargo-{mode}-pair");
        let branch = format!("branch-cargo-{mode}-pair");
        let stage = format!("stage-check-cargo-{mode}-pair");
        let restore = format!("restore-cargo-{mode}-pair");
        let refs = transaction::git(root, &["show-ref"]);
        assert_eq!(cli(root, &[&verify, "weekly", &base], Some(&req)), expected);
        assert_eq!(transaction::git(root, &["show-ref"]), refs);
        // Normal dirty documentation and staged source must remain untouched
        // while a separate candidate branch is created and recovered.
        fs::write(root.join("README.md"), "user working notes\n").unwrap();
        fs::write(root.join("src/lib.rs"), "// user source\n").unwrap();
        transaction::git(root, &["add", "src/lib.rs"]);
        let status = transaction::git(root, &["status", "--porcelain"]);
        let index = transaction::git(root, &["write-tree"]);
        let created = cli(root, &[&branch, "weekly", &base], Some(&req));
        assert_eq!(created["created"], true);
        let commit = created["commit"].as_str().unwrap();
        let tree = transaction::git(root, &["show", "-s", "--format=%T", commit])
            .trim()
            .to_owned();
        assert_eq!(
            transaction::git(root, &["show", "-s", "--format=%P", commit]).trim(),
            base
        );
        for (path, body) in expected.as_object().unwrap() {
            assert_eq!(
                transaction::git(root, &["show", &format!("{commit}:{path}")]),
                body.as_str().unwrap()
            );
        }
        assert_eq!(
            transaction::git(root, &["diff", "--name-only", &base, commit]),
            "Cargo.lock\nCargo.toml\n"
        );
        for (path, body) in ordinary.as_object().unwrap() {
            assert_eq!(
                transaction::git(root, &["show", &format!("{commit}:{path}")]),
                body.as_str().unwrap()
            );
        }
        let repeated = cli(root, &[&branch, "weekly", &base], Some(&req));
        assert_eq!(repeated["created"], false);
        assert_eq!(repeated["commit"], commit);
        let report = json!({"files":2,"revision":base,"tree":tree,"commit":commit,"publication_authorized":false});
        assert_eq!(
            cli(root, &[&stage, "weekly", &base, &tree, commit], Some(&req)),
            report
        );
        assert_eq!(
            cli(root, &["withdraw-local", &base, &tree, commit], None)["restored"],
            false
        );
        assert_eq!(
            cli(
                root,
                &[&restore, "weekly", &base, &tree, commit],
                Some(&req)
            ),
            json!({"restored":true,"commit":commit})
        );
        assert_eq!(
            cli(root, &[&stage, "weekly", &base, &tree, commit], Some(&req)),
            report
        );
        assert_eq!(transaction::git(root, &["rev-parse", "HEAD"]).trim(), base);
        assert_eq!(transaction::git(root, &["status", "--porcelain"]), status);
        assert_eq!(transaction::git(root, &["write-tree"]), index);
        assert_eq!(
            fs::read_to_string(root.join("README.md")).unwrap(),
            "user working notes\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("src/lib.rs")).unwrap(),
            "// user source\n"
        );
    }
}

#[test]
fn ordinary_cargo_transitive_local_update() {
    cargo_lifecycle(
        "transitive",
        include_str!("../fixtures/cargo-transitive-sdk-1.101.0.reference.json"),
        false,
    );
}
#[test]
fn ordinary_cargo_topology_local_update() {
    cargo_lifecycle(
        "topology",
        include_str!("../fixtures/cargo-topology-sdk-1.101.0.reference.json"),
        false,
    );
}
#[test]
fn ordinary_cargo_grouped_local_update() {
    cargo_lifecycle(
        "grouped",
        include_str!("../fixtures/cargo-grouped-sdk-1.101.0.reference.json"),
        true,
    );
}
#[test]
fn ordinary_cargo_overlap_local_update() {
    cargo_lifecycle(
        "overlap",
        include_str!("../fixtures/cargo-overlap-sdk-1.101.0.reference.json"),
        true,
    );
}
#[test]
fn ordinary_cargo_incompatible_major_local_update() {
    cargo_lifecycle(
        "split",
        include_str!("../fixtures/cargo-split-sdk-1.101.0.reference.json"),
        true,
    );
}
