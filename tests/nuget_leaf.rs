//! Synthetic NuGet transactions use independent archive bytes, not a resolver.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

// An independently generated NUPKG with one inert nuspec and empty lib marker.
const NUPKG: &str = "UEsDBBQAAAAIAAAAIVBb9nMeaQAAAJkAAAAQAAAARGVtby5MZWFmLm51c3BlY02OwQ6DMAxDf4UvaMbdygkhTdpPRDRAtUFRGtA+H3ao2NH2k21sMrxlUsaiLlFcGClyp0sOL5URdCkcaiXlldvQhgeoSsjuc7bCffr6bgqqBqKWwdLmP+y5qnnzudqasYL/OejepvrnBFBLAwQUAAAACAAAACFQAAAAAAIAAAAAAAAADwAAAGxpYi9uZXQxMC4wL18uXwMAUEsBAhQDFAAAAAgAAAAhUFv2cx5pAAAAmQAAABAAAAAAAAAAAAAAAIABAAAAAERlbW8uTGVhZi5udXNwZWNQSwECFAMUAAAACAAAACFQAAAAAAIAAAAAAAAADwAAAAAAAAAAAAAAgAGXAAAAbGliL25ldDEwLjAvXy5fUEsFBgAAAAACAAIAewAAAMYAAAAAAA==";
const TARGET: &str =
    "NdeYzTbov7TvPWQBd0MdgN58wmoLN0lqRU098ynr9a89PQyFDqmzah5Tk/Rxi8nW0t36KdIVX2Ufr15NMixEuQ==";
const FILE: &str = "App.csproj";
const BASE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const DEFAULT_LOCK: &str = "packages.lock.json";

fn project(version: &str, custom: Option<&str>) -> String {
    let property = custom.map_or(String::new(), |path| {
        format!("<NuGetLockFilePath>{path}</NuGetLockFilePath>")
    });
    format!(
        r#"<Project Sdk="Microsoft.NET.Sdk">
  <PropertyGroup><TargetFramework>net10.0</TargetFramework><RestorePackagesWithLockFile>true</RestorePackagesWithLockFile>{property}</PropertyGroup>
  <ItemGroup>
    <PackageReference Include="Demo.Leaf" Version="{version}" />
    <PackageReference Include="aa" Version="2.0.0" />
  </ItemGroup>
</Project>
"#
    )
}

fn lock(version: &str, digest: &str) -> String {
    let untouched = format!("{}AA==", "B".repeat(84));
    format!(
        r#"{{
  "version": 1,
  "dependencies": {{
    "net10.0": {{
      "aa": {{
        "type": "Direct",
        "requested": "[2.0.0, )",
        "resolved": "2.0.0",
        "contentHash": "{untouched}"
      }},
      "Demo.Leaf": {{
        "type": "Direct",
        "requested": "[{version}, )",
        "resolved": "{version}",
        "contentHash": "{digest}"
      }}
    }}
  }}
}}"#
    )
}

fn request(custom: Option<&str>) -> Value {
    let lock_path = custom.unwrap_or(DEFAULT_LOCK);
    json!({
        "revision": BASE,
        "files": { (FILE):project("1.0.0",custom), (lock_path):lock("1.0.0",&format!("{}==","A".repeat(86))) },
        "group": {"name":"trial","updates":[{"dep":{
            "file":FILE,"manager":"nuget","datasource":"nuget","name":"Demo.Leaf","current":"1.0.0"
        },"next":"1.1.0"}]},
        "trusted":[{"file":FILE,"package":"Demo.Leaf","version":"1.1.0","content_hash":TARGET,"leaf":true}],
        "archives":[{"package":"Demo.Leaf","version":"1.1.0","nupkg_base64":NUPKG}],
    })
}

fn invoke(root: &Path, args: &[&str], data: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(root)
        .env_clear()
        // Preserve only the coverage runner's profile destination; the
        // disposable project must still remain completely untouched.
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(data).unwrap())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn verify(root: &Path, data: &Value) -> Output {
    invoke(root, &["verify-nuget-lock", "trial", BASE], data)
}

fn held(root: &Path, data: &Value) {
    let out = verify(root, data);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(out.stderr, b"renovo: invalid NuGet leaf transaction\n");
}

#[test]
fn reviewed_leaf_preserves_untouched_direct_record_and_custom_path() {
    let root = tempfile::tempdir().unwrap();
    for custom in [None, Some("locks/App.lock.json")] {
        let path = custom.unwrap_or(DEFAULT_LOCK);
        let data = request(custom);
        let plan = json!({"files":data["files"],"config":"{}",
            "releases":{"nuget:Demo.Leaf":["1.1.0"],"nuget:aa":["2.0.0"]}});
        let extraction = invoke(root.path(), &["extract"], &plan);
        assert!(extraction.status.success() && extraction.stderr.is_empty());
        let deps: Value = serde_json::from_slice(&extraction.stdout).unwrap();
        assert_eq!(deps.as_array().unwrap().len(), 2);
        let ordinary = invoke(root.path(), &["plan"], &plan);
        assert_eq!(ordinary.status.code(), Some(1));
        assert_eq!(
            ordinary.stderr,
            b"renovo: NuGet lock verification required\n"
        );
        let out = verify(root.path(), &data);
        assert!(out.status.success() && out.stderr.is_empty());
        let patch: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            patch,
            json!({(FILE):project("1.1.0",custom),(path):lock("1.1.0",TARGET)})
        );
        let replan = json!({"files":patch,"config":"{}",
            "releases":{"nuget:Demo.Leaf":["1.1.0"],"nuget:aa":["2.0.0"]}});
        let result = invoke(root.path(), &["plan"], &replan);
        assert!(result.status.success() && result.stderr.is_empty());
        assert_eq!(
            serde_json::from_slice::<Value>(&result.stdout).unwrap()["groups"],
            json!([])
        );
        let mut stale = data;
        stale["files"] = patch;
        held(root.path(), &stale);
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 0);
    }
}

#[test]
fn each_planned_leaf_consumes_its_own_receipt_and_archive() {
    let root = tempfile::tempdir().unwrap();
    const OTHER_ARCHIVE: &str = "UEsDBBQAAAAIAAAAIVDK07UOYwAAAJIAAAAJAAAAYWEubnVzcGVjTY5LDoNADEOvwgkIZW1lidRjWEygo5aPMgH1+C2LUbuybD/Jxs7xydkUiwUTg4qclIR8Bad5yduqfXtrO0i14BGPzYsO+R2HG6QGSFZGz3tc2H01j+ZlnJqpgv895Dcq9cgHUEsDBBQAAAAIAAAAIVAAAAAAAgAAAAAAAAAPAAAAbGliL25ldDEwLjAvXy5fAwBQSwECFAMUAAAACAAAACFQytO1DmMAAACSAAAACQAAAAAAAAAAAAAAgAEAAAAAYWEubnVzcGVjUEsBAhQDFAAAAAgAAAAhUAAAAAACAAAAAAAAAA8AAAAAAAAAAAAAAIABigAAAGxpYi9uZXQxMC4wL18uX1BLBQYAAAAAAgACAHQAAAC5AAAAAAA=";
    const OTHER_TARGET: &str =
        "AwcVRX0zCa7gjmNeIPltn9oItu3kzv5WiDaOhN0KtzV6RORK45zuYTCiREm7X+diyYOcUHjfUWHdazHqPLiXNQ==";
    let mut data = request(None);
    let mut update = data["group"]["updates"][0].clone();
    update["dep"]["name"] = "aa".into();
    update["dep"]["current"] = "2.0.0".into();
    update["next"] = "2.1.0".into();
    data["group"]["updates"]
        .as_array_mut()
        .unwrap()
        .push(update.clone());
    data["trusted"].as_array_mut().unwrap().push(json!({
        "file": FILE, "package": "aa", "version": "2.1.0",
        "content_hash": OTHER_TARGET, "leaf": true,
    }));
    data["archives"].as_array_mut().unwrap().push(json!({
        "package":"aa", "version":"2.1.0", "nupkg_base64": OTHER_ARCHIVE,
    }));
    let out = verify(root.path(), &data);
    assert!(out.status.success() && out.stderr.is_empty());
    let patch: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        patch[FILE],
        project("1.1.0", None).replace("2.0.0", "2.1.0")
    );
    assert_eq!(
        patch[DEFAULT_LOCK],
        lock("1.1.0", TARGET)
            .replace("2.0.0", "2.1.0")
            .replace(&format!("{}AA==", "B".repeat(84)), OTHER_TARGET)
    );
    data["group"]["updates"][1] = data["group"]["updates"][0].clone();
    held(root.path(), &data);
}

#[test]
fn stale_or_incomplete_release_and_archive_evidence_fails() {
    let root = tempfile::tempdir().unwrap();
    let original = request(None);
    for case in 0..16 {
        let mut bad = original.clone();
        match case {
            0 => bad["revision"] = "b".repeat(40).into(),
            1 => bad["group"]["name"] = "another".into(),
            2 => bad["group"]["updates"][0]["dep"]["current"] = "0.9.0".into(),
            3 => bad["group"]["updates"][0]["dep"]["name"] = "demo.leaf".into(),
            4 => bad["group"]["updates"][0]["dep"]["manager"] = "npm".into(),
            5 => bad["trusted"][0]["leaf"] = false.into(),
            6 => bad["trusted"][0]["file"] = "Other.csproj".into(),
            7 => bad["trusted"][0]["version"] = "1.2.0".into(),
            8 => bad["archives"][0]["version"] = "1.2.0".into(),
            9 => bad["trusted"][0]["content_hash"] = format!("{}==", "A".repeat(86)).into(),
            10 => bad["archives"][0]["nupkg_base64"] = "invalid".into(),
            11 => bad["trusted"] = json!([]),
            12 => bad["files"]["Directory.Packages.props"] = "<Project/>".into(),
            13 => bad["archives"][0]["unexpected"] = true.into(),
            14 => {
                bad["group"]["updates"][0]["next"] = "2147483648.0.0".into();
                bad["trusted"][0]["version"] = "2147483648.0.0".into();
                bad["archives"][0]["version"] = "2147483648.0.0".into();
            }
            _ => bad["files"][FILE] = project("1.0.1", None).into(),
        }
        held(root.path(), &bad);
    }
}

#[test]
fn ambiguous_msbuild_and_nonleaf_lock_graphs_remain_held() {
    let root = tempfile::tempdir().unwrap();
    let data = request(None);
    let source = data["files"][FILE].as_str().unwrap();
    for wrong in [
        source.replace("<ItemGroup>", r#"<ItemGroup Condition="true">"#),
        source.replace(
            "<ItemGroup>",
            r#"<Import Project="other.props" /><ItemGroup>"#,
        ),
        source.replace(r#"Include="aa""#, r#"Include="demo.leaf""#),
        source.replace(r#"Version="1.0.0""#, r#"Version="[1.0.0]""#),
        source.replace(
            "</PropertyGroup>",
            "<TargetFramework>net8.0</TargetFramework></PropertyGroup>",
        ),
        source.replace(
            "</PropertyGroup>",
            "<NuGetLockFilePath>../escape.json</NuGetLockFilePath></PropertyGroup>",
        ),
        source.replace(
            "</PropertyGroup>",
            "<NuGetLockFilePath>$(Unknown)/x.json</NuGetLockFilePath></PropertyGroup>",
        ),
        source.replace(
            "</PropertyGroup>",
            "<ManagePackageVersionsCentrally>true</ManagePackageVersionsCentrally></PropertyGroup>",
        ),
    ] {
        let mut bad = data.clone();
        bad["files"][FILE] = wrong.into();
        held(root.path(), &bad);
    }
    let old = data["files"][DEFAULT_LOCK].as_str().unwrap();
    for wrong in [
        old.replace(r#""version": 1"#, r#""version": 2"#),
        old.replace(r#""type": "Direct""#, r#""type": "Transitive""#),
        old.replace(r#""requested": "[1.0.0, )""#, r#""requested": "[1.0.0]""#),
        old.replace(r#""resolved": "1.0.0""#, r#""resolved": "1.0.1""#),
        old.replace(
            r#""type": "Direct","#,
            r#""type": "Direct", "dependencies": {"Other":"1.0.0"},"#,
        ),
        old.replace(r#""version": 1,"#, r#""version": 1, "version": 1,"#),
        format!("{old}\n"),
    ] {
        let mut bad = data.clone();
        bad["files"][DEFAULT_LOCK] = wrong.into();
        held(root.path(), &bad);
    }
}

const NESTED: &str = "src/app/App.csproj";
const CENTRAL: &str = "<Project><PropertyGroup><RestorePackagesWithLockFile>true</RestorePackagesWithLockFile><NuGetLockFilePath>$(MSBuildThisFileDirectory)locks/$(MSBuildProjectName).packages.lock.json</NuGetLockFilePath></PropertyGroup></Project>";

fn inherited_request(props: &str, lock_path: &str, source: &str) -> Value {
    let mut input = request(None);
    let lock = input["files"][DEFAULT_LOCK].clone();
    input["files"] = json!({
        (NESTED):source, "Directory.Build.props":props, (lock_path):lock
    });
    input["group"]["updates"][0]["dep"]["file"] = NESTED.into();
    input["trusted"][0]["file"] = NESTED.into();
    input
}

fn inherited_project(version: &str) -> String {
    project(version, None).replace(
        "<RestorePackagesWithLockFile>true</RestorePackagesWithLockFile>",
        "",
    )
}

fn assert_inherited_patch(root: &Path, input: &Value, lock_path: &str, next: &str) {
    let result = verify(root, input);
    assert!(result.status.success() && result.stderr.is_empty());
    let patch: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(
        patch,
        json!({(NESTED):next,(lock_path):lock("1.1.0",TARGET)})
    );
    assert!(patch.get("Directory.Build.props").is_none());
    let plan = json!({"files":input["files"],"config":"{}",
        "releases":{"nuget:Demo.Leaf":["1.1.0"],"nuget:aa":["2.0.0"]}});
    let ordinary = invoke(root, &["plan"], &plan);
    assert_eq!(ordinary.status.code(), Some(1));
    assert_eq!(
        ordinary.stderr,
        b"renovo: NuGet lock verification required\n"
    );
    let mut merged = input["files"].clone();
    for (path, source) in patch.as_object().unwrap() {
        merged[path] = source.clone();
    }
    let replan = invoke(
        root,
        &["plan"],
        &json!({"files":merged,"config":"{}",
        "releases":{"nuget:Demo.Leaf":["1.1.0"],"nuget:aa":["2.0.0"]}}),
    );
    assert!(replan.status.success() && replan.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&replan.stdout).unwrap()["groups"],
        json!([])
    );
}

#[test]
fn inherited_central_lock_path_and_fixed_msbuild_properties_are_bound() {
    let root = tempfile::tempdir().unwrap();
    for (template, selected) in [
        (
            "$(MSBuildThisFileDirectory)locks/$(MSBuildProjectName).packages.lock.json",
            "locks/App.packages.lock.json",
        ),
        (
            "$(MSBuildThisFileDirectory)/locks/$(MSBuildProjectFile).json",
            "locks/App.csproj.json",
        ),
        (
            "$(msbuildprojectdirectory)/locks/$(MSBuildProjectName).json",
            "src/app/locks/App.json",
        ),
        (r"..\..\locks\$(MSBuildProjectName).json", "locks/App.json"),
    ] {
        let props = CENTRAL.replace(
            "$(MSBuildThisFileDirectory)locks/$(MSBuildProjectName).packages.lock.json",
            template,
        );
        let data = inherited_request(&props, selected, &inherited_project("1.0.0"));
        assert_inherited_patch(root.path(), &data, selected, &inherited_project("1.1.0"));
    }
}

#[test]
fn nearest_props_shadow_parent_and_project_override_or_reset_wins() {
    let root = tempfile::tempdir().unwrap();
    let default = "src/app/packages.lock.json";
    let mut data = inherited_request(CENTRAL, default, &project("1.0.0", None));
    data["files"]["src/app/Directory.Build.props"] = "<Project/>".into();
    assert_inherited_patch(root.path(), &data, default, &project("1.1.0", None));
    // Removing the nearest props makes the selected lock differ.
    data["files"]
        .as_object_mut()
        .unwrap()
        .remove("src/app/Directory.Build.props");
    held(root.path(), &data);

    for (setting, path) in [("local.json", "src/app/local.json"), ("", default)] {
        let source = project("1.0.0", Some(setting));
        let next = project("1.1.0", Some(setting));
        let data = inherited_request(CENTRAL, path, &source);
        assert_inherited_patch(root.path(), &data, path, &next);
    }
}

#[test]
fn unknown_or_uncontained_msbuild_paths_and_unreviewed_controls_hold() {
    let root = tempfile::tempdir().unwrap();
    let valid = inherited_request(
        CENTRAL,
        "locks/App.packages.lock.json",
        &inherited_project("1.0.0"),
    );
    for invalid in [
        "$(Unknown)/locks/App.json",
        "$([MSBuild]::GetPathOfFileAbove('file'))",
        "../../../escape.json",
        "/absolute.json",
        r"C:\temp\escape.json",
        "bad:segment/../locks/App.json",
        "../../.git/locks/App.json",
        "locks/file.yaml",
    ] {
        let mut data = valid.clone();
        data["files"]["Directory.Build.props"] = CENTRAL
            .replace(
                "$(MSBuildThisFileDirectory)locks/$(MSBuildProjectName).packages.lock.json",
                invalid,
            )
            .into();
        held(root.path(), &data);
    }
    for invalid in [
        CENTRAL.replace("<PropertyGroup>", r#"<PropertyGroup Condition="true">"#),
        CENTRAL.replace(
            "</Project>",
            r#"<Import Project="unreviewed.props" /></Project>"#,
        ),
        CENTRAL.replace(
            "</PropertyGroup>",
            "<NuGetLockFilePath>other.json</NuGetLockFilePath></PropertyGroup>",
        ),
        CENTRAL.replace(
            "</PropertyGroup>",
            "<ManagePackageVersionsCentrally>true</ManagePackageVersionsCentrally></PropertyGroup>",
        ),
    ] {
        let mut data = valid.clone();
        data["files"]["Directory.Build.props"] = invalid.into();
        held(root.path(), &data);
    }
    for path in [
        "other/Directory.Build.props",
        "Directory.Build.targets",
        "other/Other.csproj",
    ] {
        let mut data = valid.clone();
        data["files"][path] = "<Project/>".into();
        held(root.path(), &data);
    }
    let mut wrong = valid.clone();
    let lock = wrong["files"]
        .as_object_mut()
        .unwrap()
        .remove("locks/App.packages.lock.json")
        .unwrap();
    wrong["files"]["src/app/packages.lock.json"] = lock;
    held(root.path(), &wrong);
    let mut no_restore = valid;
    no_restore["files"]["src/Directory.Build.props"] = "<Project/>".into();
    held(root.path(), &no_restore);
}
