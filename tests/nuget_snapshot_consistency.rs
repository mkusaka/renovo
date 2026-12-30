use serde_json::{Value, json};
use std::{
    io::{Seek, Write},
    process::{Command, Output},
};

const PROJECT: &str = "src/App Web.Core.csproj";
const MANIFEST: &str = r#"<Project><ItemGroup>
  <PackageReference Include="Newtonsoft.Json" Version="13.0.1" />
</ItemGroup></Project>"#;

fn invoke(args: &[&str], locks: &[&str]) -> Output {
    let mut files = serde_json::Map::from_iter([(PROJECT.into(), json!(MANIFEST))]);
    for path in locks {
        files.insert((*path).into(), json!("{\"version\":1,\"dependencies\":{}}"));
    }
    let snapshot = json!({
        "config": "{}",
        "files": files,
        "releases": {"nuget:Newtonsoft.Json": ["13.0.3"]},
    });
    let mut input = tempfile::tempfile().unwrap();
    input
        .write_all(&serde_json::to_vec(&snapshot).unwrap())
        .unwrap();
    input.rewind().unwrap();
    Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .args(args)
        .stdin(input)
        .output()
        .unwrap()
}

#[test]
fn snapshot_holds_mixed_case_default_and_matching_project_locks() {
    for lock in [
        "src/Packages.Lock.JSON",
        "src/PACKAGES.app_web.CORE.Lock.Json",
    ] {
        for command in [vec!["plan"], vec!["patch", "nuget:Newtonsoft.Json"]] {
            let result = invoke(&command, &[lock]);
            assert_eq!(result.status.code(), Some(1), "{lock} {command:?}");
            assert!(result.stdout.is_empty(), "{lock} {command:?}");
            assert_eq!(
                result.stderr, b"renovo: NuGet lock verification required\n",
                "{lock} {command:?}"
            );
        }
    }
}

#[test]
fn snapshot_allows_unrelated_mixed_case_locks() {
    let locks = [
        "Src/Packages.Lock.JSON",
        "sibling/Packages.Lock.JSON",
        "sibling/PACKAGES.app_web.CORE.Lock.Json",
        "src/PACKAGES.other.Lock.Json",
    ];
    let result = invoke(&["plan"], &locks);
    assert!(result.status.success() && result.stderr.is_empty());
    let plan: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(plan["groups"][0]["name"], "nuget:Newtonsoft.Json");
    assert_eq!(plan["groups"].as_array().unwrap().len(), 1);

    let result = invoke(&["patch", "nuget:Newtonsoft.Json"], &locks);
    assert!(result.status.success() && result.stderr.is_empty());
    let patched: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(
        patched,
        json!({(PROJECT): MANIFEST.replace("13.0.1", "13.0.3")})
    );
}
