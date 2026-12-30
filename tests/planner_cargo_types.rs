//! Source-backed registry declaration matching without npm range semantics.
use renovo::{
    Dependency, Group,
    planner::{plan, plan_with_files},
    providers, publish,
};
use std::collections::BTreeMap;

#[path = "support/provider_fixture.rs"]
mod provider_fixture;

#[test]
fn renamed_build_and_target_registry_pins_keep_the_dev_hold() -> Result<(), String> {
    provider_fixture::verify(
        include_str!("../fixtures/cargo-alias-profile.json"),
        "rust",
        3,
        2,
    )
}

const FILE: &str = "Cargo.toml";
const BODY: &str = r#"[dependencies]
runtime = "1.0.0"
[dev-dependencies]
hidden = "1.0.0"
[build-dependencies]
local = { package = "compiler", version = "1.0.0" }
[workspace.dependencies]
common = "1.0.0"
[target.'cfg(unix)'.dependencies]
unix = "1.0.0"
[target.'cfg(unix)'.dev-dependencies]
check = "1.0.0"
[target.'cfg(unix)'.build-dependencies]
platform = "1.0.0"
"#;
const RULES: &str = r#"{
    extends:[':disableDevDependencies'],groupName:'runtime',groupSingleUpdates:true,
    packageRules:[
        {matchDepTypes:['build-dependencies'],groupName:'build'},
        {matchDepTypes:['workspace.dependencies'],groupName:'workspace'},
        {matchDepTypes:['dev-dependencies'],matchDepNames:['check'],enabled:true,groupName:'build'},
        {matchDepTypes:['build-dependencies'],matchDepNames:['local'],matchPackageNames:['compiler'],
         groupName:'{{depName}} {{packageName}}'},
    ]
}"#;
fn run(
    config: &str,
    deps: &[Dependency],
    files: &BTreeMap<String, String>,
) -> Result<Vec<Group>, String> {
    let releases = deps
        .iter()
        .filter(|d| d.name != "hidden")
        .map(|d| (format!("{}:{}", d.datasource, d.name), vec!["1.1.0".into()]))
        .collect();
    let (groups, warnings) = plan_with_files(
        &[config],
        &BTreeMap::new(),
        deps,
        &releases,
        None,
        None,
        Some(files),
    )?;
    assert!(warnings.is_empty());
    Ok(groups)
}

#[test]
fn target_workspace_and_alias_types_keep_distinct_memberships() -> Result<(), String> {
    let deps = providers::extract(FILE, BODY)?;
    assert_eq!(deps.len(), 7);
    let files = BTreeMap::from([(FILE.into(), BODY.into())]);
    let groups = run(RULES, &deps, &files)?;
    assert_eq!(groups.len(), 4);
    for g in &groups {
        let mut names = g
            .updates
            .iter()
            .map(|u| u.dep.name.as_str())
            .collect::<Vec<_>>();
        names.sort_unstable();
        match g.name.as_str() {
            "runtime" => assert_eq!(names, ["runtime", "unix"]),
            "workspace" => assert_eq!(names, ["common"]),
            "build" => assert_eq!(names, ["check", "platform"]),
            "local compiler" => {
                assert_eq!(names, ["compiler"]);
                assert_eq!(
                    publish::reconstruct(g, &files)?[FILE],
                    BODY.replace("version = \"1.0.0\"", "version = \"1.1.0\"")
                );
            }
            _ => return Err("unexpected group".into()),
        }
    }
    Ok(())
}

#[test]
fn disable_development_in_mixed_projects_without_looking_up_excluded_crates() -> Result<(), String>
{
    let files: BTreeMap<String, String> = BTreeMap::from([
        (
            FILE.into(),
            "[dev-dependencies]\nhidden='1.0.0'\n[dependencies]\nnormal='1.0.0'".into(),
        ),
        (
            "package.json".into(),
            r#"{"devDependencies":{"hidden":"1.0.0"},"dependencies":{"normal":"1.0.0"}}"#.into(),
        ),
    ]);
    let mut deps = Vec::new();
    for (file, contents) in &files {
        deps.extend(providers::extract(file, contents)?);
    }
    assert_eq!(deps.len(), 4);
    let groups = run(RULES, &deps, &files)?;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].updates.len(), 2);
    assert!(groups[0].updates.iter().all(|u| u.dep.name == "normal"));
    Ok(())
}

#[test]
fn reject_missing_ambiguous_or_unsupported_cargo_context() -> Result<(), String> {
    let original = "[dependencies]\ncore='1.0.0'\n";
    let deps = providers::extract(FILE, original)?;
    assert!(plan(RULES, &deps, &BTreeMap::new()).is_err());
    for raw in [
        "[dependencies]\ncore='1.0.1'",
        "[workspace.dev-dependencies]\ncore='1.0.0'",
        "[dependencies]\ncore='1.0.0'\n[dev-dependencies]\ncore='1.0.0'",
        "[dependencies]\ncore='1.0.0'\n[target.arm.dependencies]\ncore='1.0.0'",
        "[dependencies]\ncore={version='1.0.0',registry='other'}",
    ] {
        let files = BTreeMap::from([(FILE.into(), raw.into())]);
        assert!(run(RULES, &deps, &files).is_err());
    }
    let files = BTreeMap::from([(FILE.into(), original.into())]);
    assert!(
        run(
            "{packageRules:[{matchDepTypes:['dependencies'],rangeStrategy:'auto'}]}",
            &deps,
            &files
        )
        .is_err()
    );
    Ok(())
}
