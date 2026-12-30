//! A private, append-only set of prelaunch records. One directory per batch.
//! The operator owns the parent path and retention policy.
use super::{Observation, SandboxError, Tracked, filters, inspect_registered};
use std::{
    collections::BTreeMap,
    fs::{self, File, Metadata, OpenOptions},
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt},
    },
    path::{Path, PathBuf},
    sync::{Mutex, RwLock, RwLockWriteGuard},
};

const FAILED: SandboxError = SandboxError::Unavailable;
const MAX_RECORD: u64 = 128;

/// Hold an exclusive, advisory directory lock for the supervisor's lifetime.
/// Keep the ledger out of all job mounts and repository snapshots.
pub struct Ledger {
    directory: File,
    owner: u32,
    gate: Mutex<()>,
    dispatch: RwLock<()>,
}

/// Only callbacks holding this reservation may append to a tracked
/// dispatch. The separate record gate still permits concurrent inspection.
pub struct Batch<'a> {
    ledger: &'a Ledger,
    _dispatch: RwLockWriteGuard<'a, ()>,
}

impl Batch<'_> {
    /// Persist a launch in the batch that owns the current reservation.
    pub fn record(&self, entry: Tracked<'_>) -> Result<(), SandboxError> {
        self.ledger.append(entry)
    }
}

fn same(a: &Metadata, b: &Metadata) -> bool {
    a.dev() == b.dev() && a.ino() == b.ino()
}

fn private(metadata: &Metadata, uid: u32, mode: u32) -> bool {
    metadata.uid() == uid && metadata.mode() & 0o7777 == mode
}

impl Ledger {
    /// Open an operator-created 0700 directory on Linux. Verify the directory
    /// itself, pin it by descriptor and reject previous malformed records.
    pub fn open(path: &Path) -> Result<Self, SandboxError> {
        let owner = fs::metadata("/proc/self").map_err(|_| FAILED)?.uid();
        let info = fs::symlink_metadata(path).map_err(|_| FAILED)?;
        if !info.is_dir() || !private(&info, owner, 0o700) {
            return Err(FAILED);
        }
        let directory = File::open(path).map_err(|_| FAILED)?;
        if !same(&info, &directory.metadata().map_err(|_| FAILED)?) {
            return Err(FAILED);
        }
        directory.try_lock().map_err(|_| FAILED)?;
        let ledger = Self {
            directory,
            owner,
            gate: Mutex::new(()),
            dispatch: RwLock::new(()),
        };
        ledger.read_entries()?;
        Ok(ledger)
    }

    fn root(&self) -> Result<PathBuf, SandboxError> {
        let info = self.directory.metadata().map_err(|_| FAILED)?;
        if !private(&info, self.owner, 0o700) {
            return Err(FAILED);
        }
        Ok(PathBuf::from(format!(
            "/proc/self/fd/{}",
            self.directory.as_raw_fd()
        )))
    }

    /// Claim an empty ledger for one dispatch. A recursive authorization
    /// callback or competing group must fail immediately, even before the
    /// first launch. Recovery reads never need this reservation.
    pub fn reserve_dispatch(&self) -> Result<Batch<'_>, SandboxError> {
        let batch = Batch {
            ledger: self,
            _dispatch: self.dispatch.try_write().map_err(|_| FAILED)?,
        };
        if !self.entries().map_err(|_| FAILED)?.is_empty() {
            return Err(SandboxError::Command);
        }
        Ok(batch)
    }

    /// Synchronous launch callback. A failed or partial write leaves evidence
    /// in place and prevents launch. No record is overwritten or deleted.
    pub fn record(&self, entry: Tracked<'_>) -> Result<(), SandboxError> {
        let _manual = self.dispatch.try_read().map_err(|_| FAILED)?;
        self.append(entry)
    }

    fn append(&self, entry: Tracked<'_>) -> Result<(), SandboxError> {
        if entry.id.is_some() {
            return Err(SandboxError::Command);
        }
        filters(&[entry])?;
        let _guard = self.gate.lock().map_err(|_| FAILED)?;
        if self.read_entries()?.len() >= 128 {
            return Err(SandboxError::Limits);
        }
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(self.root()?.join(entry.name))
            .map_err(|_| FAILED)?;
        let meta = file.metadata().map_err(|_| FAILED)?;
        if !meta.is_file() || !private(&meta, self.owner, 0o600) || meta.nlink() != 1 {
            return Err(FAILED);
        }
        writeln!(file, "RENOVO/1 {} {}", entry.name, entry.image).map_err(|_| FAILED)?;
        file.sync_all().map_err(|_| FAILED)?;
        self.directory.sync_all().map_err(|_| FAILED)
    }

    fn read_entries(&self) -> Result<BTreeMap<String, String>, SandboxError> {
        let mut records = BTreeMap::new();
        for item in fs::read_dir(self.root()?).map_err(|_| FAILED)? {
            if records.len() >= 128 {
                return Err(SandboxError::Limits);
            }
            let entry = item.map_err(|_| FAILED)?;
            let name = entry.file_name().into_string().map_err(|_| FAILED)?;
            let info = entry.metadata().map_err(|_| FAILED)?;
            if !info.is_file()
                || !private(&info, self.owner, 0o600)
                || info.nlink() != 1
                || info.len() > MAX_RECORD
            {
                return Err(FAILED);
            }
            let file = File::open(entry.path()).map_err(|_| FAILED)?;
            if !same(&info, &file.metadata().map_err(|_| FAILED)?) {
                return Err(FAILED);
            }
            let mut record = String::new();
            file.take(MAX_RECORD + 1)
                .read_to_string(&mut record)
                .map_err(|_| FAILED)?;
            let image = record
                .strip_prefix(&format!("RENOVO/1 {name} "))
                .and_then(|s| s.strip_suffix('\n'))
                .ok_or(FAILED)?;
            filters(&[Tracked {
                name: &name,
                image,
                id: None,
            }])?;
            records.insert(name, image.to_owned());
        }
        Ok(records)
    }

    /// Snapshot the exact name to image mapping for supervisor-owned recovery.
    pub fn entries(&self) -> Result<BTreeMap<String, String>, SandboxError> {
        let _guard = self.gate.lock().map_err(|_| FAILED)?;
        self.read_entries()
    }

    /// One read-only runtime check. Callers with durable container IDs should
    /// instead combine [Self::entries] with those IDs and [inspect_registered].
    pub fn inspect(&self) -> Result<BTreeMap<String, Observation>, SandboxError> {
        let records = self.entries()?;
        if records.is_empty() {
            return Ok(BTreeMap::new());
        }
        let tracked: Vec<_> = records
            .iter()
            .map(|(name, image)| Tracked {
                name,
                image,
                id: None,
            })
            .collect();
        let result = inspect_registered(&tracked)?;
        Ok(records.into_keys().zip(result).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    const NAME: &str = "renovo-aabbccddeeff001122334455";
    const OTHER: &str = "renovo-bbccddeeff00112233445566";
    fn directory() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        dir
    }

    #[test]
    fn private_create_only_records_survive_reopen_and_feed_inspection() {
        let dir = directory();
        let image = format!("sha256:{}", "9".repeat(64));
        let entry = Tracked {
            name: NAME,
            image: &image,
            id: None,
        };
        let ledger = Ledger::open(dir.path()).unwrap();
        assert!(ledger.inspect().unwrap().is_empty());
        assert!(Ledger::open(dir.path()).is_err());
        ledger.record(entry).unwrap();
        let file = dir.path().join(NAME);
        assert_eq!(file.metadata().unwrap().mode() & 0o7777, 0o600);
        let alternate = format!("sha256:{}", "8".repeat(64));
        assert!(
            ledger
                .record(Tracked {
                    image: &alternate,
                    ..entry
                })
                .is_err()
        );
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            format!("RENOVO/1 {NAME} {image}\n")
        );
        ledger
            .record(Tracked {
                name: OTHER,
                ..entry
            })
            .unwrap();
        drop(ledger);
        let recovered = Ledger::open(dir.path()).unwrap();
        let saved = recovered.entries().unwrap();
        assert_eq!(saved.len(), 2);
        assert_eq!(saved[NAME], image);
        let tracked: Vec<_> = saved
            .iter()
            .map(|(name, image)| Tracked {
                name,
                image,
                id: None,
            })
            .collect();
        let id = "2".repeat(64);
        let response = format!("{id} {image} {NAME} running\n");
        let results = super::super::parse(&tracked, response.as_bytes()).unwrap();
        assert!(
            results[0]
                == Observation::Present {
                    id,
                    state: super::super::State::Running
                }
        );
        assert!(results[1] == Observation::Absent);
        assert_eq!(recovered.entries().unwrap(), saved);
    }

    #[test]
    fn directory_descriptor_does_not_follow_a_replacement_path() {
        let dir = directory();
        let slot = dir.path().join("active");
        fs::create_dir(&slot).unwrap();
        fs::set_permissions(&slot, fs::Permissions::from_mode(0o700)).unwrap();
        let ledger = Ledger::open(&slot).unwrap();
        let original = dir.path().join("first");
        fs::rename(&slot, &original).unwrap();
        fs::create_dir(&slot).unwrap();
        let image = format!("sha256:{}", "c".repeat(64));
        ledger
            .record(Tracked {
                name: NAME,
                image: &image,
                id: None,
            })
            .unwrap();
        assert!(original.join(NAME).is_file());
        assert!(!slot.join(NAME).exists());
    }

    #[test]
    fn reject_cross_directory_links_and_nonprivate_modes() {
        let dir = directory();
        let external = directory();
        let alias = external.path().join("alias");
        symlink(dir.path(), &alias).unwrap();
        assert!(Ledger::open(&alias).is_err());
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o750)).unwrap();
        assert!(Ledger::open(dir.path()).is_err());
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let ledger = Ledger::open(dir.path()).unwrap();
        let image = format!("sha256:{}", "c".repeat(64));
        let entry = Tracked {
            name: NAME,
            image: &image,
            id: None,
        };
        assert!(
            ledger
                .record(Tracked {
                    name: "../unexpected",
                    ..entry
                })
                .is_err()
        );
        assert!(
            ledger
                .record(Tracked {
                    id: Some(&"1".repeat(64)),
                    ..entry
                })
                .is_err()
        );
        ledger.record(entry).unwrap();
        let file = dir.path().join(NAME);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
        assert!(ledger.entries().is_err());
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        fs::hard_link(&file, external.path().join("external")).unwrap();
        assert!(ledger.entries().is_err());
    }

    #[test]
    fn malformed_or_partial_records_block_recovery_without_repair() {
        let image = format!("sha256:{}", "d".repeat(64));
        for record in [
            format!("RENOVO/1 {OTHER} {image}\n"),
            format!("RENOVO/1 {NAME} {image}"),
            format!("RENOVO/1 {NAME} {image}\nunexpected"),
            format!("RENOVO/2 {NAME} {image}\n"),
            "x".repeat(129),
        ] {
            let dir = directory();
            let file = dir.path().join(NAME);
            fs::write(&file, &record).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
            assert!(Ledger::open(dir.path()).is_err());
            assert_eq!(fs::read_to_string(file).unwrap(), record);
        }
        let dir = directory();
        symlink("missing", dir.path().join(NAME)).unwrap();
        assert!(Ledger::open(dir.path()).is_err());
    }

    #[test]
    fn tracked_dispatch_excludes_competing_groups_and_manual_writes() {
        let dir = directory();
        let ledger = Ledger::open(dir.path()).unwrap();
        let separate = directory();
        let other = Ledger::open(separate.path()).unwrap();
        let image = format!("sha256:{}", "8".repeat(64));
        let entry = Tracked {
            name: NAME,
            image: &image,
            id: None,
        };
        let batch = ledger.reserve_dispatch().unwrap();
        assert!(ledger.reserve_dispatch().is_err());
        std::thread::scope(|scope| {
            scope.spawn(|| {
                assert!(ledger.reserve_dispatch().is_err());
                assert_eq!(ledger.record(entry), Err(FAILED));
                assert!(ledger.entries().unwrap().is_empty());
                other.reserve_dispatch().unwrap().record(entry).unwrap();
            });
        });
        assert!(ledger.entries().unwrap().is_empty());
        std::thread::scope(|scope| {
            scope.spawn(|| batch.record(entry).unwrap());
            scope.spawn(|| {
                batch
                    .record(Tracked {
                        name: OTHER,
                        ..entry
                    })
                    .unwrap()
            });
        });
        assert_eq!(ledger.entries().unwrap().len(), 2);
        drop(batch);
        assert!(matches!(
            ledger.reserve_dispatch(),
            Err(SandboxError::Command)
        ));
        assert_eq!(other.entries().unwrap().len(), 1);
        drop(ledger);
        assert_eq!(
            Ledger::open(dir.path()).unwrap().entries().unwrap().len(),
            2
        );
    }

    #[test]
    fn concurrent_writers_cannot_replace_an_existing_record() {
        let dir = directory();
        let ledger = Ledger::open(dir.path()).unwrap();
        let image = format!("sha256:{}", "8".repeat(64));
        let entry = Tracked {
            name: NAME,
            image: &image,
            id: None,
        };
        std::thread::scope(|scope| {
            let first = scope.spawn(|| ledger.record(entry));
            let second = scope.spawn(|| ledger.record(entry));
            assert_ne!(
                first.join().unwrap().is_ok(),
                second.join().unwrap().is_ok()
            );
        });
        assert_eq!(ledger.entries().unwrap().len(), 1);
    }
    #[test]
    fn cancelled_artifact_generation_never_registers_a_job() {
        use crate::{
            isolation::Job,
            sandbox::{Cancellation, Limits, inspection::generate_tracked_artifact},
        };
        let dir = directory();
        let ledger = Ledger::open(dir.path()).unwrap();
        let job = Job {
            manager: "npm".into(),
            workspace: "private-marker".into(),
            updates: Vec::new(),
        };
        let cancel = Cancellation::default();
        cancel.cancel();
        let result = generate_tracked_artifact(
            &format!("sha256:{}", "9".repeat(64)),
            &job,
            "private-marker",
            None,
            Limits {
                memory_mib: 128,
                timeout_secs: 30,
            },
            &cancel,
            |entry| ledger.record(entry),
        );
        assert!(matches!(result, Err(SandboxError::Cancelled)));
        assert!(ledger.entries().unwrap().is_empty());
    }

    #[test]
    fn full_batches_refuse_an_extra_record_before_launch() {
        let dir = directory();
        let image = format!("sha256:{}", "d".repeat(64));
        for i in 0..128 {
            let name = format!("renovo-{i:024}");
            let file = dir.path().join(&name);
            fs::write(&file, format!("RENOVO/1 {name} {image}\n")).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        }
        let ledger = Ledger::open(dir.path()).unwrap();
        assert_eq!(
            ledger.record(Tracked {
                name: NAME,
                image: &image,
                id: None
            }),
            Err(SandboxError::Limits)
        );
        assert!(!dir.path().join(NAME).exists());
    }
}
