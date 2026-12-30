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
fn nuget_asset_metadata_survives_a_grouped_patch_and_replay() -> Result<(), String> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Fixture {
        config: String,
        files: BTreeMap<String, String>,
        releases: BTreeMap<String, Vec<String>>,
        updated: BTreeMap<String, String>,
    }
    let fixture: Fixture = serde_json::from_str(include_str!("../fixtures/nuget-assets.json"))
        .map_err(|e| e.to_string())?;
    for (files, expected) in [(&fixture.files, 1), (&fixture.updated, 0)] {
        let mut deps = Vec::new();
        for (name, contents) in files {
            deps.extend(providers::extract(name, contents)?);
        }
        assert_eq!(deps.len(), 3);
        let (groups, warnings) = plan_with_files(
            &[&fixture.config],
            &BTreeMap::new(),
            &deps,
            &fixture.releases,
            None,
            None,
            Some(files),
        )?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), expected);
        if let Some(group) = groups.first() {
            assert_eq!(group.name, "dotnet");
            assert_eq!(group.updates.len(), 2);
            assert_eq!(publish::reconstruct(group, files)?, fixture.updated);
        }
    }
    Ok(())
}

#[test]
fn nuget_tool_global_and_override_forms_preserve_exact_version_spans() -> Result<(), String> {
    let project = r#"<Project><ItemGroup>
      <DotNetCliToolReference Include="Tool" version=' 1.0.0 ' />
      <PackageReference Include="Lib" VersionOverride="1.0.0" />
      <PackageReference Update="Other"><VersionOverride> 1.0.0 </VersionOverride></PackageReference>
    </ItemGroup></Project>"#;
    verify("src/App.csproj", project, "nuget")?;
    let central = r#"<Project><ItemGroup><GlobalPackageReference Include="Analyzers" Version="1.0.0" PrivateAssets="all" /></ItemGroup></Project>"#;
    verify("Directory.Packages.props", central, "nuget")?;
    let plans = plan("src/App.csproj", project)?;
    let files = BTreeMap::from([
        ("src/App.csproj".into(), project.into()),
        ("src/packages.lock.json".into(), "{}".into()),
    ]);
    assert_eq!(
        publish::reconstruct(&plans[0], &files).unwrap_err(),
        "NuGet lock verification required"
    );
    Ok(())
}

#[test]
fn competing_nuget_versions_and_dynamic_overrides_never_produce_an_edit() -> Result<(), String> {
    for declaration in [
        r#"Version="1.0.0" version="1.0.1"/>"#,
        r#"Version="1.0.0" VersionOverride="$(EffectiveVersion)"/>"#,
        r#"version="1.0.0"><VersionOverride>2.0.0</VersionOverride></PackageReference>"#,
        r#"><Version>1.0.0</Version><VersionOverride>2.0.0</VersionOverride></PackageReference>"#,
        r#"><VersionOverride>1.0.0</VersionOverride><VersionOverride>2.0.0</VersionOverride></PackageReference>"#,
    ] {
        let body = format!(
            r#"<Project><ItemGroup><PackageReference Include="App" {declaration}</ItemGroup></Project>"#
        );
        assert_eq!(
            providers::extract("app.csproj", &body).unwrap_err(),
            "conflicting NuGet versions"
        );
    }
    for declaration in [
        r#"<PackageReference Include="App" VersionOverride="$(EffectiveVersion)" />"#,
        r#"<PackageReference Include="App"><VersionOverride>[1.0.0,2.0.0)</VersionOverride></PackageReference>"#,
        r#"<GlobalPackageReference Include="App" Update="Other" Version="1.0.0"/>"#,
        r#"<DotNetCliToolReference Include="Tool" version="1.0.*"/>"#,
    ] {
        let body = format!("<Project><ItemGroup>{declaration}</ItemGroup></Project>");
        assert!(providers::extract("app.csproj", &body)?.is_empty());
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
