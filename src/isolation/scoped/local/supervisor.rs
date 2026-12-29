//! One trusted batch, one approved route and credential in flight at a time.
use super::{BAD, Denied, Source, length, private_state, valid_handle};
use crate::{Group, isolation, sandbox::Cancellation};
use std::{
    fs::{self, File},
    os::{
        fd::AsRawFd,
        unix::fs::{FileExt, MetadataExt},
    },
    path::{Path, PathBuf},
    time::Instant,
};
use zeroize::Zeroizing;

/// Broker-only service. Resolve one opaque handle without logging the
/// handle or token. Implementations must respect the supplied deadline.
pub trait SecretStore {
    fn resolve(&mut self, handle: &str, expires: Instant) -> Result<Zeroizing<String>, Denied>;
}

/// A trusted service-owned directory of individual private token files.
/// Opening the store does not enumerate or read any entries.
pub struct PrivateFiles {
    directory: File,
    owner: u32,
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
        Ok(Self { directory, owner })
    }
}

impl SecretStore for PrivateFiles {
    fn resolve(&mut self, handle: &str, expires: Instant) -> Result<Zeroizing<String>, Denied> {
        if Instant::now() >= expires {
            return Err(Denied::Expired);
        }
        let root = self.directory.metadata().map_err(|_| BAD)?;
        if !valid_handle(handle) || root.uid() != self.owner || root.mode() & 0o7777 != 0o700 {
            return Err(BAD);
        }
        let path =
            PathBuf::from(format!("/proc/self/fd/{}", self.directory.as_raw_fd())).join(handle);
        let before = fs::symlink_metadata(&path).map_err(|_| BAD)?;
        let size = length(&before, self.owner)?;
        let mut bytes = Zeroizing::new([0u8; 4096]);
        let raw = bytes.get_mut(..size).ok_or(BAD)?;
        let file = File::open(path).map_err(|_| BAD)?;
        let info = file.metadata().map_err(|_| BAD)?;
        if before.dev() != info.dev()
            || before.ino() != info.ino()
            || length(&info, self.owner)? != size
        {
            return Err(BAD);
        }
        file.read_exact_at(raw, 0).map_err(|_| BAD)?;
        if length(&file.metadata().map_err(|_| BAD)?, self.owner)? != size {
            return Err(BAD);
        }
        if Instant::now() >= expires {
            return Err(Denied::Expired);
        }
        let token = std::str::from_utf8(raw).map_err(|_| Denied::InvalidCredential)?;
        if !isolation::valid_bearer(token) {
            return Err(Denied::InvalidCredential);
        }
        Ok(Zeroizing::new(token.to_owned()))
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

impl Source {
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
        self.collect_bound(repository, revision, group, store, cancel, None)
    }

    fn collect_bound(
        mut self,
        repository: &str,
        revision: &str,
        group: &Group,
        store: &mut impl SecretStore,
        cancel: &Cancellation,
        batch: Option<&[u8]>,
    ) -> Result<Vec<JobMetadata>, Denied> {
        running(cancel)?;
        if !(1..=4096).contains(&group.updates.len()) {
            return Err(BAD);
        }
        let jobs = isolation::jobs(group).map_err(|_| BAD)?;
        #[cfg(test)]
        let ca = self.test_ca.take();
        let plan = self.preflight_bound(repository, revision, &jobs, batch)?;
        let deadline = plan
            .iter()
            .flatten()
            .next()
            .ok_or(BAD)?
            .binding
            .grant
            .expires;
        let mut result = Vec::with_capacity(plan.len());
        let mut remaining = isolation::RESPONSE_LIMIT;
        for (job, routes) in jobs.iter().zip(plan) {
            let mut packages = Vec::with_capacity(routes.len());
            for route in routes {
                let grant = &route.binding.grant;
                let package = grant.package.to_owned();
                let datasource = grant.datasource.to_owned();
                let expires = grant.expires;
                let gateway = route.issue(|handle| {
                    running(cancel)?;
                    let token = store.resolve(handle, expires)?;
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
                packages.push(PackageMetadata {
                    datasource,
                    package,
                    versions,
                });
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
        Ok(result)
    }
}

fn require_targets(group: &Group, results: &[JobMetadata]) -> Result<(), Denied> {
    use std::collections::{BTreeMap, BTreeSet};
    let mut required = BTreeMap::new();
    for update in &group.updates {
        let dep = &update.dep;
        let workspace = dep.file.rsplit_once('/').map_or(".", |(dir, _)| dir);
        let next = if dep.manager == "cargo" {
            update.next.strip_prefix('=').unwrap_or(&update.next)
        } else {
            &update.next
        };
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
    for job in results {
        for package in &job.packages {
            let key = (
                job.manager.as_str(),
                job.workspace.as_str(),
                package.datasource.as_str(),
                package.package.as_str(),
            );
            let mut pending = required.remove(&key).ok_or(BAD)?;
            for version in &package.versions {
                pending.remove(version.as_str());
            }
            if !pending.is_empty() {
                return Err(BAD);
            }
        }
    }
    if required.is_empty() {
        Ok(())
    } else {
        Err(BAD)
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
        crate::dispatch::tracked_after(input, ledger, stats, |group, signal| {
            let reports = self
                .collect_bound(repository, revision, group, store, signal, Some(input))
                .map_err(|_| "metadata admission failed")?;
            require_targets(group, &reports).map_err(|_| "target version unavailable")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isolation::gateway_tests::job;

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
