//! Docker display aliases never authorize a different package or edit.
use renovo::{planner, providers};
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn special_image_names_are_only_for_policies_and_labels() -> Result<(), String> {
    for (path, template) in [
        ("Dockerfile", "FROM IMAGE AS build\n"),
        ("compose.yaml", "services:\n  task:\n    image: 'IMAGE'\n"),
        (
            ".github/workflows/ci.yml",
            "jobs:\n  task:\n    steps:\n      - uses: docker://IMAGE\n",
        ),
    ] {
        for (package, name) in [
            ("amd64/node", "node"),
            ("arm64/alpine", "alpine"),
            ("library/python", "python"),
            ("amd64/library/node", "node"),
            ("library/amd64/node", "amd64/node"),
            ("quay.io:5000/team/app", "quay.io/team/app"),
            ("docker.io/library/node", "docker.io/library/node"),
            (
                "registry.example:5000/team/app",
                "registry.example:5000/team/app",
            ),
        ] {
            let body = template.replace("IMAGE", &format!("{package}:1.2"));
            let deps = providers::extract(path, &body)?;
            assert_eq!(deps.len(), 1);
            assert_eq!(deps[0].name, package);
            let mut releases = BTreeMap::from([(format!("docker:{package}"), vec!["1.3".into()])]);
            if package != name {
                releases.insert(format!("docker:{name}"), vec!["9.9".into()]);
            }
            let config = json!({
                "versioning":"docker",
                "packageRules":[
                    {"matchPackageNames":[package],"enabled":false},
                    {"matchPackageNames":[package],"matchDepNames":[name],"enabled":true,
                     "groupName":"{{depName}} for {{packageName}}"}
                ]
            });
            let groups = planner::plan(&config.to_string(), &deps, &releases)?;
            assert_eq!(groups.len(), 1);
            assert_eq!(groups[0].name, format!("{name} for {package}"));
            let update = &groups[0].updates[0];
            assert_eq!(update.next, "1.3");
            assert_eq!(
                providers::edit(&body, update)?,
                body.replace(":1.2", ":1.3")
            );
            let ignored = json!({"versioning":"docker","ignoreDeps":[name]});
            let (groups, warnings) =
                planner::plan_with_diagnostics(&ignored.to_string(), &deps, &BTreeMap::new())?;
            assert!(groups.is_empty() && warnings.is_empty());
            if package != name {
                assert!(providers::edit(&body.replace(package, name), update).is_err());
            }
        }
    }
    Ok(())
}

#[test]
fn aliases_do_not_leak_into_other_docker_managers() -> Result<(), String> {
    let body = "FROM library/python:1.2\n";
    let mut deps = providers::extract("Dockerfile", body)?;
    let mut custom = deps[0].clone();
    custom.file = "versions.env".into();
    custom.manager = "custom.regex".into();
    deps.push(custom);
    let releases = BTreeMap::from([("docker:library/python".into(), vec!["1.3".into()])]);
    let config = "{versioning:'docker',packageRules:[{matchDepNames:['python'],enabled:false}]}";
    let groups = planner::plan(config, &deps, &releases)?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].updates.len(), 1);
    assert_eq!(groups[0].updates[0].dep.manager, "custom.regex");
    Ok(())
}
