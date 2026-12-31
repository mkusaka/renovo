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
fn optional_leaves_require_both_the_importer_role_and_the_snapshot_flag() {
    let mut input = request();
    let mut wanted = expected();
    for files in [&mut input["files"], &mut wanted] {
        files["package.json"] = files["package.json"]
            .as_str()
            .unwrap()
            .replace("dependencies", "optionalDependencies")
            .into();
        let lock = files["pnpm-lock.yaml"].as_str().unwrap();
        let (header, body) = lock.split_once("    dependencies:\n").unwrap();
        let (demo, rest) = body.split_once("    devDependencies:\n").unwrap();
        let (other, rest) = rest.split_once("\npackages:\n").unwrap();
        let rest = rest.replacen(": {}", ":\n    optional: true", 1);
        files["pnpm-lock.yaml"] = format!(
            "{header}    devDependencies:\n{other}    optionalDependencies:\n{demo}\npackages:\n{rest}"
        ).into();
    }
    assert_eq!(proposal(&input).unwrap(), wanted);
    let lock = input["files"]["pnpm-lock.yaml"]
        .as_str()
        .unwrap()
        .to_owned();
    for wrong in [
        lock.replace(":\n    optional: true", ": {}"),
        lock.replace("optional: true", "optional: false"),
        lock.replace("other@1.0.0: {}", "other@1.0.0:\n    optional: true"),
        lock.replace("optionalDependencies", "dependencies"),
    ] {
        input["files"]["pnpm-lock.yaml"] = wrong.into();
        assert!(proposal(&input).is_err());
    }
    input["files"]["pnpm-lock.yaml"] = lock.into();
    input["files"]["package.json"] = MANIFEST
        .replace(
            "\"private\": true",
            "\"optionalDependencies\": {\"demo\":\"1.0.0\"}",
        )
        .into();
    assert!(proposal(&input).is_err());
}

#[test]
fn root_manifest_limit_includes_pin_growth() {
    // A generated package/package.json for demo@1.10.0 adds one byte to
    // the approved manifest even though the original fits the budget.
    let mut data = request();
    data["group"]["updates"][0]["next"] = "1.10.0".into();
    data["trusted"][0]["version"] = "1.10.0".into();
    data["trusted"][0]["resolved"] = "https://registry.npmjs.org/demo/-/demo-1.10.0.tgz".into();
    data["trusted"][0]["integrity"] = "sha512-/yGOgVOObFVfW8tQuHMCXhQ0aCNNhsoCibrsbXbxt+myF+Ol+sZA5cqDuOnTuo469oCfF99IukZA9i887gDQPA==".into();
    data["archives"][0]["tgz_base64"] = "H4sIAAAAAAACA+3NMQoCMRBG4RwlTC1xItktvE3QICqbLBu1Ee9uVgvBWkTwfc0b/mbGuDnGXVqOz7pDLdl8mDZ9CI8271UN3eued+/7VWesmi8411Oc2nvzn66S45BkbWWbhiILK5c01X3J8+SdV6dyMwAAAAAAAAAAAAAAAACAX3MHEeFzowAoAAA=".into();
    let limit = 256 * 1024;
    let mut original = MANIFEST.to_owned();
    original.extend(std::iter::repeat_n(' ', limit - 1 - original.len()));
    data["files"]["package.json"] = original.clone().into();
    assert_eq!(
        proposal(&data).unwrap()["package.json"]
            .as_str()
            .unwrap()
            .len(),
        limit
    );
    original.push(' ');
    data["files"]["package.json"] = original.into();
    assert!(proposal(&data).is_err());
}

#[test]
fn root_peers_must_cover_both_required_direct_pins() {
    let with_peers = |source: &str, peers: &str| {
        source.replace(
            "\"private\": true",
            &format!("\"private\": true, \"peerDependencies\": {peers}"),
        )
    };
    let mut input = request();
    for peers in [
        r#"{"demo":"*"}"#,
        r#"{"other":"*"}"#,
        r#"{"demo":"*","other":"*"}"#,
        r#"{"demo":"^1.0.0","other":"~1.0.0"}"#,
        r#"{"demo":"^1.0.0 || ^2.0.0"}"#,
        r#"{"demo":"~1.0.0 || ~1.1.0"}"#,
        r#"{"demo":"^0.1.0 || ^1.0.0"}"#,
    ] {
        input["files"]["package.json"] = with_peers(MANIFEST, peers).into();
        let mut wanted = expected();
        wanted["package.json"] = with_peers(wanted["package.json"].as_str().unwrap(), peers).into();
        assert_eq!(proposal(&input).unwrap(), wanted);
    }
    for bad in [
        "null",
        "[]",
        "{}",
        r#"{"other":false}"#,
        r#"{"missing":"*"}"#,
        r#"{"demo":"^1.1.0"}"#,
        r#"{"demo":"~1.0.0"}"#,
        r#"{"demo":"^1.0"}"#,
        r#"{"demo":"^1.0.0-beta"}"#,
        r#"{"demo":"~1.0.0 || ~1.2.0"}"#,
        r#"{"demo":"^1.0.0 || ~1.1.0"}"#,
        r#"{"demo":"^1.0.0 || invalid"}"#,
        r#"{"demo":"~1.1.0 || ~1.0.0"}"#,
        r#"{"demo":"0.0.1 || ^1.0.0"}"#,
        r#"{"demo":"1.0.0"}"#,
    ] {
        input["files"]["package.json"] = with_peers(MANIFEST, bad).into();
        assert!(proposal(&input).is_err());
    }
    input["files"]["package.json"] = with_peers(MANIFEST, r#"{"other":"*"}"#)
        .replace("devDependencies", "optionalDependencies")
        .into();
    input["files"]["pnpm-lock.yaml"] = LOCK
        .replace("devDependencies", "optionalDependencies")
        .replace("other@1.0.0: {}", "other@1.0.0:\n    optional: true")
        .into();
    assert!(proposal(&input).is_err());
}

#[test]
fn corepack_metadata_is_preserved_without_authorizing_a_tool_edit() {
    let digest = "a4".repeat(64);
    let tool = format!("pnpm@10.1.2+sha512.{digest}");
    let set_tool = |manifest: &str, pin: &str| {
        manifest.replace(
            "\"private\": true",
            &format!(r#""private": true,"packageManager":"{pin}""#),
        )
    };
    let mut input = request();
    input["files"]["package.json"] = set_tool(MANIFEST, &tool).into();
    let mut wanted = expected();
    wanted["package.json"] = set_tool(wanted["package.json"].as_str().unwrap(), &tool).into();
    assert_eq!(proposal(&input).unwrap(), wanted);
    for bad in [
        tool.replace("10.1.2", "8.1.2"),
        tool.replace("10.1.2", "10.1.2-beta.1"),
        tool.replace("sha512", "sha256"),
        tool.replace(&digest, &digest.to_uppercase()),
        tool.replace(&digest, &digest[1..]),
        format!("{tool}0"),
    ] {
        input["files"]["package.json"] = set_tool(MANIFEST, &bad).into();
        assert!(proposal(&input).is_err());
    }
}

#[test]
fn peer_optional_metadata_and_empty_sections_do_not_create_importer_rows() {
    let decorate = |text: &str, meta: &str| {
        text.replace("\"private\": true", &format!(
            r#""optionalDependencies":{{}},"peerDependencies":{{"demo":"*"}},"peerDependenciesMeta":{meta}"#
        ))
    };
    let mut input = request();
    for meta in [
        r#"{"demo":{"optional":true}}"#,
        r#"{"demo":{"optional":false}}"#,
    ] {
        input["files"]["package.json"] = decorate(MANIFEST, meta).into();
        let mut wanted = expected();
        wanted["package.json"] = decorate(wanted["package.json"].as_str().unwrap(), meta).into();
        assert_eq!(proposal(&input).unwrap(), wanted);
    }
    for bad in [
        "[]",
        "null",
        r#"{"other":{"optional":true}}"#,
        r#"{"demo":{}}"#,
        r#"{"demo":{"optional":"true"}}"#,
        r#"{"demo":{"optional":true,"extra":1}}"#,
    ] {
        input["files"]["package.json"] = decorate(MANIFEST, bad).into();
        assert!(proposal(&input).is_err());
    }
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
    invoke(
        dir,
        &[command, group, request["revision"].as_str().unwrap()],
        request,
    )
}

fn invoke(dir: &Path, args: &[&str], request: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(dir)
        .env_clear()
        // Keep instrumented child output out of the disposable repository.
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .env("PATH", "/usr/bin:/bin")
        .args(args)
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

const WORKSPACE: &str = "verify-pnpm-workspace";
const API: &str = "apps/api/package.json";
const WEB: &str = "apps/web/package.json";
const ROSTER: &str = "pnpm-workspace.yaml";
const SHARED: &str = "pnpm-lock.yaml";

fn shared_lock(single: &str, version: &str) -> String {
    single.replace("  .:\n", "  .: {}\n\n  apps/api:\n").replace(
        "    devDependencies:\n",
        &format!("\n  apps/web:\n    devDependencies:\n      demo:\n        specifier: {version}\n        version: {version}\n"),
    )
}

fn shared_request() -> Value {
    let mut data = request();
    data["files"][ROSTER] = "packages:\n  - 'apps/web'\n  - 'apps/api'\n".into();
    data["files"][SHARED] = shared_lock(LOCK, "1.0.0").into();
    data["files"]["package.json"] = r#"{"name":"root","private":true,"version":"1.0.0"}"#.into();
    data["files"][API] =
        r#"{"name":"api","private":true,"version":"1.0.0","dependencies":{"demo":"1.0.0"}}"#.into();
    data["files"][WEB] = r#"{"name":"web","private":true,"version":"1.0.0","devDependencies":{"demo":"1.0.0","other":"1.0.0"}}"#.into();
    let mut updates = Vec::new();
    let mut receipts = Vec::new();
    for file in [WEB, API] {
        let mut update = data["group"]["updates"][0].clone();
        let mut receipt = data["trusted"][0].clone();
        update["dep"]["file"] = file.into();
        receipt["file"] = file.into();
        updates.push(update);
        receipts.push(receipt);
    }
    data["group"]["updates"] = updates.into();
    data["trusted"] = receipts.into();
    data
}

#[test]
fn shared_pnpm_roster_updates_all_users_and_one_lock_without_publication() {
    let dir = tempfile::tempdir().unwrap();
    let data = shared_request();
    let out = cli(dir.path(), WORKSPACE, "weekly", &data);
    assert!(out.status.success());
    let patch: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(patch.as_object().unwrap().len(), 3);
    assert_eq!(
        patch[SHARED],
        shared_lock(expected()[SHARED].as_str().unwrap(), "1.1.0")
    );
    let mut stale = data.clone();
    for file in [API, WEB] {
        let text = data["files"][file].as_str().unwrap();
        assert_eq!(
            patch[file],
            text.replace(r#""demo":"1.0.0""#, r#""demo":"1.1.0""#)
        );
        stale["files"][file] = patch[file].clone();
    }
    stale["files"][SHARED] = patch[SHARED].clone();
    assert_eq!(
        out.stdout,
        cli(dir.path(), WORKSPACE, "weekly", &data).stdout
    );
    assert!(
        !cli(dir.path(), WORKSPACE, "weekly", &stale)
            .status
            .success()
    );
    assert!(!cli(dir.path(), WORKSPACE, "wrong", &data).status.success());
    for command in ["verify-pnpm", "branch-pnpm"] {
        assert!(!cli(dir.path(), command, "weekly", &data).status.success());
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

fn divergent_shared_request(web_version: &str, web_integrity: &str) -> Value {
    let mut data = shared_request();
    data["files"][WEB] = data["files"][WEB]
        .as_str()
        .unwrap()
        .replace(r#""demo":"1.0.0""#, &format!(r#""demo":"{web_version}""#))
        .into();
    let lock = data["files"][SHARED].as_str().unwrap();
    let (before_web, web_and_records) = lock.split_once("  apps/web:\n").unwrap();
    let web = web_and_records
        .replacen("specifier: 1.0.0", &format!("specifier: {web_version}"), 1)
        .replacen("version: 1.0.0", &format!("version: {web_version}"), 1)
        .replace(
            "  other@1.0.0:\n",
            &format!(
                "  demo@{web_version}:\n    resolution: {{integrity: {web_integrity}}}\n\n  other@1.0.0:\n"
            ),
        )
        .replace(
            "  other@1.0.0: {}\n",
            &format!("  demo@{web_version}: {{}}\n\n  other@1.0.0: {{}}\n"),
        );
    data["files"][SHARED] = format!("{before_web}  apps/web:\n{web}").into();
    // Only the API user's original record is selected.
    data["group"]["updates"] = json!([data["group"]["updates"][1]]);
    data["trusted"] = json!([data["trusted"][1]]);
    data
}

#[test]
fn shared_pnpm_updates_one_installed_version_without_rewriting_the_other() {
    let dir = tempfile::tempdir().unwrap();
    let keep = format!("sha512-{}AA==", "B".repeat(84));
    let data = divergent_shared_request("1.0.2", &keep);
    let old = format!("sha512-{}==", "A".repeat(86));
    let lock = data["files"][SHARED].as_str().unwrap();
    let (head, _) = lock.split_once("\npackages:\n").unwrap();
    let head = head
        .replacen("specifier: 1.0.0", "specifier: 1.1.0", 1)
        .replacen("version: 1.0.0", "version: 1.1.0", 1);
    let expected = format!(
        "{head}\npackages:\n\n  demo@1.0.2:\n    resolution: {{integrity: {keep}}}\n\n  demo@1.1.0:\n    resolution: {{integrity: {INTEGRITY}}}\n\n  other@1.0.0:\n    resolution: {{integrity: {old}}}\n\nsnapshots:\n\n  demo@1.0.2: {{}}\n\n  demo@1.1.0: {{}}\n\n  other@1.0.0: {{}}\n"
    );
    let out = cli(dir.path(), WORKSPACE, "weekly", &data);
    assert!(out.status.success() && out.stderr.is_empty());
    let patch: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        patch,
        json!({
            (API): data["files"][API].as_str().unwrap().replace(r#""demo":"1.0.0""#,r#""demo":"1.1.0""#),
            (SHARED): expected,
        })
    );
    let plan = |files: &Value| {
        let input = json!({
            "files": files,
            "config": "{groupName:'weekly',packageRules:[{matchFileNames:['apps/web/package.json'],enabled:false}]}",
            "releases": {"npm:demo":["1.1.0"],"npm:other":["1.0.0"]},
        });
        let output = invoke(dir.path(), &["plan"], &input);
        assert!(output.status.success() && output.stderr.is_empty());
        serde_json::from_slice::<Value>(&output.stdout).unwrap()
    };
    let report = plan(&data["files"]);
    assert_eq!(report["groups"][0]["checked_files"], json!([API]));
    assert_eq!(
        report["workspaces"][0]["shared_lock"]["blockers"],
        json!(["shared_resolution_disabled"])
    );
    let mut applied = data["files"].clone();
    for (path, source) in patch.as_object().unwrap() {
        applied[path] = source.clone();
    }
    assert_eq!(plan(&applied)["groups"], json!([]));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn shared_pnpm_existing_target_must_keep_its_digest_and_merge_snapshots() {
    let dir = tempfile::tempdir().unwrap();
    let keep = format!("sha512-{}AA==", "B".repeat(84));
    let wrong = divergent_shared_request("1.1.0", &keep);
    assert!(
        !cli(dir.path(), WORKSPACE, "weekly", &wrong)
            .status
            .success()
    );
    let data = divergent_shared_request("1.1.0", INTEGRITY);
    let out = cli(dir.path(), WORKSPACE, "weekly", &data);
    assert!(out.status.success() && out.stderr.is_empty());
    let patch: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(patch.as_object().unwrap().len(), 2);
    assert!(patch.get(WEB).is_none());
    assert_eq!(
        patch[SHARED],
        shared_lock(expected()[SHARED].as_str().unwrap(), "1.1.0")
    );
    // Merge into a previously optional target. The required API user turns
    // just that record's flag off; the untouched manifest stays identical.
    let mut optional = data.clone();
    optional["files"][WEB] = optional["files"][WEB]
        .as_str()
        .unwrap()
        .replace(
            r#""devDependencies":{"demo":"1.1.0","other":"1.0.0"}"#,
            r#""devDependencies":{"other":"1.0.0"},"optionalDependencies":{"demo":"1.1.0"}"#,
        )
        .into();
    let lock = optional["files"][SHARED].as_str().unwrap().replace(
        "  apps/web:\n    devDependencies:\n      demo:\n        specifier: 1.1.0\n        version: 1.1.0\n      other:\n        specifier: 1.0.0\n        version: 1.0.0\n",
        "  apps/web:\n    devDependencies:\n      other:\n        specifier: 1.0.0\n        version: 1.0.0\n    optionalDependencies:\n      demo:\n        specifier: 1.1.0\n        version: 1.1.0\n",
    );
    optional["files"][SHARED] = lock
        .replace("  demo@1.1.0: {}", "  demo@1.1.0:\n    optional: true")
        .into();
    let out = cli(dir.path(), WORKSPACE, "weekly", &optional);
    assert!(out.status.success() && out.stderr.is_empty());
    let patch: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(patch.get(WEB).is_none());
    let lock = patch[SHARED].as_str().unwrap();
    assert!(lock.contains("  demo@1.1.0: {}\n"));
    assert!(!lock.contains("optional: true"));
    assert_eq!(lock.matches("  demo@1.1.0:").count(), 2);
}

#[test]
fn distinct_old_versions_can_share_a_single_verified_target_archive() {
    let dir = tempfile::tempdir().unwrap();
    let keep = format!("sha512-{}AA==", "B".repeat(84));
    let mut data = divergent_shared_request("1.0.2", &keep);
    let mut other = data["group"]["updates"][0].clone();
    other["dep"]["file"] = WEB.into();
    other["dep"]["current"] = "1.0.2".into();
    data["group"]["updates"].as_array_mut().unwrap().push(other);
    let mut receipt = data["trusted"][0].clone();
    receipt["file"] = WEB.into();
    data["trusted"].as_array_mut().unwrap().push(receipt);
    let out = cli(dir.path(), WORKSPACE, "weekly", &data);
    assert!(out.status.success() && out.stderr.is_empty());
    let patch: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(patch.as_object().unwrap().len(), 3);
    assert_eq!(
        patch[SHARED],
        shared_lock(expected()[SHARED].as_str().unwrap(), "1.1.0")
    );
    let mut bad = data.clone();
    bad["group"]["updates"][1]["dep"]["current"] = "1.0.0".into();
    assert!(!cli(dir.path(), WORKSPACE, "weekly", &bad).status.success());
}

#[test]
fn shared_pnpm_retains_the_all_users_rule_for_each_exact_record() {
    let dir = tempfile::tempdir().unwrap();
    let data = divergent_shared_request("1.0.0", &format!("sha512-{}AA==", "B".repeat(84)));
    // A forged second record for the same installed version cannot be
    // used to avoid the existing requirement that both users move.
    assert!(!cli(dir.path(), WORKSPACE, "weekly", &data).status.success());
    let mut data = shared_request();
    data["group"]["updates"] = json!([data["group"]["updates"][1]]);
    data["trusted"] = json!([data["trusted"][1]]);
    assert!(!cli(dir.path(), WORKSPACE, "weekly", &data).status.success());
}

#[test]
fn local_workspace_links_survive_native_plan_verification_and_replan() {
    let dir = tempfile::tempdir().unwrap();
    let plan = |files: &Value| {
        let input = json!({
            "files": files,
            "config": "{groupName:'weekly'}",
            "releases": {"npm:demo":["1.1.0"],"npm:other":["1.0.0"],"npm:member-2":["9.9.9"]},
        });
        let output = invoke(dir.path(), &["plan"], &input);
        assert!(output.status.success() && output.stderr.is_empty());
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["dependencies"], 3);
        assert_eq!(report["warnings"], json!([]));
        report
    };
    let mut data = shared_request();
    add_empty_member(&mut data, "apps/idle", 2);
    let files = &mut data["files"];
    files[ROSTER] = "packages: [apps/web, 'apps/idle', apps/api,]\n".into();
    files[API] = files[API]
        .as_str()
        .unwrap()
        .replace(
            r#""demo":"1.0.0""#,
            r#""demo":"1.0.0","member-2":"workspace:^1.0.0""#,
        )
        .into();
    files[SHARED] = files[SHARED].as_str().unwrap().replace(
        "\n\n  apps/idle:",
        "\n      member-2:\n        specifier: workspace:^1.0.0\n        version: link:../idle\n\n  apps/idle:",
    ).into();
    let report = plan(files);
    assert_eq!(
        report["workspaces"][0]["shared_lock"],
        json!({
            "affected_groups":{"weekly":[API,WEB]},
            "blockers":["shared_resolution_disabled"],
            "conflicts":[],
        })
    );
    let group = &report["groups"][0];
    assert_eq!(group["name"], "weekly");
    assert_eq!(group["checked_files"], json!([API, WEB]));
    let jobs = group["jobs"].as_array().unwrap();
    assert_eq!(jobs.len(), 2);
    assert_eq!(jobs[0]["workspace"], "apps/api");
    assert_eq!(jobs[1]["workspace"], "apps/web");
    data["group"]["updates"] = json!([jobs[0]["updates"][0], jobs[1]["updates"][0]]);
    let out = cli(dir.path(), WORKSPACE, "weekly", &data);
    assert!(out.status.success());
    let patch: BTreeMap<String, String> = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(patch.len(), 3);
    assert!(patch[API].contains("workspace:^1.0.0"));
    assert!(patch[SHARED].contains("version: link:../idle\n"));
    for (path, text) in patch {
        data["files"][path] = text.into();
    }
    assert_eq!(plan(&data["files"])["groups"], json!([]));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn shared_pnpm_marks_only_unanimously_optional_snapshots() {
    const OPTIONAL: &str = "optionalDependencies";
    let sections = ["dependencies", "devDependencies", OPTIONAL];
    let verify = |data: &Value| {
        let bytes = serde_json::to_vec(data).unwrap();
        renovo::publish::pnpm_workspace(&bytes, "weekly", &"a".repeat(40))
    };
    for api in sections {
        for web in sections {
            let mut data = shared_request();
            for (file, original, role) in
                [(API, "dependencies", api), (WEB, "devDependencies", web)]
            {
                data["files"][file] = data["files"][file]
                    .as_str()
                    .unwrap()
                    .replace(original, role)
                    .into();
            }
            let render = |source: &str, version: &str, optional: bool| {
                let mut lock = shared_lock(source, version)
                    .replace(
                        "apps/api:\n    dependencies:",
                        &format!("apps/api:\n    {api}:"),
                    )
                    .replace(
                        "apps/web:\n    devDependencies:",
                        &format!("apps/web:\n    {web}:"),
                    );
                for (name, pin, flag) in [
                    ("demo", version, optional),
                    ("other", "1.0.0", web == OPTIONAL),
                ] {
                    if flag {
                        lock = lock.replace(
                            &format!("{name}@{pin}: {{}}"),
                            &format!("{name}@{pin}:\n    optional: true"),
                        );
                    }
                }
                lock
            };
            let optional = api == OPTIONAL && web == OPTIONAL;
            data["files"][SHARED] = render(LOCK, "1.0.0", optional).into();
            let patch = verify(&data).unwrap();
            assert_eq!(
                patch[SHARED],
                render(expected()[SHARED].as_str().unwrap(), "1.1.0", optional)
            );
            data["files"][SHARED] = render(LOCK, "1.0.0", !optional).into();
            assert!(verify(&data).is_err());
        }
    }
}

#[test]
fn each_peer_is_bound_to_its_own_importer_before_and_after_the_group() {
    let verify = |input: &Value| {
        renovo::publish::pnpm_workspace(
            &serde_json::to_vec(input).unwrap(),
            "weekly",
            &"a".repeat(40),
        )
    };
    let with_peer = |file: &str, name: &str, range: &str| {
        let mut data = shared_request();
        let mut manifest: Value =
            serde_json::from_str(data["files"][file].as_str().unwrap()).unwrap();
        manifest["peerDependencies"] = json!({(name):range});
        data["files"][file] = manifest.to_string().into();
        data
    };
    for file in [API, WEB] {
        let input = with_peer(file, "demo", "~1.0.0 || ~1.1.0");
        let patch = verify(&input).unwrap();
        let changed: Value = serde_json::from_str(patch[file].as_str().unwrap()).unwrap();
        assert_eq!(changed["peerDependencies"]["demo"], "~1.0.0 || ~1.1.0");
        assert_eq!(
            patch[SHARED],
            shared_lock(expected()[SHARED].as_str().unwrap(), "1.1.0")
        );
        for bad in ["~1.0.0", "^1.1.0"] {
            assert!(verify(&with_peer(file, "demo", bad)).is_err());
        }
    }
    assert!(verify(&with_peer(API, "other", "*")).is_err());
    assert!(verify(&with_peer("package.json", "demo", "*")).is_err());
    let mut optional = with_peer(API, "demo", "*");
    for file in [API, SHARED] {
        optional["files"][file] = optional["files"][file]
            .as_str()
            .unwrap()
            .replace("dependencies", "optionalDependencies")
            .into();
    }
    assert!(verify(&optional).is_err());
}

#[test]
fn virtual_pnpm_workspace_requires_exact_absence_of_the_root_importer() {
    let verify = |input: &Value| {
        renovo::publish::pnpm_workspace(
            &serde_json::to_vec(input).unwrap(),
            "weekly",
            &"a".repeat(40),
        )
    };
    let mut data = shared_request();
    let mut wanted = verify(&data).unwrap();
    let strip_root = |files: &mut Value| {
        files[SHARED] = files[SHARED]
            .as_str()
            .unwrap()
            .replace("\n  .: {}\n", "")
            .into();
    };
    let root = data["files"]
        .as_object_mut()
        .unwrap()
        .remove("package.json")
        .unwrap();
    assert!(verify(&data).is_err());
    strip_root(&mut data["files"]);
    strip_root(&mut wanted);
    assert_eq!(verify(&data).unwrap(), wanted);
    data["files"]["package.json"] = root;
    assert!(verify(&data).is_err());
    data["files"]
        .as_object_mut()
        .unwrap()
        .remove("package.json");
    for i in 2..64 {
        add_empty_member(&mut data, &format!("z{i:02}"), i);
    }
    assert!(verify(&data).is_ok());
    add_empty_member(&mut data, "z64", 64);
    assert!(verify(&data).is_err());
}

#[test]
fn shared_pnpm_links_only_match_declared_members() {
    let verify = |input: &Value| {
        renovo::publish::pnpm_workspace(
            &serde_json::to_vec(input).unwrap(),
            "weekly",
            &"a".repeat(40),
        )
    };
    let mut data = shared_request();
    add_empty_member(&mut data, "apps/idle", 2);
    let api = data["files"][API].as_str().unwrap().replace(
        r#""demo":"1.0.0""#,
        r#""demo":"1.0.0","member-2":"workspace:*""#,
    );
    let lock = data["files"][SHARED].as_str().unwrap().replace(
        "\n\n  apps/idle:",
        "\n      member-2:\n        specifier: workspace:*\n        version: link:../idle\n\n  apps/idle:",
    );
    data["files"][API] = api.clone().into();
    data["files"][SHARED] = lock.clone().into();
    let patch = verify(&data).unwrap();
    assert_eq!(patch.as_object().unwrap().len(), 3);
    assert_eq!(
        patch[API],
        api.replace(r#""demo":"1.0.0""#, r#""demo":"1.1.0""#)
    );
    assert!(
        patch[SHARED]
            .as_str()
            .unwrap()
            .contains("version: link:../idle\n")
    );
    for path in [
        "../api",
        "../member-2",
        "../../idle",
        "../idle/..",
        "../web",
    ] {
        let mut bad = data.clone();
        bad["files"][SHARED] = lock.replace("../idle", path).into();
        assert!(verify(&bad).is_err(), "{path}");
    }
    for name in ["absent", "api", "root"] {
        let mut bad = data.clone();
        bad["files"][API] = api.replace("member-2", name).into();
        bad["files"][SHARED] = lock.replace("member-2", name).into();
        assert!(verify(&bad).is_err(), "{name}");
    }
    for section in ["dependencies", "devDependencies", "optionalDependencies"] {
        let (manifest, importer) = if section == "dependencies" {
            (api.clone(), lock.clone())
        } else {
            (
                api.replace(
                    r#","member-2""#,
                    &format!("}},\"{section}\":{{\"member-2\""),
                ),
                lock.replace(
                    "      member-2:",
                    &format!("    {section}:\n      member-2:"),
                ),
            )
        };
        for spec in [
            "workspace:*",
            "workspace:^",
            "workspace:~",
            "workspace:1.0.0",
            "workspace:^1.0.0",
            "workspace:~1.0.0",
        ] {
            let mut linked = data.clone();
            let source = manifest.replace("workspace:*", spec);
            linked["files"][API] = source.clone().into();
            linked["files"][SHARED] = importer.replace("workspace:*", spec).into();
            let patch = verify(&linked).unwrap();
            assert_eq!(
                patch[API],
                source.replace(r#""demo":"1.0.0""#, r#""demo":"1.1.0""#)
            );
            assert!(patch[SHARED].as_str().unwrap().contains(&format!(
                "specifier: {spec}\n        version: link:../idle\n"
            )));
            linked["files"][SHARED] = importer
                .replace(
                    "workspace:*",
                    if spec == "workspace:^" {
                        "workspace:~"
                    } else {
                        "workspace:^"
                    },
                )
                .into();
            assert!(verify(&linked).is_err(), "{section} {spec}");
        }
    }
    for (range, accepted) in [
        ("1.2.3", true),
        ("^1.0.0", true),
        ("~1.2.0", true),
        ("1.2.2", false),
        ("^2.0.0", false),
        ("~1.1.0", false),
    ] {
        let mut linked = data.clone();
        let spec = format!("workspace:{range}");
        let idle = "apps/idle/package.json";
        linked["files"][idle] = data["files"][idle]
            .as_str()
            .unwrap()
            .replace("1.0.0", "1.2.3")
            .into();
        linked["files"][API] = api.replace("workspace:*", &spec).into();
        linked["files"][SHARED] = lock.replace("workspace:*", &spec).into();
        assert_eq!(verify(&linked).is_ok(), accepted, "{range}");
    }
    for spec in [
        "workspace:1.0.1",
        "workspace:^1.0.1",
        "workspace:~1.0.1",
        "workspace:1",
        "workspace:^1",
        "workspace:~1.0",
        "workspace:1.0.0-beta",
        "workspace:1.0.0+meta",
        "workspace:",
        "workspace:**",
        "link:../idle",
        "workspace:../idle",
    ] {
        let mut bad = data.clone();
        bad["files"][API] = api.replace("workspace:*", spec).into();
        bad["files"][SHARED] = lock.replace("workspace:*", spec).into();
        assert!(verify(&bad).is_err(), "{spec}");
    }
}

#[test]
fn workspace_links_are_relative_to_the_importer_directory() {
    let verify = |data: &Value| {
        renovo::publish::pnpm_workspace(
            &serde_json::to_vec(data).unwrap(),
            "weekly",
            &"a".repeat(40),
        )
    };
    for (dir, relative) in [
        ("apps", ".."),
        ("apps/api/lib", "lib"),
        ("apps/api-extra/lib", "../api-extra/lib"),
        ("libs/deep/idle", "../../libs/deep/idle"),
        (".", "../.."),
    ] {
        let mut data = shared_request();
        let name = if dir == "." {
            "root"
        } else {
            add_empty_member(&mut data, dir, 2);
            "member-2"
        };
        let manifest = data["files"][API].as_str().unwrap();
        data["files"][API] = manifest
            .replace(
                r#""demo":"1.0.0""#,
                &format!(r#""demo":"1.0.0","{name}":"workspace:~""#),
            )
            .into();
        let link = format!("version: link:{relative}\n");
        let lock = data["files"][SHARED].as_str().unwrap().replacen(
            "        version: 1.0.0\n",
            &format!("        version: 1.0.0\n      {name}:\n        specifier: workspace:~\n        {link}"),
            1,
        );
        data["files"][SHARED] = lock.clone().into();
        let patch = verify(&data).unwrap();
        assert!(patch[SHARED].as_str().unwrap().contains(&link));
        data["files"][SHARED] = lock.replace("version: link:", "version: link:./").into();
        assert!(verify(&data).is_err(), "{dir}");
    }
}

#[test]
fn shared_pnpm_lock_rejects_partial_or_ambiguous_evidence() {
    let data = shared_request();
    let bytes = |input: &Value| serde_json::to_vec(input).unwrap();
    let verify =
        |input: &Value| renovo::publish::pnpm_workspace(&bytes(input), "weekly", &"a".repeat(40));
    assert!(verify(&data).is_ok());
    for case in 0..17 {
        let mut bad = data.clone();
        match case {
            0 => {
                bad["group"]["updates"].as_array_mut().unwrap().pop();
                bad["trusted"].as_array_mut().unwrap().pop();
            }
            1 => bad["trusted"][0]["file"] = API.into(),
            2 => bad["trusted"][1]["integrity"] = "sha512-invalid".into(),
            3 => bad["archives"][0]["tgz_base64"] = "invalid".into(),
            4 => bad["files"][ROSTER] = "packages:\n  - 'apps/*'\n".into(),
            5 => bad["files"][ROSTER] = "packages:\n  - 'apps/api'\n  - 'apps/api'\n".into(),
            6 => bad["files"]["apps/web/yarn.lock"] = "".into(),
            7 => {
                bad["files"].as_object_mut().unwrap().remove(WEB);
            }
            8 => bad["files"][SHARED] = LOCK.into(),
            9 => {
                bad["files"][SHARED] = data["files"][SHARED]
                    .as_str()
                    .unwrap()
                    .replace("apps/web:", "apps/other:")
                    .into()
            }
            10 => {
                bad["files"][API] = data["files"][API]
                    .as_str()
                    .unwrap()
                    .replace("api", "web")
                    .into()
            }
            11 => {
                bad["files"][API] = data["files"][API]
                    .as_str()
                    .unwrap()
                    .replace("api", "demo")
                    .into()
            }
            12 => {
                bad["files"][API] = data["files"][API]
                    .as_str()
                    .unwrap()
                    .replace("1.0.0", "1.0.2")
                    .into()
            }
            13 => bad["revision"] = "b".repeat(40).into(),
            14 => bad["candidates"] = json!({}),
            15 => bad["group"]["updates"][0]["dep"]["current"] = "0.9.0".into(),
            _ => {
                bad["files"][API] = data["files"][API]
                    .as_str()
                    .unwrap()
                    .replace(r#""demo":"1.0.0""#, r#""demo":"workspace:*""#)
                    .into()
            }
        }
        assert!(verify(&bad).is_err(), "case {case}");
    }
}

fn add_empty_member(input: &mut Value, directory: &str, index: usize) {
    let path = format!("{directory}/package.json");
    let member = json!({"name":format!("member-{index}"),"version":"1.0.0","private":true});
    input["files"][path] = member.to_string().into();
    let marker = input["files"][ROSTER].as_str().unwrap();
    input["files"][ROSTER] = format!("{marker}  - '{directory}'\n").into();
    let point = if directory < "apps/api" {
        "\n  apps/api:\n"
    } else if directory < "apps/web" {
        "\n  apps/web:\n"
    } else {
        "\npackages:\n"
    };
    let old = input["files"][SHARED].as_str().unwrap();
    input["files"][SHARED] = old
        .replace(point, &format!("\n  {directory}: {{}}\n{point}"))
        .into();
}

#[test]
fn shared_pnpm_roster_matches_only_unescaped_literal_rows() {
    let verify = |input: &Value| {
        renovo::publish::pnpm_workspace(
            &serde_json::to_vec(input).unwrap(),
            "weekly",
            &"a".repeat(40),
        )
    };
    let mut data = shared_request();
    let expected = verify(&data).unwrap();
    for marker in [
        "packages:\n- apps/web\n- apps/api",
        "packages:\n- 'apps/api'\n- \"apps/web\"\n",
        "packages: [apps/api, apps/web]",
        "packages: ['apps/web', \"apps/api\",]\n",
    ] {
        data["files"][ROSTER] = marker.into();
        assert_eq!(verify(&data).unwrap(), expected);
    }
    for marker in [
        "packages:\n  - apps/web\n- apps/api\n",
        "packages:\n- apps/web\n  - apps/api\n",
        "packages: [apps/api, apps/web, apps/api]",
        "packages: [apps/api, 'apps/web]",
        "packages: [apps/api,  apps/web]",
        "packages: [apps/api, apps/web, ,]",
        "packages: [apps/api, apps/web] # extra",
        "packages: [apps/api, apps/web]\ncatalog: {}",
        "packages: ['apps/*']",
        "packages: [apps/api, apps/web]\npackages: []",
        "packages: [apps/api, apps/web]\n\n",
    ] {
        data["files"][ROSTER] = marker.into();
        assert!(verify(&data).is_err(), "{marker}");
    }
    for row in ["apps/api", "'apps/api'", "\"apps/api\""] {
        data["files"][ROSTER] = format!("packages:\n  - apps/web\n  - {row}\n").into();
        assert_eq!(verify(&data).unwrap(), expected);
    }
    for row in [
        "'apps/api\"",
        "\"apps/api",
        "apps/api'",
        "apps/api # note",
        " apps/api",
        "apps/api ",
        "!apps/api",
        "apps/*",
        r#""apps\x2fapi""#,
        "&path apps/api",
        "*path",
    ] {
        data["files"][ROSTER] = format!("packages:\n  - apps/web\n  - {row}\n").into();
        assert!(verify(&data).is_err(), "{row}");
    }
}

#[test]
fn shared_pnpm_paths_and_total_manifest_bytes_are_bounded() {
    let verify = |input: &Value| {
        renovo::publish::pnpm_workspace(
            &serde_json::to_vec(input).unwrap(),
            "weekly",
            &"a".repeat(40),
        )
    };
    // Keep each component within its individual limit. The full path,
    // including the slash and package.json, occupies exactly 512 bytes.
    let path = format!(
        "{}/{}/{}",
        "a".repeat(165),
        "b".repeat(165),
        "c".repeat(167)
    );
    for dir in [path.clone(), format!("{path}d")] {
        let mut input = shared_request();
        add_empty_member(&mut input, &dir, 0);
        assert_eq!(verify(&input).is_ok(), dir == path);
    }

    let mut input = shared_request();
    for i in 1..=3 {
        add_empty_member(&mut input, &format!("idle{i}"), i);
    }
    let files = &mut input["files"];
    let active = files[API].as_str().unwrap().len() + files[WEB].as_str().unwrap().len();
    let limit = 256 * 1024;
    let pad = |source: &Value, size: usize| {
        let mut text = source.as_str().unwrap().to_owned();
        text.extend(std::iter::repeat_n(' ', size - text.len()));
        Value::String(text)
    };
    for file in ["package.json", "idle1/package.json", "idle2/package.json"] {
        files[file] = pad(&files[file], limit);
    }
    let final_file = "idle3/package.json";
    files[final_file] = pad(&files[final_file], limit - active);
    assert!(verify(&input).is_ok());
    // Exceed the aggregate budget by one byte without crossing any
    // individual limit, then exceed only one manifest's limit.
    let files = &mut input["files"];
    files[final_file] = format!("{} ", files[final_file].as_str().unwrap()).into();
    assert!(verify(&input).is_err());
    let files = &mut input["files"];
    files[final_file] = files[final_file].as_str().unwrap().trim_end().into();
    files["package.json"] = format!("{} ", files["package.json"].as_str().unwrap()).into();
    assert!(verify(&input).is_err());
}

#[test]
fn shared_pnpm_roster_budget_and_literal_order_are_exact() {
    use std::fmt::Write as _;
    let verify = |input: &Value| {
        renovo::publish::pnpm_workspace(
            &serde_json::to_vec(input).unwrap(),
            "weekly",
            &"a".repeat(40),
        )
    };
    let mut input = shared_request();
    let mut punctuation = String::new();
    for (i, dir) in [
        "apps/api-a",
        "apps/api.b",
        "apps/api/c",
        "apps/api1",
        "apps/api_extra",
    ]
    .into_iter()
    .enumerate()
    {
        add_empty_member(&mut input, dir, i);
        writeln!(punctuation, "\n  {dir}: {{}}").unwrap();
    }
    let patch = verify(&input).unwrap();
    assert!(patch[SHARED].as_str().unwrap().contains(&punctuation));
    let mut wrong_order = input.clone();
    wrong_order["files"][SHARED] = input["files"][SHARED]
        .as_str()
        .unwrap()
        .replace("apps/api-a", "apps/api.tmp")
        .replace("apps/api.b", "apps/api-a")
        .replace("apps/api.tmp", "apps/api.b")
        .into();
    assert!(verify(&wrong_order).is_err());

    for i in 7..64 {
        add_empty_member(&mut input, &format!("z{i:02}"), i);
    }
    assert_eq!(verify(&input).unwrap().as_object().unwrap().len(), 3);
    add_empty_member(&mut input, "z64", 64);
    assert!(verify(&input).is_err());

    for dir in [
        "true",
        "false",
        "null",
        "on",
        "off",
        "n",
        "y",
        "no",
        "yes",
        "01",
        "1.2",
        ".hidden",
        "-name",
        "_name",
        "@scope/name",
        "node_modules",
        "apps/../web",
        "apps/foo.",
        "apps//nested",
        "package.json",
        "pnpm-lock.yaml",
        "pnpm-workspace.yaml",
        "pnpm-workspace.yml",
        "package-lock.json",
        "npm-shrinkwrap.json",
        "apps/yarn.lock/web",
        "bun.lock",
        "bun.lockb",
        "apps/.git",
        "apps/*",
    ] {
        let mut input = shared_request();
        add_empty_member(&mut input, dir, 8);
        assert!(verify(&input).is_err(), "{dir}");
    }
}

#[test]
fn pnpm_record_order_keeps_prefix_sibling_integrity_with_the_right_importers() {
    let base = "a".repeat(40);
    let keep = format!("sha512-{}AA==", "B".repeat(84));
    let old = format!("sha512-{}==", "A".repeat(86));
    for shared in [false, true] {
        let mut input = if shared { shared_request() } else { request() };
        let verify = |request: &Value| {
            let data = serde_json::to_vec(request).unwrap();
            if shared {
                renovo::publish::pnpm_workspace(&data, "weekly", &base)
            } else {
                renovo::publish::pnpm(&data, "weekly", &base, false)
            }
        };
        let manifest = if shared { WEB } else { "package.json" };
        for file in [manifest, SHARED] {
            input["files"][file] = input["files"][file]
                .as_str()
                .unwrap()
                .replace("other", "demo-extra")
                .into();
        }
        assert!(verify(&input).is_err());
        let (head, _) = input["files"][SHARED]
            .as_str()
            .unwrap()
            .split_once("\npackages:")
            .unwrap();
        input["files"][SHARED] = format!(
            "{head}\npackages:\n\n  demo-extra@1.0.0:\n    resolution: {{integrity: {keep}}}\n\n  demo@1.0.0:\n    resolution: {{integrity: {old}}}\n\nsnapshots:\n\n  demo-extra@1.0.0: {{}}\n\n  demo@1.0.0: {{}}\n"
        ).into();
        let patch = verify(&input).unwrap();
        let lock = patch[SHARED].as_str().unwrap();
        assert!(lock.contains(&format!(
            "demo-extra@1.0.0:\n    resolution: {{integrity: {keep}}}"
        )));
        assert!(lock.contains(&format!(
            "demo@1.1.0:\n    resolution: {{integrity: {INTEGRITY}}}"
        )));
        assert!(lock.ends_with("  demo-extra@1.0.0: {}\n\n  demo@1.1.0: {}\n"));
    }
}

#[test]
fn pnpm_transactions_require_named_records_in_both_modes() {
    let base = "a".repeat(40);
    for shared in [false, true] {
        let input = if shared { shared_request() } else { request() };
        let verify = |bytes: &[u8]| {
            if shared {
                renovo::publish::pnpm_workspace(bytes, "weekly", &base)
            } else {
                renovo::publish::pnpm(bytes, "weekly", &base, false)
            }
        };
        let body = input.to_string();
        assert!(verify(body.as_bytes()).is_ok());
        let duplicate = body.replacen(
            r#""files":{"#,
            r#""files":{"pnpm-lock.yam\u006c":"shadow","#,
            1,
        );
        assert_ne!(duplicate, body);
        assert!(verify(duplicate.as_bytes()).is_err());
        let group = &input["group"];
        let update = &group["updates"][0];
        let archive = &input["archives"][0];
        for (path, positional) in [
            (
                "",
                json!([
                    input["revision"],
                    group,
                    input["files"],
                    input["trusted"],
                    input["archives"]
                ]),
            ),
            ("/group", json!([group["name"], group["updates"]])),
            ("/group/updates/0", json!([update["dep"], update["next"]])),
            (
                "/archives/0",
                json!([archive["package"], archive["tgz_base64"]]),
            ),
        ] {
            let mut changed = input.clone();
            *changed.pointer_mut(path).unwrap() = positional;
            assert!(verify(&serde_json::to_vec(&changed).unwrap()).is_err());
        }
        for path in ["/group", "/group/updates/0", "/group/updates/0/dep"] {
            let mut changed = input.clone();
            changed.pointer_mut(path).unwrap()["unexpected"] = true.into();
            assert!(verify(&serde_json::to_vec(&changed).unwrap()).is_err());
        }
    }
}
