//! Preflight one isolated job before the broker opens any credential handle.
#[cfg(target_os = "linux")]
pub mod local;

use super::{Denied, Job, RegistryGateway, RegistryGrant};
use std::collections::{BTreeMap, BTreeSet};
use zeroize::Zeroizing;

/// A trusted administrator binds the handle directly to the complete grant.
/// No handle, URL or secret is deserialized from a manifest.
pub struct Binding<'a, H> {
    pub grant: RegistryGrant<'a>,
    pub handle: H,
}

/// Non-cloneable and broker-only. Hand the worker only the worker endpoint
/// returned by channel::bind after issuing the gateway.
pub struct Approved<'a, H> {
    repository: &'a str,
    job: &'a Job,
    binding: Binding<'a, H>,
}

impl<H> Approved<'_, H> {
    #[cfg(unix)]
    pub(super) fn expires(&self) -> std::time::Instant {
        self.binding.grant.expires
    }

    pub fn issue(
        self,
        resolve: impl FnOnce(H) -> Result<Zeroizing<String>, Denied>,
    ) -> Result<RegistryGateway, Denied> {
        self.issue_scoped(|handle, _| resolve(handle))
    }

    /// A trusted store may also check the approved route before it releases
    /// a token. The grant remains in the broker and cannot be renewed.
    pub fn issue_scoped(
        self,
        resolve: impl FnOnce(H, &RegistryGrant<'_>) -> Result<Zeroizing<String>, Denied>,
    ) -> Result<RegistryGateway, Denied> {
        RegistryGateway::issue_with(self.repository, self.job, self.binding.grant, |grant| {
            resolve(self.binding.handle, grant)
        })
    }
}

/// Each distinct package in this job requires exactly one approved binding.
/// Duplicate dependencies in sibling files can share a single metadata reply.
/// Reject all missing, conflicting or additional grants before any lookup.
pub fn preflight<'a, H>(
    repository: &'a str,
    job: &'a Job,
    bindings: Vec<Binding<'a, H>>,
) -> Result<Vec<Approved<'a, H>>, Denied> {
    if !crate::git::valid_path(repository)
        || bindings.is_empty()
        || bindings.len() > 256
        || job.updates.len() > 4096
    {
        return Err(Denied::OutsideJob);
    }
    let mut required = BTreeSet::new();
    for u in &job.updates {
        if !crate::git::valid_path(&u.dep.file)
            || u.dep.name.trim().is_empty()
            || u.dep.name.chars().any(char::is_control)
        {
            return Err(Denied::OutsideJob);
        }
        required.insert((u.dep.datasource.as_str(), u.dep.name.as_str()));
    }
    if required.len() != bindings.len() {
        return Err(Denied::OutsideJob);
    }
    for binding in &bindings {
        let grant = &binding.grant;
        if !required.remove(&(grant.datasource, grant.package)) {
            return Err(Denied::OutsideJob);
        }
        RegistryGateway::authorize(repository, job, grant)?;
    }
    Ok(bindings
        .into_iter()
        .map(|binding| Approved {
            repository,
            job,
            binding,
        })
        .collect())
}

/// Authorize every partition before resolving any handle. The trusted
/// controller must supply the complete output of isolation::jobs for the
/// approved group. No permission crosses the manager/workspace boundary.
pub fn preflight_jobs<'a, H>(
    repository: &'a str,
    jobs: &'a [Job],
    bindings: Vec<Binding<'a, H>>,
) -> Result<Vec<Vec<Approved<'a, H>>>, Denied> {
    if jobs.is_empty() || jobs.len() > 256 || bindings.len() > 4096 {
        return Err(Denied::OutsideJob);
    }
    let mut partitions = BTreeMap::new();
    for job in jobs {
        if partitions
            .insert((job.manager.as_str(), job.workspace.as_str()), Vec::new())
            .is_some()
        {
            return Err(Denied::OutsideJob);
        }
    }
    for binding in bindings {
        let key = (binding.grant.manager, binding.grant.workspace);
        partitions
            .get_mut(&key)
            .ok_or(Denied::OutsideJob)?
            .push(binding);
    }
    jobs.iter()
        .map(|job| {
            let partition = partitions
                .remove(&(job.manager.as_str(), job.workspace.as_str()))
                .ok_or(Denied::OutsideJob)?;
            preflight(repository, job, partition)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::isolation::gateway_tests::{grant, job};
    use std::time::Instant;

    const REPO: &str = "owner/repo";

    fn binding(name: &'static str) -> Binding<'static, &'static str> {
        Binding {
            grant: RegistryGrant {
                package: name,
                endpoint: if name == "demo" {
                    "https://registry.example.invalid/demo"
                } else {
                    "https://registry.example.invalid/other"
                },
                ..grant()
            },
            handle: name,
        }
    }

    #[test]
    fn grouping_keeps_three_distinct_vault_handles_and_refuses_partial_sets() {
        let npm = job();
        let mut ruby = job();
        ruby.manager = "bundler".into();
        let dep = &mut ruby.updates[0].dep;
        dep.manager = "bundler".into();
        dep.file = "web/Gemfile".into();
        dep.datasource = "rubygems".into();
        let mut second = job();
        second.workspace = "ui".into();
        second.updates[0].dep.file = "ui/package.json".into();
        let jobs = vec![npm, ruby, second];
        let ruby = || Binding {
            handle: "web-bundler",
            grant: RegistryGrant {
                manager: "bundler",
                datasource: "rubygems",
                endpoint: "https://gems.example.invalid/demo",
                ..grant()
            },
        };
        let second = || Binding {
            handle: "ui-npm",
            grant: RegistryGrant {
                workspace: "ui",
                endpoint: "https://ui.example.invalid/demo",
                ..grant()
            },
        };
        assert!(preflight_jobs(REPO, &jobs, vec![binding("demo"), ruby()]).is_err());
        assert!(preflight_jobs(REPO, &jobs, vec![binding("demo"), ruby(), ruby()]).is_err());
        assert!(preflight_jobs(REPO, &jobs[..2], vec![binding("demo"), ruby(), second()]).is_err());
        let partitions =
            preflight_jobs(REPO, &jobs, vec![second(), binding("demo"), ruby()]).unwrap();
        assert_eq!(partitions.len(), 3);
        for (mut entries, expected) in partitions
            .into_iter()
            .zip(["demo", "web-bundler", "ui-npm"])
        {
            assert_eq!(entries.len(), 1);
            entries
                .pop()
                .unwrap()
                .issue(|handle| {
                    assert_eq!(handle, expected);
                    Ok(Zeroizing::new("fixture".into()))
                })
                .unwrap();
        }
        let duplicated = [job(), job()];
        assert!(preflight_jobs(REPO, &duplicated, vec![binding("demo"), binding("demo")]).is_err());
    }

    #[test]
    fn scoped_grants_are_exact_and_credentials_are_lazy() {
        let mut job = job();
        let mut other = job.updates[0].clone();
        other.dep.name = "other".into();
        job.updates.push(other);
        let mut repeated = job.updates[0].clone();
        repeated.dep.file = "web/second.json".into();
        job.updates.push(repeated);
        assert!(preflight(REPO, &job, vec![binding("demo")]).is_err());
        assert!(preflight(REPO, &job, vec![binding("other"), binding("other")]).is_err());
        assert!(
            preflight(
                REPO,
                &job,
                vec![binding("demo"), binding("other"), binding("extra")]
            )
            .is_err()
        );
        for invalid in [
            RegistryGrant {
                manager: "bundler",
                datasource: "rubygems",
                ..grant()
            },
            RegistryGrant {
                repository: "other/repo",
                ..grant()
            },
            RegistryGrant {
                workspace: "api",
                ..grant()
            },
            RegistryGrant {
                endpoint: "http://registry.example.invalid/demo",
                ..grant()
            },
            RegistryGrant {
                expires: Instant::now(),
                ..grant()
            },
        ] {
            let bad = Binding {
                grant: invalid,
                handle: "unrelated",
            };
            assert!(preflight(REPO, &job, vec![binding("other"), bad]).is_err());
        }
        let approved = preflight(REPO, &job, vec![binding("other"), binding("demo")]).unwrap();
        let mut resolved = Vec::new();
        for entry in approved {
            let gateway = entry
                .issue(|handle| {
                    resolved.push(handle);
                    Ok(Zeroizing::new("fixture".into()))
                })
                .unwrap();
            assert_eq!(gateway.proxy.transport.package, *resolved.last().unwrap());
        }
        assert_eq!(resolved, ["other", "demo"]);
    }

    #[test]
    fn unrelated_or_expired_grant_never_resolves() {
        let job = job();
        for unauthorized in [
            RegistryGrant {
                manager: "dockerfile",
                datasource: "docker",
                ..grant()
            },
            RegistryGrant {
                expires: Instant::now(),
                ..grant()
            },
            RegistryGrant {
                endpoint: "https://registry.example.invalid/demo?key=1",
                ..grant()
            },
        ] {
            assert!(
                RegistryGateway::issue_with(REPO, &job, unauthorized, |_| panic!(
                    "unexpected credential read"
                ))
                .is_err()
            );
        }
        let item = preflight(REPO, &job, vec![binding("demo")])
            .unwrap()
            .pop()
            .unwrap();
        assert!(matches!(
            item.issue(|_| Err(Denied::InvalidCredential)),
            Err(Denied::InvalidCredential)
        ));
    }
}
