#![cfg(target_os = "linux")]
#![forbid(unsafe_code)]

//! Only synthetic, deliberately unauthorized requests. No network or Podman.
#[path = "support/clean_exec.rs"]
mod clean_exec;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    process::{Command, Stdio},
};

fn rejected(input: &[u8], extra: bool) {
    let mut command = clean_exec::command();
    command
        .env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .arg("private-artifacts")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if extra {
        command.arg("unexpected");
    }
    let mut child = command.spawn().unwrap();
    let _ = child.stdin.take().unwrap().write_all(input);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(output.stderr == b"renovo: private artifact batch failed\n");
}

#[test]
fn malformed_private_inputs_and_surplus_arguments_are_redacted() {
    rejected(b"private-marker", true);
    rejected(b"{\"bearer\":\"private-marker\"}\n{}", false);
    rejected(&vec![b'x'; 65537], false);
}

#[test]
fn private_state_is_consumed_only_after_valid_pin_and_directory_checks() {
    let root = tempfile::tempdir().unwrap();
    let create = |name: &str| {
        let path = root.path().join(name);
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    };
    let policy = create("policy").join("grant.json");
    let state = create("state");
    let tokens = create("tokens");
    let launches = create("launches");
    let output = create("results");
    let rev = "a".repeat(40);
    let body = serde_json::to_vec(&json!({
            "schema":1,"workers":1,"capacity_mib":128,
            "managers":{"npm":{"image":format!("sha256:{}","a".repeat(64)),"memory_mib":128,"timeout_secs":1}},
            "group":{"name":"private-marker","updates":[{"dep":{"file":"package.json","name":"demo",
                "manager":"npm","datasource":"npm","current":"1.0.0"},"next":"1.1.0"}]},
            "files":{"package.json":"{\"dependencies\":{\"demo\":\"1.0.0\"}}"}
        })).unwrap();
    let bytes=serde_json::to_vec(&json!({
        "schema":2,"batch_sha256":format!("{:x}",Sha256::digest(&body)), "repository":"operator/private-marker","revision":rev,
        "issued_at":1,"expires_at":2,"routes":[{"workspace":".","manager":"npm",
        "datasource":"npm","package":"demo","handle":"private-marker","endpoint":"https://example.invalid/demo"}]
    })).unwrap();
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&policy)
        .unwrap()
        .write_all(&bytes)
        .unwrap();
    let valid = json!({
        "schema":1,"repository":"operator/private-marker","revision":rev,
        "policy_sha256":format!("{:x}",Sha256::digest(&bytes)),
        "policy":policy,"secrets":tokens,"state":state,"launches":launches,"output":output
    });
    let request = |control: &Value| {
        let mut input = serde_json::to_vec(control).unwrap();
        input.push(b'\n');
        input.extend_from_slice(&body);
        input
    };
    let attempt = |control: &Value| {
        rejected(&request(control), false);
        for dir in [&output, &launches, &tokens] {
            assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
        }
    };
    for (key, field) in [
        ("policy_sha256", json!("0".repeat(64))),
        ("secrets", json!(state)),
        ("output", json!("relative")),
        ("bearer", json!("private-marker")),
    ] {
        let mut invalid = valid.clone();
        invalid[key] = field;
        attempt(&invalid);
        assert_eq!(fs::read_dir(&state).unwrap().count(), 0);
    }
    // Reopening a previous batch must never consume the new pin or
    // overwrite an interrupted launch, staging file or completed output.
    let name = "renovo-aabbccddeeff001122334455";
    let launch = format!("RENOVO/1 {name} sha256:{}\n", "a".repeat(64));
    for (field, filename, content) in [
        ("launches", name, launch.as_str()),
        ("output", ".unfinished", "partial"),
        ("output", "artifacts.json", "{}"),
    ] {
        let stale = create(filename);
        let marker = stale.join(filename);
        let mut record = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o600)
            .open(&marker)
            .unwrap();
        record.write_all(content.as_bytes()).unwrap();
        record.sync_all().unwrap();
        drop(record);
        let mut control = valid.clone();
        control[field] = json!(stale);
        for _ in 0..2 {
            attempt(&control);
            assert_eq!(fs::read_dir(&state).unwrap().count(), 0);
            assert_eq!(fs::read_dir(&stale).unwrap().count(), 1);
            assert!(fs::read(&marker).unwrap() == content.as_bytes());
        }
    }
    // Metadata admission fails because the pinned policy is expired.
    // A second invocation cannot consume the same authenticated input.
    for _ in 0..2 {
        attempt(&valid);
        assert_eq!(fs::read_dir(&state).unwrap().count(), 1);
    }
}

#[test]
fn private_commands_refuse_inherited_authority_before_reading_control() {
    let mut command = Command::new("/usr/bin/python3");
    command
        .env_clear()
        .args([
            "-I",
            "-c",
            r#"
import json, os, socket, subprocess, sys
writer, control = socket.socketpair()
def reject(extra=(), injected=None):
    env = {} if injected is None else injected
    if "LLVM_PROFILE_FILE" in os.environ:
        env["LLVM_PROFILE_FILE"] = os.environ["LLVM_PROFILE_FILE"]
    for mode in ([], ["--check-scopes"], ["--stats"]):
        # Keep the writer open without sending any bytes. Reading even
        # the first line would block and fail this probe.
        result = subprocess.run([sys.argv[1], "private-artifacts", *mode], env=env,
            stdin=control, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
            pass_fds=extra, timeout=5)
        assert result.returncode == 1
        assert result.stderr == b"renovo: private artifact batch failed\n"
        if mode == ["--stats"]:
            stats = dict(queued_jobs=0, queued_mib=0, pending_jobs=0, pending_mib=0,
                         peak_reserved_mib=0, peak_outstanding_jobs=0, budget_stalls=0,
                         accepted_jobs=0, reserved_at_exit_mib=0)
            assert json.loads(result.stdout) == dict(schema=1, success=False, stats=stats, artifacts=None)
        else:
            assert not result.stdout

with writer, control, open("/dev/null", "rb") as ambient:
    reject((ambient.fileno(),))
    reject((writer.fileno(),))
    pipe = os.pipe()
    try:
        reject(pipe)
    finally:
        for fd in pipe:
            os.close(fd)
    for name in ("NPM_TOKEN", "NODE_AUTH_TOKEN", "BUNDLE_RUBYGEMS__ORG",
                 "CARGO_REGISTRY_TOKEN", "CARGO_REGISTRIES_CRATES_IO_TOKEN",
                 "DOCKER_AUTH_CONFIG", "DOCKER_CONFIG", "REGISTRY_AUTH_FILE",
                 "BUNDLE_GEMS__EXAMPLE__INVALID", "GEM_HOST_API_KEY", "RUBYGEMS_API_KEY",
                 "NPM_AUTH_TOKEN", "NPM_CONFIG_USERCONFIG", "npm_config_globalconfig",
                 "npm_config_//packages.example.invalid/:_authToken",
                 "CARGO_REGISTRIES_PRIVATE_TOKEN", "YARN_NPM_AUTH_TOKEN",
                 "GH_TOKEN", "GITHUB_TOKEN", "GITLAB_TOKEN", "RENOVATE_TOKEN",
                 "COMPOSER_AUTH", "NuGetPackageSourceCredentials_Company.Feed",
                 "NUGET_AUTH_TOKEN", "GH_ENTERPRISE_TOKEN", "GITHUB_ENTERPRISE_TOKEN",
                 "renovate_host_rules"):
        reject(injected={name: "synthetic-marker"})
    reject(injected={"NPM_TOKEN": ""})
    reject(injected={"RENOVATE_HOST_RULES": ""})
    reject(injected={os.fsdecode(b"NuGetPackageSourceCredentials_\xff"): ""})
    reject(injected={"BUNDLE_PRIVATE__INVALID": ""})
    reject(injected={"npm_config_//packages.example.invalid/:_password": os.fsdecode(b"\xff")})
    reject(injected={"GITHUB_TOKEN": os.fsdecode(b"\xff")})
"#,
        ])
        .arg(env!("CARGO_BIN_EXE_renovo"));
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    assert!(
        command.output().unwrap().status.success(),
        "private command accepted ambient authority"
    );
}

#[test]
fn rejected_private_metrics_have_no_sensitive_fields_or_partial_success() {
    let mut command = clean_exec::command();
    command
        .env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .args(["private-artifacts", "--stats"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"{\"repository\":\"private-marker\"}\n{}")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stderr == b"renovo: private artifact batch failed\n");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        report
            == json!({"schema":1, "success":false, "artifacts":null,
        "stats":{"queued_jobs":0,"queued_mib":0,"pending_jobs":0,"pending_mib":0,
            "peak_reserved_mib":0,"peak_outstanding_jobs":0,"budget_stalls":0,
            "accepted_jobs":0,"reserved_at_exit_mib":0}})
    );
}

#[test]
fn scoped_preflight_consumes_a_distinct_approval_and_leaves_no_jobs_or_results() {
    use std::time::{SystemTime, UNIX_EPOCH};
    let root = tempfile::tempdir().unwrap();
    let directory = |name: &str| {
        let path = root.path().join(name);
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    };
    let grants = directory("policy");
    let tokens = directory("secrets");
    let launches = directory("ledger");
    let output = directory("results");
    let state = directory("state");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let rev = "a".repeat(40);
    let repository = "example/private-marker";
    let mut batch = json!({
        "schema":1,"workers":1,"capacity_mib":128,
        "managers":{"npm":{"image":format!("sha256:{}","a".repeat(64)),"memory_mib":128,"timeout_secs":30}},
        "group":{"name":"private-marker","updates":[]},"files":{}
    });
    let mut routes = Vec::new();
    for workspace in ["client", "server"] {
        let file = format!("{workspace}/package.json");
        let route = json!({"manager":"npm","datasource":"npm","package":"demo","workspace":workspace,
                           "handle":workspace,"endpoint":"https://registry.invalid/demo"});
        let mut header = route.clone();
        header["schema"] = json!(1);
        header["repository"] = json!(repository);
        let secret = tokens.join(workspace);
        fs::write(&secret, format!("{header}\nsynthetic-{workspace}")).unwrap();
        fs::set_permissions(&secret, fs::Permissions::from_mode(0o600)).unwrap();
        routes.push(route);
        batch["files"][&file] = json!(r#"{"dependencies":{"demo":"1.0.0"}}"#);
        batch["group"]["updates"].as_array_mut().unwrap().push(json!({
            "dep":{"manager":"npm","datasource":"npm","file":file,"name":"demo","current":"1.0.0"},"next":"1.1.0"
        }));
    }
    type Mode = (u8, Option<bool>);
    let invoke = |attempt: u64, schema: u8, mode: Mode, body: &Value, success: bool| {
        let input = serde_json::to_vec(body).unwrap();
        let policy = grants.join(format!("policy-{attempt}"));
        let grant = serde_json::to_vec(&json!({
            "schema":schema,"batch_sha256":format!("{:x}",Sha256::digest(&input)),
            "repository":repository,"revision":rev,"issued_at":now-attempt,"expires_at":now+60-attempt,
            "routes":routes
        })).unwrap();
        fs::write(&policy, &grant).unwrap();
        fs::set_permissions(&policy, fs::Permissions::from_mode(0o600)).unwrap();
        let mut control = json!({
            "schema":mode.0,"repository":repository,"revision":rev,
            "policy_sha256":format!("{:x}",Sha256::digest(&grant)),"policy":policy,
            "state":state,"launches":launches,"output":output,"secrets":tokens
        });
        if let Some(scoped) = mode.1 {
            control["scoped_credentials"] = json!(scoped);
        }
        let mut request = serde_json::to_vec(&control).unwrap();
        request.push(b'\n');
        request.extend(input);
        let mut child = clean_exec::command()
            .args(["private-artifacts", "--check-scopes"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = child.stdin.take().unwrap().write_all(&request);
        let result = child.wait_with_output().unwrap();
        if success {
            assert!(result.status.success() && result.stderr.is_empty());
            assert!(
                serde_json::from_slice::<Value>(&result.stdout)
                    .is_ok_and(|v| v == json!({"schema":1,"offline":true,"scopes_checked":2}))
            );
        } else {
            assert_eq!(result.status.code(), Some(1));
            assert!(
                result.stdout.is_empty()
                    && result.stderr == b"renovo: private artifact batch failed\n"
            );
        }
        for dir in [&launches, &output] {
            assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
        }
    };
    let legacy = (1, Some(true));
    let current = (2, None);
    invoke(0, 3, (1, Some(false)), &batch, false);
    invoke(0, 3, (2, Some(false)), &batch, false);
    assert_eq!(fs::read_dir(&state).unwrap().count(), 0);
    invoke(0, 3, legacy, &batch, true);
    invoke(0, 3, current, &batch, false);
    invoke(1, 2, current, &batch, false);
    let mut oversized = batch.clone();
    oversized["capacity_mib"] = json!(127);
    invoke(2, 3, current, &oversized, false);
    // The second job has a valid credential. A fresh digest covers the
    // exact stale declaration or invalid lock frame seen by the binary.
    let mut stale = batch.clone();
    stale["files"]["server/package.json"] = json!(r#"{"dependencies":{"demo":"1.0.5"}}"#);
    invoke(3, 3, current, &stale, false);
    let mut invalid = batch.clone();
    invalid["files"]["server/package-lock.json"] = json!("invalid\0prior");
    invoke(4, 3, current, &invalid, false);
    assert_eq!(fs::read_dir(&state).unwrap().count(), 5);
    invoke(5, 3, current, &batch, true);
    let original = fs::read_to_string(tokens.join("server")).unwrap();
    fs::write(tokens.join("server"), "synthetic-server").unwrap();
    invoke(6, 3, current, &batch, false);
    fs::copy(tokens.join("client"), tokens.join("server")).unwrap();
    invoke(7, 3, current, &batch, false);
    assert_eq!(fs::read_dir(&state).unwrap().count(), 8);
    // Keep every binding field correct. Only the bearer changes between
    // attempts. Reject literal reflection in the approved URL and scope.
    for (attempt, token) in [(8, "registry"), (9, "server"), (10, "a=b")] {
        let modified = original.replace("synthetic-server", token);
        fs::write(tokens.join("server"), modified).unwrap();
        invoke(attempt, 3, current, &batch, false);
    }
    fs::write(tokens.join("server"), original).unwrap();
    invoke(11, 3, current, &batch, true);
    // The same npm token may serve separate workspaces when the operator
    // explicitly approved a separate binding for each.
    let client = fs::read_to_string(tokens.join("client")).unwrap();
    let shared = client.replace("synthetic-client", "synthetic-server");
    fs::write(tokens.join("client"), shared).unwrap();
    invoke(12, 3, current, &batch, true);
    assert_eq!(fs::read_dir(&state).unwrap().count(), 13);
}
