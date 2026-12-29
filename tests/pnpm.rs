//! Synthetic manager transaction. No registry or install required.
use renovo::lockfile::{batch::Release, pnpm, shared::Archive};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

// Independently generated gzip tar containing only package/package.json.
// The fixture hash is constant, never obtained from the implementation.
const ARCHIVE: &str = "H4sIAAAAAAACA+3NMQoCMRBG4dSeQqaWOAlhC28TNCwqmywbtRHvbtRiwVpE8H3NG/5mxrg9xj6tx1ftoZZsPkybLoRnm/eqBj/fj925znuzVPMF53qKU3tv/tNVchySbGSXhiIruaSp7ktug7POqtwWBgAAAAAAAAAAAAAAAADwg+6O1l+LACgAAA==";
const INTEGRITY: &str = "sha512-NXc0H8SWdpgwVJyacB/KpZEe2Ejxl296LOBrCK7z9uT6mgSip1nyNxU1g755n8h325//NVEUQcikT3xnZKiU7w==";
const MANIFEST: &str = r#"{
  "name": "probe",
  "version": "1.0.0",
  "private": true,
  "dependencies": { "demo" : "1.0.0" },
  "devDependencies": {"other":"1.0.0"}
}
"#;
const LOCK: &str = r#"lockfileVersion: '9.0'

settings:
  autoInstallPeers: true
  excludeLinksFromLockfile: false

importers:

  .:
    dependencies:
      demo:
        specifier: 1.0.0
        version: 1.0.0
    devDependencies:
      other:
        specifier: 1.0.0
        version: 1.0.0

packages:

  demo@1.0.0:
    resolution: {integrity: sha512-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==}

  other@1.0.0:
    resolution: {integrity: sha512-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==}

snapshots:

  demo@1.0.0: {}

  other@1.0.0: {}
"#;

fn expected() -> Value {
    let manifest = MANIFEST.replace("\"demo\" : \"1.0.0\"", "\"demo\" : \"1.1.0\"");
    let lock = LOCK
        .replacen("specifier: 1.0.0", "specifier: 1.1.0", 1)
        .replacen("version: 1.0.0", "version: 1.1.0", 1)
        .replace("demo@1.0.0:", "demo@1.1.0:")
        .replacen(&format!("sha512-{}==", "A".repeat(86)), INTEGRITY, 1);
    json!({"package.json":manifest, "pnpm-lock.yaml":lock})
}

fn request() -> Value {
    json!({
        "revision":"a".repeat(40),
        "files":{"package.json": MANIFEST, "pnpm-lock.yaml": LOCK},
        "group":{"name":"weekly","updates":[{"dep":{"manager":"npm","datasource":"npm",
            "file":"package.json","name":"demo","current":"1.0.0"},"next":"1.1.0"}]},
        "trusted":[{"manager":"npm","file":"package.json","package":"demo",
            "version":"1.1.0","resolved":"https://registry.npmjs.org/demo/-/demo-1.1.0.tgz",
            "integrity":INTEGRITY}],
        "archives":[{"package":"demo","tgz_base64":ARCHIVE}]
    })
}

fn proposal(input: &Value) -> Result<Value, String> {
    let group = serde_json::from_value(input["group"].clone()).unwrap();
    let files: BTreeMap<String, String> = serde_json::from_value(input["files"].clone()).unwrap();
    let approvals: Vec<Release> = serde_json::from_value(input["trusted"].clone()).unwrap();
    let archives: Vec<Archive> = serde_json::from_value(input["archives"].clone()).unwrap();
    pnpm::propose(&group, &files, &approvals, &archives)
        .map(|patch| serde_json::to_value(patch).unwrap())
}

#[test]
fn exact_manifest_and_lock_change_preserves_the_other_leaf() {
    let mut input = request();
    let mut wanted = expected();
    assert_eq!(proposal(&input).unwrap(), wanted);
    for map in [&mut input["files"], &mut wanted] {
        map["pnpm-lock.yaml"] = map["pnpm-lock.yaml"]
            .as_str()
            .unwrap()
            .replace("  excludeLinks", "  dedupePeers: true\n  excludeLinks")
            .into();
    }
    assert_eq!(proposal(&input).unwrap(), wanted);
}

#[test]
fn scoped_keys_bind_exact_owner_and_tarball_leaf() {
    const SCOPED_ARCHIVE: &str = "H4sIAAAAAAACA+3NsQrCMBCA4TxKyCxtIm0GJ18laJQqTUrSFkF8d1MdBGcRwf9b/uNuuMHtzu7o6+HZ6pRjEB+mC9s0jxbv1bptX/OyN8aurZBafMGUR5fKe/Gfriq43quNVNtDdxmn5Ou976NaSTX7lLsYlpupTKXVTQAAAAAAAAAAAAAAAAAAfsUdEHZMMgAoAAA=";
    const SCOPED_DIGEST: &str = "sha512-ZI8N1H/SWlAtcZuB+4eqztKlWGA5XQEPy2o56slwEQRjVAqMnCgfu65x8cQ/1KJnal/DvRmIqTSMn37DX/woZw==";
    let mut input = request();
    input["group"]["updates"][0]["dep"]["name"] = "@fixture/demo".into();
    input["trusted"][0]["package"] = "@fixture/demo".into();
    input["trusted"][0]["resolved"] =
        "https://registry.npmjs.org/@fixture/demo/-/demo-1.1.0.tgz".into();
    input["trusted"][0]["integrity"] = SCOPED_DIGEST.into();
    input["archives"][0] = json!({"package":"@fixture/demo", "tgz_base64": SCOPED_ARCHIVE});
    let mut wanted = expected();
    for files in [&mut input["files"], &mut wanted] {
        files["package.json"] = files["package.json"]
            .as_str()
            .unwrap()
            .replace("\"demo\"", "\"@fixture/demo\"")
            .into();
        files["pnpm-lock.yaml"] = files["pnpm-lock.yaml"]
            .as_str()
            .unwrap()
            .replace("demo:", "'@fixture/demo':")
            .replace("demo@1.0.0:", "'@fixture/demo@1.0.0':")
            .replace("demo@1.1.0:", "'@fixture/demo@1.1.0':")
            .replace(INTEGRITY, SCOPED_DIGEST)
            .into();
    }
    assert_eq!(proposal(&input).unwrap(), wanted);
    for (old, new) in [
        ("'@fixture/demo':", "@fixture/demo:"),
        ("'@fixture/demo@1.0.0':", "'@decoy/demo@1.0.0':"),
        ("'@fixture/demo':", "\"@fixture/demo\":"),
    ] {
        let mut bad = input.clone();
        bad["files"]["pnpm-lock.yaml"] = input["files"]["pnpm-lock.yaml"]
            .as_str()
            .unwrap()
            .replace(old, new)
            .into();
        assert!(proposal(&bad).is_err());
    }
    input["trusted"][0]["resolved"] = "https://registry.npmjs.org/demo/-/demo-1.1.0.tgz".into();
    assert!(proposal(&input).is_err());
}

#[test]
fn stale_duplicate_ambiguous_or_additional_yaml_is_rejected() {
    let mut input = request();
    for bad in [
        LOCK.replace("'9.0'", "'6.0'"),
        LOCK.replace("  .:", "  app:"),
        LOCK.replace("  .:", "  .:\n  .:"),
        LOCK.replace("autoInstallPeers: true", "autoInstallPeers: false"),
        LOCK.replacen("specifier: 1.0.0", "specifier: ^1.0.0", 1),
        LOCK.replacen("version: 1.0.0", "version: 1.0.1", 1),
        LOCK.replacen("sha512-", "sha256-", 1),
        LOCK.replacen("resolution: {", "resolution: {tarball: file:demo, ", 1),
        LOCK.replacen("demo@1.0.0:", "demo@1.0.0: &alias", 1),
        LOCK.replacen("other@1.0.0:", "demo@1.0.0:", 1),
        LOCK.replace(
            "other@1.0.0: {}",
            "other@1.0.0:\n    dependencies:\n      demo: 1.0.0",
        ),
        LOCK.replace("demo@1.0.0: {}", "demo@1.0.0: {optional: true}"),
        LOCK.trim_end().into(),
        format!("{LOCK}\n---\nsettings: {{}}\n"),
    ] {
        input["files"]["pnpm-lock.yaml"] = bad.into();
        assert!(proposal(&input).is_err());
    }
}

#[test]
fn manifest_and_approval_scope_cannot_expand() {
    for bad in [
        MANIFEST.replace("\"private\": true", "\"workspaces\": [\"apps/*\"]"),
        MANIFEST.replace("\"private\": true", "\"pnpm\": {}"),
        MANIFEST.replace("\"private\": true", "\"scripts\": {}"),
        MANIFEST.replace("\"private\": true", "\"packageManager\": \"yarn@4.0.0\""),
        MANIFEST.replace("\"other\"", "\"demo\""),
        MANIFEST.replace("\"demo\"", "\"demo\":\"1.0.0\", \"demo\""),
        MANIFEST.replace("\"demo\" : \"1.0.0\"", "\"demo\" : \"^1.0.0\""),
    ] {
        let mut input = request();
        input["files"]["package.json"] = bad.into();
        assert!(proposal(&input).is_err());
    }
    for (key, bad) in [
        ("/group/updates/0/dep/current", "1.0.1"),
        ("/group/updates/0/dep/datasource", "rubygems"),
        ("/trusted/0/file", "other/package.json"),
        ("/trusted/0/version", "1.1.1"),
        (
            "/trusted/0/resolved",
            "https://example.invalid/demo-1.1.0.tgz",
        ),
        ("/archives/0/package", "other"),
        ("/archives/0/tgz_base64", "H4sIAAAA"),
    ] {
        let mut input = request();
        *input.pointer_mut(key).unwrap() = bad.into();
        assert!(proposal(&input).is_err());
    }
    for key in ["trusted", "archives"] {
        let mut input = request();
        let extra = input[key][0].clone();
        input[key].as_array_mut().unwrap().push(extra);
        assert!(proposal(&input).is_err());
    }
    let mut input = request();
    input["files"]["pnpm-workspace.yaml"] = "packages: []".into();
    assert!(proposal(&input).is_err());
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "local Git fixture failed");
    String::from_utf8(out.stdout).unwrap()
}

fn cli(dir: &Path, command: &str, group: &str, request: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(dir)
        .env_clear()
        // Keep instrumented child output out of the disposable repository.
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .env("PATH", "/usr/bin:/bin")
        .args([command, group, request["revision"].as_str().unwrap()])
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
    let output = child.wait_with_output().unwrap();
    for bytes in [&output.stderr, &output.stdout] {
        assert!(!String::from_utf8_lossy(bytes).contains(ARCHIVE));
    }
    if !output.status.success() {
        assert!(output.stdout.is_empty());
        assert!(!String::from_utf8_lossy(&output.stderr).contains(dir.to_str().unwrap()));
    }
    output
}

fn baseline(dir: &Path) -> Value {
    let mut input = request();
    git(dir, &["init", "-q", "-b", "main"]);
    for (path, text) in input["files"].as_object().unwrap() {
        fs::write(dir.join(path), text.as_str().unwrap()).unwrap();
    }
    git(dir, &["add", "."]);
    git(dir, &["commit", "-qm", "initial"]);
    input["revision"] = git(dir, &["rev-parse", "HEAD"]).trim().into();
    input
}

#[test]
fn cli_binds_both_replacements_to_one_local_commit() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let input = baseline(path);
    let before = git(path, &["show-ref"]);
    let verified = cli(path, "verify-pnpm", "weekly", &input);
    assert!(verified.status.success() && verified.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&verified.stdout).unwrap(),
        expected()
    );
    assert_eq!(git(path, &["show-ref"]), before);
    let published = cli(path, "branch-pnpm", "weekly", &input);
    assert!(published.status.success() && published.stderr.is_empty());
    let report: Value = serde_json::from_slice(&published.stdout).unwrap();
    let commit = report["commit"].as_str().unwrap();
    assert_eq!(report["created"], true);
    assert_eq!(
        git(path, &["rev-parse", &format!("{commit}^")]).trim(),
        input["revision"]
    );
    for (file, text) in expected().as_object().unwrap() {
        assert_eq!(git(path, &["show", &format!("{commit}:{file}")]), *text);
    }
    assert_eq!(git(path, &["rev-parse", "HEAD"]).trim(), input["revision"]);
    assert!(git(path, &["status", "--porcelain"]).is_empty());
    let again = cli(path, "branch-pnpm", "weekly", &input);
    assert!(again.status.success());
    let retry: Value = serde_json::from_slice(&again.stdout).unwrap();
    assert_eq!(retry["created"], false);
    assert_eq!(retry["commit"], commit);
}

#[test]
fn cli_rejects_tampering_and_hidden_workspace_without_modifying_refs() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let mut input = baseline(path);
    let before = git(path, &["show-ref"]);
    for (pointer, value) in [
        ("/archives/0/tgz_base64", "H4sIAAAA"),
        ("/trusted/0/file", "web/package.json"),
        ("/group/name", "unreviewed"),
        ("/revision", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
    ] {
        let mut bad = input.clone();
        *bad.pointer_mut(pointer).unwrap() = value.into();
        assert!(!cli(path, "branch-pnpm", "weekly", &bad).status.success());
        assert_eq!(git(path, &["show-ref"]), before);
    }
    let mut stale = input.clone();
    stale["files"]["package.json"] = format!(" {MANIFEST}").into();
    assert!(!cli(path, "branch-pnpm", "weekly", &stale).status.success());
    assert_eq!(git(path, &["show-ref"]), before);
    fs::write(path.join("pnpm-workspace.yaml"), "packages: ['apps/*']\n").unwrap();
    git(path, &["add", "."]);
    git(path, &["commit", "-qm", "new workspace"]);
    input["revision"] = git(path, &["rev-parse", "HEAD"]).trim().into();
    let before = git(path, &["show-ref"]);
    assert!(!cli(path, "branch-pnpm", "weekly", &input).status.success());
    assert_eq!(git(path, &["show-ref"]), before);
}
