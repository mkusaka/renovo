//! Inspection never constructs a manifest update, branch request or patch.
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn request(spec: &str) -> Result<Value> {
    let mut lock: Value = serde_json::from_str(include_str!("../fixtures/npm/base.json"))?;
    lock["packages"][""]["dependencies"]["picocolors"] = json!(spec);
    Ok(json!({
        "schema":1,"package":"picocolors",
        "manifest":lock["packages"][""].to_string(),"lock":lock.to_string(),
        "releases":["1.1.0","1.1.1"]
    }))
}

fn inspect(query: &Value) -> Result<Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_renovo"));
    command
        .arg("inspect-npm-lock")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    let mut child = command.spawn()?;
    child
        .stdin
        .take()
        .ok_or("missing pipe")?
        .write_all(&serde_json::to_vec(query)?)?;
    Ok(child.wait_with_output()?)
}

#[test]
fn root_lock_with_unchanged_manifest_only_reports_candidate() -> Result<()> {
    for prefix in ["^", "~"] {
        let mut query = request(&format!("{prefix}1.1.0"))?;
        for target in [Some("1.1.1"), None] {
            let output = inspect(&query)?;
            assert!(output.status.success() && output.stderr.is_empty());
            assert_eq!(
                serde_json::from_slice::<Value>(&output.stdout)?,
                json!({
                    "schema":1,"locked":"1.1.0","candidate":target,"lock_only":target.is_some()
                })
            );
            query["releases"] = json!(["1.1.0"]);
        }
    }
    Ok(())
}

#[test]
fn rejects_untrusted_graph_and_ambiguous_selection_without_echo() -> Result<()> {
    let template = request("~1.1.0")?;
    let mut invalid = vec![request("1.1.0")?, request("~1.1")?];
    for (key, value) in [
        ("schema", json!(2)),
        ("package", json!("private-marker")),
        ("locked_only", json!("private-marker")),
        ("lock", json!("private-marker")),
        ("releases", json!([])),
        ("releases", json!(["1.1.1"])),
        ("releases", json!(["1.1.0", "1.2.0"])),
        ("releases", json!(["1.1.0", "1.1.1-beta"])),
        ("releases", json!(["1.1.0", "1.1.1+private-marker"])),
        ("releases", json!(["1.1.0", "1.1.0"])),
        ("releases", json!(["1.1.1", "1.1.0"])),
    ] {
        let mut query = template.clone();
        query[key] = value;
        invalid.push(query);
    }
    for query in invalid {
        let output = inspect(&query)?;
        assert!(!output.status.success() && output.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&output.stderr).contains("private-marker"));
    }
    Ok(())
}
