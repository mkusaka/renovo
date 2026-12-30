//! Credential-free diagnostic for operator-approved offline worker profiles.
use super::{Cancellation, Limits, SandboxError, check_cgroup_limits, spec, supervisor, worker};
use std::{fs, io::Read, os::unix::fs::MetadataExt};

const INVALID: SandboxError = SandboxError::Failed;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: u8,
    service_uid: u32,
    runtime: crate::dispatch::Runtime,
}

// Verify executable lookup without running a package manager. Exercise the
// same regular-file split used by the artifact bridge on synthetic bytes.
fn capability(manager: &str) -> Result<String, SandboxError> {
    let lookup = match manager {
        "npm" => r#"test -x "$(command -v npm)""#,
        "bundler" => r#"test -x "$(command -v bundle)""#,
        "cargo" => r#"test -x "$(command -v cargo)"; touch probe"#,
        _ => return Err(INVALID),
    };
    Ok(format!(
        r#"(
set -eu
mkdir renovo-deployment-marker
cd renovo-deployment-marker
env -i HOME=/tmp PATH="$PATH" /bin/sh -c 'test "$HOME" = /tmp'
{lookup}
printf '%s' inputlock > manifest
test "$(wc -c < manifest)" -eq 9
tail -c +6 manifest > lock
truncate -s 5 manifest
test "$(cat manifest)" = input
test "$(cat lock)" = lock
)
"#
    ))
}

const OBSERVE: &str = r#"
cat /sys/fs/cgroup/memory.max /sys/fs/cgroup/pids.max /sys/fs/cgroup/cpu.max
printf 'UID_MAP\n'
cat /proc/self/uid_map
"#;

fn command(manager: &str, limits: Limits) -> Result<String, SandboxError> {
    let mut script = worker::preflight(limits);
    script.push_str(&capability(manager)?);
    script.push_str(worker::VERIFY);
    script.push_str(OBSERVE);
    Ok(script)
}

// Support the direct rootless mapping only. With a nested mapping the
// parent namespace's UID is not evidence of the host service identity.
fn validate_observation(bytes: &[u8], limits: Limits, service: u32) -> Result<(), SandboxError> {
    let text = std::str::from_utf8(bytes).map_err(|_| INVALID)?;
    let (controls, map) = text.split_once("UID_MAP\n").ok_or(INVALID)?;
    check_cgroup_limits(controls.as_bytes(), limits)?;
    let mut root = None;
    let mut worker = None;
    for row in map.strip_suffix('\n').ok_or(INVALID)?.split('\n') {
        let mut columns = row.split_ascii_whitespace();
        let mut column = || {
            let text = columns.next().ok_or(INVALID)?;
            if !text.bytes().all(|b| b.is_ascii_digit()) {
                return Err(INVALID);
            }
            text.parse::<u32>().map_err(|_| INVALID)
        };
        let inner = column()?;
        let outer = column()?;
        let size = column()?;
        let end = inner.checked_add(size).ok_or(INVALID)?;
        if columns.next().is_some() || size == 0 || outer.checked_add(size).is_none() {
            return Err(INVALID);
        }
        for (uid, slot) in [(0, &mut root), (65534, &mut worker)] {
            if (inner..end).contains(&uid) && slot.replace(outer + (uid - inner)).is_some() {
                return Err(INVALID);
            }
        }
    }
    if service == 0
        || root != Some(service)
        || !worker.is_some_and(|uid| uid != 0 && uid != service)
    {
        return Err(SandboxError::NotRootless);
    }
    Ok(())
}

fn check(
    input: &[u8],
    owner: u32,
    mut probe: impl FnMut(&str, &str, Limits) -> Result<Vec<u8>, SandboxError>,
) -> Result<usize, SandboxError> {
    let request: Request = crate::unique_json::from_object(input).map_err(|_| INVALID)?;
    if request.schema != 1 || owner == 0 || owner != request.service_uid {
        return Err(INVALID);
    }
    let profiles = request.runtime.deployment_profiles().map_err(|_| INVALID)?;
    for &(manager, image, limits) in &profiles {
        validate_observation(&probe(manager, image, limits)?, limits, owner)?;
    }
    Ok(profiles.len())
}

/// Probe trusted, preloaded images sequentially. Read no grant files and
/// make no registry requests. Only a count leaves this diagnostic.
pub fn check_deployment(input: impl Read) -> Result<usize, SandboxError> {
    crate::isolation::paired::require_private_descriptors().map_err(|_| INVALID)?;
    let owner = fs::metadata("/proc/self").map_err(|_| INVALID)?.uid();
    let mut bytes = Vec::new();
    input
        .take(65537)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() > 65536 {
        return Err(INVALID);
    }
    check(&bytes, owner, |manager, image, limits| {
        let command = command(manager, limits)?;
        let flags = spec(image, &["/bin/sh", "-c", &command], limits)?;
        supervisor::run(flags, limits, &Cancellation::default(), None, 4096)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const CONTROL: &str = "67108864\n64\n100000 100000\nUID_MAP\n";
    const MAP: &str = "         0       1001          1\n         1     100000      65536\n";
    const LIMITS: Limits = Limits {
        memory_mib: 64,
        timeout_secs: 20,
    };

    fn request() -> Value {
        let profile = json!({"image":format!("sha256:{}", "a".repeat(64)), "memory_mib":64,"timeout_secs":20});
        json!({"schema":1,"service_uid":1001,"runtime":{"schema":1,"workers":2,"capacity_mib":64,
            "managers":{"cargo":profile,"npm":profile}}})
    }
    #[test]
    fn deployment_runs_artifact_checks_before_tools_and_after_resolution() {
        use std::{os::unix::fs::symlink, process::Command};

        let tools = tempfile::tempdir().unwrap();
        let path = format!("{}:/usr/bin:/bin", tools.path().display());
        for (manager, executable) in [("npm", "npm"), ("cargo", "cargo"), ("bundler", "bundle")] {
            symlink("/bin/false", tools.path().join(executable)).unwrap();
            let script = worker::tests::localize(&command(manager, LIMITS).unwrap())
                .replace("/proc/self/uid_map", "./uid_map");
            let run = |memory: &str, failures: &str, started: bool, success: bool| {
                let scratch = tempfile::tempdir().unwrap();
                let root = scratch.path();
                worker::tests::install(root);
                fs::write(root.join("cgroup.procs"), "0\n1\n").unwrap();
                fs::write(root.join("uid_map"), MAP).unwrap();
                fs::write(root.join("memory.max"), memory).unwrap();
                let events = format!("low 1\nhigh 2\nmax 7\noom 0\noom_kill 0\n{failures}");
                fs::write(root.join("memory.events"), events).unwrap();
                fs::write(root.join("pids.events"), "max 0\nfuture 1 2\n").unwrap();
                let result = Command::new("/bin/sh")
                    .env_clear()
                    .env("HOME", "/tmp")
                    .env("PATH", &path)
                    .current_dir(root)
                    .args(["-c", &script])
                    .output()
                    .unwrap();
                assert_eq!(root.join("renovo-deployment-marker").exists(), started);
                assert_eq!(result.status.success(), success);
                if success {
                    assert_eq!(validate_observation(&result.stdout, LIMITS, 1001), Ok(()));
                } else {
                    assert!(result.stdout.is_empty());
                }
            };
            run("67108864\n", "future 1 2\n", true, true);
            run("67108865\n", "", false, false);
            run("67108864\n", "oom_group_kill 1\n", true, false);
        }
    }

    #[test]
    fn verifies_each_tool_and_file_split_without_starting_the_manager() {
        use std::os::unix::fs::symlink;
        use std::process::Command;

        assert!(capability("unknown").is_err());
        for (manager, program) in [("npm", "npm"), ("cargo", "cargo"), ("bundler", "bundle")] {
            let tools = tempfile::tempdir().unwrap();
            let bin = tools.path();
            for utility in ["mkdir", "cat", "wc", "tail", "truncate"] {
                symlink(format!("/bin/{utility}"), bin.join(utility)).unwrap();
            }
            symlink("/usr/bin/env", bin.join("env")).unwrap();
            let source = capability(manager).unwrap();
            let run = |expected| {
                let scratch = tempfile::tempdir().unwrap();
                let result = Command::new("/bin/sh")
                    .env_clear()
                    .env("PATH", bin)
                    .current_dir(scratch.path())
                    .args(["-c", &source])
                    .output()
                    .unwrap();
                assert!(result.stdout.is_empty());
                assert_eq!(result.status.success(), expected);
            };
            run(false);
            symlink("/bin/false", bin.join(program)).unwrap();
            if manager == "cargo" {
                run(false);
                symlink("/bin/touch", bin.join("touch")).unwrap();
            }
            run(true);
            fs::remove_file(bin.join("env")).unwrap();
            run(false);
            symlink("/usr/bin/env", bin.join("env")).unwrap();
            fs::remove_file(bin.join("truncate")).unwrap();
            run(false);
        }
    }

    #[test]
    fn verifies_all_profiles_against_the_operating_uid() {
        let mut calls = 0;
        let mut request = request();
        request["runtime"]["managers"]["npm"]["timeout_secs"] = json!(40);
        let result = check(
            &serde_json::to_vec(&request).unwrap(),
            1001,
            |manager, image, limits| {
                assert_eq!(manager, if calls == 0 { "cargo" } else { "npm" });
                assert!(image.starts_with("sha256:"));
                calls += 1;
                assert_eq!(limits.memory_mib, 64);
                assert_eq!(limits.timeout_secs, 20 * calls);
                Ok(format!("{CONTROL}{MAP}").into_bytes())
            },
        );
        assert_eq!(result, Ok(2));
        assert_eq!(calls, 2);
    }

    #[test]
    fn requires_named_approvals_before_the_first_probe() {
        let mut req = request();
        let runtime = &req["runtime"];
        let outer = json!([1, 1001, runtime]);
        let mut positional_runtime = req.clone();
        positional_runtime["runtime"] = json!([1, 64, 2, runtime["managers"]]);
        let npm = &mut req["runtime"]["managers"]["npm"];
        *npm = json!([npm["image"], 64, 20]);
        for malformed in [outer, positional_runtime, req] {
            let bytes = serde_json::to_vec(&malformed).unwrap();
            assert_eq!(
                check(&bytes, 1001, |_, _, _| panic!("unexpected probe")),
                Err(INVALID)
            );
        }
    }

    #[test]
    fn refuses_bad_service_or_late_policy_before_any_launch() {
        for (key, value) in [
            ("/schema", json!(2)),
            ("/service_uid", json!(0)),
            ("/service_uid", json!(1002)),
            ("/runtime/schema", json!(0)),
            ("/runtime/workers", json!(17)),
            ("/runtime/capacity_mib", json!(63)),
            ("/runtime/managers", json!({})),
            ("/runtime/managers/npm/image", json!("untrusted")),
            ("/runtime/managers/npm/timeout_secs", json!(0)),
            ("/runtime/managers/npm/memory_mib", json!(65)),
        ] {
            let mut req = request();
            *req.pointer_mut(key).unwrap() = value;
            let bytes = serde_json::to_vec(&req).unwrap();
            assert!(check(&bytes, 1001, |_, _, _| panic!("unexpected probe")).is_err());
        }
    }

    #[test]
    fn rejects_unmapped_root_shared_worker_and_ambiguous_reports() {
        for map in [
            "0 0 4294967295\n",
            "0 1001 1\n",
            "0 1001 1\n65534 1001 1\n",
            "0 1001 1\n65534 0 1\n",
            "0 1001 1\n65534 2 1\n65534 3 1\n",
            "0 1001 1\n65534 4294967295 2\n",
            "0 1001 1\n65534 2 1 trailing\n",
            "0 1001 1\n65534 2 1",
        ] {
            assert!(
                validate_observation(format!("{CONTROL}{map}").as_bytes(), LIMITS, 1001).is_err()
            );
        }
        assert!(
            validate_observation(
                format!("max\n64\n1 1\nUID_MAP\n{MAP}").as_bytes(),
                LIMITS,
                1001
            )
            .is_err()
        );
    }
}
