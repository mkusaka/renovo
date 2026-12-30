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
            let binding = json!({
                "schema":1, "handle":handle, "repository":grant.repository,
                "workspace":workspace, "manager":manager, "datasource":grant.datasource,
                "package":grant.package, "endpoint":grant.endpoint
            });
            let path = root.path().join(handle);
            fs::write(&path, format!("{binding}\n{token}")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            store.resolve_for(handle, &grant).map(drop)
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
