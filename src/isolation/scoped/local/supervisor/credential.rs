//! The independently provisioned header names exactly one approved route.
//! Bearer bytes remain in the bounded zeroizing buffer outside the parser.
use super::{BAD, Denied, RegistryGrant};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding<'a> {
    schema: u8,
    handle: &'a str,
    repository: &'a str,
    workspace: &'a str,
    manager: &'a str,
    datasource: &'a str,
    package: &'a str,
    endpoint: &'a str,
}

pub(super) fn bound<'a>(
    input: &'a [u8],
    handle: &str,
    grant: &RegistryGrant<'_>,
) -> Result<&'a [u8], Denied> {
    let split = input
        .iter()
        .take(4096)
        .position(|b| *b == b'\n')
        .ok_or(BAD)?;
    let binding: Binding<'_> = crate::unique_json::from_object(&input[..split]).map_err(|_| BAD)?;
    if binding.schema != 1
        || binding.handle != handle
        || binding.repository != grant.repository
        || binding.workspace != grant.workspace
        || binding.manager != grant.manager
        || binding.datasource != grant.datasource
        || binding.package != grant.package
        || binding.endpoint != grant.endpoint
    {
        return Err(BAD);
    }
    Ok(&input[split + 1..])
}

#[cfg(test)]
mod tests {
    use super::super::{PrivateFiles, SecretStore};
    use super::RegistryGrant;
    use serde_json::json;
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        time::{Duration, Instant},
    };

    fn resolve_fixture(
        root: &std::path::Path,
        store: &mut PrivateFiles,
        handle: &str,
        grant: &RegistryGrant<'_>,
        token: &str,
    ) -> Result<(), super::Denied> {
        let binding = json!({
            "schema":1, "handle":handle, "repository":grant.repository,
            "workspace":grant.workspace, "manager":grant.manager, "datasource":grant.datasource,
            "package":grant.package, "endpoint":grant.endpoint
        });
        let path = root.join(handle);
        fs::write(&path, format!("{binding}\n{token}")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        store.resolve_for(handle, grant).map(drop)
    }

    #[test]
    fn workspace_isolation_is_explicit_and_never_reassigns_a_token() {
        for isolate in [false, true] {
            let root = tempfile::tempdir().unwrap();
            fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
            let mut store = if isolate {
                PrivateFiles::open_workspace_scoped(root.path())
            } else {
                PrivateFiles::open_scoped(root.path())
            }
            .unwrap();
            let mut check = |handle: &str, workspace: &str, package: &str, token: &str| {
                let endpoint = format!("https://mirror.invalid/{workspace}/npm/{package}");
                let grant = RegistryGrant {
                    workspace,
                    package,
                    endpoint: &endpoint,
                    ..crate::isolation::gateway_tests::grant()
                };
                resolve_fixture(root.path(), &mut store, handle, &grant, token)
            };
            let token = "synthetic-first";
            assert_eq!(check("alpha", "web", "demo", token), Ok(()));
            assert_eq!(check("beta", "web", "tool", token), Ok(()));
            let expected = if isolate {
                Err(super::Denied::InvalidCredential)
            } else {
                Ok(())
            };
            assert_eq!(check("gamma", "web/api", "demo", token), expected);
            assert_eq!(check("delta", "other", "demo", token), expected);
            assert_eq!(
                check("epsilon", "web/api", "demo", "synthetic-next"),
                Ok(())
            );
            assert_eq!(check("zeta", "web", "demo", token), Ok(()));
        }
    }

    #[test]
    fn copied_bearer_cannot_cross_managers_even_with_correct_headers() {
        let root = tempfile::tempdir().unwrap();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let mut store = PrivateFiles::open_scoped(root.path()).unwrap();
        let mut check = |manager: &str, workspace: &str, handle: &str, token: &str| {
            let grant = RegistryGrant {
                manager,
                workspace,
                ..crate::isolation::gateway_tests::grant()
            };
            resolve_fixture(root.path(), &mut store, handle, &grant, token)
        };
        assert_eq!(check("npm", "web", "first", "synthetic-a"), Ok(()));
        assert_eq!(check("npm", "api", "second", "synthetic-a"), Ok(()));
        assert_eq!(
            check("bun", "web", "third", "synthetic-a"),
            Err(super::Denied::InvalidCredential)
        );
        assert_eq!(check("bun", "web", "third", "synthetic-b"), Ok(()));
        assert_eq!(
            check("npm", "web", "first", "synthetic-b"),
            Err(super::Denied::InvalidCredential)
        );
    }

    #[test]
    fn scoped_bearer_is_bound_to_one_manager_and_https_origin() {
        let root = tempfile::tempdir().unwrap();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let mut store = PrivateFiles::open_scoped(root.path()).unwrap();
        let mut check = |handle: &str,
                         workspace: &str,
                         source: &str,
                         package: &str,
                         endpoint: &str,
                         token: &str| {
            let grant = RegistryGrant {
                manager: "github-actions",
                workspace,
                datasource: source,
                package,
                endpoint,
                ..crate::isolation::gateway_tests::grant()
            };
            resolve_fixture(root.path(), &mut store, handle, &grant, token)
        };
        let token = "synthetic-first";
        let rejected = Err(super::Denied::InvalidCredential);
        let tags = "https://api.github.com/repos/org/demo/tags";
        let image = "https://ghcr.io/v2/org/image/tags/list";
        assert_eq!(
            check("first", "web", "github-tags", "org/demo", tags, token),
            Ok(())
        );
        assert_eq!(
            check(
                "second",
                "api",
                "github-tags",
                "org/tool",
                "https://api.github.com/repos/org/tool/tags",
                token
            ),
            Ok(())
        );
        assert_eq!(
            check("image", "api", "docker", "ghcr.io/org/image", image, token),
            rejected
        );
        assert_eq!(
            check(
                "image",
                "api",
                "docker",
                "ghcr.io/org/image",
                image,
                "synthetic-second"
            ),
            Ok(())
        );
        let mirror = "https://registry.invalid:8443/v2/org/image/tags/list";
        let third = "synthetic-third";
        assert_eq!(
            check(
                "mirror",
                "api",
                "docker",
                "registry.invalid:8443/org/image",
                mirror,
                third
            ),
            Ok(())
        );
        for (host, package) in [
            ("registry.invalid", "registry.invalid/org/image"),
            ("registry.invalid:9443", "registry.invalid:9443/org/image"),
            ("other.invalid:8443", "other.invalid:8443/org/image"),
        ] {
            let endpoint = format!("https://{host}/v2/org/image/tags/list");
            assert_eq!(
                check("sibling", "api", "docker", package, &endpoint, third),
                rejected
            );
        }
        assert_eq!(
            check("third", "web", "github-tags", "org/demo", tags, token),
            Ok(())
        );
    }

    #[test]
    fn scoped_file_needs_every_bound_field_and_never_downgrades_to_raw() {
        let root = tempfile::tempdir().unwrap();
        fs::set_permissions(root.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let file = root.path().join("only-npm");
        fs::write(&file, "synthetic").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        let mut store = PrivateFiles::open_scoped(root.path()).unwrap();
        let mut grant = RegistryGrant {
            repository: "example/repo",
            workspace: "web",
            manager: "npm",
            datasource: "npm",
            package: "demo",
            endpoint: "https://registry.invalid/demo",
            expires: Instant::now() + Duration::from_secs(30),
        };
        let binding = json!({
            "schema":1, "handle":"only-npm", "repository":grant.repository,
            "workspace":grant.workspace, "manager":grant.manager,
            "datasource":grant.datasource, "package":grant.package, "endpoint":grant.endpoint
        });
        assert!(store.resolve("only-npm", grant.expires).is_err());
        assert!(store.resolve_for("only-npm", &grant).is_err());
        for (key, wrong) in [
            ("schema", json!(2)),
            ("handle", json!("other")),
            ("repository", json!("other/repo")),
            ("workspace", json!(".")),
            ("manager", json!("bundler")),
            ("datasource", json!("docker")),
            ("package", json!("other")),
            ("endpoint", json!("https://registry.invalid/other")),
            ("unknown", json!(1)),
        ] {
            let mut bad = binding.clone();
            bad[key] = wrong;
            fs::write(&file, format!("{bad}\nsynthetic")).unwrap();
            assert!(store.resolve_for("only-npm", &grant).is_err());
        }
        let positional = json!([
            1,
            "only-npm",
            grant.repository,
            grant.workspace,
            grant.manager,
            grant.datasource,
            grant.package,
            grant.endpoint
        ]);
        for invalid in [
            format!("{positional}\nsynthetic"),
            format!("{binding}\n"),
            format!("{binding}\na=b"),
            format!("{binding}\nonly-npm"),
            format!("{binding}\nregistry"),
            format!("{binding}\nweb"),
            format!("{binding}\nsynthetic\n"),
            format!("{binding}\n{}", "a".repeat(4097)),
            format!("{binding:<4096}\nsynthetic", binding = binding.to_string()),
            format!(
                "{}\nsynthetic",
                binding
                    .to_string()
                    .replacen('{', r#"{"handle":"only-npm","#, 1)
            ),
        ] {
            fs::write(&file, invalid).unwrap();
            assert!(store.resolve_for("only-npm", &grant).is_err());
        }
        let header = binding.to_string();
        let marker = "x".repeat(4096);
        fs::write(&file, format!("{header:<4095}\n{marker}")).unwrap();
        assert!(
            store
                .resolve_for("only-npm", &grant)
                .is_ok_and(|value| value.as_str() == marker)
        );
        assert!(
            PrivateFiles::open(root.path())
                .unwrap()
                .resolve_for("only-npm", &grant)
                .is_err()
        );
        grant.expires = Instant::now();
        assert!(store.resolve_for("only-npm", &grant).is_err());
    }
}
