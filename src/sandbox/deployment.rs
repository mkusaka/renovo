//! Credential-free diagnostic for operator-approved offline worker profiles.
use super::{Cancellation, Limits, SandboxError, check_cgroup_limits, spec, supervisor};
use std::{fs, io::Read, os::unix::fs::MetadataExt};

const INVALID: SandboxError = SandboxError::Failed;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    schema: u8,
    service_uid: u32,
    runtime: crate::dispatch::Runtime,
}

// No arguments, environment or policy text are interpolated into this script.
// Read the status of the shell itself, including its effective and saved IDs.
const CHECK: &str = r#"
set -eu
test "$HOME" = /tmp
test "$(pwd)" = /tmp
uid=0 gid=0 caps=0 restricted=0
while read -r key a b c d tail; do
    case "$key" in
        Uid:) test "$a $b $c $d" = "65534 65534 65534 65534"; uid=1 ;;
        Gid:) test "$a $b $c $d" = "65534 65534 65534 65534"; gid=1 ;;
        CapEff:) test "$a" = 0000000000000000; caps=1 ;;
        NoNewPrivs:) test "$a" = 1; restricted=1 ;;
    esac
done < /proc/self/status
test "$uid$gid$caps$restricted" = 1111
lo=0
while read -r iface tail; do
    case "$iface" in
        lo:) lo=1 ;;
        *:) exit 1 ;;
    esac
done < /proc/net/dev
test "$lo" = 1
root=0 scratch=0 unified=0
while read -r device point kind options tail; do
    case "$point,$kind,$options," in
        /,*,ro,*) root=1 ;;
        /tmp,tmpfs,rw,*) scratch=1 ;;
        /sys/fs/cgroup,cgroup2,*) unified=1 ;;
    esac
done < /proc/mounts
test "$root$scratch$unified" = 111
test ! -e renovo-deployment-marker
printf '%s' ok > renovo-deployment-marker
cat /sys/fs/cgroup/memory.max /sys/fs/cgroup/pids.max /sys/fs/cgroup/cpu.max
printf 'UID_MAP\n'
cat /proc/self/uid_map
"#;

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
    mut probe: impl FnMut(&str, Limits) -> Result<Vec<u8>, SandboxError>,
) -> Result<usize, SandboxError> {
    let request: Request = serde_json::from_slice(input).map_err(|_| INVALID)?;
    if request.schema != 1 || owner == 0 || owner != request.service_uid {
        return Err(INVALID);
    }
    let profiles = request.runtime.deployment_profiles().map_err(|_| INVALID)?;
    for &(image, limits) in &profiles {
        validate_observation(&probe(image, limits)?, limits, owner)?;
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
    check(&bytes, owner, |image, limits| {
        let flags = spec(image, &["/bin/sh", "-c", CHECK], limits)?;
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
    fn verifies_all_profiles_against_the_operating_uid() {
        let mut calls = 0;
        let mut request = request();
        request["runtime"]["managers"]["npm"]["timeout_secs"] = json!(40);
        let result = check(
            &serde_json::to_vec(&request).unwrap(),
            1001,
            |image, limits| {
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
            assert!(check(&bytes, 1001, |_, _| panic!("unexpected probe")).is_err());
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
