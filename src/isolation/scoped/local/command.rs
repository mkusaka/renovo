//! Local supervisor command. Only aggregate counters may leave on stdout.
use super::{BAD, Denied, PrivateFiles, Source, length, pin, private_state};
use crate::{dispatch::DispatchStats, sandbox::inspection::Ledger};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufRead, BufWriter, Read, Write},
    os::{fd::AsRawFd, unix::ffi::OsStringExt, unix::fs::MetadataExt},
    path::{Path, PathBuf},
};
use zeroize::{Zeroize, Zeroizing};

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
    launches: &'a Path,
    output: &'a Path,
}

// Only omission can select a schema default. Reject null and non-booleans.
fn explicit_scope<'de, D: serde::Deserializer<'de>>(data: D) -> Result<Option<bool>, D::Error> {
    bool::deserialize(data).map(Some)
}

impl Control<'_> {
    fn scoped(&self) -> Result<bool, Denied> {
        match self.schema {
            1 => Ok(self.scoped_credentials.unwrap_or(false)),
            2 if self.scoped_credentials != Some(false) => Ok(true),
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
    guarded(input, &mut DispatchStats::default())
}

/// Execute once and return only volume and scheduler counters. On failure
/// callers must still treat the batch as rejected, regardless of counts.
pub fn private_artifacts_report(input: impl BufRead) -> PrivateReport {
    PrivateReport::collect(|stats| guarded(input, stats))
}

// Reject accidental service-wide credentials before touching the control
// stream or consuming a pin. Only the launcher can remove inherited values.
fn private_process() -> Result<(), Denied> {
    crate::isolation::paired::require_private_descriptors()?;
    for name in [
        "NPM_TOKEN",
        "NODE_AUTH_TOKEN",
        "BUNDLE_RUBYGEMS__ORG",
        "CARGO_REGISTRY_TOKEN",
        "CARGO_REGISTRIES_CRATES_IO_TOKEN",
        "DOCKER_AUTH_CONFIG",
        "REGISTRY_AUTH_FILE",
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "GITLAB_TOKEN",
        "RENOVATE_TOKEN",
    ] {
        if let Some(value) = std::env::var_os(name) {
            value.into_vec().zeroize();
            return Err(BAD);
        }
    }
    Ok(())
}

fn guarded(input: impl BufRead, stats: &mut DispatchStats) -> Result<Summary, Denied> {
    private_process()?;
    run(
        input,
        stats,
        #[cfg(test)]
        None,
    )
}

#[cfg(test)]
pub(crate) fn run_with_test_ca(input: impl BufRead, ca: PathBuf) -> PrivateReport {
    PrivateReport::collect(|stats| run(input, stats, Some(ca)))
}

struct Prepared {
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
    private_process()?;
    let mut batch = prepare(input, true)?;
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

fn prepare(mut input: impl BufRead, require_scoped: bool) -> Result<Prepared, Denied> {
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
    let control: Control<'_> = serde_json::from_slice(&header).map_err(|_| BAD)?;
    let scoped = control.scoped()?;
    if require_scoped && !scoped {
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
    let owner = fs::metadata("/proc/self").map_err(|_| BAD)?.uid();
    directories(&control, owner)?;
    let output = Output::open(control.output, owner)?;
    let ledger = Ledger::open(control.launches).map_err(|_| BAD)?;
    if !ledger.entries().map_err(|_| BAD)?.is_empty() {
        return Err(BAD);
    }
    let store = if scoped {
        PrivateFiles::open_scoped(control.secrets)?
    } else {
        PrivateFiles::open(control.secrets)?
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
    #[cfg(test)] ca: Option<PathBuf>,
) -> Result<Summary, Denied> {
    let Prepared {
        repository,
        revision,
        source,
        mut store,
        body,
        ledger,
        output,
    } = prepare(input, false)?;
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
    fn control_schema_selects_exactly_one_file_format() {
        let mode = |schema: u8, field: &str| {
            let input = format!(
                r#"{{"schema":{schema},"repository":"org/repo","revision":"a",
                "policy_sha256":"b","policy":"grant","state":"state","secrets":"tokens",
                "launches":"ledger","output":"output"{field}}}"#
            );
            let control: Control<'_> = serde_json::from_str(&input).map_err(|_| BAD)?;
            control.scoped()
        };
        let raw = r#","scoped_credentials":false"#;
        let bound = r#","scoped_credentials":true"#;
        assert_eq!(mode(1, ""), Ok(false));
        assert_eq!(mode(1, raw), Ok(false));
        assert_eq!(mode(1, bound), Ok(true));
        assert_eq!(mode(2, ""), Ok(true));
        assert_eq!(mode(2, bound), Ok(true));
        assert!(mode(2, raw).is_err());
        assert!(mode(3, bound).is_err());
        for schema in [1, 2] {
            assert!(mode(schema, r#","scoped_credentials":null"#).is_err());
            assert!(mode(schema, r#","scoped_credentials":"true""#).is_err());
            assert!(mode(schema, &format!("{bound}{bound}")).is_err());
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
