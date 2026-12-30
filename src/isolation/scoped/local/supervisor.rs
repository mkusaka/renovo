//! One trusted batch, one approved route and credential in flight at a time.
use super::{BAD, Denied, Purpose, RegistryGrant, Source, length, private_state, valid_handle};
use crate::{Group, isolation, sandbox::Cancellation};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet, btree_map::Entry},
    fs::{self, File},
    os::{
        fd::AsRawFd,
        unix::fs::{FileExt, MetadataExt},
    },
    path::{Path, PathBuf},
    time::Instant,
};
use zeroize::{Zeroize, Zeroizing};

/// Broker-only service. Resolve one opaque handle without logging the
/// handle or token. Implementations must respect the supplied deadline.
pub trait SecretStore {
    fn resolve(&mut self, handle: &str, expires: Instant) -> Result<Zeroizing<String>, Denied>;

    /// Invoked by the scoped collector after grant validation. Existing
    /// handle-only providers retain their own authorization policy.
    fn resolve_for(
        &mut self,
        handle: &str,
        grant: &RegistryGrant<'_>,
    ) -> Result<Zeroizing<String>, Denied> {
        self.resolve(handle, grant.expires)
    }
}

/// A trusted service-owned directory of individual private token files.
/// Opening the store does not enumerate or read any entries.
pub struct PrivateFiles {
    directory: File,
    path: PathBuf,
    owner: u32,
    scopes: Option<BTreeMap<CredentialId, CredentialScope>>,
    isolate_workspace_tokens: bool,
}

// Keep the authority, never the package path or the credential itself.
struct CredentialScope {
    manager: Box<str>,
    origin: Box<str>,
    workspace: Option<Box<str>>,
}

// A handle and a binding header can both be correct while the operator
// accidentally copies a secret into another manager or registry's file.
// Keep no raw token for comparison, and never serialize or log the key.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct CredentialId([u8; 32]);

impl Drop for CredentialId {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

// Ignore access time, which can advance because of our own read.
// Compare the opened file and the current directory entry to the same
// pre-read identity so a rotation during a read fails this admission.
fn unchanged(before: &fs::Metadata, after: &fs::Metadata) -> bool {
    before.dev() == after.dev()
        && before.ino() == after.ino()
        && before.uid() == after.uid()
        && before.mode() == after.mode()
        && before.nlink() == after.nlink()
        && before.len() == after.len()
        && before.mtime() == after.mtime()
        && before.mtime_nsec() == after.mtime_nsec()
        && before.ctime() == after.ctime()
        && before.ctime_nsec() == after.ctime_nsec()
}

impl PrivateFiles {
    pub fn open(path: &Path) -> Result<Self, Denied> {
        let owner = fs::metadata("/proc/self").map_err(|_| BAD)?.uid();
        let identity = private_state(path, owner)?;
        let directory = File::open(path).map_err(|_| BAD)?;
        let info = directory.metadata().map_err(|_| BAD)?;
        if (info.dev(), info.ino()) != identity {
            return Err(BAD);
        }
        Ok(Self {
            directory,
            path: path.to_owned(),
            owner,
            scopes: None,
            isolate_workspace_tokens: false,
        })
    }

    /// Require a separate scope header in every credential file. A request
    /// without grant context never opens a file in this mode. Open a fresh
    /// store per approved batch. Remember at most 4096 credential identities.
    pub fn open_scoped(path: &Path) -> Result<Self, Denied> {
        let mut store = Self::open(path)?;
        store.scopes = Some(BTreeMap::new());
        Ok(store)
    }

    /// Bind each bearer to its first workspace as well as its manager
    /// and registry origin. Use one store per approved repository batch.
    pub fn open_workspace_scoped(path: &Path) -> Result<Self, Denied> {
        let mut store = Self::open_scoped(path)?;
        store.isolate_workspace_tokens = true;
        Ok(store)
    }

    fn check_directory(&self) -> Result<(), Denied> {
        let root = self.directory.metadata().map_err(|_| BAD)?;
        if private_state(&self.path, self.owner)? != (root.dev(), root.ino()) {
            return Err(BAD);
        }
        Ok(())
    }

    fn read<const MAX: usize>(
        &self,
        handle: &str,
        expires: Instant,
        grant: Option<&RegistryGrant<'_>>,
    ) -> Result<Zeroizing<String>, Denied> {
        if Instant::now() >= expires {
            return Err(Denied::Expired);
        }
        if !valid_handle(handle) {
            return Err(BAD);
        }
        self.check_directory()?;
        let path =
            PathBuf::from(format!("/proc/self/fd/{}", self.directory.as_raw_fd())).join(handle);
        let before = fs::symlink_metadata(&path).map_err(|_| BAD)?;
        let size = length(&before, self.owner)?;
        let mut bytes = Zeroizing::new([0u8; MAX]);
        let raw = bytes.get_mut(..size).ok_or(BAD)?;
        let file = File::open(&path).map_err(|_| BAD)?;
        let info = file.metadata().map_err(|_| BAD)?;
        if !unchanged(&before, &info) {
            return Err(BAD);
        }
        file.read_exact_at(raw, 0).map_err(|_| BAD)?;
        let after = file.metadata().map_err(|_| BAD)?;
        let entry = fs::symlink_metadata(&path).map_err(|_| BAD)?;
        if !unchanged(&before, &after) || !unchanged(&before, &entry) {
            return Err(BAD);
        }
        self.check_directory()?;
        if Instant::now() >= expires {
            return Err(Denied::Expired);
        }
        let raw = match grant {
            Some(grant) => credential::bound(raw, handle, grant)?,
            None => raw,
        };
        let token = std::str::from_utf8(raw).map_err(|_| Denied::InvalidCredential)?;
        if !isolation::valid_bearer(token) {
            return Err(Denied::InvalidCredential);
        }
        Ok(Zeroizing::new(token.to_owned()))
    }
}

mod credential;

impl SecretStore for PrivateFiles {
    fn resolve(&mut self, handle: &str, expires: Instant) -> Result<Zeroizing<String>, Denied> {
        if self.scopes.is_some() {
            return Err(BAD);
        }
        self.read::<4096>(handle, expires, None)
    }

    fn resolve_for(
        &mut self,
        handle: &str,
        grant: &RegistryGrant<'_>,
    ) -> Result<Zeroizing<String>, Denied> {
        let endpoint = self
            .scopes
            .as_ref()
            .map(|_| isolation::query_free_https(grant.endpoint))
            .transpose()?;
        let token = if endpoint.is_some() {
            self.read::<8192>(handle, grant.expires, Some(grant))?
        } else {
            self.resolve(handle, grant.expires)?
        };
        if !grant.permits_bearer(&token) || handle.contains(token.as_str()) {
            return Err(Denied::InvalidCredential);
        }
        if let Some(scopes) = &mut self.scopes {
            // query_free_https requires a canonical URL. This slice includes
            // the scheme, hostname and any non-default port, never the path.
            let endpoint = endpoint.ok_or(BAD)?;
            let origin = &endpoint[..url::Position::BeforePath];
            let workspace = self.isolate_workspace_tokens.then_some(grant.workspace);
            let id = CredentialId(Sha256::digest(token.as_bytes()).into());
            let full = scopes.len() >= 4096;
            match scopes.entry(id) {
                Entry::Occupied(entry) => {
                    let scope = entry.get();
                    if scope.manager.as_ref() != grant.manager
                        || scope.origin.as_ref() != origin
                        || scope.workspace.as_deref() != workspace
                    {
                        return Err(Denied::InvalidCredential);
                    }
                }
                Entry::Vacant(entry) => {
                    if full {
                        return Err(BAD);
                    }
                    entry.insert(CredentialScope {
                        manager: grant.manager.into(),
                        origin: origin.into(),
                        workspace: workspace.map(Into::into),
                    });
                }
            }
        }
        Ok(token)
    }
}

/// Trusted supervisor output. Send each job only its own metadata.
#[derive(serde::Serialize)]
pub struct JobMetadata {
    pub manager: String,
    pub workspace: String,
    pub packages: Vec<PackageMetadata>,
}

#[derive(serde::Serialize)]
pub struct PackageMetadata {
    pub datasource: String,
    pub package: String,
    pub versions: Vec<String>,
}

fn running(signal: &Cancellation) -> Result<(), Denied> {
    if signal.is_cancelled() {
        Err(BAD)
    } else {
        Ok(())
    }
}

enum Admission {
    Inspection(Vec<JobMetadata>),
    Verified,
    Unavailable,
}

type Route<'a> = (&'a str, &'a str, &'a str, &'a str);

/// Only the target identities are kept across private registry reads.
struct Targets<'a>(BTreeMap<Route<'a>, BTreeSet<&'a str>>);

impl<'a> Targets<'a> {
    fn new(group: &'a Group) -> Result<Self, Denied> {
        let mut required = BTreeMap::new();
        for update in &group.updates {
            let dep = &update.dep;
            let workspace = dep.file.rsplit_once('/').map_or(".", |(dir, _)| dir);
            let next = update.requested_release();
            semver::Version::parse(next).map_err(|_| BAD)?;
            required
                .entry((
                    dep.manager.as_str(),
                    workspace,
                    dep.datasource.as_str(),
                    dep.name.as_str(),
                ))
                .or_insert_with(BTreeSet::new)
                .insert(next);
        }
        Ok(Self(required))
    }

    fn accept(&mut self, route: Route<'a>, versions: &[String]) -> Result<(), Denied> {
        let mut pending = self.0.remove(&route).ok_or(BAD)?;
        for version in versions {
            pending.remove(version.as_str());
            if pending.is_empty() {
                return Ok(());
            }
        }
        Err(BAD)
    }

    fn complete(self) -> Result<(), Denied> {
        if self.0.is_empty() { Ok(()) } else { Err(BAD) }
    }
}

// Original bytes bind the grant. The parsed files come from the same
// request and never enter the metadata transport.
type DispatchInput<'a> = (&'a [u8], &'a BTreeMap<String, String>);

impl Source {
    /// A schema 3 policy authorizes only local file and binding inspection.
    /// Do not construct a transport or retain a token between checks.
    pub(super) fn check_files(
        mut self,
        repository: &str,
        revision: &str,
        batch: &[u8],
        store: &mut PrivateFiles,
    ) -> Result<usize, Denied> {
        if store.scopes.is_none() {
            return Err(BAD);
        }
        let (group, files) = crate::dispatch::checked_inputs(batch).map_err(|_| BAD)?;
        Targets::new(&group)?;
        let jobs = isolation::jobs(&group).map_err(|_| BAD)?;
        let approved =
            self.preflight_bound(repository, revision, &jobs, Purpose::CheckScopes(batch))?;
        crate::sandbox::check_worker_inputs(&jobs, &files).map_err(|_| BAD)?;
        let mut checked = 0;
        for route in approved.into_iter().flatten() {
            let binding = route.binding;
            drop(store.resolve_for(binding.handle, &binding.grant)?);
            if Instant::now() >= binding.grant.expires {
                return Err(Denied::Expired);
            }
            checked += 1;
        }
        Ok(checked)
    }

    /// Resolve the complete group before any worker starts. A denied route
    /// or later failure yields no partial output. Cancellation discards the
    /// result but cannot recall an upstream request already in progress.
    pub fn collect(
        self,
        repository: &str,
        revision: &str,
        group: &Group,
        store: &mut impl SecretStore,
        cancel: &Cancellation,
    ) -> Result<Vec<JobMetadata>, Denied> {
        match self.collect_bound(repository, revision, group, store, cancel, None)? {
            Admission::Inspection(result) => Ok(result),
            _ => Err(BAD),
        }
    }

    fn collect_bound(
        mut self,
        repository: &str,
        revision: &str,
        group: &Group,
        store: &mut impl SecretStore,
        cancel: &Cancellation,
        batch: Option<DispatchInput<'_>>,
    ) -> Result<Admission, Denied> {
        running(cancel)?;
        if !(1..=4096).contains(&group.updates.len()) {
            return Err(BAD);
        }
        let jobs = isolation::jobs(group).map_err(|_| BAD)?;
        #[cfg(test)]
        let ca = self.test_ca.take();
        let purpose = batch.map_or(Purpose::Metadata, |(raw, _)| Purpose::Dispatch(raw));
        let plan = self.preflight_bound(repository, revision, &jobs, purpose)?;
        let deadline = plan
            .iter()
            .flatten()
            .next()
            .ok_or(BAD)?
            .binding
            .grant
            .expires;
        let mut targets = match batch {
            Some((_, files)) => {
                let Ok(required) = Targets::new(group) else {
                    return Ok(Admission::Unavailable);
                };
                crate::sandbox::check_worker_inputs(&jobs, files).map_err(|_| BAD)?;
                Some(required)
            }
            None => None,
        };
        let mut result = Vec::new();
        let mut remaining = isolation::RESPONSE_LIMIT;
        for (job, routes) in jobs.iter().zip(plan) {
            let mut packages = Vec::new();
            for route in routes {
                let grant = &route.binding.grant;
                let package = grant.package;
                let datasource = grant.datasource;
                let gateway = route.issue_scoped(|handle, grant| {
                    running(cancel)?;
                    let token = store.resolve_for(handle, grant)?;
                    running(cancel)?;
                    Ok(token)
                })?;
                #[cfg(test)]
                let gateway = {
                    let mut gateway = gateway;
                    gateway.proxy.transport.test_ca.clone_from(&ca);
                    gateway
                };
                running(cancel)?;
                let versions = gateway.releases()?;
                running(cancel)?;
                for version in &versions {
                    remaining = remaining
                        .checked_sub(version.len() + size_of::<String>())
                        .ok_or(Denied::InvalidResponse)?;
                }
                if let Some(required) = &mut targets {
                    let key = (
                        job.manager.as_str(),
                        job.workspace.as_str(),
                        datasource,
                        package,
                    );
                    if required.accept(key, &versions).is_err() {
                        return Ok(Admission::Unavailable);
                    }
                    // Discard this page before resolving the next credential.
                    continue;
                }
                packages.push(PackageMetadata {
                    datasource: datasource.to_owned(),
                    package: package.to_owned(),
                    versions,
                });
            }
            if targets.is_some() {
                continue;
            }
            result.push(JobMetadata {
                manager: job.manager.clone(),
                workspace: job.workspace.clone(),
                packages,
            });
        }
        running(cancel)?;
        if Instant::now() >= deadline {
            return Err(Denied::Expired);
        }
        Ok(match targets {
            Some(required) => {
                required.complete()?;
                Admission::Verified
            }
            None => Admission::Inspection(result),
        })
    }
}

impl Source {
    /// Require a schema 2 approval with an independent pin of the exact
    /// dispatch bytes, including image IDs, limits, update plan and snapshot.
    /// Metadata never crosses into the offline jobs. Results remain untrusted.
    pub fn tracked_artifacts(
        self,
        repository: &str,
        revision: &str,
        input: &[u8],
        store: &mut impl SecretStore,
        ledger: &crate::sandbox::inspection::Ledger,
    ) -> Result<std::collections::BTreeMap<String, String>, &'static str> {
        self.tracked_artifacts_measured(
            repository,
            revision,
            input,
            store,
            ledger,
            &mut crate::dispatch::DispatchStats::default(),
        )
    }

    /// Record aggregate scheduling counters only after metadata admission.
    /// A failed worker may leave counters but never a partial artifact map.
    pub fn tracked_artifacts_measured(
        self,
        repository: &str,
        revision: &str,
        input: &[u8],
        store: &mut impl SecretStore,
        ledger: &crate::sandbox::inspection::Ledger,
        stats: &mut crate::dispatch::DispatchStats,
    ) -> Result<std::collections::BTreeMap<String, String>, &'static str> {
        *stats = crate::dispatch::DispatchStats::default();
        if input.len() > 16 * 1024 * 1024 {
            return Err("invalid artifact batch");
        }
        crate::dispatch::tracked_after::<true>(input, ledger, stats, |group, files, signal| {
            let batch = Some((input, files));
            match self.collect_bound(repository, revision, group, store, signal, batch) {
                Ok(Admission::Verified) => Ok(()),
                Ok(Admission::Unavailable) => Err("target version unavailable"),
                _ => Err("metadata admission failed"),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isolation::gateway_tests::job;

    #[test]
    fn rotated_directory_requires_a_new_store() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("active");
        let file = path.join("handle");
        let install = |value: &[u8]| {
            fs::create_dir(&path).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            fs::write(&file, value).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        };
        let until = Instant::now() + std::time::Duration::from_secs(15);
        install(b"first");
        let mut store = PrivateFiles::open(&path).unwrap();
        assert!(store.resolve("handle", until).is_ok());
        fs::rename(&path, dir.path().join("old")).unwrap();
        install(b"second");
        assert!(store.resolve("handle", until).is_err());
        let mut fresh = PrivateFiles::open(&path).unwrap();
        assert!(fresh.resolve("handle", until).unwrap().as_str() == "second");
    }

    #[test]
    fn same_size_changes_and_atomic_rotation_invalidate_a_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("secret");
        let replacement = dir.path().join("replacement");
        fs::write(&path, b"first").unwrap();
        let file = File::open(&path).unwrap();
        let before = file.metadata().unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"first");
        assert!(unchanged(&before, &file.metadata().unwrap()));

        fs::write(&path, b"other").unwrap();
        file.set_modified(std::time::UNIX_EPOCH).unwrap();
        let changed = file.metadata().unwrap();
        assert!(!unchanged(&before, &changed));
        fs::write(&replacement, b"third").unwrap();
        fs::rename(&replacement, &path).unwrap();
        assert!(!unchanged(&changed, &fs::metadata(&path).unwrap()));
        assert!(!unchanged(&changed, &file.metadata().unwrap()));
    }

    fn require_targets(group: &Group, results: &[JobMetadata]) -> Result<(), Denied> {
        let mut targets = Targets::new(group)?;
        for job in results {
            for package in &job.packages {
                targets.accept(
                    (
                        &job.manager,
                        &job.workspace,
                        &package.datasource,
                        &package.package,
                    ),
                    &package.versions,
                )?;
            }
        }
        targets.complete()
    }

    #[test]
    fn every_requested_version_must_be_observed_on_one_page() {
        let mut group = Group {
            name: "fixture".into(),
            updates: job().updates,
        };
        let mut second = group.updates[0].clone();
        second.next = "1.3.0".into();
        group.updates.push(second);
        let key = ("npm", "web", "npm", "demo");
        let mut missing = Targets::new(&group).unwrap();
        assert!(
            missing
                .accept(key, &["1.2.0".into(), "1.2.0".into()])
                .is_err()
        );
        let mut full = Targets::new(&group).unwrap();
        let versions = ["1.3.0".into(), "1.2.0".into()];
        full.accept(key, &versions).unwrap();
        assert!(full.accept(key, &versions).is_err());
        full.complete().unwrap();
    }

    #[test]
    fn target_membership_is_scoped_to_each_job_and_exact_version() {
        let mut group = Group {
            name: "fixture".into(),
            updates: job().updates,
        };
        let mut other = group.updates[0].clone();
        other.dep.file = "api/package.json".into();
        other.next = "1.3.0".into();
        group.updates.push(other);
        let report = |workspace: &str, version: &str| JobMetadata {
            workspace: workspace.into(),
            manager: "npm".into(),
            packages: vec![PackageMetadata {
                datasource: "npm".into(),
                package: "demo".into(),
                versions: vec![version.into()],
            }],
        };
        let ok = || [report("api", "1.3.0"), report("web", "1.2.0")];
        require_targets(&group, &ok()).unwrap();
        assert!(require_targets(&group, &[report("web", "1.2.0")]).is_err());
        assert!(
            require_targets(&group, &[report("api", "1.2.0"), report("web", "1.3.0")]).is_err()
        );
        let mut wrong = ok();
        wrong[0].packages[0].datasource = "docker".into();
        assert!(require_targets(&group, &wrong).is_err());
        group.updates[0].next = "^1.2.0".into();
        assert!(require_targets(&group, &ok()).is_err());
    }
}
