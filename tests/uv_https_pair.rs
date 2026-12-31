//! Fixed actual private HTTPS PEP503 uv lock capture. Hash-bound supplied
//! byte identity is distinct from registry/metadata/runtime authenticity.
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
    let capture: Value =
        serde_json::from_str(include_str!("support/uv_https_leaf_lock.json")).unwrap();
    let full: Value = serde_json::from_str(include_str!("support/pip_hash_set.json")).unwrap();
    let snapshots: Vec<_> = capture["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|case| {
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
                        .find(|r| r["filename"] == row["filename"])
                        .unwrap();
                    json!({"filename":row["filename"],"sha256":row["sha256"],"size":row["size"],
                   "data_base64":source["data_base64"]})
                })
                .collect();
            json!({"manifest":case["manifest"],"lock":case["lock"],
               "manifest_sha256":sha(case["manifest"].as_str().unwrap()),
               "lock_sha256":sha(case["lock"].as_str().unwrap()),"trusted":trusted})
        })
        .collect();
    json!({
        "schema":1,"authority":capture["authority"],"package":"renovo-example-leaf","current":"1.0.0","next":"1.1.0",
        "tool":{"version":"0.13.15","python_version":"3.12.16",
            "archive_sha256":"58264a947daa2a6da71cd7d63542c0cb3369e70aec905fa13d936d7c67c93b28",
            "binary_sha256":capture["uv_binary_sha256"]},
        "index":{"package_url":"https://wheels.example.invalid:18443/simple/renovo-example-leaf/",
            "html":capture["index"],"sha256":capture["index_sha256"]},
        "original":snapshots[0],"candidate":snapshots[1]
    })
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
    // A malformed object can be rejected by the typed decoder before
    // the entire longer input is consumed. Do not treat that expected
    // early child exit as a test harness failure.
    if let Err(err) = written {
        assert_eq!(err.kind(), std::io::ErrorKind::BrokenPipe);
        assert!(!result.status.success());
    }
    result
}

fn checked(request: &Value) -> Value {
    let out = cli("review-uv-https-leaf-lock-pair", request);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}

fn held(request: &Value) {
    let out = cli("review-uv-https-leaf-lock-pair", request);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        out.stderr,
        b"renovo: invalid or unsupported reviewed uv HTTPS leaf lock pair\n"
    );
}

fn replace_text(request: &mut Value, side: &str, field: &str, text: String) {
    let key = format!("{field}_sha256");
    request[side][key.as_str()] = sha(&text).into();
    request[side][field] = text.into();
}

fn replace_index(request: &mut Value, text: String) {
    request["index"]["sha256"] = sha(&text).into();
    request["index"]["html"] = text.into();
}

#[test]
fn actual_old_new_https_lock_and_six_complete_receipts_are_hash_bound_read_only() {
    let request = request();
    let old = request["original"]["trusted"].as_array().unwrap();
    let new = request["candidate"]["trusted"].as_array().unwrap();
    let filenames = |rows: &[Value]| {
        rows.iter()
            .map(|row| row["filename"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        checked(&request),
        json!({
            "schema":1,"authority":request["authority"],"root":"fixture-root","package":"renovo-example-leaf",
            "current":"1.0.0","next":"1.1.0","index_sha256":request["index"]["sha256"],"index_wheels":6,
            "original_manifest_sha256":request["original"]["manifest_sha256"],"original_lock_sha256":request["original"]["lock_sha256"],
            "candidate_manifest_sha256":request["candidate"]["manifest_sha256"],"candidate_lock_sha256":request["candidate"]["lock_sha256"],
            "original_wheel_order":filenames(old),"candidate_wheel_order":filenames(new),
            "supplied_receipts_sha256_verified":6,"lock_hashes_bound":6,"lock_sizes_bound":0,
            "consistent":true,"tool_receipt_bound":true,"lock_hash_bound":true,"runtime_verified":false,
            "portable":false,"source_verified":false,"archive_metadata_verified":false,"artifact_verified":false,"publication_authorized":false
        })
    );
    for side in ["original", "candidate"] {
        let old_scope = json!({"schema":1,"manifest":request[side]["manifest"],"lock":request[side]["lock"],"trusted":request[side]["trusted"]});
        let out = cli("inspect-uv-leaf-lock", &old_scope);
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
    }
}

#[test]
fn wrong_authority_tool_pin_archive_receipts_schema_and_digests_hold() {
    let request = request();
    for (key, value) in [
        ("/schema", json!(2)),
        ("/authority", json!("https://wheels.example.invalid/simple")),
        (
            "/authority",
            json!("http://wheels.example.invalid:18443/simple"),
        ),
        (
            "/authority",
            json!("https://wheels.example.invalid:18443/simple/"),
        ),
        (
            "/authority",
            json!("https://wheels.example.invalid:18444/simple"),
        ),
        (
            "/authority",
            json!("https://other.example.invalid:18443/simple"),
        ),
        ("/package", json!("other")),
        ("/current", json!("1.1.0")),
        ("/next", json!("1.0.0")),
        ("/tool/version", json!("0.13.16")),
        ("/tool/python_version", json!("3.12.15")),
        ("/tool/archive_sha256", json!("0".repeat(64))),
        ("/tool/binary_sha256", json!("0".repeat(64))),
        (
            "/index/package_url",
            json!("https://wheels.example.invalid:18443/simple/other/"),
        ),
        ("/index/sha256", json!("0".repeat(64))),
        ("/original/manifest_sha256", json!("0".repeat(64))),
        ("/candidate/lock_sha256", json!("0".repeat(64))),
        ("/candidate/trusted/0/sha256", json!("0".repeat(64))),
        ("/candidate/trusted/0/size", json!(1)),
        ("/candidate/trusted/0/data_base64", json!("UEsDBAA=")),
        ("/candidate/trusted/0/filename", json!("other.whl")),
        ("/candidate/trusted/0", json!([])),
        ("/tool", json!([])),
        ("/original", json!([])),
    ] {
        let mut bad = request.clone();
        *bad.pointer_mut(key).unwrap() = value;
        held(&bad);
    }
    let mut wrong = request.clone();
    wrong["candidate"]["trusted"][0]["data_base64"] =
        request["original"]["trusted"][0]["data_base64"].clone();
    wrong["candidate"]["trusted"][0]["size"] = request["original"]["trusted"][0]["size"].clone();
    held(&wrong);
    let mut missing = request.clone();
    missing["candidate"]["trusted"]
        .as_array_mut()
        .unwrap()
        .pop();
    held(&missing);
    let mut duplicate = request.clone();
    duplicate["candidate"]["trusted"][1] = duplicate["candidate"]["trusted"][0].clone();
    held(&duplicate);
}

#[test]
fn exact_ordered_index_roster_and_hash_url_binding_are_required() {
    let request = request();
    let index = request["index"]["html"].as_str().unwrap();
    let first = index.lines().find(|line| line.starts_with("<a ")).unwrap();
    let hash = request["original"]["trusted"][0]["sha256"]
        .as_str()
        .unwrap();
    for changed in [
        index.replacen(first,&format!("{first}\n{first}"),1),
        index.replacen(&format!("{first}\n"),"",1),
        index.replacen(hash,&"a".repeat(64),1),
        index.replacen(":18443/packages/",":18444/packages/",1),
        index.replacen("#sha256=","#sha512=",1),
        index.replace("</body></html>",&format!(
            "<a href=\"https://wheels.example.invalid:18443/packages/zzz.whl#sha256={}\">zzz.whl</a>\n</body></html>","a".repeat(64))),
    ] {
        let mut bad=request.clone();replace_index(&mut bad,changed);held(&bad);
    }
}

#[test]
fn exact_byte_reconstruction_preserves_nonselected_project_metadata_and_wheel_tags() {
    let request = request();
    for field in ["manifest", "lock"] {
        let mut bad = request.clone();
        replace_text(
            &mut bad,
            "candidate",
            field,
            format!(
                "# unrelated candidate line\n{}",
                request["candidate"][field].as_str().unwrap()
            ),
        );
        held(&bad);
    }
    let mut stale = request.clone();
    replace_text(
        &mut stale,
        "candidate",
        "lock",
        request["original"]["lock"].as_str().unwrap().to_owned(),
    );
    held(&stale);
    let lock = request["candidate"]["lock"].as_str().unwrap();
    let digest = request["candidate"]["trusted"][0]["sha256"]
        .as_str()
        .unwrap();
    for changed in [
        lock.replacen(digest, &"a".repeat(64), 1),
        lock.replacen(":18443/packages/", ":18444/packages/", 1),
        lock.replacen("hash = \"sha256:", "hash = \"sha512:", 1),
        lock.replacen("\" },\n    { url", "\", size = 922 },\n    { url", 1),
        lock.replacen(
            "-cp312-cp312-win_amd64.whl",
            "-cp312-cp312-win_arm64.whl",
            1,
        ),
        lock.replacen("fixture-root", "other-root", 1),
    ] {
        let mut bad = request.clone();
        replace_text(&mut bad, "candidate", "lock", changed);
        held(&bad);
    }
    let mut unrelated = request.clone();
    let manifest = request["candidate"]["manifest"]
        .as_str()
        .unwrap()
        .replace("0.1.0", "0.2.0");
    replace_text(&mut unrelated, "candidate", "manifest", manifest);
    let changed = lock.replace("0.1.0", "0.2.0");
    replace_text(&mut unrelated, "candidate", "lock", changed);
    held(&unrelated);
}

#[test]
fn coherent_independent_candidate_roster_changes_still_require_same_tags_and_distinct_digests() {
    let request = request();
    let mut tags = request.clone();
    let old = "renovo_example_leaf-1.1.0-cp312-cp312-win_amd64.whl";
    let new = "renovo_example_leaf-1.1.0-cp312-cp312-win_arm64.whl";
    replace_text(
        &mut tags,
        "candidate",
        "lock",
        request["candidate"]["lock"]
            .as_str()
            .unwrap()
            .replace(old, new),
    );
    replace_index(
        &mut tags,
        request["index"]["html"].as_str().unwrap().replace(old, new),
    );
    let row = tags["candidate"]["trusted"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r["filename"] == old)
        .unwrap();
    row["filename"] = new.into();
    held(&tags);
    let mut reused = request.clone();
    let previous = request["original"]["trusted"][0]["sha256"]
        .as_str()
        .unwrap();
    let next = request["candidate"]["trusted"][0]["sha256"]
        .as_str()
        .unwrap();
    for field in ["data_base64", "sha256", "size"] {
        reused["candidate"]["trusted"][0][field] = request["original"]["trusted"][0][field].clone();
    }
    replace_text(
        &mut reused,
        "candidate",
        "lock",
        request["candidate"]["lock"]
            .as_str()
            .unwrap()
            .replace(next, previous),
    );
    replace_index(
        &mut reused,
        request["index"]["html"]
            .as_str()
            .unwrap()
            .replace(next, previous),
    );
    // Caller identities/complete receipts/index/lock are individually
    // coherent but cross-version duplicate digest is not admitted.
    held(&reused);
}

#[test]
fn unchanged_unrelated_comment_bytes_are_preserved_not_canonicalized() {
    let request = request();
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
    assert_eq!(checked(&preserved)["lock_hash_bound"], true);
}
