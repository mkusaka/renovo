//! Deterministic job planning and a transport-independent registry read policy.
//! A Job is a plan, never evidence of a caller's identity or an OS sandbox.

use crate::{Group, Update};
use serde::Serialize;
use std::collections::BTreeMap;
use std::time::Instant;
use url::Url;
use zeroize::Zeroizing;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Job {
    pub manager: String,
    pub workspace: String,
    pub updates: Vec<Update>,
}

/// Use the manifest parent until an ecosystem can supply a verified workspace
/// root. Never share writable workspaces between these jobs.
pub fn jobs(group: &Group) -> Result<Vec<Job>, String> {
    let mut partitions = BTreeMap::<(&str, &str), Vec<Update>>::new();
    for update in &group.updates {
        let dep = &update.dep;
        let path = &dep.file;
        if path.contains(['\\', ':'])
            || path.chars().any(char::is_control)
            || path.split('/').any(|p| matches!(p, "" | "." | ".."))
            || dep.manager.is_empty()
            || !dep
                .manager
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err("invalid job manifest path or manager".into());
        }
        let parent = path.rsplit_once('/').map_or(".", |(dir, _)| dir);
        partitions
            .entry((&dep.manager, parent))
            .or_default()
            .push(update.clone());
    }
    Ok(partitions
        .into_iter()
        .map(|((manager, workspace), updates)| Job {
            manager: manager.to_owned(),
            workspace: workspace.to_owned(),
            updates,
        })
        .collect())
}

#[derive(Debug, PartialEq, Eq)]
pub enum Denied {
    InvalidEndpoint,
    InvalidCredential,
    OutsideJob,
    Expired,
}

/// Trusted transport only. Its implementation must verify TLS and never follow
/// redirects or reflect authorization headers. No transport is selected by jobs.
pub trait RegistryTransport {
    fn get(&mut self, endpoint: &Url, bearer: &str) -> u16;
}

/// Kept exclusively on the trusted side. The job-specific proxy instance is
/// selected by the supervisor, never by an ID supplied inside an HTTP request.
pub struct ReadProxy<T> {
    endpoint: Url,
    expires: Instant,
    token: Zeroizing<String>,
    transport: T,
}

impl<T: RegistryTransport> ReadProxy<T> {
    /// The entire grant, including the exact package URL, must come from
    /// administrator policy. A repository cannot select its own upstream.
    pub fn issue(
        job: &Job,
        manager: &str,
        package: &str,
        approved_endpoint: &str,
        expires: Instant,
        token: Zeroizing<String>,
        transport: T,
    ) -> Result<Self, Denied> {
        if job.manager != manager
            || package.is_empty()
            || !job
                .updates
                .iter()
                .any(|u| u.dep.name == package && u.dep.manager == manager)
        {
            return Err(Denied::OutsideJob);
        }
        let endpoint = Url::parse(approved_endpoint).map_err(|_| Denied::InvalidEndpoint)?;
        if endpoint.scheme() != "https"
            || endpoint.host_str().is_none()
            || !endpoint.username().is_empty()
            || endpoint.password().is_some()
            || endpoint.query().is_some()
            || endpoint.fragment().is_some()
            || endpoint.path() == "/"
            || endpoint.as_str() != approved_endpoint
        {
            return Err(Denied::InvalidEndpoint);
        }
        if token.is_empty() || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(Denied::InvalidCredential);
        }
        Ok(Self {
            endpoint,
            expires,
            token,
            transport,
        })
    }

    /// Only exact GET requests are representable. Never forward client headers.
    pub fn get(&mut self, requested_endpoint: &str) -> Result<u16, Denied> {
        if Instant::now() >= self.expires {
            return Err(Denied::Expired);
        }
        if requested_endpoint != self.endpoint.as_str() {
            return Err(Denied::OutsideJob);
        }
        Ok(self.transport.get(&self.endpoint, self.token.as_str()))
    }

    /// Drop the lease and erase the broker's local token buffer.
    pub fn revoke(self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Dependency;
    use std::time::Duration;

    const TARGET: &str = "https://registry.example.invalid/library";

    fn update(manager: &str, file: &str) -> Update {
        Update {
            dep: Dependency {
                manager: manager.into(),
                datasource: manager.into(),
                file: file.into(),
                name: "library".into(),
                current: "1.0.0".into(),
            },
            next: "1.1.0".into(),
        }
    }

    fn group() -> Group {
        Group {
            name: "shared".into(),
            updates: vec![
                update("npm", "web/package.json"),
                update("bundler", "web/Gemfile"),
                update("npm", "package.json"),
            ],
        }
    }

    #[test]
    fn grouping_preserves_boundaries() {
        let parts = jobs(&group()).unwrap();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[0].manager, "bundler");
        assert_eq!(parts[1].workspace, ".");
        assert_eq!(parts[2].workspace, "web");
        assert!(parts.iter().all(|j| j.updates.len() == 1));
    }

    #[test]
    fn invalid_paths_abort_the_group() {
        for path in ["/etc", "a/../b", "a//b", "a/./b", "a\\b", "a\0b", "C:/file"] {
            let mut g = group();
            g.updates.push(update("npm", path));
            assert!(jobs(&g).is_err());
        }
    }

    #[derive(Default)]
    struct Mock(usize);

    impl RegistryTransport for Mock {
        fn get(&mut self, endpoint: &Url, bearer: &str) -> u16 {
            assert_eq!(endpoint.as_str(), TARGET);
            assert_eq!(bearer, "fixture");
            self.0 += 1;
            200
        }
    }

    fn issue(job: &Job, endpoint: &str, expires: Instant) -> Result<ReadProxy<Mock>, Denied> {
        ReadProxy::issue(
            job,
            "npm",
            "library",
            endpoint,
            expires,
            Zeroizing::new("fixture".into()),
            Mock::default(),
        )
    }

    #[test]
    fn credentials_only_reach_exact_approved_reads() {
        let parts = jobs(&group()).unwrap();
        let later = Instant::now() + Duration::from_secs(60);
        assert!(matches!(
            issue(&parts[0], TARGET, later),
            Err(Denied::OutsideJob)
        ));
        let mut proxy = issue(&parts[1], TARGET, later).unwrap();
        for denied in ["/other", "?extra", "/../library", "#fragment"] {
            assert_eq!(
                proxy.get(&format!("{TARGET}{denied}")),
                Err(Denied::OutsideJob)
            );
        }
        assert_eq!(
            proxy.get("https://other.example.invalid/library"),
            Err(Denied::OutsideJob)
        );
        assert_eq!(proxy.transport.0, 0);
        assert_eq!(proxy.get(TARGET), Ok(200));
        assert_eq!(proxy.transport.0, 1);
        proxy.revoke();
    }

    #[test]
    fn expired_and_invalid_grants_do_not_forward() {
        let job = &jobs(&group()).unwrap()[1];
        for target in [
            "http://example.invalid/path",
            "https://user@example.invalid/path",
            "https://example.invalid/",
        ] {
            assert!(matches!(
                issue(job, target, Instant::now()),
                Err(Denied::InvalidEndpoint)
            ));
        }
        let mut expired = issue(job, TARGET, Instant::now()).unwrap();
        assert_eq!(expired.get(TARGET), Err(Denied::Expired));
        assert_eq!(expired.transport.0, 0);
    }
}
