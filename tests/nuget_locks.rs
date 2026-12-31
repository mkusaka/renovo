use renovo::{Group, custom::CustomManagers, planner, providers, publish};
use std::collections::BTreeMap;

type Files = BTreeMap<String, String>;

const PROJECT: &str = "src/ProjectA/ProjectA.csproj";
const XML: &str = r#"<Project><ItemGroup>
  <PackageReference Include="Newtonsoft.Json" Version="13.0.1" />
</ItemGroup></Project>"#;
const PROPS: &str = r#"<Project><PropertyGroup>
  <NuGetLockFilePath>$(MSBuildThisFileDirectory)/_packageslockfiles/$(MSBuildProjectName).packages.lock.json</NuGetLockFilePath>
</PropertyGroup></Project>"#;

fn proposal(file: &str, xml: &str) -> Result<Group, String> {
    let deps = providers::extract(file, xml)?;
    let releases = BTreeMap::from([("nuget:Newtonsoft.Json".into(), vec!["13.0.3".into()])]);
    let mut groups = planner::plan("{}", &deps, &releases)?;
    assert_eq!(groups.len(), 1);
    groups.pop().ok_or("missing NuGet group".into())
}

fn held(group: &Group, files: &Files) {
    let custom = CustomManagers::default();
    let message = "NuGet lock verification required";
    let checked = publish::check_plan(group, files, &custom);
    assert_eq!(checked.unwrap_err(), message);
    assert_eq!(publish::reconstruct(group, files).unwrap_err(), message);
}

#[test]
fn central_lock_path_holds_project_even_before_restore() -> Result<(), String> {
    let group = proposal(PROJECT, XML)?;
    let mut files = Files::from([
        (PROJECT.into(), XML.into()),
        ("Directory.Build.props".into(), PROPS.into()),
    ]);
    held(&group, &files);
    let lock = "_packageslockfiles/ProjectA.packages.lock.json";
    files.insert(lock.into(), "{}".into());
    held(&group, &files);
    files.insert("src/Directory.Build.props".into(), "<Project/>".into());
    held(&group, &files);
    Ok(())
}

#[test]
fn only_related_project_and_shared_declarations_are_held() -> Result<(), String> {
    let group = proposal(PROJECT, XML)?;
    let mut files = Files::from([
        (PROJECT.into(), XML.into()),
        ("src/ProjectB/packages.lock.json".into(), "{}".into()),
        ("src/ProjectB/Directory.Build.props".into(), PROPS.into()),
    ]);
    let expected = XML.replace("13.0.1", "13.0.3");
    assert_eq!(publish::reconstruct(&group, &files)?[PROJECT], expected);
    let central = "Directory.Packages.props";
    let xml = XML.replace("PackageReference", "PackageVersion");
    files.insert(central.into(), xml.clone());
    held(&proposal(central, &xml)?, &files);
    files.insert("src/ProjectA/packages.lock.json".into(), "{}".into());
    held(&group, &files);
    Ok(())
}

#[test]
fn local_lock_settings_are_never_expanded_or_executed() -> Result<(), String> {
    for setting in [
        "<nugetlockfilepath>$(Unknown)/x</nugetlockfilepath>",
        "<NuGetLockFilePath/>",
        "<RestorePackagesWithLockFile>true</RestorePackagesWithLockFile>",
        "<RestoreLockedMode>true</RestoreLockedMode>",
    ] {
        let props = format!("<Project><PropertyGroup>{setting}</PropertyGroup>");
        let xml = XML.replace("<Project>", &props);
        let group = proposal(PROJECT, &xml)?;
        held(&group, &Files::from([(PROJECT.into(), xml)]));
    }
    Ok(())
}

#[test]
fn custom_project_lock_paths_hold_manifest_only_updates() -> Result<(), String> {
    for (setting, lock) in [
        (
            "<NuGetLockFilePath>own.lock.json</NuGetLockFilePath>",
            "src/ProjectA/own.lock.json",
        ),
        (
            r"<NuGetLockFilePath>..\locks\$(MSBuildProjectFile).json</NuGetLockFilePath>",
            "src/locks/ProjectA.csproj.json",
        ),
        (
            r#"<NuGetLockFilePath Condition="'$(CI)' == 'true'">ci.json</NuGetLockFilePath>"#,
            "src/ProjectA/ci.json",
        ),
    ] {
        let props = format!("<Project><PropertyGroup>{setting}</PropertyGroup>");
        let xml = XML.replace("<Project>", &props);
        let group = proposal(PROJECT, &xml)?;
        let mut files = Files::from([(PROJECT.into(), xml)]);
        held(&group, &files);
        files.insert(lock.into(), "{}".into());
        held(&group, &files);
    }
    Ok(())
}

#[test]
fn project_specific_lock_is_scoped_by_directory_and_normalized_stem() -> Result<(), String> {
    for ext in ["csproj", "fsproj", "vbproj"] {
        let path = format!("src/App Web.Core.{ext}");
        let group = proposal(&path, XML)?;
        let mut files = Files::from([
            (path.clone(), XML.into()),
            ("src/packages.Other.lock.json".into(), "{}".into()),
            (
                "elsewhere/packages.App_Web.Core.lock.json".into(),
                "{}".into(),
            ),
        ]);
        assert_eq!(
            publish::reconstruct(&group, &files)?[&path],
            XML.replace("13.0.1", "13.0.3")
        );
        files.insert("src/packages.App_Web.Core.lock.json".into(), "{}".into());
        held(&group, &files);
    }
    let central = "Directory.Packages.props";
    let xml = XML.replace("PackageReference", "PackageVersion");
    let files = Files::from([
        (central.into(), xml.clone()),
        (
            "somewhere/packages.App_Web.Core.lock.json".into(),
            "{}".into(),
        ),
    ]);
    held(&proposal(central, &xml)?, &files);
    Ok(())
}
