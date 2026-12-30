//! Read-only collection for an operator-approved list of public dependencies.
use super::lookup;
use crate::Dependency;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Ord, PartialOrd, Eq, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Permit {
    file: String,
    manager: String,
    package: String,
}

const INVALID: &str = "public lookup not approved";
type Releases = BTreeMap<String, Vec<String>>;

fn endpoint(manager: &str, name: &str) -> Result<(&'static str, String), &'static str> {
    if !crate::lockfile::package_name(name) {
        return Err(INVALID);
    }
    match manager {
        "npm" | "bun" => Ok((
            "npm",
            format!("https://registry.npmjs.org/{}", name.replace('/', "%2f")),
        )),
        "cargo" if !name.contains(['/', '.']) => {
            Ok(("crate", format!("https://crates.io/api/v1/crates/{name}")))
        }
        "bundler" if !name.contains('/') => Ok((
            "rubygems",
            format!("https://rubygems.org/api/v1/versions/{name}.json"),
        )),
        _ => Err(INVALID),
    }
}

/// All names must be approved before the first network operation. Each scope
/// gets a fresh one-shot public grant. Different workspaces must agree on
/// versions before the shared planner is allowed to consume them.
pub fn collect(
    repository: &str,
    permits: Vec<Permit>,
    deps: &[Dependency],
) -> Result<Releases, &'static str> {
    gather(repository, permits, deps, |bytes, _| {
        lookup::public_plan(bytes).map_err(|_| "public lookup failed")
    })
}

/// CLI entry point. Authorize the entire snapshot first, then run a
/// dedicated broker and reader for each approved public metadata operation.
#[cfg(unix)]
pub fn collect_paired(
    repository: &str,
    permits: Vec<Permit>,
    deps: &[Dependency],
) -> Result<Releases, &'static str> {
    gather(repository, permits, deps, |bytes, key| {
        let versions = super::paired::public_plan(bytes).map_err(|_| "public lookup failed")?;
        Ok(BTreeMap::from([(key, versions)]))
    })
}

fn gather(
    repository: &str,
    permits: Vec<Permit>,
    deps: &[Dependency],
    mut read: impl FnMut(&[u8], String) -> Result<Releases, &'static str>,
) -> Result<Releases, &'static str> {
    if !crate::git::valid_path(repository)
        || permits.is_empty()
        || permits.len() > 32
        || permits.len() != deps.len()
    {
        return Err(INVALID);
    }
    let mut allow: BTreeSet<_> = permits.into_iter().collect();
    let mut pending = Vec::new();
    for dep in deps {
        let (source, endpoint) = endpoint(&dep.manager, &dep.name)?;
        if source != dep.datasource
            || !crate::git::valid_path(&dep.file)
            || !allow.remove(&Permit {
                file: dep.file.clone(),
                manager: dep.manager.clone(),
                package: dep.name.clone(),
            })
        {
            return Err(INVALID);
        }
        let workspace = dep.file.rsplit_once('/').map_or(".", |(parent, _)| parent);
        let scope = serde_json::json!({"repository":repository,"manager":dep.manager,"package":dep.name,"workspace":workspace,"datasource":source});
        let message=serde_json::to_vec(&serde_json::json!({"job":scope,"grant":{"scope":scope,"endpoint":endpoint,"mode":"public","ttl_seconds":10}})).map_err(|_|INVALID)?;
        lookup::check(&message[..]).map_err(|_| INVALID)?;
        pending.push((message, format!("{source}:{}", dep.name)));
    }
    let mut releases = Releases::new();
    let mut remaining = 16 * 1024 * 1024_usize;
    for (message, key) in pending {
        for (name, versions) in read(&message, key)? {
            for v in &versions {
                remaining = remaining
                    .checked_sub(v.len() + size_of::<String>())
                    .ok_or(INVALID)?;
            }
            if releases.get(&name).is_some_and(|old| *old != versions) {
                return Err("inconsistent public registry reads");
            }
            releases.insert(name, versions);
        }
    }
    Ok(releases)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pair(file: &str) -> (Permit, Dependency) {
        let p = Permit {
            file: file.into(),
            manager: "npm".into(),
            package: "@example/demo".into(),
        };
        let dep = Dependency {
            file: p.file.clone(),
            manager: p.manager.clone(),
            name: p.package.clone(),
            current: "1.0.0".into(),
            datasource: "npm".into(),
        };
        (p, dep)
    }

    #[test]
    fn all_scopes_checked_before_any_request() {
        let (a, web) = pair("web/package.json");
        let (b, mut api) = pair("api/package.json");
        api.name = "unapproved".into();
        assert!(gather("owner/repo", vec![a, b], &[web, api], |_, _| panic!()).is_err());
    }

    #[test]
    fn internal_permits_fail_before_an_external_request() -> Result<(), String> {
        let body = r#"{"dependencies":{"@example/demo":"1.0.0"}}"#;
        let files = BTreeMap::from([
            (
                "web/package.json".into(),
                r#"{"workspaces":["packages/*"]}"#.into(),
            ),
            (
                "web/packages/lib/package.json".into(),
                r#"{"name":"@example/demo"}"#.into(),
            ),
            ("web/packages/app/package.json".into(), body.into()),
            ("api/package.json".into(), body.into()),
        ]);
        let (stale, local) = pair("web/packages/app/package.json");
        let (allowed, external) = pair("api/package.json");
        let (policy, _) = crate::planner::prepare(&["{}"], &BTreeMap::new())?;
        let scoped = policy.workspace(vec![local, external], &files)?;
        let deps = scoped.dependencies();
        assert_eq!(deps.len(), 1);
        assert!(gather("owner/repo", vec![stale], deps, |_, _| panic!()).is_err());
        let mut calls = 0;
        let releases = gather("owner/repo", vec![allowed], deps, |bytes, key| {
            let message: serde_json::Value = serde_json::from_slice(bytes).unwrap();
            assert_eq!(message["job"]["workspace"], "api");
            assert_eq!(message["job"], message["grant"]["scope"]);
            calls += 1;
            Ok(BTreeMap::from([(key, vec!["1.1.0".into()])]))
        })?;
        assert_eq!(calls, 1);
        assert_eq!(releases["npm:@example/demo"], ["1.1.0"]);
        Ok(())
    }

    #[test]
    fn bun_requires_its_own_permit_even_with_the_same_npm_endpoint() {
        let (npm, mut dep) = pair("web/package.json");
        dep.manager = "bun".into();
        assert!(
            gather(
                "owner/repo",
                vec![npm],
                std::slice::from_ref(&dep),
                |_, _| panic!()
            )
            .is_err()
        );
        let (mut bun, _) = pair("web/package.json");
        bun.manager = "bun".into();
        let result = gather("owner/repo", vec![bun], &[dep], |bytes, key| {
            let message: serde_json::Value = serde_json::from_slice(bytes).unwrap();
            assert_eq!(message["job"]["manager"], "bun");
            assert_eq!(message["job"]["datasource"], "npm");
            assert_eq!(message["job"], message["grant"]["scope"]);
            assert_eq!(message["grant"]["mode"], "public");
            assert_eq!(
                message["grant"]["endpoint"],
                "https://registry.npmjs.org/@example%2fdemo"
            );
            assert_eq!(key, "npm:@example/demo");
            Ok(BTreeMap::from([(key, vec!["1.1.0".into()])]))
        });
        assert_eq!(result.unwrap()["npm:@example/demo"], ["1.1.0"]);
    }

    #[test]
    fn scoped_requests_must_agree() {
        for drift in [true, false] {
            let (a, web) = pair("web/package.json");
            let (b, api) = pair("api/package.json");
            let mut calls = 0;
            let result = gather("owner/repo", vec![b, a], &[web, api], |bytes, key| {
                assert_eq!(key, "npm:@example/demo");
                let v: serde_json::Value = serde_json::from_slice(bytes).unwrap();
                assert_eq!(v["grant"]["scope"], v["job"]);
                assert_eq!(v["job"]["workspace"], ["web", "api"][calls]);
                assert_eq!(
                    v["grant"]["endpoint"],
                    "https://registry.npmjs.org/@example%2fdemo"
                );
                assert!(v.get("bearer").is_none());
                calls += 1;
                let version = if drift && calls == 2 {
                    "2.0.0"
                } else {
                    "1.0.1"
                };
                Ok(BTreeMap::from([(
                    "npm:@example/demo".into(),
                    vec![version.into()],
                )]))
            });
            assert_eq!(calls, 2);
            assert_eq!(result.is_err(), drift);
        }
    }
}
