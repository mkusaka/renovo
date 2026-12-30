//! Linux supervisor policy snapshot. The expected digest must arrive over
//! a separate authenticated administrator channel. The file holds opaque
//! lookup handles only. The broker resolves them after complete preflight.
use super::{Approved, Binding, Denied, Job, RegistryGrant, preflight_jobs};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::{self, File, Metadata, OpenOptions},
    os::{
        fd::AsRawFd,
        unix::fs::{FileExt, MetadataExt, OpenOptionsExt},
    },
    path::Path,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;

mod command;
mod supervisor;
#[cfg(test)]
pub(crate) use command::run_with_test_ca;
pub use command::{
    PrivateReport, ScopeReport, Summary, check_scopes, private_artifacts, private_artifacts_report,
    private_artifacts_report_with_budget,
};
pub use supervisor::{JobMetadata, PackageMetadata, PrivateFiles, SecretStore};

fn pin(hex: &str) -> Result<[u8; 32], Denied> {
    if hex.len() != 64
        || !hex
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err(BAD);
    }
    let mut result = [0; 32];
    for (byte, pair) in result.iter_mut().zip(hex.as_bytes().as_chunks::<2>().0) {
        *byte =
            u8::from_str_radix(std::str::from_utf8(pair).map_err(|_| BAD)?, 16).map_err(|_| BAD)?;
    }
    Ok(result)
}

// Only a missing field represents an unbound metadata-only approval.
// Explicit null and malformed hexadecimal strings are never accepted.
fn batch_pin<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<[u8; 32]>, D::Error> {
    let hex = <&str>::deserialize(d)?;
    pin(hex)
        .map(Some)
        .map_err(|_| serde::de::Error::custom("invalid batch pin"))
}

fn valid_handle(handle: &str) -> bool {
    (1..=64).contains(&handle.len())
        && handle
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

const BAD: Denied = Denied::OutsideJob;
const MAX_BYTES: u64 = 256 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Policy<'a> {
    schema: u8,
    #[serde(default, deserialize_with = "batch_pin")]
    batch_sha256: Option<[u8; 32]>,
    repository: &'a str,
    revision: &'a str,
    issued_at: u64,
    expires_at: u64,
    #[serde(borrow)]
    routes: Vec<RouteRecord<'a>>,
}

// The routes list is an array. Its elements must be named records.
#[derive(Deserialize)]
struct RouteRecord<'a>(#[serde(borrow, deserialize_with = "crate::unique_json::object")] Route<'a>);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Route<'a> {
    workspace: &'a str,
    manager: &'a str,
    datasource: &'a str,
    package: &'a str,
    endpoint: &'a str,
    handle: &'a str,
}

fn length(info: &Metadata, owner: u32) -> Result<usize, Denied> {
    if !info.is_file()
        || info.uid() != owner
        || info.nlink() != 1
        || !matches!(info.mode() & 0o7777, 0o400 | 0o600)
        || !(1..=MAX_BYTES).contains(&info.len())
    {
        return Err(BAD);
    }
    Ok(info.len() as usize)
}

fn private_state(path: &Path, owner: u32) -> Result<(u64, u64), Denied> {
    let info = fs::symlink_metadata(path).map_err(|_| BAD)?;
    if !info.is_dir() || info.uid() != owner || info.mode() & 0o7777 != 0o700 {
        return Err(BAD);
    }
    Ok((info.dev(), info.ino()))
}

fn check_marker(path: &Path, marker: &File, owner: u32) -> Result<(), Denied> {
    let entry = fs::symlink_metadata(path).map_err(|_| BAD)?;
    let info = marker.metadata().map_err(|_| BAD)?;
    if !info.is_file()
        || info.nlink() != 1
        || info.uid() != owner
        || info.mode() & 0o7777 != 0o600
        || info.len() != 0
        || (entry.dev(), entry.ino()) != (info.dev(), info.ino())
    {
        return Err(BAD);
    }
    Ok(())
}

// The service controls the parent path and retains this directory across
// restarts. Never replace an existing marker, including one left by a crash.
fn claim(path: &Path, owner: u32, digest: &sha2::digest::Output<Sha256>) -> Result<(), Denied> {
    let identity = private_state(path, owner)?;
    let directory = File::open(path).map_err(|_| BAD)?;
    let info = directory.metadata().map_err(|_| BAD)?;
    if (info.dev(), info.ino()) != identity {
        return Err(BAD);
    }
    let name = format!("/proc/self/fd/{}/used-{digest:x}", directory.as_raw_fd());
    let name = Path::new(&name);
    let marker = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(name)
        .map_err(|_| BAD)?;
    check_marker(name, &marker, owner)?;
    marker.sync_all().map_err(|_| BAD)?;
    directory.sync_all().map_err(|_| BAD)?;
    if private_state(path, owner)? != identity {
        return Err(BAD);
    }
    check_marker(name, &marker, owner)
}

/// One broker-side admission attempt per pinned snapshot. This type never
/// implements Debug or Serialize and no worker needs a reference to it.
pub struct Source {
    body: Zeroizing<Vec<u8>>,
    clock: Option<(Instant, SystemTime)>,
    #[cfg(test)]
    pub(crate) test_ca: Option<std::path::PathBuf>,
}

enum Purpose<'a> {
    Metadata,
    Dispatch(&'a [u8]),
    CheckScopes(&'a [u8]),
}

impl Source {
    /// Pass an already-open regular file from a trusted private directory.
    /// Verify the complete file from offset zero regardless of caller cursor.
    /// All supervisors must share a persistent, service-owned 0700 state
    /// directory. Loading consumes the pin before any admission or lookup.
    pub fn load(file: File, expected_sha256: [u8; 32], state: &Path) -> Result<Self, Denied> {
        let clock = Some((Instant::now(), SystemTime::now()));
        let owner = fs::metadata("/proc/self").map_err(|_| BAD)?.uid();
        let size = || length(&file.metadata().map_err(|_| BAD)?, owner);
        let mut body = Zeroizing::new(vec![0; size()?]);
        file.read_exact_at(&mut body, 0).map_err(|_| BAD)?;
        let digest = Sha256::digest(&*body);
        if size()? != body.len() || digest[..] != expected_sha256 {
            return Err(BAD);
        }
        claim(state, owner, &digest)?;
        Ok(Self {
            body,
            clock,
            #[cfg(test)]
            test_ca: None,
        })
    }

    /// Bind the snapshot to the verified repository revision and complete
    /// job list before resolving any handle. Errors also consume admission.
    pub fn preflight<'a>(
        &'a mut self,
        repository: &'a str,
        revision: &str,
        jobs: &'a [Job],
    ) -> Result<Vec<Vec<Approved<'a, &'a str>>>, Denied> {
        self.preflight_bound(repository, revision, jobs, Purpose::Metadata)
    }

    fn preflight_bound<'a>(
        &'a mut self,
        repository: &'a str,
        revision: &str,
        jobs: &'a [Job],
        purpose: Purpose<'_>,
    ) -> Result<Vec<Vec<Approved<'a, &'a str>>>, Denied> {
        let (start, wall) = self.clock.take().ok_or(BAD)?;
        let policy: Policy<'_> = crate::unique_json::from_object(&self.body).map_err(|_| BAD)?;
        // The expected pin comes exclusively from the authenticated grant.
        // Hash exactly the immutable bytes also consumed by the dispatcher.
        match (policy.schema, policy.batch_sha256, purpose) {
            (1, None, Purpose::Metadata) => (),
            (2, Some(expected), Purpose::Dispatch(input))
            | (3, Some(expected), Purpose::CheckScopes(input))
                if Sha256::digest(input)[..] == expected => {}
            _ => return Err(BAD),
        }
        if policy.repository != repository
            || policy.revision != revision
            || !matches!(revision.len(), 40 | 64)
            || revision.bytes().all(|b| b == b'0')
            || !revision
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            || !(1..=4096).contains(&policy.routes.len())
        {
            return Err(BAD);
        }
        let elapsed = wall
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Denied::Expired)?;
        if policy.issued_at > elapsed.as_secs()
            || policy.expires_at.saturating_sub(policy.issued_at) > 60
        {
            return Err(Denied::Expired);
        }
        let remaining = Duration::from_secs(policy.expires_at)
            .checked_sub(elapsed)
            .ok_or(Denied::Expired)?;
        let expires = start.checked_add(remaining).ok_or(Denied::Expired)?;
        let mut handles = BTreeSet::new();
        let mut bindings = Vec::with_capacity(policy.routes.len());
        for RouteRecord(route) in policy.routes {
            if !valid_handle(route.handle) || !handles.insert(route.handle) {
                return Err(BAD);
            }
            bindings.push(Binding {
                handle: route.handle,
                grant: RegistryGrant {
                    repository,
                    workspace: route.workspace,
                    manager: route.manager,
                    datasource: route.datasource,
                    package: route.package,
                    endpoint: route.endpoint,
                    expires,
                },
            });
        }
        preflight_jobs(repository, jobs, bindings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isolation::gateway_tests::job;
    use serde_json::{Value, json};
    use std::{io::Write, os::unix::fs::PermissionsExt};

    const REPO: &str = "owner/repo";
    const REV: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    fn policy() -> Value {
        json!({
            "schema":1,"repository":REPO,"revision":REV,"issued_at":1000,"expires_at":1060,
            "routes":[
                {"workspace":"web","manager":"bundler","datasource":"rubygems","package":"demo",
                 "endpoint":"https://ruby.example.invalid/demo","handle":"ruby-1"},
                {"workspace":"web","manager":"npm","datasource":"npm","package":"demo",
                 "endpoint":"https://npm.example.invalid/demo","handle":"npm-1"}
            ]
        })
    }

    fn jobs() -> [Job; 2] {
        let mut ruby = job();
        ruby.manager = "bundler".into();
        let dep = &mut ruby.updates[0].dep;
        dep.manager = ruby.manager.clone();
        dep.datasource = "rubygems".into();
        dep.file = "web/Gemfile".into();
        [job(), ruby]
    }

    fn fixture(bytes: &[u8]) -> tempfile::NamedTempFile {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.as_file()
            .set_permissions(fs::Permissions::from_mode(0o600))
            .unwrap();
        file.write_all(bytes).unwrap();
        file
    }

    fn private_dir() -> tempfile::TempDir {
        let state = tempfile::tempdir().unwrap();
        fs::set_permissions(state.path(), fs::Permissions::from_mode(0o700)).unwrap();
        state
    }

    fn source(value: &Value) -> Source {
        let bytes = serde_json::to_vec(value).unwrap();
        let file = fixture(&bytes);
        // The shared offset is at EOF. Reading must still check every byte.
        let mut source = Source::load(
            file.as_file().try_clone().unwrap(),
            Sha256::digest(&bytes).into(),
            private_dir().path(),
        )
        .unwrap();
        source.clock = Some((Instant::now(), UNIX_EPOCH + Duration::from_secs(1000)));
        source
    }

    #[test]
    fn consumes_pinned_group_once_and_resolves_only_the_issued_job() {
        let jobs = jobs();
        let mut src = source(&policy());
        let mut plans = src.preflight(REPO, REV, &jobs).unwrap();
        assert_eq!(plans.len(), 2);
        let mut seen = Vec::new();
        let gateway = plans[0]
            .pop()
            .unwrap()
            .issue(|key| {
                seen.push(key.to_owned());
                Ok(Zeroizing::new("synthetic".into()))
            })
            .unwrap();
        assert_eq!(seen, ["npm-1"]);
        assert_eq!(
            gateway.proxy.endpoint.host_str(),
            Some("npm.example.invalid")
        );
        drop(plans);
        assert!(src.preflight(REPO, REV, &jobs).is_err());
    }

    #[test]
    fn positional_approvals_and_routes_consume_the_pin_without_authorizing() {
        let batch = b"reviewed";
        let mut data = policy();
        data["schema"] = json!(3);
        data["batch_sha256"] = json!(format!("{:x}", Sha256::digest(batch)));
        let positional = json!([
            3,
            data["batch_sha256"],
            REPO,
            REV,
            1000,
            1060,
            data["routes"]
        ]);
        let mut route = data.clone();
        route["routes"][0] = json!([
            "web",
            "bundler",
            "rubygems",
            "demo",
            "https://ruby.example.invalid/demo",
            "ruby-1"
        ]);
        for (input, allowed) in [(data, true), (positional, false), (route, false)] {
            let mut src = source(&input);
            let jobs = jobs();
            let result = src.preflight_bound(REPO, REV, &jobs, Purpose::CheckScopes(batch));
            assert_eq!(result.is_ok(), allowed);
            assert!(src.clock.is_none());
        }
    }

    #[test]
    fn null_object_ids_never_authorize_a_pinned_job() {
        let batch = b"reviewed";
        let digest = json!(format!("{:x}", Sha256::digest(batch)));
        for width in [40, 64] {
            for digit in ["0", "a"] {
                let revision = digit.repeat(width);
                for (schema, purpose) in [
                    (1, Purpose::Metadata),
                    (2, Purpose::Dispatch(batch)),
                    (3, Purpose::CheckScopes(batch)),
                ] {
                    let mut data = policy();
                    data["revision"] = json!(revision);
                    data["schema"] = json!(schema);
                    if schema != 1 {
                        data["batch_sha256"] = digest.clone();
                    }
                    let mut src = source(&data);
                    let jobs = jobs();
                    let result = src.preflight_bound(REPO, &revision, &jobs, purpose);
                    assert_eq!(result.is_ok(), digit != "0");
                    assert!(src.clock.is_none());
                }
            }
        }
    }

    #[test]
    fn rejects_bad_scope_missing_or_reused_handles_and_unknown_fields() {
        for (path, value) in [
            ("/repository", json!("other/repo")),
            ("/revision", json!("b".repeat(40))),
            ("/routes/0/workspace", json!("elsewhere")),
            ("/routes/0/manager", json!("npm")),
            ("/routes/0/datasource", json!("npm")),
            ("/routes/0/package", json!("extra")),
            (
                "/routes/0/endpoint",
                json!("http://ruby.example.invalid/demo"),
            ),
            ("/routes/0/handle", json!("npm-1")),
            ("/routes/0/handle", json!("../other")),
            ("/routes/1/handle", json!("")),
            ("/routes", json!([])),
        ] {
            let mut data = policy();
            *data.pointer_mut(path).unwrap() = value;
            assert!(source(&data).preflight(REPO, REV, &jobs()).is_err());
        }
        let mut data = policy();
        data["routes"][0]["bearer"] = json!("synthetic");
        assert!(source(&data).preflight(REPO, REV, &jobs()).is_err());
        let mut src = source(&policy());
        assert!(src.preflight(REPO, REV, &[job()]).is_err());
        assert!(src.preflight(REPO, REV, &jobs()).is_err());
    }

    #[test]
    fn rejects_future_stale_extended_and_delayed_policies() {
        for (from, until) in [
            (1001, 1010),
            (940, 1000),
            (1000, 1061),
            (1000, 999),
            (0, u64::MAX),
        ] {
            let mut data = policy();
            data["issued_at"] = json!(from);
            data["expires_at"] = json!(until);
            assert!(matches!(
                source(&data).preflight(REPO, REV, &jobs()),
                Err(Denied::Expired)
            ));
        }
        let mut src = source(&policy());
        src.clock.as_mut().unwrap().0 -= Duration::from_secs(61);
        assert!(matches!(
            src.preflight(REPO, REV, &jobs()),
            Err(Denied::Expired)
        ));
    }

    #[test]
    fn refuses_unpinned_shared_linked_nonregular_and_oversized_inputs() {
        let bytes = serde_json::to_vec(&policy()).unwrap();
        let digest = Sha256::digest(&bytes).into();
        let file = fixture(&bytes);
        let open = || File::open(file.path()).expect("open test policy for reading");
        assert!(Source::load(open(), [0; 32], private_dir().path()).is_err());
        let info = open().metadata().unwrap();
        assert!(length(&info, info.uid().wrapping_add(1)).is_err());
        let permissions = |mode| {
            open()
                .set_permissions(fs::Permissions::from_mode(mode))
                .unwrap()
        };
        permissions(0o640);
        assert!(Source::load(open(), digest, private_dir().path()).is_err());
        permissions(0o400);
        assert!(Source::load(open(), digest, private_dir().path()).is_ok());
        let directory = tempfile::tempdir().unwrap();
        fs::hard_link(file.path(), directory.path().join("second")).unwrap();
        assert!(Source::load(open(), digest, private_dir().path()).is_err());
        assert!(
            Source::load(
                File::open(directory.path()).unwrap(),
                digest,
                private_dir().path()
            )
            .is_err()
        );
        let big = fixture(b"");
        big.as_file().set_len(MAX_BYTES + 1).unwrap();
        assert!(Source::load(big.reopen().unwrap(), digest, private_dir().path()).is_err());
    }

    #[test]
    fn replay_marker_must_still_name_the_original_empty_file() {
        let state = private_dir();
        let path = state.path().join("used");
        let mut marker = File::create_new(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let owner = marker.metadata().unwrap().uid();
        assert_eq!(check_marker(&path, &marker, owner), Ok(()));
        marker.write_all(b"x").unwrap();
        assert!(check_marker(&path, &marker, owner).is_err());
        marker.set_len(0).unwrap();
        let moved = state.path().join("moved");
        fs::rename(&path, &moved).unwrap();
        assert!(check_marker(&path, &marker, owner).is_err());
        File::create_new(&path)
            .unwrap()
            .set_permissions(fs::Permissions::from_mode(0o600))
            .unwrap();
        assert!(check_marker(&path, &marker, owner).is_err());
        fs::hard_link(&moved, state.path().join("alias")).unwrap();
        assert!(check_marker(&moved, &marker, owner).is_err());
    }

    #[test]
    fn invalid_state_or_reused_pin_never_opens_a_grant() {
        let bytes = serde_json::to_vec(&policy()).unwrap();
        let digest = Sha256::digest(&bytes).into();
        let file = fixture(&bytes);
        let open = |dir: &Path| Source::load(file.reopen().unwrap(), digest, dir);
        let parent = private_dir();
        let state = private_dir();
        assert!(open(&parent.path().join("missing")).is_err());
        assert!(open(file.path()).is_err());
        let alias = parent.path().join("alias");
        std::os::unix::fs::symlink(state.path(), &alias).unwrap();
        assert!(open(&alias).is_err());
        let uid = fs::metadata(state.path()).unwrap().uid();
        assert!(private_state(state.path(), uid.wrapping_add(1)).is_err());
        fs::set_permissions(state.path(), fs::Permissions::from_mode(0o750)).unwrap();
        assert!(open(state.path()).is_err());
        fs::set_permissions(state.path(), fs::Permissions::from_mode(0o700)).unwrap();
        assert!(Source::load(file.reopen().unwrap(), [0; 32], state.path()).is_err());
        assert_eq!(fs::read_dir(state.path()).unwrap().count(), 0);
        let mut first = open(state.path()).unwrap();
        assert!(first.preflight(REPO, REV, &[]).is_err());
        drop(first);
        assert!(open(state.path()).is_err());
        let marker = fs::read_dir(state.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .metadata()
            .unwrap();
        assert_eq!(marker.len(), 0);
        assert_eq!(marker.mode() & 0o7777, 0o600);
    }

    #[test]
    fn independent_supervisors_cannot_replay_one_approval() {
        use std::{
            io::Read,
            os::{
                fd::{AsFd, OwnedFd},
                unix::net::UnixStream,
            },
            process::{Command, Stdio},
        };
        const CHILD: &str = "RENOVO_TEST_GRANT_STATE";
        const TEST: &str =
            "isolation::scoped::local::tests::independent_supervisors_cannot_replay_one_approval";
        const WAIT: Duration = Duration::from_secs(15);
        if let Some(path) = std::env::var_os(CHILD) {
            let mut gate = UnixStream::from(std::io::stdin().as_fd().try_clone_to_owned().unwrap());
            gate.set_read_timeout(Some(WAIT)).unwrap();
            let root = Path::new(&path);
            let file = File::open(root.join("grant")).unwrap();
            gate.write_all(b"R").unwrap();
            let mut pin = [0; 32];
            gate.read_exact(&mut pin).unwrap();
            let admitted = match Source::load(file, pin, &root.join("state")) {
                Ok(mut src) => {
                    src.preflight(REPO, REV, &jobs()).unwrap();
                    true
                }
                Err(Denied::OutsideJob) => false,
                Err(_) => panic!("unexpected policy failure"),
            };
            gate.write_all(&[u8::from(admitted)]).unwrap();
            return;
        }

        let root = private_dir();
        fs::DirBuilder::new()
            .create(root.path().join("state"))
            .unwrap();
        fs::set_permissions(root.path().join("state"), fs::Permissions::from_mode(0o700)).unwrap();
        let mut data = policy();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        data["issued_at"] = json!(now);
        data["expires_at"] = json!(now + 60);
        let bytes = serde_json::to_vec(&data).unwrap();
        let pin = Sha256::digest(&bytes);
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(root.path().join("grant"))
            .unwrap()
            .write_all(&bytes)
            .unwrap();
        let start = || {
            let (gate, remote) = UnixStream::pair().unwrap();
            gate.set_read_timeout(Some(WAIT)).unwrap();
            let child = Command::new(std::env::current_exe().unwrap())
                .env_clear()
                .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
                .env(CHILD, root.path())
                .args(["--exact", TEST, "--test-threads=1"])
                .stdin(Stdio::from(OwnedFd::from(remote)))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            (child, gate)
        };
        let finish = |mut pair: (std::process::Child, UnixStream)| {
            let mut result = [0];
            let delivered = pair.1.read_exact(&mut result);
            assert!(pair.0.wait().unwrap().success());
            delivered.unwrap();
            result[0]
        };
        let mut pair = [start(), start()];
        for (_, gate) in &mut pair {
            let mut ready = [0];
            gate.read_exact(&mut ready).unwrap();
            assert_eq!(&ready, b"R");
        }
        for (_, gate) in &mut pair {
            gate.write_all(&pin).unwrap();
        }
        let mut results = pair.map(finish);
        results.sort_unstable();
        assert_eq!(results, [0, 1]);
        let mut restart = start();
        let mut ready = [0];
        restart.1.read_exact(&mut ready).unwrap();
        restart.1.write_all(&pin).unwrap();
        assert_eq!(finish(restart), 0);
        assert_eq!(fs::read_dir(root.path().join("state")).unwrap().count(), 1);
    }

    fn group() -> crate::Group {
        crate::Group {
            name: "fixture".into(),
            updates: jobs().into_iter().flat_map(|j| j.updates).collect(),
        }
    }

    #[test]
    fn supervisor_preflights_all_routes_and_rechecks_cancellation_after_resolution() {
        use crate::sandbox::Cancellation;
        struct Recorder(Cancellation, Vec<String>);
        impl SecretStore for Recorder {
            fn resolve(&mut self, key: &str, _: Instant) -> Result<Zeroizing<String>, Denied> {
                self.1.push(key.to_owned());
                self.0.cancel();
                Ok(Zeroizing::new("synthetic".into()))
            }
        }
        let cancel = Cancellation::default();
        let mut store = Recorder(cancel.clone(), Vec::new());
        let mut wrong = policy();
        wrong["routes"][1]["workspace"] = json!("other");
        assert!(
            source(&wrong)
                .collect(REPO, REV, &group(), &mut store, &cancel)
                .is_err()
        );
        assert!(store.1.is_empty());
        assert!(
            source(&policy())
                .collect(REPO, REV, &group(), &mut store, &cancel)
                .is_err()
        );
        assert!(cancel.is_cancelled());
        assert_eq!(store.1, ["ruby-1"]);
        assert!(
            source(&policy())
                .collect(REPO, REV, &group(), &mut store, &cancel)
                .is_err()
        );
        assert_eq!(store.1, ["ruby-1"]);
    }

    #[test]
    fn descriptor_store_reads_only_one_private_bounded_regular_file() {
        let root = private_dir();
        let path = root.path().join("approved");
        let mut store = PrivateFiles::open(root.path()).unwrap();
        let until = Instant::now() + Duration::from_secs(15);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
            .unwrap();
        file.write_all(b"synthetic").unwrap();
        assert!(store.resolve("../approved", until).is_err());
        assert!(store.resolve("approved", Instant::now()).is_err());
        std::os::unix::fs::symlink(&path, root.path().join("linked")).unwrap();
        assert!(store.resolve("linked", until).is_err());
        assert!(store.resolve("approved", until).is_ok());
        file.set_permissions(fs::Permissions::from_mode(0o644))
            .unwrap();
        assert!(store.resolve("approved", until).is_err());
        file.set_permissions(fs::Permissions::from_mode(0o600))
            .unwrap();
        file.write_all(b"\n").unwrap();
        assert!(store.resolve("approved", until).is_err());
        file.set_len(4097).unwrap();
        assert!(store.resolve("approved", until).is_err());
        file.set_len(9).unwrap();
        fs::hard_link(&path, root.path().join("alias")).unwrap();
        assert!(store.resolve("approved", until).is_err());
    }

    fn image(hex: &str) -> Value {
        json!({"image":format!("sha256:{}",hex.repeat(64)),"memory_mib":128,"timeout_secs":20})
    }

    fn reviewed_batch() -> Value {
        json!({
            "schema":1,"workers":2,"capacity_mib":256,
            "managers":{"npm":image("a"),"bundler":image("b")},
            "group":group(),
            "files":{"web/package.json":"{\"dependencies\":{\"demo\":\"1.0.0\"}}","web/Gemfile":"gem 'demo', '1.0.0'\n"}
        })
    }

    #[test]
    fn copied_bearer_consumes_scope_approval_even_after_atomic_repair() {
        let batch = serde_json::to_vec(&reviewed_batch()).unwrap();
        let state = private_dir();
        let secrets = private_dir();
        let mut grant = policy();
        grant["schema"] = json!(3);
        grant["batch_sha256"] = json!(format!("{:x}", Sha256::digest(&batch)));
        let install = |index: usize, token: &str| {
            let mut header = policy()["routes"][index].clone();
            header["repository"] = json!(REPO);
            header["schema"] = json!(1);
            let path = secrets.path().join(header["handle"].as_str().unwrap());
            let next = secrets.path().join("next");
            fs::write(&next, format!("{header}\n{token}")).unwrap();
            fs::set_permissions(&next, fs::Permissions::from_mode(0o600)).unwrap();
            fs::rename(next, path).unwrap();
        };
        let inspect = |policy: &Value| {
            let bytes = serde_json::to_vec(policy).unwrap();
            let file = fixture(&bytes);
            let pin = Sha256::digest(&bytes).into();
            let mut source = Source::load(file.reopen().unwrap(), pin, state.path())?;
            source.clock = Some((Instant::now(), UNIX_EPOCH + Duration::from_secs(1000)));
            let mut store = PrivateFiles::open_scoped(secrets.path())?;
            source.check_files(REPO, REV, &batch, &mut store)
        };
        install(0, "shared-bearer");
        install(1, "shared-bearer");
        assert_eq!(inspect(&grant), Err(Denied::InvalidCredential));
        install(1, "own-bearer");
        assert_eq!(inspect(&grant), Err(Denied::OutsideJob));
        assert_eq!(fs::read_dir(state.path()).unwrap().count(), 1);
        grant["expires_at"] = json!(1059);
        assert_eq!(inspect(&grant), Ok(2));
        assert_eq!(fs::read_dir(state.path()).unwrap().count(), 2);
    }

    #[test]
    fn offline_batch_separates_opted_in_workspaces_and_always_separates_managers() {
        // Both npm jobs request the same package at the same mirror. A
        // third job uses RubyGems on that mirror in the web workspace.
        let mut batch = reviewed_batch();
        let mut second = job().updates.remove(0);
        second.dep.file = "api/package.json".into();
        batch["group"]["updates"]
            .as_array_mut()
            .unwrap()
            .push(json!(second));
        batch["files"]["api/package.json"] = batch["files"]["web/package.json"].clone();
        let bytes = serde_json::to_vec(&batch).unwrap();
        let inspect = |schema: u8, isolated: bool, tokens: [&str; 3]| {
            let mut grant = policy();
            grant["schema"] = json!(schema);
            grant["batch_sha256"] = json!(format!("{:x}", Sha256::digest(&bytes)));
            let routes = grant["routes"].as_array_mut().unwrap();
            let mut api = routes[1].clone();
            api["workspace"] = json!("api");
            api["handle"] = json!("npm-2");
            routes.push(api);

            let secrets = private_dir();
            for (route, token) in routes.iter_mut().zip(tokens) {
                let manager = route["manager"].as_str().unwrap();
                let workspace = route["workspace"].as_str().unwrap();
                let endpoint = format!("https://mirror.invalid/{workspace}/{manager}/demo");
                route["endpoint"] = json!(endpoint);
                let mut header = route.clone();
                header["repository"] = json!(REPO);
                header["schema"] = json!(1);
                let path = secrets.path().join(header["handle"].as_str().unwrap());
                fs::write(&path, format!("{header}\n{token}")).unwrap();
                fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            }
            let mut store = if isolated {
                PrivateFiles::open_workspace_scoped(secrets.path())
            } else {
                PrivateFiles::open_scoped(secrets.path())
            }?;
            source(&grant).check_files(REPO, REV, &bytes, &mut store)
        };

        let unique = ["ruby-token", "web-token", "api-token"];
        let shared_npm = ["ruby-token", "npm-token", "npm-token"];
        let shared_managers = ["same-token", "same-token", "api-token"];
        for isolated in [false, true] {
            assert_eq!(inspect(2, isolated, unique), Err(Denied::OutsideJob));
            assert_eq!(inspect(3, isolated, unique), Ok(3));
            assert_eq!(
                inspect(3, isolated, shared_managers),
                Err(Denied::InvalidCredential)
            );
        }
        assert_eq!(inspect(3, false, shared_npm), Ok(3));
        assert_eq!(inspect(3, true, shared_npm), Err(Denied::InvalidCredential));
    }

    #[test]
    fn dispatch_binds_the_whole_reviewed_batch_before_any_secret_lookup() {
        use crate::sandbox::inspection::Ledger;
        struct NoNetwork(usize);
        impl SecretStore for NoNetwork {
            fn resolve(&mut self, _: &str, _: Instant) -> Result<Zeroizing<String>, Denied> {
                self.0 += 1;
                Err(Denied::InvalidCredential)
            }
        }
        let batch = reviewed_batch();
        let reviewed = serde_json::to_vec(&batch).unwrap();
        let mut approval = policy();
        approval["schema"] = json!(2);
        approval["batch_sha256"] = json!(format!("{:x}", Sha256::digest(&reviewed)));
        let reject = |grant: &Value, bytes: &[u8], expected: &str| {
            let dir = private_dir();
            let ledger = Ledger::open(dir.path()).unwrap();
            let mut store = NoNetwork(0);
            let result = source(grant).tracked_artifacts(REPO, REV, bytes, &mut store, &ledger);
            assert_eq!(result.err(), Some(expected));
            assert!(ledger.entries().unwrap().is_empty());
            store.0
        };
        let test = |grant: &Value, bytes: &[u8]| reject(grant, bytes, "metadata admission failed");
        // The exact administrator-approved request reaches the resolver.
        // It always returns a synthetic refusal before opening a transport.
        assert_eq!(test(&approval, &reviewed), 1);
        for (path, change) in [
            (
                "/managers/npm/image",
                json!(format!("sha256:{}", "c".repeat(64))),
            ),
            (
                "/managers/bundler/image",
                batch["managers"]["npm"]["image"].clone(),
            ),
            ("/managers/bundler/memory_mib", json!(192)),
            ("/managers/npm/timeout_secs", json!(21)),
            ("/capacity_mib", json!(512)),
            ("/workers", json!(1)),
            ("/group/updates/0/next", json!("1.9.0")),
            ("/files/web~1Gemfile", json!("gem 'demo', '1.0.1'\n")),
        ] {
            let mut modified = batch.clone();
            *modified.pointer_mut(path).unwrap() = change;
            assert_eq!(test(&approval, &serde_json::to_vec(&modified).unwrap()), 0);
        }
        // A last-wins decoder would see the original reviewed inputs.
        // Repin the ambiguous bytes so the hash check cannot mask that bug.
        let raw = std::str::from_utf8(&reviewed).unwrap();
        for (field, extra) in [
            ("files", r#""web/pack\u0061ge.json":"stale""#.to_owned()),
            ("managers", format!(r#""n\u0070m":{}"#, image("c"))),
        ] {
            let start = format!(r#""{field}":{{"#);
            let ambiguous = raw.replace(&start, &format!("{start}{extra},"));
            assert!(ambiguous != raw);
            let input = ambiguous.as_bytes();
            let mut pinned = approval.clone();
            pinned["batch_sha256"] = json!(format!("{:x}", Sha256::digest(input)));
            assert_eq!(reject(&pinned, input, "invalid artifact batch"), 0);
        }
        // The administrator pinned these exact bytes. The last job has a
        // stale declaration, so even the first job must
        // not open its credential. Keep this distinct from hash failures.
        for (path, content) in [
            ("web/package.json", r#"{"dependencies":{"demo":"1.0.5"}}"#),
            ("web/Gemfile", "gem 'other', '1.0.0'\n"),
        ] {
            let mut modified = batch.clone();
            modified["files"][path] = json!(content);
            let input = serde_json::to_vec(&modified).unwrap();
            let mut pinned = approval.clone();
            pinned["batch_sha256"] = json!(format!("{:x}", Sha256::digest(&input)));
            assert_eq!(test(&pinned, &input), 0);
        }
        // A malformed frame fails structural admission, before the
        // authorization callback can consume the pinned approval.
        let mut malformed = batch.clone();
        malformed["files"]["web/package-lock.json"] = json!("invalid\0prior");
        let input = serde_json::to_vec(&malformed).unwrap();
        let mut pinned = approval.clone();
        pinned["batch_sha256"] = json!(format!("{:x}", Sha256::digest(&input)));
        assert_eq!(reject(&pinned, &input, "invalid artifact batch"), 0);
        let mut changed = reviewed.clone();
        changed.push(b'\n');
        assert_eq!(test(&approval, &changed), 0);
        assert_eq!(test(&policy(), &reviewed), 0);
        assert!(source(&approval).preflight(REPO, REV, &jobs()).is_err());
        for value in [
            Value::Null,
            json!(""),
            json!("A".repeat(64)),
            json!("0".repeat(64)),
        ] {
            let mut wrong = approval.clone();
            wrong["batch_sha256"] = value;
            assert_eq!(test(&wrong, &reviewed), 0);
        }
        let mut downgraded = approval.clone();
        downgraded["schema"] = json!(1);
        assert_eq!(test(&downgraded, &reviewed), 0);
        assert!(source(&downgraded).preflight(REPO, REV, &jobs()).is_err());
        approval.as_object_mut().unwrap().remove("batch_sha256");
        assert_eq!(test(&approval, &reviewed), 0);
    }
}
