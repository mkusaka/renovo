//! Read-only native inspection of the exact offline uv 0.13.15 synthetic
//! leaf records. The lock itself carries no artifact hash; no publication.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

fn capture() -> Value {
    serde_json::from_str(include_str!("support/uv_leaf_lock.json")).unwrap()
}

fn request(case: &Value) -> Value {
    let full: Value = serde_json::from_str(include_str!("support/pip_hash_set.json")).unwrap();
    let artifacts = &full["request"]["trusted"][0][case["side"].as_str().unwrap()];
    let trusted: Vec<_> = case["wheel_receipts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            let source = artifacts
                .as_array()
                .unwrap()
                .iter()
                .find(|source| source["filename"] == row["filename"])
                .unwrap();
            json!({"filename":row["filename"],"sha256":row["sha256"],"size":row["size"],
               "data_base64":source["data_base64"]})
        })
        .collect();
    json!({"schema":1,"manifest":case["manifest"],"lock":case["lock"],"trusted":trusted})
}

fn cli(input: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .args(["inspect-uv-leaf-lock"])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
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

fn checked(input: &Value) -> Value {
    let result = cli(input);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.stderr.is_empty());
    serde_json::from_slice(&result.stdout).unwrap()
}

fn held(input: &Value) {
    let result = cli(input);
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
    assert_eq!(
        result.stderr,
        b"renovo: invalid or unsupported uv local leaf lock\n"
    );
}

fn sha(value: &Value) -> String {
    format!("{:x}", Sha256::digest(value.as_str().unwrap().as_bytes()))
}

#[test]
fn actual_old_and_new_virtual_leaf_receipts_match_without_lock_hash_or_authority() {
    for (case, value) in capture()["cases"]
        .as_array()
        .unwrap()
        .iter()
        .zip(["1.0.0", "1.1.0"])
    {
        let input = request(case);
        let report = checked(&input);
        let wheel = |tags| format!("renovo_example_leaf-{value}-{tags}.whl");
        assert_eq!(
            report,
            json!({
                "schema":1,"root":"fixture-root","package":"renovo-example-leaf","version":value,
                "manifest_sha256":sha(&input["manifest"]),"lock_sha256":sha(&input["lock"]),
                "wheels":3,"lock_wheel_order":[wheel("py3-none-any"),
                    wheel("cp312-cp312-manylinux_2_17_x86_64"),wheel("cp312-cp312-win_amd64")],
                "supplied_receipts_sha256_verified":3,"consistent":true,
                "lock_hash_bound":false,"portable":false,"source_verified":false,"artifact_verified":false
            })
        );
    }
}

#[test]
fn stale_manifest_or_root_metadata_cannot_borrow_an_old_lock_receipt() {
    let capture = capture();
    let old = request(&capture["cases"][0]);
    let new = request(&capture["cases"][1]);
    let mut stale = old.clone();
    stale["manifest"] = new["manifest"].clone();
    held(&stale);
    let mut stale = new.clone();
    stale["lock"] = old["lock"].clone();
    held(&stale);
    for replacement in [
        (
            "requires-python = \"==3.12.*\"",
            "requires-python = \"==3.11.*\"",
        ),
        ("specifier = \"==1.0.0\"", "specifier = \"==1.1.0\""),
        (
            "source = { virtual = \".\" }",
            "source = { editable = \".\" }",
        ),
        ("name = \"fixture-root\"", "name = \"other-root\""),
        ("version = \"0.1.0\"", "version = \"0.2.0\""),
        (
            "{ name = \"renovo-example-leaf\" }",
            "{ name = \"renovo-example-leaf\", marker = \"python_version > '3.11'\" }",
        ),
    ] {
        let mut bad = old.clone();
        bad["lock"] = old["lock"]
            .as_str()
            .unwrap()
            .replacen(replacement.0, replacement.1, 1)
            .into();
        held(&bad);
    }
}

#[test]
fn source_or_extra_graph_and_unbound_wheel_records_are_held() {
    let capture = capture();
    let old = request(&capture["cases"][0]);
    for replacement in [
        ("revision = 5", "revision = 4"),
        ("version = 1", "version = 2"),
        (
            "source = { registry = \"../mirror\" }",
            "source = { registry = \"/private/mirror\" }",
        ),
        (
            "source = { registry = \"../mirror\" }",
            "source = { registry = \"https://pypi.org/simple\" }",
        ),
        (
            "source = { registry = \"../mirror\" }",
            "source = { path = \"../mirror\" }",
        ),
        (
            "name = \"renovo-example-leaf\"\nversion",
            "name = \"fixture-root\"\nversion",
        ),
        ("version = \"1.0.0\"\nsource", "version = \"1.1.0\"\nsource"),
        (
            "{ path = \"renovo_example_leaf-1.0.0-py3-none-any.whl\" }",
            "{ path = \"renovo_example_leaf-1.0.0-py3-none-any.whl\", hash = \"sha256:other\" }",
        ),
        (
            "renovo_example_leaf-1.0.0-py3-none-any.whl",
            "../renovo_example_leaf-1.0.0-py3-none-any.whl",
        ),
        (
            "renovo_example_leaf-1.0.0-py3-none-any.whl",
            "renovo_example_leaf-1.0.0-py3-none-any.extra",
        ),
        (
            "renovo_example_leaf-1.0.0-py3-none-any.whl",
            "renovo_example_leaf-1.0.0-cp312-cp312-win_amd64.whl",
        ),
    ] {
        let mut bad = old.clone();
        bad["lock"] = old["lock"]
            .as_str()
            .unwrap()
            .replacen(replacement.0, replacement.1, 1)
            .into();
        held(&bad);
    }
    let mut bad = old.clone();
    bad["lock"] = format!(
        "{}\n[[package]]\nname = \"extra\"\nversion = \"1.0.0\"\nsource = {{ virtual = \".\" }}\n",
        old["lock"].as_str().unwrap()
    )
    .into();
    held(&bad);
    for replacement in [
        (
            "requires-python = \">=3.12,<3.13\"",
            "requires-python = \">=3.11,<3.13\"",
        ),
        ("renovo-example-leaf==1.0.0", "Renovo.Example__Leaf==1.0.0"),
        ("renovo-example-leaf==1.0.0", "renovo-example-leaf>=1.0.0"),
        ("package = false", "package = true"),
        (
            "package = false",
            "package = false\n[tool.uv.workspace]\nmembers = []",
        ),
        (
            "[tool.uv]",
            "[project.optional-dependencies]\nextra = []\n[tool.uv]",
        ),
    ] {
        let mut bad = old.clone();
        bad["manifest"] = old["manifest"]
            .as_str()
            .unwrap()
            .replacen(replacement.0, replacement.1, 1)
            .into();
        held(&bad);
    }
}

#[test]
fn complete_supplied_archive_byte_receipts_are_required_without_claiming_mirror_authenticity() {
    let capture = capture();
    let old = request(&capture["cases"][0]);
    for (pointer, value) in [
        ("/schema", json!(2)),
        ("/trusted/0/data_base64", json!("UEsDBA==")),
        ("/trusted/0/sha256", json!("0".repeat(64))),
        ("/trusted/0/size", json!(900)),
        ("/trusted/0/filename", json!("unreviewed.whl")),
        ("/trusted/0", json!(["filename", "digest", 1, "bytes"])),
    ] {
        let mut bad = old.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        held(&bad);
    }
    let mut bad = old.clone();
    bad["trusted"].as_array_mut().unwrap().pop();
    held(&bad);
    let mut bad = old.clone();
    bad["trusted"][1] = bad["trusted"][0].clone();
    held(&bad);
    let mut bad = old.clone();
    bad["trusted"][0]["artifact_verified"] = true.into();
    held(&bad);
}
