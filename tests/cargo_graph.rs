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
