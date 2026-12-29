//! Local supervisor command. Only a volume summary may leave on stdout.
use super::{BAD, Denied, PrivateFiles, Source, length, private_state};
use crate::sandbox::inspection::Ledger;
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
    launches: &'a Path,
    output: &'a Path,
}

#[derive(Serialize)]
pub struct Summary {
    schema: u8,
    files: usize,
    bytes: usize,
}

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

struct Output(File);

impl Output {
    fn open(path: &Path, owner: u32) -> Result<Self, Denied> {
        let id = private_state(path, owner)?;
        let directory = File::open(path).map_err(|_| BAD)?;
        let info = directory.metadata().map_err(|_| BAD)?;
        if (info.dev(), info.ino()) != id {
            return Err(BAD);
        }
        directory.try_lock().map_err(|_| BAD)?;
        let out = Self(directory);
        if fs::read_dir(out.root()).map_err(|_| BAD)?.next().is_some() {
            return Err(BAD);
        }
        Ok(out)
    }

    fn root(&self) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}", self.0.as_raw_fd()))
    }

    fn store(self, files: &BTreeMap<String, String>) -> Result<Summary, Denied> {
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
        private
            .persist_noclobber(root.join("artifacts.json"))
            .map_err(|_| BAD)?;
        self.0.sync_all().map_err(|_| BAD)?;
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
    run(
        input,
        #[cfg(test)]
        None,
    )
}

pub(crate) fn run(
    mut input: impl BufRead,
    #[cfg(test)] ca: Option<PathBuf>,
) -> Result<Summary, Denied> {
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
    let digest = pin(control.policy_sha256)?;
    let mut body = Zeroizing::new(Vec::new());
    input
        .take(BATCH + 1)
        .read_to_end(&mut body)
        .map_err(|_| BAD)?;
    if control.schema != 1 || body.is_empty() || body.len() > BATCH as usize {
        return Err(BAD);
    }
    let owner = fs::metadata("/proc/self").map_err(|_| BAD)?.uid();
    directories(&control, owner)?;
    let output = Output::open(control.output, owner)?;
    let ledger = Ledger::open(control.launches).map_err(|_| BAD)?;
    if !ledger.entries().map_err(|_| BAD)?.is_empty() {
        return Err(BAD);
    }
    let mut store = PrivateFiles::open(control.secrets)?;
    let info = fs::symlink_metadata(control.policy).map_err(|_| BAD)?;
    length(&info, owner)?;
    let policy = File::open(control.policy).map_err(|_| BAD)?;
    let opened = policy.metadata().map_err(|_| BAD)?;
    if (info.dev(), info.ino()) != (opened.dev(), opened.ino()) {
        return Err(BAD);
    }
    let source = Source::load(policy, digest, control.state)?;
    #[cfg(test)]
    let source = {
        let mut source = source;
        source.test_ca = ca;
        source
    };
    let files = source
        .tracked_artifacts(
            control.repository,
            control.revision,
            &body,
            &mut store,
            &ledger,
        )
        .map_err(|_| BAD)?;
    output.store(&files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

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
