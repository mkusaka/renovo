//! Exact actual uv local find-links pair. Native receipts identify only the
//! independently supplied archive bytes, not any hashless mirror record.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

fn sha(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}

fn request() -> Value {
    let capture: Value = serde_json::from_str(include_str!("support/uv_leaf_lock.json")).unwrap();
    let full: Value = serde_json::from_str(include_str!("support/pip_hash_set.json")).unwrap();
    let snapshots: Vec<_>=capture["cases"].as_array().unwrap().iter().map(|case|{
        let artifacts=&full["request"]["trusted"][0][case["side"].as_str().unwrap()];
        let trusted:Vec<_>=case["wheel_receipts"].as_array().unwrap().iter().map(|row|{
            let source=artifacts.as_array().unwrap().iter().find(|r| r["filename"]==row["filename"]).unwrap();
            json!({"filename":row["filename"],"sha256":row["sha256"],"size":row["size"],"data_base64":source["data_base64"]})
        }).collect();
        json!({"manifest":case["manifest"],"lock":case["lock"],
               "manifest_sha256":sha(case["manifest"].as_str().unwrap()),"lock_sha256":sha(case["lock"].as_str().unwrap()),"trusted":trusted})
    }).collect();
    json!({"schema":1,"authority":"../mirror","package":"renovo-example-leaf","current":"1.0.0","next":"1.1.0",
        "tool":{"version":"0.13.15","python_version":"3.12.16",
            "archive_sha256":"58264a947daa2a6da71cd7d63542c0cb3369e70aec905fa13d936d7c67c93b28",
            "binary_sha256":"47c768c92ed361f861eb2dad29f78737499b32cb5c4580cbac094fcba02d68b4"},
        "original":snapshots[0],"candidate":snapshots[1]})
}

fn cli(command: &str, input: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .args([command])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let written = child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(input).unwrap());
    let result = child.wait_with_output().unwrap();
    if let Err(err) = written {
        assert_eq!(err.kind(), std::io::ErrorKind::BrokenPipe);
        assert!(!result.status.success());
    }
    result
}

fn checked(request: &Value) -> Value {
    let out = cli("review-uv-leaf-lock-pair", request);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}

fn held(request: &Value) {
    let out = cli("review-uv-leaf-lock-pair", request);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        out.stderr,
        b"renovo: invalid or unsupported reviewed uv local leaf lock pair\n"
    );
}

fn replace_text(request: &mut Value, side: &str, field: &str, text: String) {
    let key = format!("{field}_sha256");
    request[side][key.as_str()] = sha(&text).into();
    request[side][field] = text.into();
}

#[test]
fn actual_local_pair_has_no_hash_or_size_bound_to_lock_and_no_publication() {
    let request = request();
    let order = |version: &str| {
        [
            "py3-none-any",
            "cp312-cp312-manylinux_2_17_x86_64",
            "cp312-cp312-win_amd64",
        ]
        .map(|tag| format!("renovo_example_leaf-{version}-{tag}.whl"))
    };
    assert_eq!(
        checked(&request),
        json!({
        "schema":1,"authority":"../mirror","root":"fixture-root","package":"renovo-example-leaf",
        "current":"1.0.0","next":"1.1.0","original_manifest_sha256":request["original"]["manifest_sha256"],
        "original_lock_sha256":request["original"]["lock_sha256"],"candidate_manifest_sha256":request["candidate"]["manifest_sha256"],
        "candidate_lock_sha256":request["candidate"]["lock_sha256"],"original_wheel_order":order("1.0.0"),
        "candidate_wheel_order":order("1.1.0"),"supplied_receipts_sha256_verified":6,
        "lock_hashes_bound":0,"lock_sizes_bound":0,"consistent":true,"tool_receipt_bound":true,
        "lock_hash_bound":false,"runtime_verified":false,"portable":false,"source_verified":false,
        "archive_metadata_verified":false,"artifact_verified":false,"publication_authorized":false})
    );
    // Distinct old single-source inspector stays available.
    for side in ["original", "candidate"] {
        let old = json!({"schema":1,"manifest":request[side]["manifest"],"lock":request[side]["lock"],"trusted":request[side]["trusted"]});
        let report = cli("inspect-uv-leaf-lock", &old);
        assert!(report.status.success());
        assert_eq!(
            serde_json::from_slice::<Value>(&report.stdout).unwrap()["lock_hash_bound"],
            false
        );
    }
    let other = cli("review-uv-https-leaf-lock-pair", &request);
    assert_eq!(other.status.code(), Some(1));
    assert!(other.stdout.is_empty());
}

#[test]
fn local_pair_requires_exact_scope_complete_distinct_receipts_and_tool_pin() {
    let request = request();
    for (pointer, value) in [
        ("/schema", json!(2)),
        ("/authority", json!("../other")),
        (
            "/authority",
            json!("https://wheels.example.invalid:18443/simple"),
        ),
        ("/package", json!("other")),
        ("/current", json!("1.1.0")),
        ("/next", json!("1.0.0")),
        ("/tool/version", json!("0.13.16")),
        ("/tool/archive_sha256", json!("0".repeat(64))),
        ("/original/manifest_sha256", json!("0".repeat(64))),
        ("/candidate/lock_sha256", json!("0".repeat(64))),
        ("/candidate/trusted/0/sha256", json!("0".repeat(64))),
        ("/candidate/trusted/0/size", json!(1)),
        ("/candidate/trusted/0/data_base64", json!("UEsDBAA=")),
        ("/candidate/trusted/0", json!([])),
    ] {
        let mut bad = request.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        held(&bad);
    }
    let mut missing = request.clone();
    missing["candidate"]["trusted"]
        .as_array_mut()
        .unwrap()
        .pop();
    held(&missing);
    let mut duplicate = request.clone();
    duplicate["candidate"]["trusted"][1] = duplicate["candidate"]["trusted"][0].clone();
    held(&duplicate);
    let mut reused = request.clone();
    for field in ["data_base64", "sha256", "size"] {
        reused["candidate"]["trusted"][0][field] = request["original"]["trusted"][0][field].clone();
    }
    // Both individual byte receipts would be valid in isolation, but
    // distinct before/after release receipts cannot reuse a digest.
    held(&reused);
    let mut index = request.clone();
    index["index"] = json!({"html":"extra"});
    held(&index);
}

#[test]
fn local_pair_rewrites_only_borrowed_selected_spans_and_same_wheel_tag_roster() {
    let request = request();
    for field in ["manifest", "lock"] {
        let mut bad = request.clone();
        replace_text(
            &mut bad,
            "candidate",
            field,
            format!(
                "# unrelated candidate-only line\n{}",
                request["candidate"][field].as_str().unwrap()
            ),
        );
        held(&bad);
    }
    let mut preserved = request.clone();
    for side in ["original", "candidate"] {
        for field in ["manifest", "lock"] {
            replace_text(
                &mut preserved,
                side,
                field,
                format!(
                    "# unchanged harmless line\n{}",
                    request[side][field].as_str().unwrap()
                ),
            );
        }
    }
    assert_eq!(checked(&preserved)["lock_hash_bound"], false);
    let mut stale = request.clone();
    replace_text(
        &mut stale,
        "candidate",
        "lock",
        request["original"]["lock"].as_str().unwrap().into(),
    );
    held(&stale);
    let raw = request["candidate"]["lock"].as_str().unwrap();
    for changed in [
        raw.replacen("../mirror", "../other", 1),
        raw.replacen("path = \"", "url = \"", 1),
        raw.replacen(
            "\" },\n    { path",
            "\", hash = \"sha256:abc\" },\n    { path",
            1,
        ),
        raw.replacen("renovo-example-leaf", "other-package", 1),
    ] {
        let mut bad = request.clone();
        replace_text(&mut bad, "candidate", "lock", changed);
        held(&bad);
    }
    let mut tags = request.clone();
    let old = "renovo_example_leaf-1.1.0-cp312-cp312-win_amd64.whl";
    let new = "renovo_example_leaf-1.1.0-cp312-cp312-win_arm64.whl";
    replace_text(&mut tags, "candidate", "lock", raw.replace(old, new));
    let row = tags["candidate"]["trusted"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r["filename"] == old)
        .unwrap();
    row["filename"] = new.into();
    // The caller-supplied filename roster is coherent but no longer the
    // same tag sequence as the original; both sides cannot be paired.
    held(&tags);
}
