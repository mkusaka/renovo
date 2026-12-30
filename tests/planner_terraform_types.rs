//! The provider key, registry source and module block label are separate.
use renovo::{Group, planner::plan_with_files, providers, publish};
use std::collections::BTreeMap;

const BODY: &str = r#"terraform {
  required_providers {
    cloud = {
      source = "hashicorp/aws"
      version = "1.0.0"
    }
    random = {
      source = "hashicorp/random"
      version = "2.0.0"
    }
  }
}
module "sample" {
  source = "example/network/aws"
  version = "3.0.0"
}
"#;
const RULES: &str = r#"{
    packageRules:[
      {matchDepTypes:['module','required_provider'],groupName:'tf {{depType}}'},
      {matchDepNames:['cloud'],matchPackageNames:['hashicorp/aws'],groupName:'{{depName}} {{depType}}'},
      {matchDepNames:['sample','hashicorp/aws'],enabled:false},
      {matchPackageNames:['cloud'],enabled:false}
    ]
}"#;

fn run(config: &str, file: &str, body: &str) -> Result<Vec<Group>, String> {
    let deps = providers::extract(file, body)?;
    let files = BTreeMap::from([(file.into(), body.into())]);
    let releases = BTreeMap::from([
        (
            "terraform-provider:hashicorp/aws".into(),
            vec!["1.1.0".into()],
        ),
        (
            "terraform-provider:hashicorp/random".into(),
            vec!["2.1.0".into()],
        ),
        ("terraform-provider:cloud".into(), vec!["9.9.9".into()]),
        (
            "terraform-module:example/network/aws".into(),
            vec!["3.1.0".into()],
        ),
    ]);
    let (groups, warnings) = plan_with_files(
        &[config],
        &BTreeMap::new(),
        &deps,
        &releases,
        None,
        None,
        Some(&files),
    )?;
    assert!(warnings.is_empty());
    Ok(groups)
}

#[test]
fn provider_local_name_and_module_identity_use_the_source_manifest() -> Result<(), String> {
    for file in ["main.tf", "infra/main.tofu"] {
        let groups = run(RULES, file, BODY)?;
        assert_eq!(groups.len(), 3);
        let files = BTreeMap::from([(file.into(), BODY.into())]);
        for group in groups {
            let (name, old, new) = match group.name.as_str() {
                "cloud required_provider" => ("hashicorp/aws", "1.0.0", "1.1.0"),
                "tf required_provider" => ("hashicorp/random", "2.0.0", "2.1.0"),
                "tf module" => ("example/network/aws", "3.0.0", "3.1.0"),
                _ => return Err("unexpected Terraform role".into()),
            };
            assert_eq!(group.updates.len(), 1);
            assert_eq!(group.updates[0].dep.name, name);
            assert_eq!(
                publish::reconstruct(&group, &files)?[file],
                BODY.replace(old, new)
            );
        }
    }
    Ok(())
}

#[test]
fn explicit_public_provider_keeps_the_host_and_local_key() -> Result<(), String> {
    let body = BODY.replace("hashicorp/aws", "registry.terraform.io/hashicorp/aws");
    for file in ["main.tf", "infra/main.tofu"] {
        let groups = run(RULES, file, &body)?;
        assert_eq!(groups.len(), 3);
        let group = groups
            .iter()
            .find(|g| g.name == "cloud required_provider")
            .ok_or("missing named provider")?;
        let [update] = group.updates.as_slice() else {
            return Err("expected one cloud dependency".into());
        };
        assert_eq!(update.dep.name, "hashicorp/aws");
        assert_eq!(update.dep.datasource, "terraform-provider");
        let files = BTreeMap::from([(file.into(), body.clone())]);
        assert_eq!(
            publish::reconstruct(group, &files)?[file],
            body.replace("1.0.0", "1.1.0")
        );
        let stale = body.replace("registry.terraform.io", "registry.example");
        assert!(providers::edit(&stale, update).is_err());
    }
    Ok(())
}

#[test]
fn unsupported_qualified_addresses_never_fall_back_to_public_providers() -> Result<(), String> {
    for address in [
        "registry.terraform.io.example/hashicorp/aws",
        "private.example/hashicorp/aws",
        "registry.terraform.io:443/hashicorp/aws",
        "registry.terraform.io/HashiCorp/aws",
        "registry.terraform.io/terraform-providers/aws",
        "terraform-providers/aws",
        "Terraform-Providers/aws",
        "registry.terraform.io/hashicorp/aws/extra",
        "registry.terraform.io/hashicorp//aws",
        "registry.terraform.io/aws",
        "registry.terraform.io/hashicorp/aws?query",
        "https://registry.terraform.io/hashicorp/aws",
    ] {
        let deps = providers::extract("main.tf", &BODY.replace("hashicorp/aws", address))?;
        assert_eq!(deps.len(), 2, "{address}");
        assert!(deps.iter().all(|d| d.name != "hashicorp/aws"));
    }
    let body = BODY.replace(
        "example/network/aws",
        "registry.terraform.io/example/network/aws",
    );
    assert_eq!(providers::extract("main.tf", &body)?.len(), 2);
    Ok(())
}

#[test]
fn module_subdirectory_preserves_source_and_uses_the_registry_root() -> Result<(), String> {
    let module = "example/network/aws";
    for path in ["private-endpoint", "modules/peering/v2"] {
        let body = BODY.replace(module, &format!("{module}//{path}"));
        let groups = run(RULES, "main.tf", &body)?;
        let group = groups
            .iter()
            .find(|g| g.name == "tf module")
            .ok_or("missing module")?;
        assert_eq!(group.updates.len(), 1);
        let update = &group.updates[0];
        assert_eq!(update.dep.name, module);
        assert_eq!(update.dep.datasource, "terraform-module");
        assert_eq!(
            providers::edit(&body, update)?,
            body.replace("3.0.0", "3.1.0")
        );
        assert!(providers::edit(&body.replace(module, "other/network/aws"), update).is_err());
    }
    for path in [
        "",
        "/absolute",
        "sub/",
        "a//b",
        ".",
        "..",
        "a/../b",
        "a?ref=v2",
        "${var.path}",
    ] {
        let body = BODY.replace(module, &format!("{module}//{path}"));
        assert_eq!(providers::extract("main.tf", &body)?.len(), 2, "{path}");
    }
    let provider = BODY.replace("hashicorp/aws", "hashicorp/aws//modules/v2");
    assert_eq!(providers::extract("main.tf", &provider)?.len(), 2);
    Ok(())
}

#[test]
fn only_the_local_provider_key_or_complete_module_name_matches_ignores() -> Result<(), String> {
    for config in [
        "{ignoreDeps:['cloud','example/network/aws']}",
        "{packageRules:[{matchDepTypes:['required_provider'],ignoreDeps:['cloud']},{matchManagers:['terraform'],ignoreDeps:['example/network/aws']}]}",
    ] {
        let groups = run(config, "main.tf", BODY)?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].updates[0].dep.name, "hashicorp/random");
    }
    let groups = run(
        "{ignoreDeps:['hashicorp/aws','sample'],groupName:'{{depType}}'}",
        "main.tf",
        BODY,
    )?;
    assert_eq!(groups.iter().map(|g| g.updates.len()).sum::<usize>(), 3);
    Ok(())
}

#[test]
fn ambiguous_bindings_and_stale_sources_fail_without_registry_fallback() -> Result<(), String> {
    for body in [
        BODY.replace("random =", "cloud ="),
        BODY.replace("cloud =", "cloud.env ="),
        BODY.replace("cloud =", "\"not a key\" ="),
        BODY.replace("hashicorp/random", "hashicorp/aws")
            .replace("2.0.0", "1.0.0"),
    ] {
        assert!(run(RULES, "main.tf", &body).is_err());
    }
    let deps = providers::extract("main.tf", BODY)?;
    for stale in [
        BODY.replace("1.0.0", "1.1.0"),
        BODY.replace("hashicorp/aws", "private.example/hashicorp/aws"),
    ] {
        let files = BTreeMap::from([("main.tf".into(), stale)]);
        assert!(
            plan_with_files(
                &[RULES],
                &BTreeMap::new(),
                &deps,
                &BTreeMap::new(),
                None,
                None,
                Some(&files)
            )
            .is_err()
        );
    }
    Ok(())
}

#[test]
fn terraform_cli_has_an_offline_role_independent_of_provider_aliases() -> Result<(), String> {
    use renovo::isolation::{Denied, lookup};
    use serde_json::json;
    let file = "main.tf";
    let source = BODY.replacen(
        "terraform {",
        "terraform {\n  required_version = \"1.8.1\" # retain 1.8.1",
        1,
    );
    let deps = providers::extract(file, &source)?;
    assert_eq!(deps.len(), 4);
    let cli = &deps[0];
    assert_eq!(cli.name, "hashicorp/terraform");
    assert_eq!(cli.manager, "terraform");
    assert_eq!(cli.datasource, "github-releases");
    let scope = json!({"repository":"example/sample","workspace":".","manager":cli.manager,"datasource":cli.datasource,"package":cli.name});
    let request = json!({"job":scope,"grant":{"scope":scope,"endpoint":"https://api.github.com/repos/hashicorp/terraform/releases","mode":"public","ttl_seconds":30}});
    assert_eq!(
        lookup::check(request.to_string().as_bytes()),
        Err(Denied::OutsideJob)
    );
    let config = r#"{
        packageRules:[
          {matchDepTypes:['module','required_provider'],enabled:false},
          {matchDepTypes:['required_version'],groupName:'cli {{depType}}'}
        ]
    }"#;
    let files = BTreeMap::from([(file.to_string(), source.clone())]);
    let releases = BTreeMap::from([(
        "github-releases:hashicorp/terraform".into(),
        vec!["1.8.2".into()],
    )]);
    let (groups, warnings) = plan_with_files(
        &[config],
        &BTreeMap::new(),
        &deps,
        &releases,
        None,
        None,
        Some(&files),
    )?;
    assert!(warnings.is_empty());
    let [group] = groups.as_slice() else {
        return Err("expected only a CLI update".into());
    };
    assert_eq!(group.name, "cli required_version");
    let updated = publish::reconstruct(group, &files)?;
    assert_eq!(updated[file], source.replacen("1.8.1", "1.8.2", 1));
    assert!(providers::edit(&updated[file], &group.updates[0]).is_err());
    for bad in ["1.8.1", "1.8.0", "1.9.0-beta", "1.9.0+build", "v1.9.0"] {
        let mut update = group.updates[0].clone();
        update.next = bad.into();
        assert!(providers::edit(&source, &update).is_err());
    }
    Ok(())
}

#[test]
fn dynamic_and_ambiguous_terraform_versions_are_not_pins() -> Result<(), String> {
    for value in [
        "~> 1.8.1",
        "= 1.8.1",
        ">= 1.8.1",
        "1.8",
        "1.8.1-rc.1",
        "1.8.1+build",
        "${var.cli}",
    ] {
        let source = format!("terraform {{ required_version = \"{value}\" }}");
        assert!(providers::extract("main.tf", &source)?.is_empty());
    }
    for body in [
        r#"terraform { required_version = var.cli }"#,
        r#"terraform { required_version = "1.8.1" != var.cli ? var.cli : "1.8.2" }"#,
        r#"terraform { backend "remote" { required_version = "1.8.1" } }"#,
        r#"locals { required_version = "1.8.1" }"#,
    ] {
        assert!(providers::extract("main.tf", body)?.is_empty());
    }
    let body = r#"terraform { required_version = "1.8.1" }"#;
    assert!(providers::extract("main.tofu", body)?.is_empty());
    assert!(providers::extract(".tflint.hcl", body)?.is_empty());
    assert!(providers::extract("main.tf", &format!("{body}\n{body}")).is_err());
    Ok(())
}

#[test]
fn only_provider_edits_require_an_unlocked_terraform_tree() -> Result<(), String> {
    let body = BODY.replacen(
        "terraform {",
        "terraform {\n  required_version = \"1.8.1\"",
        1,
    );
    for file in ["service/app/main.tf", "service/app/main.tofu"] {
        let deps = providers::extract(file, &body)?;
        assert_eq!(deps.len(), if file.ends_with(".tf") { 4 } else { 3 });
        for dep in deps {
            let group = Group {
                name: "weekly".into(),
                updates: vec![renovo::Update {
                    next: match dep.current.as_str() {
                        "1.0.0" => "1.0.1",
                        "1.8.1" => "1.10.0",
                        "2.0.0" => "2.0.1",
                        "3.0.0" => "3.1.0",
                        _ => return Err("unexpected release".into()),
                    }
                    .into(),
                    dep: dep.clone(),
                }],
            };
            for (lock, related) in [
                (".terraform.lock.hcl", true),
                ("service/.terraform.lock.hcl", true),
                ("service/app/.TERRAFORM.LOCK.HCL", true),
                ("service/ap/.terraform.lock.hcl", false),
                ("services/.terraform.lock.hcl", false),
                ("service/app/module/.terraform.lock.hcl", false),
                ("service/app/terraform.lock.hcl", false),
            ] {
                let files = BTreeMap::from([
                    (file.to_owned(), body.clone()),
                    (lock.to_owned(), String::new()),
                ]);
                let held = related && dep.datasource == "terraform-provider";
                assert_eq!(
                    publish::reconstruct(&group, &files).is_err(),
                    held,
                    "{file} {lock}"
                );
                assert_eq!(
                    publish::check_plan(&group, &files, &Default::default()).is_err(),
                    held,
                    "{file} {lock}"
                );
            }
        }
    }
    Ok(())
}
