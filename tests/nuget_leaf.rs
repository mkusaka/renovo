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
        .env("PATH", std::env::var_os("PATH").unwrap())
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

fn invoke_no_input(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_renovo"))
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap()
}

fn git_bytes(root: &Path, args: &[&str]) -> Vec<u8> {
    let output = Command::new("git")
        .current_dir(root)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{args:?}");
    output.stdout
}
fn git(root: &Path, args: &[&str]) -> String {
    String::from_utf8(git_bytes(root, args))
        .unwrap()
        .trim()
        .to_owned()
}
fn write(root: &Path, path: &str, contents: &str) {
    let file = root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, contents).unwrap();
}
fn initialize(root: &Path, input: &mut Value, object: &str) -> String {
    git(
        root,
        &[
            "init",
            "-q",
            "-b",
            "main",
            &format!("--object-format={object}"),
        ],
    );
    for (path, source) in input["files"].as_object().unwrap() {
        write(root, path, source.as_str().unwrap());
    }
    write(root, "README.md", "fixture\n");
    write(root, "notes.txt", "fixture\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-qm", "base"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    input["revision"] = base.clone().into();
    base
}
fn ok(output: Output) -> Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).unwrap()
}
fn branch_held(root: &Path, base: &str, input: &Value, diagnostic: &[u8]) {
    let refs = git(root, &["show-ref"]);
    let output = invoke(root, &["branch-nuget-lock", "trial", base], input);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stderr, diagnostic);
    assert!(output.stdout.is_empty());
    assert_eq!(git(root, &["show-ref"]), refs);
}
const BRANCH_HOLD: &[u8] = b"renovo: NuGet leaf branch publication failed\n";
const RECEIPT_HOLD: &[u8] = b"renovo: invalid NuGet leaf transaction\n";

#[test]
fn explicit_leaf_branches_bind_complete_committed_proposals_and_preserve_worktree() {
    let mut shadow = inherited_request(
        CENTRAL,
        "src/app/packages.lock.json",
        &project("1.0.0", None),
    );
    shadow["files"]["src/app/Directory.Build.props"] = "<Project/>".into();
    for (object, mut input) in [
        ("sha1", request(None)),
        ("sha256", request(Some("locks/App.lock.json"))),
        (
            "sha1",
            inherited_request(
                CENTRAL,
                "locks/App.packages.lock.json",
                &inherited_project("1.0.0"),
            ),
        ),
        ("sha256", shadow),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let base = initialize(root, &mut input, object);
        // The branch must use committed settings including unchanged props,
        // not a stale or untrusted working copy of an otherwise reviewed file.
        if input["files"].get("Directory.Build.props").is_some() {
            write(
                root,
                "Directory.Build.props",
                "<Project><Import Project=\"dirty.props\" /></Project>",
            );
        }
        write(root, "README.md", "dirty readme\n");
        write(root, "notes.txt", "staged note\n");
        git(root, &["add", "notes.txt"]);
        let status = git(root, &["status", "--porcelain"]);
        let index = git(root, &["write-tree"]);
        let expected = ok(invoke(root, &["verify-nuget-lock", "trial", &base], &input));
        let response = ok(invoke(root, &["branch-nuget-lock", "trial", &base], &input));
        assert_eq!(response["created"], true);
        let commit = response["commit"].as_str().unwrap();
        let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
        assert_eq!(git(root, &["rev-parse", &format!("{commit}^")]), base);
        let changed = git(
            root,
            &[
                "diff-tree",
                "--no-commit-id",
                "--name-only",
                "-r",
                &base,
                commit,
            ],
        );
        let paths = expected
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(
            changed.lines().collect::<std::collections::BTreeSet<_>>(),
            paths
        );
        for (path, contents) in input["files"].as_object().unwrap() {
            let bytes = expected
                .get(path)
                .unwrap_or(contents)
                .as_str()
                .unwrap()
                .as_bytes();
            assert_eq!(
                git_bytes(root, &["show", &format!("{commit}:{path}")]),
                bytes,
                "{path}"
            );
        }
        let again = ok(invoke(root, &["branch-nuget-lock", "trial", &base], &input));
        assert_eq!(again["created"], false);
        assert_eq!(again["commit"], commit);
        assert_eq!(git(root, &["status", "--porcelain"]), status);
        assert_eq!(git(root, &["write-tree"]), index);
        assert_eq!(git(root, &["rev-parse", "HEAD"]), base);
        let reviewed = ok(invoke(
            root,
            &["stage-check-nuget-lock", "trial", &base, &tree, commit],
            &input,
        ));
        assert_eq!(
            reviewed,
            json!({"files":2,"revision":base,"tree":tree,"commit":commit,
                                    "reviewed_only":true,"remote_stage":false})
        );
        let stage = invoke_no_input(root, &["stage-check", &base, &tree, commit]);
        assert_eq!(stage.status.code(), Some(1));
        assert!(stage.stdout.is_empty());
        assert_eq!(
            stage.stderr,
            b"renovo: remote state differs from approval\n"
        );
        let withdraw = ok(invoke_no_input(
            root,
            &["withdraw-local", &base, &tree, commit],
        ));
        assert_eq!(withdraw["restored"], false);
        stage_held(root, &input, &base, &tree, commit, STAGE_HOLD);
        let restore = invoke_no_input(root, &["restore-local", &base, &tree, commit]);
        assert_eq!(restore.status.code(), Some(1));
        assert!(restore.stdout.is_empty());
        assert_eq!(
            restore.stderr,
            b"renovo: NuGet lock verification required\n"
        );
        assert_eq!(
            git(
                root,
                &["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")]
            ),
            commit
        );
        assert_eq!(git(root, &["status", "--porcelain"]), status);
        assert_eq!(git(root, &["write-tree"]), index);
        let reviewed_restore = ok(invoke(
            root,
            &["restore-nuget-lock", "trial", &base, &tree, commit],
            &input,
        ));
        assert_eq!(reviewed_restore["restored"], true);
        assert_eq!(reviewed_restore["commit"], commit);
        assert_eq!(
            git(
                root,
                &["rev-parse", &format!("refs/heads/renovo/{base}/{tree}")]
            ),
            commit
        );
        assert!(!git(root, &["show-ref"]).contains(&format!("refs/renovo/recovery/{base}/{tree}")));
        let reviewed = ok(invoke(
            root,
            &["stage-check-nuget-lock", "trial", &base, &tree, commit],
            &input,
        ));
        assert_eq!(
            reviewed,
            json!({"files":2,"revision":base,"tree":tree,"commit":commit,
                                    "reviewed_only":true,"remote_stage":false})
        );
        let stage = invoke_no_input(root, &["stage-check", &base, &tree, commit]);
        assert_eq!(stage.status.code(), Some(1));
        assert!(stage.stdout.is_empty());
        assert_eq!(
            stage.stderr,
            b"renovo: remote state differs from approval\n"
        );
        let again = ok(invoke(root, &["branch-nuget-lock", "trial", &base], &input));
        assert_eq!(again["created"], false);
        assert_eq!(again["commit"], commit);
        assert_eq!(git(root, &["status", "--porcelain"]), status);
        assert_eq!(git(root, &["write-tree"]), index);
        assert_eq!(git(root, &["rev-parse", "HEAD"]), base);
    }
}

#[test]
fn leaf_branch_refuses_unreported_tracked_projects_controls_and_lock_like_files() {
    for marker in [
        "Other.csproj",
        "sub/Other.fsproj",
        "Directory.Build.props",
        "Directory.Build.targets",
        "Directory.Packages.props",
        "other/Directory.Build.props",
        "packages.config",
        "NuGet.Config",
        "global.json",
        "other/packages.Other.lock.json",
        "other/lock.lock.json",
        "obj/setup.txt",
        "App.slnx",
        "build.rsp",
        "package.nuspec",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut input = request(None);
        initialize(root, &mut input, "sha1");
        write(root, marker, "# unreported fixture\n");
        git(root, &["add", marker]);
        git(root, &["commit", "-qm", "extra tracked control"]);
        let base = git(root, &["rev-parse", "HEAD"]);
        input["revision"] = base.clone().into();
        // A valid subset may be inspected, but it cannot create a local ref.
        assert!(
            invoke(root, &["verify-nuget-lock", "trial", &base], &input)
                .status
                .success(),
            "{marker}"
        );
        branch_held(root, &base, &input, BRANCH_HOLD);
        assert!(!git(root, &["show-ref"]).contains("refs/heads/renovo/"));
    }
}

#[test]
fn leaf_branch_rejects_mismatched_base_or_stale_immutable_props_and_preserves_arbitrary_read_only_paths()
 {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut input = inherited_request(
        CENTRAL,
        "locks/App.packages.lock.json",
        &inherited_project("1.0.0"),
    );
    let base = initialize(root, &mut input, "sha1");
    let mut bad = input.clone();
    bad["trusted"][0]["leaf"] = false.into();
    branch_held(root, &base, &bad, RECEIPT_HOLD);
    let mut bad = input.clone();
    bad["revision"] = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into();
    branch_held(root, &base, &bad, RECEIPT_HOLD);
    let mut bad = input.clone();
    bad["archives"][0]["nupkg_base64"] = "UEsDBA==".into();
    branch_held(root, &base, &bad, RECEIPT_HOLD);
    // The props remain semantically equivalent, but their immutable bytes
    // differ, including when the transaction supplies a new matching SHA.
    write(root, "Directory.Build.props", &format!("{CENTRAL}\n"));
    git(root, &["add", "Directory.Build.props"]);
    git(root, &["commit", "-qm", "props drift"]);
    branch_held(root, &base, &input, BRANCH_HOLD);
    let changed = git(root, &["rev-parse", "HEAD"]);
    input["revision"] = changed.clone().into();
    branch_held(root, &changed, &input, BRANCH_HOLD);

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut arbitrary = request(Some("locks/arbitrary.json"));
    let base = initialize(root, &mut arbitrary, "sha1");
    assert!(
        invoke(root, &["verify-nuget-lock", "trial", &base], &arbitrary)
            .status
            .success()
    );
    branch_held(root, &base, &arbitrary, BRANCH_HOLD);
}

#[cfg(unix)]
#[test]
fn leaf_branch_rejects_a_nonregular_tracked_entry_even_when_unrelated() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut input = request(None);
    initialize(root, &mut input, "sha1");
    std::os::unix::fs::symlink("README.md", root.join("linked")).unwrap();
    git(root, &["add", "linked"]);
    git(root, &["commit", "-qm", "unreviewed symlink"]);
    let base = git(root, &["rev-parse", "HEAD"]);
    input["revision"] = base.clone().into();
    branch_held(root, &base, &input, BRANCH_HOLD);
}

const RESTORE_HOLD: &[u8] = b"renovo: NuGet leaf restoration failed\n";

fn restore_held(
    root: &Path,
    input: &Value,
    base: &str,
    tree: &str,
    commit: &str,
    diagnostic: &[u8],
) {
    let refs = git(root, &["show-ref"]);
    let status = git(root, &["status", "--porcelain"]);
    let index = git(root, &["write-tree"]);
    let result = invoke(
        root,
        &["restore-nuget-lock", "trial", base, tree, commit],
        input,
    );
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(result.stderr, diagnostic);
    assert!(result.stdout.is_empty());
    assert_eq!(git(root, &["show-ref"]), refs);
    assert_eq!(git(root, &["status", "--porcelain"]), status);
    assert_eq!(git(root, &["write-tree"]), index);
}

#[test]
fn explicit_restore_requires_fresh_receipts_actual_recovery_identity_and_base() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut input = request(None);
    let base = initialize(root, &mut input, "sha256");
    let branch = ok(invoke(root, &["branch-nuget-lock", "trial", &base], &input));
    let commit = branch["commit"].as_str().unwrap();
    let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
    // No recovery ref yet. An explicit restore cannot replace an existing branch.
    restore_held(root, &input, &base, &tree, commit, RESTORE_HOLD);
    ok(invoke_no_input(
        root,
        &["withdraw-local", &base, &tree, commit],
    ));
    for (pointer, value) in [
        ("/trusted/0/leaf", json!(false)),
        ("/trusted/0/content_hash", json!("invalid")),
        ("/archives/0/nupkg_base64", json!("UEsDBA==")),
        ("/revision", json!("b".repeat(base.len()))),
    ] {
        let mut bad = input.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        restore_held(root, &bad, &base, &tree, commit, RECEIPT_HOLD);
    }
    restore_held(root, &input, &base, &base, commit, RESTORE_HOLD);
    restore_held(root, &input, &base, &tree, &base, RESTORE_HOLD);
    // Advance an actual base without changing the review files; the old
    // receipt cannot restore a candidate against the different HEAD.
    write(root, "README.md", "later base\n");
    git(root, &["add", "README.md"]);
    git(root, &["commit", "-qm", "later base"]);
    let later = git(root, &["rev-parse", "HEAD"]);
    restore_held(root, &input, &base, &tree, commit, RESTORE_HOLD);
    assert_eq!(git(root, &["rev-parse", "HEAD"]), later);
    assert_eq!(
        git(
            root,
            &["rev-parse", &format!("refs/renovo/recovery/{base}/{tree}")]
        ),
        commit
    );
}

#[test]
fn explicit_restore_refuses_extra_missing_mode_changed_or_different_candidate_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut input = request(Some("locks/App.lock.json"));
    let base = initialize(root, &mut input, "sha1");
    let lock_path = "locks/App.lock.json";
    let patch = ok(invoke(root, &["verify-nuget-lock", "trial", &base], &input));
    for mode in [
        "extra",
        "missing",
        "stale",
        "mode",
        "wrong-path",
        "wrong-parent",
    ] {
        // These are deliberately fabricated candidate trees in the disposable
        // local fixture. The approved review remains the real expected patch.
        git(root, &["reset", "--hard", &base]);
        write(root, FILE, patch[FILE].as_str().unwrap());
        if mode != "missing" && mode != "wrong-path" {
            let content = patch[lock_path].as_str().unwrap();
            if mode == "stale" {
                write(root, lock_path, &content.replace("1.1.0", "1.0.0"));
            } else {
                write(root, lock_path, content);
            }
        }
        if mode == "extra" {
            write(root, "README.md", "extra unreviewed change\n");
        }
        if mode == "wrong-path" {
            write(
                root,
                "locks/Other.lock.json",
                patch[lock_path].as_str().unwrap(),
            );
        }
        git(root, &["add", "."]);
        if mode == "mode" {
            git(root, &["update-index", "--chmod=+x", FILE]);
        }
        let tree = git(root, &["write-tree"]);
        let commit = if mode == "wrong-parent" {
            git(root, &["commit-tree", &tree, "-m", "wrong parent fixture"])
        } else {
            git(
                root,
                &[
                    "commit-tree",
                    &tree,
                    "-p",
                    &base,
                    "-m",
                    "unreviewed fixture",
                ],
            )
        };
        let live = format!("refs/heads/renovo/{base}/{tree}");
        git(root, &["update-ref", &live, &commit]);
        stage_held(root, &input, &base, &tree, &commit, STAGE_HOLD);
        git(root, &["update-ref", "-d", &live, &commit]);
        git(
            root,
            &[
                "update-ref",
                &format!("refs/renovo/recovery/{base}/{tree}"),
                &commit,
            ],
        );
        restore_held(root, &input, &base, &tree, &commit, RESTORE_HOLD);
        assert!(
            !git(root, &["show-ref"]).contains(&format!("refs/heads/renovo/{base}/{tree}")),
            "{mode}"
        );
    }
}

const STAGE_HOLD: &[u8] = b"renovo: NuGet reviewed local stage check failed\n";

fn stage_held(root: &Path, input: &Value, base: &str, tree: &str, commit: &str, diagnostic: &[u8]) {
    let refs = git(root, &["show-ref"]);
    let status = git(root, &["status", "--porcelain"]);
    let index = git(root, &["write-tree"]);
    let result = invoke(
        root,
        &["stage-check-nuget-lock", "trial", base, tree, commit],
        input,
    );
    assert_eq!(result.status.code(), Some(1));
    assert_eq!(result.stderr, diagnostic);
    assert!(result.stdout.is_empty());
    assert_eq!(git(root, &["show-ref"]), refs);
    assert_eq!(git(root, &["status", "--porcelain"]), status);
    assert_eq!(git(root, &["write-tree"]), index);
}

#[test]
fn reviewed_stage_check_requires_live_exact_ref_fresh_receipts_and_current_head() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut input = request(None);
    let base = initialize(root, &mut input, "sha256");
    let branch = ok(invoke(root, &["branch-nuget-lock", "trial", &base], &input));
    let commit = branch["commit"].as_str().unwrap();
    let tree = git(root, &["rev-parse", &format!("{commit}^{{tree}}")]);
    let successful = || {
        ok(invoke(
            root,
            &["stage-check-nuget-lock", "trial", &base, &tree, commit],
            &input,
        ))
    };
    assert_eq!(successful()["remote_stage"], false);
    for (pointer, value) in [
        ("/trusted/0/leaf", json!(false)),
        ("/trusted/0/content_hash", json!("invalid")),
        ("/archives/0/nupkg_base64", json!("UEsDBA==")),
        ("/revision", json!("b".repeat(base.len()))),
    ] {
        let mut bad = input.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        stage_held(root, &bad, &base, &tree, commit, RECEIPT_HOLD);
    }
    stage_held(root, &input, &base, &base, commit, STAGE_HOLD);
    stage_held(root, &input, &base, &tree, &base, STAGE_HOLD);
    stage_held(root, &input, &base, "HEAD", commit, STAGE_HOLD);
    stage_held(
        root,
        &input,
        &base,
        &tree,
        &"0".repeat(base.len()),
        STAGE_HOLD,
    );
    let recovery = format!("refs/renovo/recovery/{base}/{tree}");
    git(root, &["update-ref", &recovery, commit]);
    stage_held(root, &input, &base, &tree, commit, STAGE_HOLD);
    git(root, &["update-ref", "-d", &recovery, commit]);
    // Even a resolving symbolic candidate alias or a dangling symbolic
    // recovery name is not the required single direct live ref.
    let live = format!("refs/heads/renovo/{base}/{tree}");
    let alias = "refs/heads/fixture-stage-alias";
    git(root, &["update-ref", alias, commit]);
    git(root, &["update-ref", "-d", &live, commit]);
    git(root, &["symbolic-ref", &live, alias]);
    stage_held(root, &input, &base, &tree, commit, STAGE_HOLD);
    git(root, &["symbolic-ref", "--delete", &live]);
    git(root, &["update-ref", &live, commit]);
    git(root, &["update-ref", "-d", alias, commit]);
    git(
        root,
        &["symbolic-ref", &recovery, "refs/heads/absent-recovery"],
    );
    stage_held(root, &input, &base, &tree, commit, STAGE_HOLD);
    git(root, &["symbolic-ref", "--delete", &recovery]);
    assert_eq!(successful()["files"], 2);
    // A correct tree/commit from an old HEAD is not an approval at the
    // new committed base, even though its content-addressed branch exists.
    write(root, "README.md", "later base\n");
    git(root, &["add", "README.md"]);
    git(root, &["commit", "-qm", "later"]);
    stage_held(root, &input, &base, &tree, commit, STAGE_HOLD);
}
