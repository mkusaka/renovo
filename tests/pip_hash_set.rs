//! Independent read-only multi-platform hash-set review, without any package execution.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

const FILE: &str = "requirements.txt";
const BASE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const BAD: &[u8] = b"renovo: invalid or unsupported hashed requirements artifact set\n";
const NAME: &str = "renovo-example-leaf";

fn fixture() -> Value {
    serde_json::from_str(include_str!("support/pip_hash_set.json")).unwrap()
}

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_renovo"));
    command
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|value| ("LLVM_PROFILE_FILE", value)))
        .args(args);
    command
}

fn cli(root: &Path, args: &[&str], input: &Value) -> Output {
    let mut child = command(root, args)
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

fn ok(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}

fn hold(output: Output) {
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stderr, BAD);
    assert!(output.stdout.is_empty());
}

fn hash(source: &str) -> String {
    format!("{:x}", Sha256::digest(source.as_bytes()))
}

fn inspect(files: &Value) -> Value {
    json!({"schema":1,"files":files,"config":"{groupName:'weekly'}", "releases":{
        "pypi:renovo-example-leaf":["1.1.0"], "pypi:unchanged-sample":["2.0.0"]
    }})
}

fn verify(root: &Path, request: &Value) -> Output {
    cli(root, &["verify-pip-hash-set", "weekly", BASE], request)
}

#[test]
fn canonical_package_identity_preserves_display_and_exact_non_target_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sample = fixture();
    let req = &sample["request"];
    let before = &req["files"];
    let after = &sample["expected"];
    for (index, files, version) in [(0, before, "1.0.0"), (1, after, "1.1.0")] {
        let report = ok(cli(root, &["inspect-pip-hash-set"], &inspect(files)));
        assert_eq!(report["source_sha256"], hash(files[FILE].as_str().unwrap()));
        assert_eq!(report["hashes"], 4);
        assert_eq!(
            report["declarations"],
            json!([
                {"name":"Renovo.Example__Leaf","package":NAME,"version":version,"hashes":3},
                {"name":"Unchanged.Sample","package":"unchanged-sample","version":"2.0.0","hashes":1}
            ])
        );
        assert_eq!(report["dependencies"][0]["name"], NAME);
        assert_eq!(
            report["groups"],
            if index == 0 {
                json!([req["group"]])
            } else {
                json!([])
            }
        );
        // The historical one/two-artifact canonical-only mode is unchanged.
        let legacy = cli(root, &["inspect-pip-hashes"], &inspect(files));
        assert_eq!(legacy.status.code(), Some(1));
        assert!(legacy.stdout.is_empty());
    }
    assert_eq!(ok(verify(root, req)), *after);
    let mut legacy = req.clone();
    legacy.as_object_mut().unwrap().remove("schema");
    assert!(
        !cli(root, &["verify-pip-hashes", "weekly", BASE], &legacy)
            .status
            .success()
    );
    assert!(
        !cli(root, &["branch-pip-hashes", "weekly", BASE], &legacy)
            .status
            .success()
    );
    // This deliberately unavailable branch command rejects before reading
    // stdin. A request written to its pipe races the child exit (the full
    // fixture exceeds some pipe capacities). Check the actual command
    // rejection without writing input, and keep the real verify/legacy
    // input helpers strict so unexpected BrokenPipe is still a failure.
    let unavailable = command(root, &["branch-pip-hash-set", "weekly", BASE])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert_eq!(unavailable.status.code(), Some(1));
    assert!(unavailable.stdout.is_empty());
    assert_eq!(
        unavailable.stderr,
        b"renovo: usage: renovo COMMAND [ARGUMENTS] (see renovo --help)\n"
    );
    assert!(std::fs::read_dir(root).unwrap().next().is_none());
}

#[test]
fn rejects_incomplete_mixed_stale_or_reordered_receipts_without_output() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let sample = fixture();
    let req = &sample["request"];
    for (pointer, value) in [
        ("/schema", json!(2)),
        (
            "/revision",
            json!("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"),
        ),
        ("/group/name", json!("other")),
        ("/source_sha256", json!("0".repeat(64))),
        ("/replacement_sha256", json!("0".repeat(64))),
        ("/group/updates/0/dep/name", json!("Renovo.Example__Leaf")),
        ("/trusted/0/package", json!("Renovo.Example__Leaf")),
        ("/trusted/0/old/0/yanked", json!(true)),
        ("/trusted/0/new/0/yanked", json!(true)),
        ("/trusted/0/new/0/sha256", json!("0".repeat(64))),
        ("/trusted/0/new/0/data_base64", json!("UEsDBA==")),
        (
            "/trusted/0/new/0/filename",
            json!("renovo_example_leaf-1.1.0-cp312-cp312-win_amd64.whl"),
        ),
        (
            "/trusted/0/new/0/filename",
            json!("../renovo_example_leaf-1.1.0-py3-none-any.whl"),
        ),
        (
            "/trusted/0/new/0/filename",
            json!("renovo_example_leaf-1.1.0-1-cp312-cp312-manylinux_2_17_x86_64.whl"),
        ),
    ] {
        let mut bad = req.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        hold(verify(root, &bad));
    }
    for side in ["old", "new"] {
        let mut bad = req.clone();
        bad["trusted"][0][side].as_array_mut().unwrap().pop();
        hold(verify(root, &bad));
        let mut bad = req.clone();
        bad["trusted"][0][side].as_array_mut().unwrap().swap(0, 1);
        hold(verify(root, &bad));
    }
    // Recomputed names for the same wheel identity cannot disguise a
    // duplicate tag, even though the approved payload digests differ.
    let mut duplicates = req.clone();
    for side in ["old", "new"] {
        duplicates["trusted"][0][side][1]["filename"] =
            duplicates["trusted"][0][side][0]["filename"].clone();
    }
    hold(verify(root, &duplicates));
    let mut positional = req.clone();
    let old = &req["trusted"][0]["old"][0];
    positional["trusted"][0]["old"][0] = json!([
        old["filename"],
        old["sha256"],
        old["yanked"],
        old["data_base64"]
    ]);
    hold(verify(root, &positional));
    let mut unknown = req.clone();
    unknown["trusted"][0]["new"][0]["unexpected"] = true.into();
    hold(verify(root, &unknown));
    let mut stale = req.clone();
    stale["files"][FILE] = format!("# stale\n{}", req["files"][FILE].as_str().unwrap()).into();
    hold(verify(root, &stale));
    assert!(std::fs::read_dir(root).unwrap().next().is_none());
}

#[test]
fn hash_inventory_bounds_alias_collisions_and_unsupported_grammar_fail_closed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fn many(count: usize) -> String {
        let mut source = String::from("Mixed...Name==1.0.0 \\\n");
        for i in 0..count {
            source.push_str(&format!(
                "    --hash=sha256:{:064x}{}\n",
                i + 1,
                if i + 1 < count { " \\" } else { "" }
            ));
        }
        source
    }
    let report = ok(cli(
        root,
        &["inspect-pip-hash-set"],
        &json!({"schema":1,"files":{(FILE):many(32)}}),
    ));
    assert_eq!(report["hashes"], 32);
    assert_eq!(report["declarations"][0]["package"], "mixed-name");
    hold(cli(
        root,
        &["inspect-pip-hash-set"],
        &json!({"schema":1,"files":{(FILE):many(33)}}),
    ));
    let source = fixture()["request"]["files"][FILE]
        .as_str()
        .unwrap()
        .to_owned();
    for changed in [
        source.replace("Unchanged.Sample", "Renovo-example_leaF"),
        source.replace("Renovo.Example__Leaf", "Renovo.Example__Leaf[x]"),
        source.replace("==1.0.0", "==1.0.0.post1"),
        source.replace("==1.0.0", "==1.0.0 ; python_version > '3'"),
        source.replace("Renovo.Example__Leaf", "-Renovo.Example__Leaf"),
        format!("-r other.txt\n{source}"),
    ] {
        hold(cli(
            root,
            &["inspect-pip-hash-set"],
            &json!({"schema":1,"files":{(FILE):changed}}),
        ));
    }
}

#[test]
fn a_canonical_wheel_and_sdist_pair_remains_valid_without_branch_authority() {
    let dir = tempfile::tempdir().unwrap();
    let sample: Value = serde_json::from_str(include_str!("support/pip_hashes.json")).unwrap();
    let mut req = sample["request"].clone();
    req["schema"] = 1.into();
    assert_eq!(ok(verify(dir.path(), &req)), sample["expected"]);
    assert!(std::fs::read_dir(dir.path()).unwrap().next().is_none());
}
