//! Local supervisor command. Only aggregate counters may leave on stdout.
use super::{BAD, Denied, PrivateFiles, Source, length, pin, private_state};
use crate::{
    dispatch::{BatchPermit, DispatchStats, SupervisorBudget},
    sandbox::inspection::Ledger,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufRead, BufWriter, Read, Write},
    os::{fd::AsRawFd, unix::fs::MetadataExt},
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Control<'a> {
    schema: u8,
    repository: &'a str,
    revision: &'a str,
    policy_sha256: &'a str,
    policy: &'a Path,
    state: &'a Path,
    secrets: &'a Path,
    #[serde(default, deserialize_with = "explicit_scope")]
    scoped_credentials: Option<bool>,
    #[serde(default, deserialize_with = "explicit_scope")]
    isolate_workspace_tokens: Option<bool>,
    launches: &'a Path,
    output: &'a Path,
}

// Only omission can select a schema default. Reject null and non-booleans.
fn explicit_scope<'de, D: serde::Deserializer<'de>>(data: D) -> Result<Option<bool>, D::Error> {
    bool::deserialize(data).map(Some)
}

#[derive(Debug, PartialEq, Eq)]
enum FileMode {
    Raw,
    Scoped,
    Workspace,
}

impl Control<'_> {
    fn file_mode(&self) -> Result<FileMode, Denied> {
        match (
            self.schema,
            self.scoped_credentials,
            self.isolate_workspace_tokens,
        ) {
            (1, None | Some(false), None) => Ok(FileMode::Raw),
            (1, Some(true), None) | (2, None | Some(true), None) => Ok(FileMode::Scoped),
            (2, None | Some(true), Some(true)) => Ok(FileMode::Workspace),
            _ => Err(BAD),
        }
    }
}

#[derive(Serialize)]
pub struct Summary {
    schema: u8,
    files: usize,
    bytes: usize,
}

/// An operator-only view of one invocation. Nested errors are never serialized.
#[derive(Serialize)]
pub struct PrivateReport {
    schema: u8,
    success: bool,
    stats: DispatchStats,
    artifacts: Option<Summary>,
}

impl PrivateReport {
    #[must_use]
    pub fn success(&self) -> bool {
        self.success
    }

    fn collect(run: impl FnOnce(&mut DispatchStats) -> Result<Summary, Denied>) -> Self {
        let mut stats = DispatchStats::default();
        let artifacts = run(&mut stats).ok();
        Self {
            schema: 1,
            success: artifacts.is_some(),
            stats,
            artifacts,
        }
    }
}

fn directories(control: &Control<'_>, owner: u32) -> Result<(), Denied> {
    let paths = [
        control.policy.parent().ok_or(BAD)?,
        control.state,
        control.secrets,
        control.launches,
        control.output,
    ];
    let mut ids = std::collections::BTreeSet::new();
    for (i, path) in paths.iter().enumerate() {
        if !path.is_absolute()
            || fs::canonicalize(path).map_err(|_| BAD)?.as_os_str() != path.as_os_str()
            || !ids.insert(private_state(path, owner)?)
            || paths[..i]
                .iter()
                .any(|other| path.starts_with(other) || other.starts_with(path))
        {
            return Err(BAD);
        }
    }
    Ok(())
}

struct Output {
    directory: File,
    path: PathBuf,
    owner: u32,
}

impl Output {
    fn open(path: &Path, owner: u32) -> Result<Self, Denied> {
        let id = private_state(path, owner)?;
        let directory = File::open(path).map_err(|_| BAD)?;
        let info = directory.metadata().map_err(|_| BAD)?;
        if (info.dev(), info.ino()) != id {
            return Err(BAD);
        }
        directory.try_lock().map_err(|_| BAD)?;
        let out = Self {
            directory,
            path: path.to_owned(),
            owner,
        };
        out.require_empty()?;
        Ok(out)
    }

    fn root(&self) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}", self.directory.as_raw_fd()))
    }

    // The advisory lock protects the descriptor, not its name in the parent.
    fn check_directory(&self) -> Result<(), Denied> {
        let info = self.directory.metadata().map_err(|_| BAD)?;
        if private_state(&self.path, self.owner)? != (info.dev(), info.ino())
            || fs::canonicalize(&self.path).map_err(|_| BAD)? != self.path
        {
            return Err(BAD);
        }
        Ok(())
    }

    fn require_empty(&self) -> Result<(), Denied> {
        self.check_directory()?;
        if fs::read_dir(self.root()).map_err(|_| BAD)?.next().is_some() {
            return Err(BAD);
        }
        Ok(())
    }

    fn store(self, files: &BTreeMap<String, String>) -> Result<Summary, Denied> {
        self.require_empty()?;
        let root = self.root();
        let mut private = tempfile::NamedTempFile::new_in(&root).map_err(|_| BAD)?;
        let info = private.as_file().metadata().map_err(|_| BAD)?;
        if info.mode() & 0o7777 != 0o600 || info.nlink() != 1 {
            return Err(BAD);
        }
        {
            let mut writer = BufWriter::new(private.as_file_mut());
            serde_json::to_writer(&mut writer, files).map_err(|_| BAD)?;
            writer.flush().map_err(|_| BAD)?;
        }
        private.as_file().sync_all().map_err(|_| BAD)?;
        self.check_directory()?;
        let target = root.join("artifacts.json");
        let saved = private.persist_noclobber(&target).map_err(|_| BAD)?;
        self.directory.sync_all().map_err(|_| BAD)?;
        self.check_directory()?;
        let entry = fs::symlink_metadata(target).map_err(|_| BAD)?;
        let saved = saved.metadata().map_err(|_| BAD)?;
        if (entry.dev(), entry.ino()) != (saved.dev(), saved.ino())
            || entry.uid() != self.owner
            || entry.mode() & 0o7777 != 0o600
            || entry.nlink() != 1
        {
            return Err(BAD);
        }
        Ok(Summary {
            schema: 1,
            files: files.len(),
            bytes: files.values().map(String::len).sum(),
        })
    }
}

/// Consume a private, trusted JSON control line and an ordinary artifact
/// batch from one private input stream. Return counts only. Never print
/// source data, registry metadata, paths or nested errors.
pub fn private_artifacts(input: impl BufRead) -> Result<Summary, Denied> {
    guarded(input, &mut DispatchStats::default(), None)
}

/// Execute once and return only volume and scheduler counters. On failure
/// callers must still treat the batch as rejected, regardless of counts.
pub fn private_artifacts_report(input: impl BufRead) -> PrivateReport {
    PrivateReport::collect(|stats| guarded(input, stats, None))
}

/// Require enough shared worker capacity before consuming the policy pin.
/// A rejected report does not distinguish capacity refusal from a later
/// failure. Always inspect the private replay state before retrying.
pub fn private_artifacts_report_with_budget(
    input: impl BufRead,
    budget: &SupervisorBudget,
) -> PrivateReport {
    PrivateReport::collect(|stats| guarded(input, stats, Some(budget)))
}

fn guarded(
    input: impl BufRead,
    stats: &mut DispatchStats,
    budget: Option<&SupervisorBudget>,
) -> Result<Summary, Denied> {
    crate::isolation::paired::require_private_process()?;
    run(
        input,
        stats,
        budget,
        #[cfg(test)]
        None,
    )
}

#[cfg(test)]
pub(crate) fn run_with_test_ca(input: impl BufRead, ca: PathBuf) -> PrivateReport {
    PrivateReport::collect(|stats| run(input, stats, None, Some(ca)))
}

struct Prepared<'a> {
    permit: Option<BatchPermit<'a>>,
    repository: String,
    revision: String,
    source: Source,
    store: PrivateFiles,
    body: Zeroizing<Vec<u8>>,
    ledger: Ledger,
    output: Output,
}

#[derive(Serialize)]
pub struct ScopeReport {
    schema: u8,
    offline: bool,
    scopes_checked: usize,
}

/// Consume a separate inspection-only approval and verify bound files
/// without creating a client, launching workers or persisting artifacts.
pub fn check_scopes(input: impl BufRead) -> Result<ScopeReport, Denied> {
    crate::isolation::paired::require_private_process()?;
    let mut batch = prepare(input, true, None)?;
    let scopes_checked = batch.source.check_files(
        &batch.repository,
        &batch.revision,
        &batch.body,
        &mut batch.store,
    )?;
    Ok(ScopeReport {
        schema: 1,
        offline: true,
        scopes_checked,
    })
}

// Charge the exact bytes that will later enter the ordinary dispatcher.
// The projection cannot authorize work. The normal parser still checks
// the complete batch, including the manager profiles and manifests.
fn charge<'a>(body: &[u8], budget: &'a SupervisorBudget) -> Result<BatchPermit<'a>, Denied> {
    #[derive(Deserialize)]
    struct Capacity {
        capacity_mib: std::num::NonZeroU64,
    }
    let request: Capacity = crate::unique_json::from_object(body).map_err(|_| BAD)?;
    budget.reserve(request.capacity_mib).map_err(|_| BAD)
}

fn prepare(
    mut input: impl BufRead,
    require_scoped: bool,
    budget: Option<&SupervisorBudget>,
) -> Result<Prepared<'_>, Denied> {
    const HEADER: u64 = 64 * 1024;
    const BATCH: u64 = 16 * 1024 * 1024;
    let mut header = Zeroizing::new(Vec::with_capacity(HEADER as usize + 1));
    let count = input
        .by_ref()
        .take(HEADER + 1)
        .read_until(b'\n', &mut header)
        .map_err(|_| BAD)?;
    if count > HEADER as usize || header.last() != Some(&b'\n') {
        return Err(BAD);
    }
    let control: Control<'_> = crate::unique_json::from_object(&header).map_err(|_| BAD)?;
    let mode = control.file_mode()?;
    if require_scoped && mode == FileMode::Raw {
        return Err(BAD);
    }
    let digest = pin(control.policy_sha256)?;
    let mut body = Zeroizing::new(Vec::new());
    input
        .take(BATCH + 1)
        .read_to_end(&mut body)
        .map_err(|_| BAD)?;
    if body.is_empty() || body.len() > BATCH as usize {
        return Err(BAD);
    }
    let permit = budget.map(|pool| charge(&body, pool)).transpose()?;
    let owner = fs::metadata("/proc/self").map_err(|_| BAD)?.uid();
    directories(&control, owner)?;
    let output = Output::open(control.output, owner)?;
    let ledger = Ledger::open(control.launches).map_err(|_| BAD)?;
    if !ledger.entries().map_err(|_| BAD)?.is_empty() {
        return Err(BAD);
    }
    let store = match mode {
        FileMode::Workspace => PrivateFiles::open_workspace_scoped(control.secrets)?,
        FileMode::Scoped => PrivateFiles::open_scoped(control.secrets)?,
        FileMode::Raw => PrivateFiles::open(control.secrets)?,
    };
    let info = fs::symlink_metadata(control.policy).map_err(|_| BAD)?;
    length(&info, owner)?;
    let policy = File::open(control.policy).map_err(|_| BAD)?;
    let opened = policy.metadata().map_err(|_| BAD)?;
    if (info.dev(), info.ino()) != (opened.dev(), opened.ino()) {
        return Err(BAD);
    }
    let source = Source::load(policy, digest, control.state)?;
    Ok(Prepared {
        permit,
        repository: control.repository.to_owned(),
        revision: control.revision.to_owned(),
        source,
        store,
        body,
        ledger,
        output,
    })
}

fn run(
    input: impl BufRead,
    stats: &mut DispatchStats,
    budget: Option<&SupervisorBudget>,
    #[cfg(test)] ca: Option<PathBuf>,
) -> Result<Summary, Denied> {
    let Prepared {
        permit: _permit,
        repository,
        revision,
        source,
        mut store,
        body,
        ledger,
        output,
    } = prepare(input, false, budget)?;
    #[cfg(test)]
    let source = {
        let mut source = source;
        source.test_ca = ca;
        source
    };
    let files = source
        .tracked_artifacts_measured(&repository, &revision, &body, &mut store, &ledger, stats)
        .map_err(|_| BAD)?;
    output.store(&files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn private_reservations_require_one_unambiguous_capacity() {
        let pool = SupervisorBudget::new(std::num::NonZeroU64::MAX);
        for bad in [
            r#"{}"#,
            r#"[64]"#,
            r#"{"capacity_mib":null}"#,
            r#"{"capacity_mib":0}"#,
            r#"{"capacity_mib":128.0}"#,
            r#"{"capacity_mib":18446744073709551616}"#,
            r#"{"capacity_mib":128,"capacity_\u006dib":1}"#,
            r#"{"capacity_mib":128}{}"#,
        ] {
            assert!(charge(bad.as_bytes(), &pool).is_err());
            assert_eq!(pool.available_mib(), u64::MAX);
        }
        let exact = br#"{"files":{"capacity_mib":1},"capacity_mib":18446744073709551615}"#;
        let held = charge(exact, &pool).unwrap();
        assert_eq!(pool.available_mib(), 0);
        drop(held);
        assert_eq!(pool.available_mib(), u64::MAX);
    }

    #[test]
    fn exhausted_supervisor_budget_leaves_the_policy_pin_unused() {
        use sha2::{Digest, Sha256};
        use std::num::NonZeroU64;
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        for name in ["policy", "state", "secrets", "launches", "output"] {
            let dir = root.join(name);
            fs::create_dir(&dir).unwrap();
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).unwrap();
        }
        // Loadable file with no usable approval or credential. A funded
        // attempt consumes the pin but cannot authorize a real lookup.
        let bytes = b"{}";
        let digest = format!("{:x}", Sha256::digest(bytes));
        let policy = root.join("policy/grant");
        fs::write(&policy, bytes).unwrap();
        fs::set_permissions(&policy, fs::Permissions::from_mode(0o600)).unwrap();
        let control = serde_json::json!({
            "schema":2,"repository":"owner/repo","revision":"a".repeat(40),
            "policy":policy,"policy_sha256":digest,"state":root.join("state"),
            "secrets":root.join("secrets"),"launches":root.join("launches"),
            "output":root.join("output")
        });
        let input = format!("{control}\n{{\"capacity_mib\":128}}");
        let marker = root.join("state").join(format!("used-{digest}"));
        let pool = SupervisorBudget::new(NonZeroU64::new(128).unwrap());
        let deny = || {
            let mut stats = DispatchStats::default();
            assert!(run(input.as_bytes(), &mut stats, Some(&pool), None).is_err());
            assert_eq!(stats, DispatchStats::default());
            for name in ["secrets", "launches", "output"] {
                assert!(fs::read_dir(root.join(name)).unwrap().next().is_none());
            }
        };
        let held = pool.reserve(NonZeroU64::MIN).unwrap();
        deny();
        assert!(!marker.try_exists().unwrap());
        assert_eq!(pool.available_mib(), 127);
        drop(held);
        deny();
        assert!(marker.is_file());
        assert_eq!(pool.available_mib(), 128);
        deny();
        assert_eq!(pool.available_mib(), 128);
    }

    #[test]
    fn positional_control_cannot_select_a_credential_format() {
        let input = br#"[2,"org/repo","a","b","grant","state","tokens",true,"ledger","output"]"#;
        assert!(crate::unique_json::from_object::<Control<'_>>(input).is_err());
    }

    #[test]
    fn control_schema_selects_exactly_one_file_format() {
        let mode = |schema: u8, field: &str| {
            let input = format!(
                r#"{{"schema":{schema},"repository":"org/repo","revision":"a",
                "policy_sha256":"b","policy":"grant","state":"state","secrets":"tokens",
                "launches":"ledger","output":"output"{field}}}"#
            );
            let control: Control<'_> =
                crate::unique_json::from_object(input.as_bytes()).map_err(|_| BAD)?;
            control.file_mode()
        };
        let raw = r#","scoped_credentials":false"#;
        let bound = r#","scoped_credentials":true"#;
        assert_eq!(mode(1, ""), Ok(FileMode::Raw));
        assert_eq!(mode(1, raw), Ok(FileMode::Raw));
        assert_eq!(mode(1, bound), Ok(FileMode::Scoped));
        assert_eq!(mode(2, ""), Ok(FileMode::Scoped));
        assert_eq!(mode(2, bound), Ok(FileMode::Scoped));
        assert!(mode(2, raw).is_err());
        assert!(mode(3, bound).is_err());
        let isolated = r#","isolate_workspace_tokens":true"#;
        assert_eq!(mode(2, isolated), Ok(FileMode::Workspace));
        assert_eq!(
            mode(2, &format!("{bound}{isolated}")),
            Ok(FileMode::Workspace)
        );
        assert!(mode(2, &format!("{raw}{isolated}")).is_err());
        assert!(mode(1, isolated).is_err());
        assert!(mode(1, &format!("{bound}{isolated}")).is_err());
        for schema in [1, 2] {
            assert!(mode(schema, r#","scoped_credentials":null"#).is_err());
            assert!(mode(schema, r#","scoped_credentials":"true""#).is_err());
            assert!(mode(schema, &format!("{bound}{bound}")).is_err());
            assert!(mode(schema, r#","isolate_workspace_tokens":false"#).is_err());
            assert!(mode(schema, r#","isolate_workspace_tokens":null"#).is_err());
            assert!(mode(schema, r#","isolate_workspace_tokens":"true""#).is_err());
            assert!(mode(schema, &format!("{isolated}{isolated}")).is_err());
        }
    }

    #[test]
    fn a_failed_batch_keeps_only_reservation_counts() {
        let report = PrivateReport::collect(|stats| {
            stats.queued_jobs = 2;
            stats.queued_mib = 256;
            stats.accepted_jobs = 1;
            stats.peak_outstanding_jobs = 1;
            stats.peak_reserved_mib = 128;
            Err(Denied::Transport)
        });
        assert!(!report.success());
        assert!(
            serde_json::to_value(report).unwrap()
                == serde_json::json!({
                    "schema":1,"success":false,"artifacts":null,
                    "stats":{"queued_jobs":2,"queued_mib":256,"pending_jobs":0,"pending_mib":0,
                        "peak_reserved_mib":128,"peak_outstanding_jobs":1,"budget_stalls":0,
                        "accepted_jobs":1,"reserved_at_exit_mib":0}
                })
        );
    }

    #[test]
    fn private_output_does_not_disclose_or_overwrite_artifacts() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::set_permissions(root, fs::Permissions::from_mode(0o700)).unwrap();
        let owner = fs::metadata(root).unwrap().uid();
        let files = BTreeMap::from([("hidden/Gemfile.lock".into(), "sensitive".into())]);
        let out = Output::open(root, owner).unwrap();
        assert!(Output::open(root, owner).is_err());
        let report = out.store(&files).unwrap();
        assert!(
            serde_json::to_value(report).unwrap()
                == serde_json::json!({"schema":1,"files":1,"bytes":9})
        );
        let saved = root.join("artifacts.json");
        assert_eq!(fs::metadata(&saved).unwrap().mode() & 0o7777, 0o600);
        assert!(Output::open(root, owner).is_err());
        assert!(
            serde_json::from_reader::<_, BTreeMap<String, String>>(File::open(saved).unwrap())
                .unwrap()
                == files
        );
    }

    #[test]
    fn changed_output_directory_rejects_publication_after_dispatch() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("output");
        let moved = dir.path().join("moved");
        let owner = fs::metadata(dir.path()).unwrap().uid();
        let create = || {
            fs::create_dir(&root).unwrap();
            fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        };
        create();
        let out = Output::open(&root, owner).unwrap();
        fs::rename(&root, &moved).unwrap();
        create();
        assert!(out.store(&BTreeMap::new()).is_err());
        assert!(!moved.join("artifacts.json").exists());
        let out = Output::open(&root, owner).unwrap();
        fs::set_permissions(&root, fs::Permissions::from_mode(0o750)).unwrap();
        assert!(out.store(&BTreeMap::new()).is_err());
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700)).unwrap();
        let out = Output::open(&root, owner).unwrap();
        fs::write(root.join("unexpected"), b"").unwrap();
        assert!(out.store(&BTreeMap::new()).is_err());
        assert!(!root.join("artifacts.json").exists());
    }

    #[test]
    fn concurrent_output_creation_cannot_be_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::set_permissions(root, fs::Permissions::from_mode(0o700)).unwrap();
        let owner = fs::metadata(root).unwrap().uid();
        let out = Output::open(root, owner).unwrap();
        let saved = root.join("artifacts.json");
        fs::write(&saved, b"existing").unwrap();
        assert!(out.store(&BTreeMap::new()).is_err());
        assert!(fs::read(saved).unwrap() == b"existing");
    }
}
