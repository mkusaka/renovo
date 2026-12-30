use renovo::lockfile::cargo::graph::{review, verify};
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

const MANIFEST: &str = r#"[package]
name = "demo"
version = "1.0.0"

[target.'cfg(unix)'.dependencies]
widget = { version = "1.0.0", optional = true, default-features = false }

[target.'cfg(unix)'.dev-dependencies]
tool = { version = "1.0.0", features = ["fs"] }
"#;
const SOURCE: &str = "registry+https://github.com/rust-lang/crates.io-index";
fn lock() -> String {
    let mut lock = String::from(
        "version = 4\n\n[[package]]\nname = \"demo\"\nversion = \"1.0.0\"\ndependencies = [\"tool\", \"widget\"]\n",
    );
    for (name, version, hash, edge) in [
        ("tool", "1.0.0", "1", "support 2.0.0"),
        ("widget", "1.0.0", "2", "support 1.0.0"),
        ("support", "1.0.0", "3", ""),
        ("support", "2.0.0", "4", ""),
    ] {
        lock.push_str(&format!("\n[[package]]\nname = \"{name}\"\nversion = \"{version}\"\nsource = \"{SOURCE}\"\nchecksum = \"{}\"\n",hash.repeat(64)));
        if !edge.is_empty() {
            lock.push_str(&format!("dependencies = [\"{edge}\"]\n"));
        }
    }
    lock
}

// Deterministic fixture tarballs contain a single synthetic Cargo.toml.
fn request() -> Value {
    let trusted: Value = serde_json::from_str(include_str!("support/cargo_graph.json")).unwrap();
    let updates:Vec<_>=trusted.as_array().unwrap().iter().map(|row|json!({
        "dep":{"file":"Cargo.toml","name":row["package"],"manager":"cargo","datasource":"crate","current":"1.0.0"},
        "next":"1.0.1"
    })).collect();
    json!({"revision":"a".repeat(40),"files":{"Cargo.toml":MANIFEST,"Cargo.lock":lock()},
           "group":{"name":"weekly","updates":updates},"trusted":trusted})
}

fn proposal(req: &Value) -> Result<Value, &'static str> {
    review(&serde_json::to_vec(req).unwrap(), "weekly", &"a".repeat(40)).map(|files| json!(files))
}

#[test]
fn scoped_versions_and_two_reviewed_non_leaf_edits() {
    let report = verify(MANIFEST, &lock()).unwrap();
    assert_eq!(
        json!(report),
        json!({"schema":1,"direct":2,"optional":1,"target_specific":2,"development":1,"transitive":2,"edges":4})
    );
    let input = request();
    let mut expected = lock();
    for row in input["trusted"].as_array().unwrap() {
        let old = format!("name = {}\nversion = \"1.0.0\"", row["package"]);
        expected = expected
            .replace(&old, &old.replace("1.0.0", "1.0.1"))
            .replace(
                row["previous_checksum"].as_str().unwrap(),
                row["checksum"].as_str().unwrap(),
            );
    }
    let patch = proposal(&input).unwrap();
    assert_eq!(
        patch,
        json!({"Cargo.toml":MANIFEST.replace("version = \"1.0.0\",","version = \"1.0.1\","),"Cargo.lock":expected})
    );
    let mut stale = input;
    stale["files"] = patch;
    assert!(proposal(&stale).is_err());
}

#[test]
fn unverified_sources_missing_edges_unused_or_ambiguous_packages_fail() {
    for altered in [
        lock().replace("support 1.0.0", "support"),
        lock().replace("support 1.0.0", "support 2.0.0"),
        lock().replace("support 1.0.0", "unknown"),
        lock().replace("support 1.0.0", "demo"),
        lock().replace("\"tool\", \"widget\"", "\"tool\", \"tool\""),
        lock().replace(SOURCE, "registry+https://example.invalid"),
        lock().replace("version = 4", "version = 3"),
        lock().replace(&"1".repeat(64), "BAD"),
    ] {
        assert!(verify(MANIFEST, &altered).is_err());
    }
    for altered in [
        MANIFEST.replace("optional = true", "git = \"https://example.invalid\""),
        MANIFEST.replace("default-features = false", "workspace = true"),
        MANIFEST.replace("version = \"1.0.0\",", "version = \"^1.0.0\","),
        format!("{MANIFEST}\n[workspace]\n"),
        format!("{MANIFEST}\n[dependencies]\nwidget = \"1.0.0\"\n"),
    ] {
        assert!(verify(&altered, &lock()).is_err());
    }
}

#[test]
fn archive_metadata_and_direct_only_authority_are_mandatory() {
    for (path, bad) in [
        ("/trusted/0/yanked", json!(true)),
        ("/trusted/0/checksum", json!("8".repeat(64))),
        ("/trusted/1/previous_checksum", json!("f".repeat(64))),
        ("/trusted/0/resolved_dependencies", json!(["support 1.0.0"])),
        ("/trusted/0/crate_base64", json!("H4sIAAAA")),
        ("/trusted/1/package", json!("tool")),
        ("/group/updates/1/dep/manager", json!("npm")),
        ("/revision", json!("f".repeat(40))),
    ] {
        let mut input = request();
        *input.pointer_mut(path).unwrap() = bad;
        assert!(proposal(&input).is_err());
    }
    let mut input = request();
    input["files"]["Cargo.lock"] = lock()
        .replace("\"support 2.0.0\"", "\"support 2.0.0\", \"widget\"")
        .into();
    verify(MANIFEST, input["files"]["Cargo.lock"].as_str().unwrap()).unwrap();
    input["trusted"][0]["resolved_dependencies"] = json!(["support 2.0.0", "widget"]);
    assert!(proposal(&input).is_err());
}

#[test]
fn cli_accepts_reviewed_evidence_and_redacts_failed_review() {
    let input = request();
    for name in ["weekly", "other"] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .args(["verify-cargo-update", name, &"a".repeat(40)])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(&input).unwrap())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        if name == "weekly" {
            assert_eq!(
                serde_json::from_slice::<Value>(&result.stdout).unwrap(),
                proposal(&input).unwrap()
            );
        } else {
            assert!(!result.status.success() && result.stdout.is_empty());
            assert!(!String::from_utf8_lossy(&result.stderr).contains("H4sIA"));
        }
    }
}

#[path = "support/leaf.rs"]
mod transaction;

fn workspace() -> Value {
    let mut input = request();
    input["files"]["Cargo.toml"] = r#"[workspace]
resolver = "3"
members = ["apps/a", "apps/b"]

[workspace.dependencies]
tool = "1.0.0"
widget = { version = "1.0.0" }
"#
    .into();
    input["files"]["apps/a/Cargo.toml"] = r#"[package]
name = "alpha"
version = "1.0.0"

[dependencies]
widget.workspace = true
"#
    .into();
    input["files"]["apps/b/Cargo.toml"] = r#"[package]
name = "beta"
version = "1.0.0"

[dependencies]
widget = { workspace = true }

[dev-dependencies]
tool.workspace = true
"#
    .into();
    input["files"]["Cargo.lock"] = lock()
        .replace(
            "name = \"demo\"",
            r#"name = "alpha"
version = "1.0.0"
dependencies = ["widget"]

[[package]]
name = "beta""#,
        )
        .into();
    input
}

#[test]
fn cargo_receipts_and_workspace_members_require_named_unique_fields() {
    for input in [request(), workspace()] {
        let row = &input["trusted"][0];
        let mut positional = input.clone();
        positional["trusted"][0] = json!([
            row["package"],
            row["version"],
            row["previous_checksum"],
            null,
            row["checksum"],
            row["resolved_dependencies"],
            row["yanked"],
            row["crate_base64"]
        ]);
        assert!(proposal(&positional).is_err());
        let mut unknown = input;
        unknown["group"]["updates"][0]["dep"]["unexpected"] = true.into();
        assert!(proposal(&unknown).is_err());
    }
    let source = workspace().to_string();
    let bad = source.replacen(
        r#""files":{"#,
        r#""files":{"apps/a/Cargo.tom\u006c":"shadow","#,
        1,
    );
    assert_ne!(bad, source);
    assert!(review(bad.as_bytes(), "weekly", &"a".repeat(40)).is_err());
}

#[test]
fn one_commit_checks_workspace_members_but_only_edits_shared_pins_and_lock() {
    for input in [request(), workspace()] {
        let patch = proposal(&input).unwrap();
        assert_eq!(patch.as_object().unwrap().len(), 2);
        assert_eq!(
            patch["Cargo.toml"],
            input["files"]["Cargo.toml"]
                .as_str()
                .unwrap()
                .replace("version = \"1.0.0\",", "version = \"1.0.1\",")
                .replace("tool = \"1.0.0\"", "tool = \"1.0.1\"")
                .replace("version = \"1.0.0\" }", "version = \"1.0.1\" }")
        );
        transaction::commit(input, patch, "verify-cargo-update", "branch-cargo-update");
    }
    transaction::reject(request(), "branch-cargo-update", ".cargo/config.toml");
    transaction::reject(workspace(), "branch-cargo-update", "apps/b/Cargo.lock");
    transaction::reject(workspace(), "branch-cargo-update", "unreviewed/Cargo.toml");
}

#[test]
fn unsupported_workspace_forms_and_hidden_members_fail_closed() {
    let input = workspace();
    for (path, from, to) in [
        ("Cargo.toml", "apps/a", "apps/*"),
        ("Cargo.toml", "apps/a", "apps/b"),
        ("Cargo.toml", "resolver = \"3\"", "exclude = [\"apps/b\"]"),
        ("apps/a/Cargo.toml", "workspace = true", "workspace = false"),
        ("apps/b/Cargo.toml", "workspace = true", "path = \"../a\""),
        ("apps/a/Cargo.toml", "widget.workspace", "tool.workspace"),
        ("apps/b/Cargo.toml", "beta", "alpha"),
        ("Cargo.lock", "[\"tool\", \"widget\"]", "[\"widget\"]"),
    ] {
        let mut bad = input.clone();
        bad["files"][path] = input["files"][path]
            .as_str()
            .unwrap()
            .replace(from, to)
            .into();
        assert!(proposal(&bad).is_err());
    }
    let mut missing = input;
    missing["files"]
        .as_object_mut()
        .unwrap()
        .remove("apps/a/Cargo.toml");
    assert!(proposal(&missing).is_err());
}

#[test]
fn member_snapshot_mismatch_blocks_branch_while_worktree_drift_is_preserved() {
    use transaction::{baseline, cli, git};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let input = baseline(path, workspace());
    let branch = "branch-cargo-update";
    let member = "apps/a/Cargo.toml";
    let mut stale = input.clone();
    stale["files"][member] = format!("{}\n", input["files"][member].as_str().unwrap()).into();
    assert!(
        review(
            &serde_json::to_vec(&stale).unwrap(),
            "weekly",
            input["revision"].as_str().unwrap()
        )
        .is_ok()
    );
    let before = git(path, &["show-ref"]);
    assert!(!cli(path, branch, "weekly", &stale).status.success());
    assert_eq!(git(path, &["show-ref"]), before);
    std::fs::write(path.join(member), "staged").unwrap();
    git(path, &["add", member]);
    std::fs::write(path.join(member), "unstaged").unwrap();
    let result = cli(path, branch, "weekly", &input);
    assert!(result.status.success());
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    let commit = report["commit"].as_str().unwrap();
    assert_eq!(
        git(path, &["show", &format!("{commit}:{member}")]),
        input["files"][member]
    );
    assert_eq!(git(path, &["show", &format!(":{member}")]), "staged");
    assert_eq!(
        std::fs::read_to_string(path.join(member)).unwrap(),
        "unstaged"
    );
}

#[test]
fn workspace_replans_only_the_root_and_leaves_generic_shared_resolution_disabled() {
    let input = workspace();
    let plan = |files: &Value| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .arg("plan")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let payload = json!({"files":files,"config":"{groupName:'weekly'}","releases":{"crate:tool":["1.0.1"],"crate:widget":["1.0.1"]}});
        child
            .stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(&payload).unwrap())
            .unwrap();
        let result = child.wait_with_output().unwrap();
        assert!(result.status.success());
        serde_json::from_slice::<Value>(&result.stdout).unwrap()
    };
    let mut files = input["files"].clone();
    let report = plan(&files);
    assert_eq!(report["dependencies"], 2);
    assert_eq!(report["groups"][0]["checked_files"], json!(["Cargo.toml"]));
    assert_eq!(
        report["workspaces"][0]["members"],
        json!(["apps/a/Cargo.toml", "apps/b/Cargo.toml"])
    );
    assert_eq!(
        report["workspaces"][0]["shared_lock"]["blockers"],
        json!(["shared_resolution_disabled"])
    );
    assert_eq!(
        report["groups"][0]["jobs"][0]["updates"],
        input["group"]["updates"]
    );
    for (path, body) in proposal(&input).unwrap().as_object().unwrap() {
        files[path] = body.clone();
    }
    assert_eq!(plan(&files)["groups"], json!([]));
}

fn inherited_workspace() -> Value {
    let mut input = workspace();
    input["files"]["Cargo.toml"] = r#"[workspace]
resolver = "3"
members = ["apps/a", "apps/b"]

[workspace.package]
version = "1.0.0"
edition = "2024"

[workspace.dependencies]
tool = "1.0.0"
widget = { version = "1.0.0" }
"#
    .into();
    input["files"]["apps/a/Cargo.toml"] = r#"[package]
name = "alpha"
version.workspace = true
edition.workspace = true

[target.'cfg(unix)'.dependencies]
widget.workspace = true
"#
    .into();
    input["files"]["apps/b/Cargo.toml"] = r#"[package]
name = "beta"
version = { workspace = true }
edition = "2021"

[dependencies]
widget = { workspace = true }

[target.'cfg(target_arch = "wasm32")'.dev-dependencies]
tool.workspace = true
"#
    .into();
    input
}

#[test]
fn inherited_member_identity_and_target_edges_are_bound_to_the_shared_lock() {
    let input = inherited_workspace();
    let root = input["files"]["Cargo.toml"].as_str().unwrap();
    let patch = proposal(&input).unwrap();
    assert_eq!(patch.as_object().unwrap().len(), 2);
    let (head, body) = root.split_once("[workspace.dependencies]").unwrap();
    let expected = format!(
        "{head}[workspace.dependencies]{}",
        body.replace("1.0.0", "1.0.1")
    );
    assert_eq!(patch["Cargo.toml"], expected);
    for section in [
        "cfg(windows)",
        "x86_64-unknown-linux-gnu",
        "cfg(target_os = \"linux\")",
    ] {
        let mut another = input.clone();
        let file = "apps/a/Cargo.toml";
        another["files"][file] = input["files"][file]
            .as_str()
            .unwrap()
            .replace("cfg(unix)", section)
            .into();
        assert_eq!(proposal(&another).unwrap(), patch);
    }
    transaction::commit(input, patch, "verify-cargo-update", "branch-cargo-update");
}

#[test]
fn reject_unbound_workspace_fields_repeated_targets_and_local_overrides() {
    let input = inherited_workspace();
    for (file, from, to) in [
        (
            "Cargo.toml",
            "version = \"1.0.0\"\nedition",
            "version = \"1.0.2\"\nedition",
        ),
        ("Cargo.toml", "version = \"1.0.0\"\nedition", "edition"),
        ("Cargo.toml", "edition = \"2024\"", "edition = \"2027\""),
        ("Cargo.toml", "edition = \"2024\"", ""),
        ("Cargo.toml", "edition = \"2024\"", "license = \"MIT\""),
        (
            "apps/a/Cargo.toml",
            "version.workspace = true",
            "version.workspace = false",
        ),
        (
            "apps/a/Cargo.toml",
            "edition.workspace = true",
            "edition.workspace = false",
        ),
        ("apps/a/Cargo.toml", "cfg(unix)", "cfg(any(unix, windows))"),
        (
            "apps/a/Cargo.toml",
            "widget.workspace = true",
            "widget = {workspace=true, path='./local'}",
        ),
        (
            "apps/a/Cargo.toml",
            "widget.workspace = true",
            "widget.workspace = true\n[dependencies]\nwidget.workspace = true",
        ),
        (
            "apps/b/Cargo.toml",
            "version = { workspace = true }",
            "version = { workspace = true, local = true }",
        ),
        (
            "apps/b/Cargo.toml",
            "tool.workspace = true",
            "tool = \"1.0.0\"",
        ),
        (
            "Cargo.lock",
            "name = \"alpha\"\nversion = \"1.0.0\"",
            "name = \"alpha\"\nversion = \"1.0.1\"",
        ),
        (
            "Cargo.lock",
            "dependencies = [\"tool\", \"widget\"]",
            "dependencies = [\"widget\"]",
        ),
    ] {
        let mut changed = input.clone();
        let before = input["files"][file].as_str().unwrap();
        assert!(before.contains(from));
        changed["files"][file] = before.replace(from, to).into();
        assert!(proposal(&changed).is_err(), "{file} {from}");
    }
}

fn bind_workspace(input: &mut Value) {
    let files = serde_json::from_value(input["files"].clone()).unwrap();
    let hash = renovo::lockfile::cargo::graph::workspace_sha256(&files);
    for approval in input["trusted"].as_array_mut().unwrap() {
        approval["workspace_sha256"] = hash.clone().into();
    }
}

fn featured_workspace() -> Value {
    let mut input = inherited_workspace();
    for (file, from, to) in [
        (
            "apps/a/Cargo.toml",
            "widget.workspace = true",
            "widget = { workspace = true, features = [\"fast\"], optional = true }",
        ),
        (
            "apps/b/Cargo.toml",
            "tool.workspace = true",
            "tool.workspace = true\ntool.features = [\"test-hooks\"]",
        ),
    ] {
        input["files"][file] = input["files"][file]
            .as_str()
            .unwrap()
            .replace(from, to)
            .into();
    }
    bind_workspace(&mut input);
    input
}

#[test]
fn reviewed_member_features_bind_every_receipt_and_allow_atomic_retry() {
    let input = featured_workspace();
    let patch = proposal(&input).unwrap();
    assert_eq!(patch, proposal(&inherited_workspace()).unwrap());
    transaction::commit(
        input.clone(),
        patch,
        "verify-cargo-update",
        "branch-cargo-update",
    );
    for index in 0..2 {
        let mut missing = input.clone();
        missing["trusted"][index]
            .as_object_mut()
            .unwrap()
            .remove("workspace_sha256");
        assert!(proposal(&missing).is_err());
        let mut forged = input.clone();
        forged["trusted"][index]["workspace_sha256"] = "b".repeat(64).into();
        assert!(proposal(&forged).is_err());
    }
    let mut stripped = input.clone();
    stripped["files"] = inherited_workspace()["files"].clone();
    assert!(proposal(&stripped).is_err());
    for file in [
        "Cargo.toml",
        "Cargo.lock",
        "apps/a/Cargo.toml",
        "apps/b/Cargo.toml",
    ] {
        let mut drift = input.clone();
        drift["files"][file] = format!("{}\n", input["files"][file].as_str().unwrap()).into();
        assert!(proposal(&drift).is_err());
    }
}

#[test]
fn reviewed_workspace_still_requires_exact_options_and_edge_identity() {
    let input = featured_workspace();
    for (file, from, to) in [
        ("apps/a/Cargo.toml", "optional = true", "optional = 'yes'"),
        (
            "apps/a/Cargo.toml",
            "optional = true",
            "default-features = false",
        ),
        ("apps/a/Cargo.toml", "[\"fast\"]", "[\"fast\", \"fast\"]"),
        ("apps/a/Cargo.toml", "[\"fast\"]", "[1]"),
        ("apps/a/Cargo.toml", "[\"fast\"]", "[]"),
        ("apps/a/Cargo.toml", "[\"fast\"]", "[\"dep:other\"]"),
        (
            "apps/b/Cargo.toml",
            "tool.workspace = true",
            "tool.workspace = true\ntool.optional = true",
        ),
        (
            "Cargo.lock",
            "dependencies = [\"widget\"]",
            "dependencies = [\"tool\"]",
        ),
        ("Cargo.lock", "support 1.0.0", "support 2.0.0"),
    ] {
        let mut bad = input.clone();
        let original = input["files"][file].as_str().unwrap();
        assert!(original.contains(from));
        bad["files"][file] = original.replace(from, to).into();
        bind_workspace(&mut bad);
        assert!(proposal(&bad).is_err(), "{file}: {to}");
    }
    let mut swapped = input.clone();
    for index in 0..2 {
        swapped["trusted"][index]["resolved_dependencies"] =
            input["trusted"][1 - index]["resolved_dependencies"].clone();
    }
    assert!(proposal(&swapped).is_err());
}

fn inspect_graph(body: &str) -> std::process::Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg("verify-cargo-graph")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(body.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn inspection_emits_only_audited_counts_and_bound_workspace_digest() {
    let mut input = featured_workspace();
    let path = "apps/a/Cargo.toml";
    input["files"][path] = format!(
        "# SYNTHETIC_PRIVATE_MARKER \u{03bb}\r\n{}",
        input["files"][path].as_str().unwrap().replace('\n', "\r\n")
    )
    .into();
    let envelope = json!({"schema":1,"files":input["files"]}).to_string();
    let report = inspect_graph(&envelope);
    assert!(report.status.success() && report.stderr.is_empty());
    let summary: Value = serde_json::from_slice(&report.stdout).unwrap();
    let digest = &summary["workspace_sha256"];
    assert_ne!(digest, &input["trusted"][0]["workspace_sha256"]);
    bind_workspace(&mut input);
    assert_eq!(
        summary,
        json!({"schema":1,"direct":2,"target_specific":2,"optional":1,"development":1,"transitive":2,"edges":5,"workspace_sha256":input["trusted"][0]["workspace_sha256"],"workspace_binding_required":true})
    );
    assert!(proposal(&input).is_ok());

    // Spelling an equivalent Unicode escape
    // must not change the original file bytes.
    let escaped = envelope.replace('\u{03bb}', r"\u03bb");
    assert_ne!(escaped, envelope);
    assert_eq!(inspect_graph(&escaped).stdout, report.stdout);
    let changed = inspect_graph(&envelope.replace(r"\r\n", r"\n"));
    assert!(changed.status.success());
    assert_ne!(
        serde_json::from_slice::<Value>(&changed.stdout).unwrap()["workspace_sha256"],
        *digest
    );

    let plain = inspect_graph(&json!({"schema":1,"files":workspace()["files"]}).to_string());
    assert!(plain.status.success() && plain.stderr.is_empty());
    let parsed: Value = serde_json::from_slice(&plain.stdout).unwrap();
    assert_eq!(parsed["workspace_binding_required"], false);
    assert_eq!(parsed["workspace_sha256"].as_str().unwrap().len(), 64);
    let legacy = inspect_graph(&json!({"schema":1,"manifest":MANIFEST,"lock":lock()}).to_string());
    assert!(legacy.status.success() && legacy.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&legacy.stdout).unwrap(),
        json!(verify(MANIFEST, &lock()).unwrap())
    );
}

#[test]
fn invalid_workspace_never_emits_partial_digest_or_private_data() {
    let files = &featured_workspace()["files"];
    let good = json!({"schema":1,"files":files}).to_string();
    let mut missing = files.clone();
    missing.as_object_mut().unwrap().remove("apps/b/Cargo.toml");
    for body in [
        json!({"schema":1,"files":missing}).to_string(),
        json!({"schema":1,"files":request()["files"]}).to_string(),
        json!({"schema":1,"files":files,"manifest":null}).to_string(),
        json!({"schema":1,"lock":"SYNTHETIC_PRIVATE_MARKER","files":files}).to_string(),
        json!({"schema":1,"files":files,"trusted":[]}).to_string(),
        json!({"schema":2,"files":files}).to_string(),
        json!([1, files]).to_string(),
        good.replace(
            r#""Cargo.lock":"#,
            r#""Cargo.\u006cock":"duplicate","Cargo.lock":"#,
        ),
        good.replace(
            "apps/a/Cargo.toml",
            "../SYNTHETIC_PRIVATE_MARKER/Cargo.toml",
        ),
        good.replacen("alpha", "SYNTHETIC_PRIVATE_MARKER", 1),
        format!("{good}{{}}"),
    ] {
        assert_ne!(body, good);
        let result = inspect_graph(&body);
        assert_eq!(result.status.code(), Some(1));
        assert!(result.stdout.is_empty());
        assert_eq!(
            result.stderr,
            b"renovo: invalid or unsupported Cargo graph\n"
        );
    }
}

fn glob_workspace() -> Value {
    let mut input = inherited_workspace();
    input["files"]["Cargo.toml"] = input["files"]["Cargo.toml"]
        .as_str()
        .unwrap()
        .replace(r#""apps/a", "apps/b""#, r#""apps/*""#)
        .into();
    input
}

#[test]
fn wildcard_members_always_require_a_full_workspace_binding() {
    let mut input = glob_workspace();
    assert!(proposal(&input).is_err());
    bind_workspace(&mut input);
    let report = inspect_graph(&json!({"schema":1, "files":input["files"]}).to_string());
    assert!(report.status.success());
    let report: Value = serde_json::from_slice(&report.stdout).unwrap();
    assert_eq!(report["workspace_binding_required"], true);
    assert_eq!(
        report["workspace_sha256"],
        input["trusted"][0]["workspace_sha256"]
    );
    let mut stale = input.clone();
    stale["files"]["Cargo.toml"] = inherited_workspace()["files"]["Cargo.toml"].take();
    assert!(proposal(&stale).is_err());
    let patch = proposal(&input).unwrap();
    assert_eq!(patch.as_object().unwrap().len(), 2);
    transaction::commit(input, patch, "verify-cargo-update", "branch-cargo-update");
}

#[test]
fn wildcard_patterns_are_exact_nonoverlapping_and_single_level() {
    for pattern in [
        "apps/**",
        "*/a",
        "apps/?",
        "apps/[ab]",
        "*",
        "apps/*/src",
        "apps/*\", \"apps/a",
        "apps/*\", \"apps/*",
        "apps/*\", \"other/*",
    ] {
        let mut input = glob_workspace();
        input["files"]["Cargo.toml"] = input["files"]["Cargo.toml"]
            .as_str()
            .unwrap()
            .replace("apps/*", pattern)
            .into();
        bind_workspace(&mut input);
        assert!(proposal(&input).is_err(), "{pattern}");
    }
    let mut nested = glob_workspace();
    nested["files"]["Cargo.toml"] = nested["files"]["Cargo.toml"]
        .as_str()
        .unwrap()
        .replace("apps/*", "apps/*\", \"apps/more/b")
        .into();
    nested["files"]["apps/more/b/Cargo.toml"] = nested["files"]
        .as_object_mut()
        .unwrap()
        .remove("apps/b/Cargo.toml")
        .unwrap();
    bind_workspace(&mut nested);
    assert!(proposal(&nested).is_err());
}

#[test]
fn wildcard_directories_are_bound_to_the_tracked_tree() {
    for (file, mode, accepted) in [
        ("apps/README.md", "100644", true),
        ("apps/a/src/lib.rs", "100644", true),
        ("apps/spare/README", "100644", false),
        ("apps/.hidden/README", "100644", false),
        ("apps/spare/Cargo.toml", "100644", false),
        ("apps/link", "120000", false),
        ("apps/submodule", "160000", false),
    ] {
        check_inventory(glob_workspace(), file, mode, accepted);
    }
}

fn check_inventory(source: Value, file: &str, mode: &str, accepted: bool) {
    use transaction::{baseline, cli, git};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let mut input = baseline(path, source);
    bind_workspace(&mut input);
    let object = if mode == "160000" {
        "HEAD"
    } else {
        "HEAD:Cargo.toml"
    };
    let id = git(path, &["rev-parse", object]);
    git(
        path,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("{mode},{},{file}", id.trim()),
        ],
    );
    git(path, &["commit", "-qm", "inventory"]);
    input["revision"] = git(path, &["rev-parse", "HEAD"]).trim().into();
    let before = git(path, &["show-ref"]);
    let result = cli(path, "branch-cargo-update", "weekly", &input);
    assert_eq!(result.status.success(), accepted, "{file}");
    if !accepted {
        assert_eq!(git(path, &["show-ref"]), before);
    }
}

fn excluded_workspace(exclude: &str) -> Value {
    let mut input = glob_workspace();
    input["files"]["Cargo.toml"] = input["files"]["Cargo.toml"]
        .as_str()
        .unwrap()
        .replace("[workspace]", &format!("[workspace]\nexclude = {exclude}"))
        .into();
    bind_workspace(&mut input);
    input
}

#[test]
fn literal_excludes_cannot_mask_members_or_escape_the_wildcard() {
    let input = excluded_workspace(r#"["apps/docs"]"#);
    assert!(proposal(&input).is_ok());
    let mut stale = input;
    stale["files"]["Cargo.toml"] = stale["files"]["Cargo.toml"]
        .as_str()
        .unwrap()
        .replace("apps/docs", "apps/misc")
        .into();
    assert!(proposal(&stale).is_err());
    for exclude in [
        r#"["apps/a"]"#,
        r#"["apps/B"]"#,
        r#"["apps/doc", "apps/DOC"]"#,
        r#"["apps/doc", "apps/doc"]"#,
        r#"["apps/doc/other"]"#,
        r#"["apps/../doc"]"#,
        r#"["apps/*"]"#,
        r#"["apps/docs/"]"#,
        r#"["other/docs"]"#,
        "[]",
        "[1]",
    ] {
        assert!(proposal(&excluded_workspace(exclude)).is_err(), "{exclude}");
    }
}

#[test]
fn tracked_excludes_must_be_real_directories_without_other_cargo_inputs() {
    for (file, mode, accepted) in [
        ("apps/docs/README", "100644", true),
        ("apps/docs/sub/README", "100644", true),
        ("apps/docs", "100644", false),
        ("apps/docs/Cargo.toml", "100644", false),
        ("apps/docs/sub/Cargo.lock", "100644", false),
        ("apps/docs/.cargo/config", "100644", false),
        ("apps/docs/link", "120000", false),
        ("apps/docs/submodule", "160000", false),
        ("apps/README.md", "100644", false),
    ] {
        check_inventory(excluded_workspace(r#"["apps/docs"]"#), file, mode, accepted);
    }
    check_inventory(
        excluded_workspace(r#"["apps/docs", "apps/readme"]"#),
        "apps/docs/README",
        "100644",
        false,
    );
}

#[test]
fn self_edges_are_rejected_before_inspection_or_approval() {
    let other_version = format!("{}dependencies = [\"support 1.0.0\"]\n", lock());
    assert_eq!(verify(MANIFEST, &other_version).unwrap().edges, 5);
    let direct = lock().replace("\"support 2.0.0\"", "\"support 2.0.0\", \"tool\"");
    let transitive = format!("{}dependencies = [\"support 2.0.0\"]\n", lock());
    for invalid in [direct, transitive] {
        assert!(verify(MANIFEST, &invalid).is_err());
        let input = json!({"schema":1,"manifest":MANIFEST,"lock":invalid});
        let output = inspect_graph(&input.to_string());
        assert!(!output.status.success() && output.stdout.is_empty());
        let expected = b"renovo: invalid or unsupported Cargo graph\n";
        assert_eq!(output.stderr.as_slice(), expected);
        let mut req = request();
        req["files"]["Cargo.lock"] = invalid.into();
        assert!(proposal(&req).is_err());
    }
}

#[test]
fn reordered_batch_with_shorter_versions_preserves_unrelated_literals() {
    let mut req = request();
    let expected = proposal(&req).unwrap();
    let before = MANIFEST.replace("1.0.0\",", "0.1000.0\",");
    let mut original = lock();
    for update in req["group"]["updates"].as_array_mut().unwrap() {
        let old = format!("name = {}\nversion = \"1.0.0\"", update["dep"]["name"]);
        original = original.replace(&old, &old.replace("1.0.0", "0.1000.0"));
        update["dep"]["current"] = "0.1000.0".into();
    }
    req["group"]["updates"].as_array_mut().unwrap().reverse();
    req["files"]["Cargo.toml"] = before.into();
    req["files"]["Cargo.lock"] = original.into();
    assert_eq!(proposal(&req).unwrap(), expected);
}

fn with_defaults(mut input: Value, selectors: &str) -> Value {
    let root = input["files"]["Cargo.toml"].as_str().unwrap();
    input["files"]["Cargo.toml"] = root
        .replacen(
            "[workspace]",
            &format!("[workspace]\ndefault-members = {selectors}"),
            1,
        )
        .into();
    input
}

#[test]
fn default_members_do_not_narrow_the_approved_lock_graph() {
    let mut input = with_defaults(workspace(), r#"["apps/a"]"#);
    assert!(proposal(&input).is_err());
    bind_workspace(&mut input);
    let report = renovo::lockfile::cargo::graph::read_report(
        json!({"schema":1,"files":input["files"]})
            .to_string()
            .as_bytes(),
    )
    .unwrap();
    assert_eq!(report.workspace_binding_required, Some(true));
    assert_eq!(report.edges, 5);
    let patch = proposal(&input).unwrap();
    assert_eq!(
        patch["Cargo.lock"],
        proposal(&workspace()).unwrap()["Cargo.lock"]
    );
    assert_eq!(
        patch["Cargo.toml"],
        input["files"]["Cargo.toml"]
            .as_str()
            .unwrap()
            .replace("1.0.0", "1.0.1")
    );
    // tool is used only by beta, which is outside the default selection.
    let mut reselected = input.clone();
    reselected["files"]["Cargo.toml"] =
        with_defaults(workspace(), r#"["apps/b"]"#)["files"]["Cargo.toml"].take();
    assert!(proposal(&reselected).is_err());
    let mut changed = input.clone();
    changed["files"]["apps/b/Cargo.toml"] = format!(
        "{}\n",
        input["files"]["apps/b/Cargo.toml"].as_str().unwrap()
    )
    .into();
    assert!(proposal(&changed).is_err());
    let mut missing = input.clone();
    missing["files"]
        .as_object_mut()
        .unwrap()
        .remove("apps/b/Cargo.toml");
    bind_workspace(&mut missing);
    assert!(proposal(&missing).is_err());
    for approval in 0..input["trusted"].as_array().unwrap().len() {
        let mut partial = input.clone();
        partial["trusted"][approval]
            .as_object_mut()
            .unwrap()
            .remove("workspace_sha256");
        assert!(proposal(&partial).is_err());
    }
    transaction::commit(input, patch, "verify-cargo-update", "branch-cargo-update");
}

#[test]
fn default_members_require_a_distinct_literal_subset_after_expansion() {
    let mut excluded = with_defaults(excluded_workspace(r#"["apps/docs"]"#), r#"["apps/docs"]"#);
    bind_workspace(&mut excluded);
    assert!(proposal(&excluded).is_err());
    for selectors in [r#"["apps/b"]"#, r#"["apps/b","apps/a"]"#] {
        let mut valid = with_defaults(glob_workspace(), selectors);
        bind_workspace(&mut valid);
        assert!(proposal(&valid).is_ok());
    }
    for selectors in [
        "[]",
        "[3]",
        r#""apps/a""#,
        r#"["apps/*"]"#,
        r#"["."]"#,
        r#"["./apps/a"]"#,
        r#"["apps/A"]"#,
        r#"["apps/missing"]"#,
        r#"["apps/a","apps/a"]"#,
        r#"["apps/a","apps/b","apps/b"]"#,
    ] {
        let mut invalid = with_defaults(workspace(), selectors);
        bind_workspace(&mut invalid);
        assert!(proposal(&invalid).is_err(), "{selectors}");
    }
}

#[test]
fn single_split_direct_records_need_exact_qualified_edges_and_remain_read_only() {
    let manifest = format!("{MANIFEST}\n[dependencies]\nsupport = \"1.0.0\"\n");
    // Both versions remain reachable through independent edges even if
    // the local package takes the wrong one.
    let source = lock().replace(
        r#"["tool", "widget"]"#,
        r#"["support 1.0.0", "tool", "widget"]"#,
    );
    let report = verify(&manifest, &source).unwrap();
    assert_eq!((report.direct, report.transitive, report.edges), (3, 1, 5));
    for reference in [
        "support",
        "support 2.0.0",
        "support 3.0.0",
        "support  1.0.0",
    ] {
        assert!(verify(&manifest, &source.replacen("support 1.0.0", reference, 1)).is_err());
    }
    // tool has unchanged, independently approved outgoing edges. Even
    // this unrelated update must stay held while the graph is read-only.
    let mut input = request();
    input["files"]["Cargo.toml"] = manifest.into();
    input["files"]["Cargo.lock"] = source.into();
    input["trusted"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row["package"] == "tool");
    input["group"]["updates"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row["dep"]["name"] == "tool");
    assert_eq!(input["trusted"].as_array().unwrap().len(), 1);
    assert!(proposal(&input).is_err());
}

fn split_workspace() -> Value {
    let mut input = workspace();
    for (path, line) in [
        ("Cargo.toml", "support = \"1.0.0\""),
        ("apps/a/Cargo.toml", "support.workspace = true"),
    ] {
        input["files"][path] = format!("{}{line}\n", input["files"][path].as_str().unwrap()).into();
    }
    input["files"]["Cargo.lock"] = input["files"]["Cargo.lock"]
        .as_str()
        .unwrap()
        .replacen(
            r#"dependencies = ["widget"]"#,
            r#"dependencies = ["support 1.0.0", "widget"]"#,
            1,
        )
        .into();
    input
}

#[test]
fn split_workspace_binds_unique_targets_and_preserves_both_references() {
    let mut input = split_workspace();
    assert!(proposal(&input).is_err());
    let report = renovo::lockfile::cargo::graph::read_report(
        json!({"schema":1,"files":input["files"]})
            .to_string()
            .as_bytes(),
    )
    .unwrap();
    assert_eq!(report.workspace_binding_required, Some(true));
    bind_workspace(&mut input);
    let patch = proposal(&input).unwrap();
    let expected = proposal(&workspace()).unwrap();
    assert_eq!(
        patch["Cargo.toml"],
        format!(
            "{}support = \"1.0.0\"\n",
            expected["Cargo.toml"].as_str().unwrap()
        )
    );
    assert_eq!(
        patch["Cargo.lock"],
        expected["Cargo.lock"].as_str().unwrap().replacen(
            r#"dependencies = ["widget"]"#,
            r#"dependencies = ["support 1.0.0", "widget"]"#,
            1
        )
    );
    for index in 0..2 {
        let mut incomplete = input.clone();
        incomplete["trusted"][index]
            .as_object_mut()
            .unwrap()
            .remove("workspace_sha256");
        assert!(proposal(&incomplete).is_err());
        let mut swapped = input.clone();
        swapped["trusted"][index]["resolved_dependencies"] =
            input["trusted"][1 - index]["resolved_dependencies"].clone();
        assert!(proposal(&swapped).is_err());
    }
    transaction::commit(input, patch, "verify-cargo-update", "branch-cargo-update");
}

#[test]
fn reapproval_cannot_allow_incoming_edges_on_selected_workspace_targets() {
    let mut input = split_workspace();
    input["files"]["Cargo.lock"] = format!(
        "{}dependencies = [\"widget\"]\n",
        input["files"]["Cargo.lock"].as_str().unwrap()
    )
    .into();
    bind_workspace(&mut input);
    let report = renovo::lockfile::cargo::graph::read_report(
        json!({"schema":1,"files":input["files"]})
            .to_string()
            .as_bytes(),
    )
    .unwrap();
    assert_eq!(report.edges, 7);
    assert!(proposal(&input).is_err());
}

fn paired_workspace(first: &str, second: &str) -> Value {
    let mut input = workspace();
    input["files"]["apps/a/Cargo.toml"] = format!(
        r#"[package]
name = "alpha"
version = "1.0.0"

[target.'{first}'.dependencies]
widget.workspace = true

[target.'{second}'.dependencies]
widget = {{ workspace = true }}
"#
    )
    .into();
    input
}

#[test]
fn inherited_roles_share_one_lock_edge_with_full_binding() {
    let path = "apps/a/Cargo.toml";
    let expected = proposal(&workspace()).unwrap();
    let normal = "dependencies";
    let dev = "dev-dependencies";
    let build = "build-dependencies";
    for (left, right, other, development) in [
        (normal, build, dev, 1),
        (normal, dev, build, 2),
        (dev, build, normal, 2),
    ] {
        for (first, second) in [(left, right), (right, left)] {
            let mut input = workspace();
            let source = format!(
                "[package]\nname = \"alpha\"\nversion = \"1.0.0\"\n[{first}]\nwidget.workspace = true\n[{second}]\nwidget = {{ workspace = true }}\n"
            );
            input["files"][path] = source.clone().into();
            assert!(proposal(&input).is_err());
            bind_workspace(&mut input);
            let report = renovo::lockfile::cargo::graph::read_report(
                json!({"schema":1,"files":input["files"]})
                    .to_string()
                    .as_bytes(),
            )
            .unwrap();
            assert_eq!((report.development, report.edges), (development, 5));
            assert_eq!(report.workspace_binding_required, Some(true));
            assert_eq!(proposal(&input).unwrap(), expected);
            let mut incomplete = input.clone();
            incomplete["trusted"][0]
                .as_object_mut()
                .unwrap()
                .remove("workspace_sha256");
            assert!(proposal(&incomplete).is_err());
            let triple = format!("{source}[{other}]\nwidget.workspace = true\n");
            let mut all = input.clone();
            all["files"][path] = triple.clone().into();
            assert!(proposal(&all).is_err());
            bind_workspace(&mut all);
            assert_eq!(proposal(&all).unwrap(), expected);
            for (role, changed) in [
                (
                    first,
                    source.replace(
                        "widget.workspace = true",
                        "widget.workspace = true\nwidget.features = ['fast']",
                    ),
                ),
                (
                    second,
                    source.replace(
                        "workspace = true }",
                        "workspace = true, features = ['fast'] }",
                    ),
                ),
            ] {
                let mut altered = input.clone();
                altered["files"][path] = changed.into();
                assert!(proposal(&altered).is_err());
                bind_workspace(&mut altered);
                if other == build && role == dev {
                    assert_eq!(proposal(&altered).unwrap(), expected);
                } else {
                    assert!(proposal(&altered).is_err());
                }
            }
            for changed in [
                source.replace(
                    "widget.workspace = true",
                    "widget.workspace = true\nwidget.features = ['fast', 'fast']",
                ),
                source.replace("workspace = true }", "workspace = true, features = [] }"),
                format!("{triple}widget.features = ['fast']\n"),
                format!("{triple}[target.'cfg(unix)'.dependencies]\nwidget.workspace = true\n"),
                format!("{source}[target.'cfg(unix)'.dependencies]\nwidget.workspace = true\n"),
            ] {
                let mut altered = input.clone();
                altered["files"][path] = changed.into();
                bind_workspace(&mut altered);
                assert!(proposal(&altered).is_err());
            }
        }
    }
}

#[test]
fn opposite_plain_targets_share_one_bound_lock_edge_in_either_order() {
    let expected = proposal(&workspace()).unwrap();
    for (first, second) in [("cfg(unix)", "cfg(windows)"), ("cfg(windows)", "cfg(unix)")] {
        let mut input = paired_workspace(first, second);
        assert!(proposal(&input).is_err());
        bind_workspace(&mut input);
        let report = renovo::lockfile::cargo::graph::read_report(
            json!({"schema":1,"files":input["files"]})
                .to_string()
                .as_bytes(),
        )
        .unwrap();
        assert_eq!((report.target_specific, report.edges), (2, 5));
        assert_eq!(report.workspace_binding_required, Some(true));
        assert_eq!(proposal(&input).unwrap(), expected);
    }
}

#[test]
fn other_repeated_target_declarations_are_held_even_after_rebinding() {
    let input = paired_workspace("cfg(unix)", "cfg(windows)");
    let path = "apps/a/Cargo.toml";
    for (from, to) in [
        ("cfg(windows)", r#"cfg(target_os = "linux")"#),
        ("cfg(unix)", r#"cfg(target_arch = "wasm32")"#),
        ("cfg(unix)'.dependencies", "cfg(unix)'.build-dependencies"),
        (
            "cfg(windows)'.dependencies",
            "cfg(windows)'.dev-dependencies",
        ),
        ("workspace = true }", "workspace = true, optional = false }"),
        (
            "widget.workspace = true",
            "widget.workspace = true\nwidget.features = ['fast']",
        ),
        (
            "widget.workspace = true",
            "widget.workspace = true\n[dependencies]\nwidget.workspace = true",
        ),
        (
            "widget.workspace = true",
            "widget.workspace = true\n[target.'x86_64-unknown-linux-gnu'.dependencies]\nwidget.workspace = true",
        ),
    ] {
        let mut invalid = input.clone();
        invalid["files"][path] = input["files"][path]
            .as_str()
            .unwrap()
            .replace(from, to)
            .into();
        bind_workspace(&mut invalid);
        assert!(proposal(&invalid).is_err(), "{to}");
    }
}

#[test]
fn member_may_repeat_only_an_explicitly_disabled_workspace_default() {
    let mut input = workspace();
    let root = "Cargo.toml";
    let member = "apps/a/Cargo.toml";
    let source = input["files"][root].as_str().unwrap().replace(
        r#"widget = { version = "1.0.0" }"#,
        r#"widget = { version = "1.0.0", default-features = false }"#,
    );
    input["files"][root] = source.clone().into();
    input["files"][member] = format!(
        "{}widget.default-features = false\n",
        input["files"][member].as_str().unwrap()
    )
    .into();
    assert!(proposal(&input).is_err());
    bind_workspace(&mut input);
    let patch = proposal(&input).unwrap();
    assert_eq!(patch[root], source.replace("1.0.0", "1.0.1"));
    assert_eq!(
        patch["Cargo.lock"],
        proposal(&workspace()).unwrap()["Cargo.lock"]
    );
    for (file, from, to) in [
        (root, ", default-features = false", ""),
        (root, "default-features = false", "default-features = true"),
        (
            member,
            "default-features = false",
            "default-features = true",
        ),
        (
            member,
            "default-features = false",
            "default-features = 'false'",
        ),
    ] {
        let mut invalid = input.clone();
        invalid["files"][file] = input["files"][file]
            .as_str()
            .unwrap()
            .replace(from, to)
            .into();
        bind_workspace(&mut invalid);
        assert!(proposal(&invalid).is_err(), "{file} {to}");
    }
}

fn renamed_workspace() -> Value {
    let mut input = workspace();
    input["files"]["Cargo.toml"] = input["files"]["Cargo.toml"]
        .as_str()
        .unwrap()
        .replace("widget = {", r#"local_widget = { package = "widget","#)
        .into();
    for member in ["apps/a/Cargo.toml", "apps/b/Cargo.toml"] {
        input["files"][member] = input["files"][member]
            .as_str()
            .unwrap()
            .replace("widget", "local_widget")
            .into();
    }
    input
}

#[test]
fn workspace_rename_binds_local_inheritance_to_one_registry_identity() {
    let mut input = renamed_workspace();
    assert!(proposal(&input).is_err());
    bind_workspace(&mut input);
    let report = renovo::lockfile::cargo::graph::read_report(
        json!({"schema":1,"files":input["files"]})
            .to_string()
            .as_bytes(),
    )
    .unwrap();
    assert_eq!(report.workspace_binding_required, Some(true));
    assert_eq!((report.direct, report.edges), (2, 5));
    let patch = proposal(&input).unwrap();
    assert_eq!(
        patch["Cargo.toml"],
        input["files"]["Cargo.toml"]
            .as_str()
            .unwrap()
            .replace("1.0.0", "1.0.1")
    );
    assert_eq!(
        patch["Cargo.lock"],
        proposal(&workspace()).unwrap()["Cargo.lock"]
    );
    let mut wrong = input.clone();
    for row in wrong["trusted"].as_array_mut().unwrap() {
        if row["package"] == "widget" {
            row["package"] = "local_widget".into();
        }
    }
    assert!(proposal(&wrong).is_err());
    transaction::commit(input, patch, "verify-cargo-update", "branch-cargo-update");
}

#[test]
fn ambiguous_and_shadowed_workspace_aliases_cannot_be_reapproved() {
    let input = renamed_workspace();
    let root = "Cargo.toml";
    for (path, from, to) in [
        (root, "local_widget", "alpha"),
        (root, r#"package = "widget""#, r#"package = "tool""#),
        (root, r#"package = "widget""#, r#"package = "local_widget""#),
        (
            root,
            r#"package = "widget""#,
            r#"package = "widget", registry = "other""#,
        ),
        (
            root,
            r#"package = "widget""#,
            r#"package = "widget", path = "vendor""#,
        ),
        (
            root,
            "tool = \"1.0.0\"",
            r#"another = {package = "widget", version = "1.0.0"}"#,
        ),
        ("apps/a/Cargo.toml", "local_widget", "widget"),
        (
            "apps/b/Cargo.toml",
            "workspace = true }",
            "workspace = true, package = 'widget' }",
        ),
        ("Cargo.lock", r#"["widget"]"#, r#"["local_widget"]"#),
    ] {
        let mut invalid = input.clone();
        invalid["files"][path] = input["files"][path]
            .as_str()
            .unwrap()
            .replace(from, to)
            .into();
        assert_ne!(invalid, input);
        bind_workspace(&mut invalid);
        assert!(proposal(&invalid).is_err(), "{path} {to}");
    }
    for name in ["alpha", "local-widget"] {
        let mut shadowed = input.clone();
        shadowed["files"][root] = input["files"][root]
            .as_str()
            .unwrap()
            .replace(
                "tool = \"1.0.0\"",
                &format!(r#"{name} = {{package = "tool", version = "1.0.0"}}"#),
            )
            .into();
        shadowed["files"]["apps/b/Cargo.toml"] = input["files"]["apps/b/Cargo.toml"]
            .as_str()
            .unwrap()
            .replace("tool.workspace", &format!("{name}.workspace"))
            .into();
        bind_workspace(&mut shadowed);
        assert!(proposal(&shadowed).is_err());
    }
    let single = MANIFEST.replace("widget = {", r#"alias = { package = "widget","#);
    assert!(verify(&single, &lock()).is_err());
}

fn explicit_owner(owner: &str) -> Value {
    let mut input = workspace();
    let member = &mut input["files"]["apps/b/Cargo.toml"];
    *member = member
        .as_str()
        .unwrap()
        .replace("[package]", &format!("[package]\nworkspace = {owner}"))
        .into();
    input
}

#[test]
fn member_can_confirm_only_its_exact_reviewed_virtual_root() {
    let mut input = explicit_owner(r#""../..""#);
    assert!(proposal(&input).is_err());
    bind_workspace(&mut input);
    let expected = proposal(&workspace()).unwrap();
    assert_eq!(proposal(&input).unwrap(), expected);
    let mut stale = workspace();
    stale["trusted"] = input["trusted"].clone();
    assert!(proposal(&stale).is_err());
    for owner in [
        "true",
        "[]",
        r#""""#,
        r#"".""#,
        r#""..""#,
        r#""../../..""#,
        r#"".././..""#,
        r#""../../""#,
        r#""..//..""#,
        r#""../../other""#,
        r#""../a""#,
        r#""/../..""#,
        r#"'..\..'"#,
    ] {
        let mut wrong = explicit_owner(owner);
        bind_workspace(&mut wrong);
        assert!(proposal(&wrong).is_err(), "{owner}");
    }
    transaction::commit(
        input,
        expected,
        "verify-cargo-update",
        "branch-cargo-update",
    );
}

#[test]
fn explicit_owner_requires_a_regular_member_even_for_identical_blob_bytes() {
    use transaction::{baseline, cli, git};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let mut input = baseline(path, explicit_owner(r#""../..""#));
    bind_workspace(&mut input);
    let member = "apps/b/Cargo.toml";
    let id = git(path, &["rev-parse", &format!("HEAD:{member}")]);
    git(
        path,
        &["update-index", "--cacheinfo", "120000", id.trim(), member],
    );
    git(path, &["commit", "-qm", "nonregular member"]);
    input["revision"] = git(path, &["rev-parse", "HEAD"]).trim().into();
    let before = git(path, &["show-ref"]);
    assert!(
        cli(path, "verify-cargo-update", "weekly", &input)
            .status
            .success()
    );
    assert!(
        !cli(path, "branch-cargo-update", "weekly", &input)
            .status
            .success()
    );
    assert_eq!(git(path, &["show-ref"]), before);
}

fn package_only_workspace() -> Value {
    let mut input = workspace();
    let member = &mut input["files"]["apps/a/Cargo.toml"];
    *member = member
        .as_str()
        .unwrap()
        .split_once("[dependencies]")
        .unwrap()
        .0
        .into();
    let lock = &mut input["files"]["Cargo.lock"];
    *lock = lock
        .as_str()
        .unwrap()
        .replacen("dependencies = [\"widget\"]\n", "", 1)
        .into();
    input
}

#[test]
fn package_only_member_is_a_bound_root_even_when_it_is_the_sole_default() {
    let mut input = package_only_workspace();
    assert!(proposal(&input).is_err());
    bind_workspace(&mut input);
    let patch = proposal(&input).unwrap();
    let mut defaults = with_defaults(input.clone(), r#"["apps/a"]"#);
    assert!(proposal(&defaults).is_err());
    bind_workspace(&mut defaults);
    let changed = proposal(&defaults).unwrap();
    assert_eq!(changed["Cargo.lock"], patch["Cargo.lock"]);
    let report = renovo::lockfile::cargo::graph::read_report(
        json!({"schema":1,"files":defaults["files"]})
            .to_string()
            .as_bytes(),
    )
    .unwrap();
    assert_eq!(report.workspace_binding_required, Some(true));
    assert_eq!((report.direct, report.edges, report.transitive), (2, 4, 2));
    transaction::commit(
        defaults,
        changed,
        "verify-cargo-update",
        "branch-cargo-update",
    );
}

#[test]
fn package_only_member_must_still_match_the_manifest_and_lock_inventory() {
    let input = package_only_workspace();
    let member = "apps/a/Cargo.toml";
    let lock = input["files"]["Cargo.lock"].as_str().unwrap();
    let (_, beta) = lock.split_once("name = \"beta\"").unwrap();
    let mut missing = input.clone();
    missing["files"].as_object_mut().unwrap().remove(member);
    bind_workspace(&mut missing);
    assert!(proposal(&missing).is_err());
    for (path, value) in [
        (
            "Cargo.lock",
            format!("version = 4\n\n[[package]]\nname = \"beta\"{beta}"),
        ),
        (
            "Cargo.lock",
            workspace()["files"]["Cargo.lock"].as_str().unwrap().into(),
        ),
        ("Cargo.lock", lock.replacen("1.0.0", "1.0.1", 1)),
        (
            member,
            format!(
                "{}[dependencies]\n",
                input["files"][member].as_str().unwrap()
            ),
        ),
        (
            member,
            input["files"][member]
                .as_str()
                .unwrap()
                .replace("alpha", "beta"),
        ),
        // No remaining member consumes tool or widget.
        (
            "apps/b/Cargo.toml",
            "[package]\nname = \"beta\"\nversion = \"1.0.0\"\n".into(),
        ),
    ] {
        let mut changed = input.clone();
        changed["files"][path] = value.into();
        bind_workspace(&mut changed);
        assert!(proposal(&changed).is_err(), "{path}");
    }
}
