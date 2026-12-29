//! Resolve package roles from the same XML declarations as the editor.
use renovo::{Group, planner::plan_with_files, providers, publish};
use std::collections::BTreeMap;

const RULES: &str = r#"{packageRules:[{matchDepTypes:['compile','runtime','test','system','provided','import','optional','build','nuget'],groupName:'xml {{depType}}'}]}"#;

fn plan(file: &str, body: &str) -> Result<Vec<Group>, String> {
    let deps = providers::extract(file, body)?;
    assert!(!deps.is_empty());
    let releases = deps
        .iter()
        .map(|dep| {
            (
                format!("{}:{}", dep.datasource, dep.name),
                vec!["1.1.0".into()],
            )
        })
        .collect();
    let files = BTreeMap::from([(file.into(), body.into())]);
    let (groups, warnings) = plan_with_files(
        &[RULES],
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

fn verify(file: &str, body: &str, expected: &str) -> Result<(), String> {
    let groups = plan(file, body)?;
    assert_eq!(groups.len(), 1);
    let group = &groups[0];
    assert_eq!(group.name, format!("xml {expected}"));
    let files = BTreeMap::from([(file.into(), body.into())]);
    assert_eq!(
        publish::reconstruct(group, &files)?[file],
        body.replace("1.0.0", "1.1.0")
    );
    Ok(())
}

fn dependency(extra: &str) -> String {
    format!(
        "<dependency><groupId>org</groupId><artifactId>demo</artifactId><version>1.0.0</version>{extra}</dependency>"
    )
}
fn project(extra: &str) -> String {
    format!(
        "<project><dependencies>{}</dependencies></project>",
        dependency(extra)
    )
}

#[test]
fn maven_settings_override_only_their_own_scope() -> Result<(), String> {
    for role in ["compile", "test", "runtime", "provided", "system", "import"] {
        verify(
            "dir/pom.xml",
            &project(&format!(
                "<optional>false</optional><scope> {role} </scope>"
            )),
            role,
        )?;
    }
    verify("pom.xml", &project(""), "compile")?;
    let optional = "<scope>runtime</scope><optional>true</optional>";
    verify("pom.xml", &project(optional), "optional")?;
    for section in ["build", "reporting"] {
        let plugin = format!(
            "<project><{section}><plugins><plugin><groupId>org</groupId><artifactId>builder</artifactId><version>1.0.0</version><dependencies>{}</dependencies></plugin></plugins></{section}></project>",
            dependency(optional)
        );
        verify("pom.xml", &plugin, "build")?;
    }
    Ok(())
}

#[test]
fn nuget_attribute_and_child_versions_group_together() -> Result<(), String> {
    let body = r#"<Project><ItemGroup><PackageVersion Include="App" Version="1.0.0"/><PackageReference Update="Lib"><Version> 1.0.0 </Version></PackageReference></ItemGroup></Project>"#;
    for file in [
        "dir/App.csproj",
        "App.vbproj",
        "Lib.fsproj",
        "Directory.Packages.props",
        "Directory.Build.props",
        "Directory.Build.targets",
    ] {
        verify(file, body, "nuget")?;
    }
    Ok(())
}

#[test]
fn ambiguous_and_dynamic_scopes_do_not_fall_back_to_compile() {
    for extra in [
        "<scope>custom</scope>",
        "<scope>${mode}</scope>",
        "<scope>runtime</scope><scope>test</scope>",
        "<optional>${enabled}</optional>",
        "<scope/>",
        "<optional>true</optional><optional>false</optional>",
    ] {
        assert!(plan("pom.xml", &project(extra)).is_err());
    }
    let mixed = format!(
        "<project><dependencies>{}{}</dependencies></project>",
        dependency(""),
        dependency("<scope>test</scope>")
    );
    assert!(plan("pom.xml", &mixed).is_err());
    let parent = "<project><parent><groupId>org</groupId><artifactId>parent</artifactId><version>1.0.0</version></parent></project>";
    assert!(plan("pom.xml", parent).is_err());
    assert!(
        plan(
            "packages.config",
            r#"<packages><package id="Library" version="1.0.0"/></packages>"#
        )
        .is_err()
    );
}
