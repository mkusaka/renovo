//! Exact actual synthetic private HTTPS Helm pair capture. The new
//! independent review validates receipt bytes and ordered lock digest,
//! but does not authorize publication or authenticate registry metadata.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

fn fixture() -> Value {
    serde_json::from_str(include_str!("support/helm_https_pair.json")).unwrap()
}

fn cli(command: &str, request: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .args([command])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(request).unwrap())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn checked(request: &Value) -> Value {
    let out = cli("review-helm-chart-lock-pair", request);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    serde_json::from_slice(&out.stdout).unwrap()
}

fn held(request: &Value) {
    let out = cli("review-helm-chart-lock-pair", request);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        out.stderr,
        b"renovo: invalid or unsupported reviewed Helm Chart.lock pair\n"
    );
}

fn sha(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}

fn claimed_lock_digest(text: &Value) -> String {
    text.as_str()
        .unwrap()
        .lines()
        .find_map(|line| line.strip_prefix("digest: "))
        .unwrap()
        .to_owned()
}

fn replace_text(request: &mut Value, side: &str, field: &str, body: String) {
    request[side][format!("{field}_sha256")] = sha(&body).into();
    request[side][field] = body.into();
}

#[test]
fn actual_explicit_https_port_pair_and_full_archive_roster_are_verified_read_only() {
    let request = fixture();
    let report = checked(&request);
    assert_eq!(
        report,
        json!({
            "schema":1,"authority":"https://charts.example.invalid:18443/stable",
            "index_sha256":request["index"]["sha256"],
            "original_chart_sha256":request["original"]["chart_sha256"],
            "original_lock_sha256":request["original"]["lock_sha256"],
            "candidate_chart_sha256":request["candidate"]["chart_sha256"],
            "candidate_lock_sha256":request["candidate"]["lock_sha256"],
            "original_dependency_digest":claimed_lock_digest(&request["original"]["lock"]),
            "candidate_dependency_digest":claimed_lock_digest(&request["candidate"]["lock"]),
            "dependencies":2,"updates":1,"index_releases":3,"supplied_archive_receipts_sha256_verified":4,
            "consistent":true,"tool_receipt_bound":true,"runtime_verified":false,"source_verified":false,
            "archive_metadata_verified":false,"artifact_verified":false,"publication_authorized":false
        })
    );
    let existing =
        json!({"schema":1,"chart":request["original"]["chart"],"lock":request["original"]["lock"]});
    let out = cli("inspect-helm-chart-lock", &existing);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
}

#[test]
fn metadata_source_and_tool_attestations_cannot_override_exact_hash_and_authority() {
    let request = fixture();
    for (pointer, value) in [
        ("/schema", json!(2)),
        ("/authority", json!("https://charts.example.invalid/stable")),
        (
            "/authority",
            json!("https://other.example.invalid:18443/stable"),
        ),
        (
            "/index/repository",
            json!("https://charts.example.invalid:18444/stable"),
        ),
        ("/index/sha256", json!("0".repeat(64))),
        ("/tool/version", json!("3.19.1")),
        ("/tool/binary_sha256", json!("0".repeat(64))),
        ("/tool/archive_sha256", json!("0".repeat(64))),
        ("/original/chart_sha256", json!("0".repeat(64))),
        ("/candidate/lock_sha256", json!("0".repeat(64))),
        ("/trusted/0/new/sha256", json!("0".repeat(64))),
        ("/trusted/0/new/size", json!(1)),
        ("/trusted/0/new/tgz_base64", json!("H4sIAAAA")),
        ("/trusted/0/new/chart_name", json!("other")),
        ("/trusted/0/new/version", json!("1.0.0")),
        (
            "/trusted/0/new/repository",
            json!("https://other.example.invalid:18443/stable"),
        ),
        (
            "/trusted/0/new/archive_url",
            json!("https://charts.example.invalid:18444/stable/fixture-a-1.1.0.tgz"),
        ),
        ("/trusted/0/new/metadata_leaf_attested", json!(false)),
        ("/trusted/0/new", json!([])),
        ("/tool", json!(["3.19.0", "hash", "hash"])),
        ("/updates/0/next", json!("1.2.0")),
        ("/updates/0/current", json!("0.9.0")),
    ] {
        let mut bad = request.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        held(&bad);
    }
    let mut wrong_version = request.clone();
    wrong_version["trusted"][0]["new"]["tgz_base64"] =
        wrong_version["trusted"][0]["old"]["tgz_base64"].clone();
    wrong_version["trusted"][0]["new"]["size"] = wrong_version["trusted"][0]["old"]["size"].clone();
    // The approved new index/receipt digest has not changed.
    held(&wrong_version);
}

#[test]
fn complete_index_and_receipt_roster_must_not_have_omitted_or_unreviewed_records() {
    let request = fixture();
    let mut missing = request.clone();
    missing["trusted"].as_array_mut().unwrap().pop();
    held(&missing);
    let mut duplicate = request.clone();
    duplicate["trusted"][1] = duplicate["trusted"][0].clone();
    held(&duplicate);
    let mut duplicate = request.clone();
    let update = duplicate["updates"][0].clone();
    duplicate["updates"].as_array_mut().unwrap().push(update);
    held(&duplicate);
    let mut none = request.clone();
    none["updates"] = json!([]);
    held(&none);
    let mut bad = request.clone();
    let text=request["index"]["text"].as_str().unwrap().replace(
        "generated: ",
        "  fixture-unreviewed:\n  - apiVersion: v2\n    name: fixture-unreviewed\n    version: 1.0.0\n    urls:\n    - https://charts.example.invalid:18443/stable/fixture-unreviewed-1.0.0.tgz\n    digest: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n    created: \"2022-01-20T17:48:47Z\"\ngenerated: ");
    bad["index"]["sha256"] = sha(&text).into();
    bad["index"]["text"] = text.into();
    held(&bad);
    for replacement in [
        (
            "    version: 1.1.0",
            "    version: 1.1.0\n    version: 1.1.0",
        ),
        (
            "https://charts.example.invalid:18443/stable/fixture-a-1.1.0.tgz",
            "https://charts.example.invalid:18444/stable/fixture-a-1.1.0.tgz",
        ),
    ] {
        let mut bad = request.clone();
        let text =
            request["index"]["text"]
                .as_str()
                .unwrap()
                .replacen(replacement.0, replacement.1, 1);
        bad["index"]["sha256"] = sha(&text).into();
        bad["index"]["text"] = text.into();
        held(&bad);
    }
}

#[test]
fn exact_nonselected_bytes_and_stale_pair_held_even_with_recomputed_file_sha() {
    let request = fixture();
    for field in ["chart", "lock"] {
        let mut bad = request.clone();
        let text = format!(
            "# unrelated candidate line\n{}",
            request["candidate"][field].as_str().unwrap()
        );
        replace_text(&mut bad, "candidate", field, text);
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
    let mut root = request.clone();
    let changed = request["candidate"]["chart"]
        .as_str()
        .unwrap()
        .replace("name: fixture-root", "name: other-root");
    replace_text(&mut root, "candidate", "chart", changed);
    held(&root);
    // The valid caller-provided generated annotation is the one
    // deliberately non-hashed/replaced raw field. No timestamp is invented.
    let mut generated = request.clone();
    let text = request["candidate"]["lock"].as_str().unwrap();
    let old = text
        .lines()
        .find(|line| line.starts_with("generated: "))
        .unwrap();
    let changed = text.replace(old, "generated: \"2024-02-29T00:00:00Z\"");
    replace_text(&mut generated, "candidate", "lock", changed);
    assert_eq!(checked(&generated)["consistent"], true);
}
