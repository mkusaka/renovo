//! CLI boundaries: migration emits configuration, whereas a read-only
//! repository check validates support without disclosing configuration.
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Output, Stdio},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const LEGACY: &str = r#"{
    extends:[':ignoreModulesAndTests', 'renovo:recommendedGroups'],
    enabledManagers:['yarn'],
    stabilityDays:1,
    minimumReleaseAgeBuffer:'30 minutes',
    minimumReleaseAgeBehaviour:'timestamp-required',
    packages:[
        {matchManagers:['npm'],ignoreDeps:['ignored']},
        {packageName:'widget',rangeStrategy:'replace',groupName:'{{manager}} runtime'},
        {packageName:'@glimmer/component',stabilityDays:0}
    ]
}"#;

fn cli(dir: &Path, args: &[&str], data: &[u8]) -> Result<Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_renovo"));
    command
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").ok_or("missing PATH")?)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Instrumented children otherwise write default.profraw in the directory
    // being checked for migration side effects. Keep the test runner's sink.
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    let mut child = command.spawn()?;
    child.stdin.take().ok_or("missing stdin")?.write_all(data)?;
    Ok(child.wait_with_output()?)
}

fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let out = Command::new("git")
        .current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").ok_or("missing PATH")?)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .args([
            "-c",
            "user.name=Fixture",
            "-c",
            "user.email=fixture@example.invalid",
            "-c",
            "commit.gpgSign=false",
        ])
        .args(args)
        .output()?;
    assert!(out.status.success(), "fixture git failed");
    Ok(String::from_utf8(out.stdout)?.trim().to_owned())
}

#[test]
fn migration_preserves_ordered_rules_and_planner_thresholds() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let migrated = cli(dir.path(), &["migrate"], LEGACY.as_bytes())?;
    assert!(migrated.status.success() && migrated.stderr.is_empty());
    let current = cli(dir.path(), &["migrate"], &migrated.stdout)?;
    assert!(current.status.success() && current.stderr.is_empty());
    assert_eq!(current.stdout, migrated.stdout);
    let doc: Value = serde_json::from_slice(&migrated.stdout)?;
    assert_eq!(doc["enabledManagers"], json!(["npm"]));
    assert_eq!(doc["minimumReleaseAge"], "1 day");
    assert_eq!(doc["minimumReleaseAgeBuffer"], "30 minutes");
    assert_eq!(doc["minimumReleaseAgeBehaviour"], "timestamp-required");
    assert_eq!(doc["packageRules"][0]["ignoreDeps"], json!(["ignored"]));
    assert_eq!(
        doc["packageRules"][1]["matchPackageNames"],
        json!(["widget"])
    );
    assert_eq!(doc["packageRules"][1]["rangeStrategy"], "replace");
    assert_eq!(doc["packageRules"][2]["minimumReleaseAge"], Value::Null);
    for now in [88199, 88200] {
        let snapshot = json!({
            "files":{
                "package.json":r#"{"dependencies":{"widget":"^1.0.0","ignored":"1.0.0","@glimmer/component":"1.0.0"}}"#,
                "tests/package.json":r#"{"dependencies":{"fixture":"1.0.0"}}"#
            },
            "config":doc.to_string(),
            "releases":{"npm:widget":["2.3.7"],"npm:@glimmer/component":["1.1.0"]},
            "sources":{"npm:widget":null,"npm:ignored":null,"npm:@glimmer/component":null},
            "time":{"now":now,"published":{"npm:widget":{"2.3.7":0}}}
        });
        let planned = cli(dir.path(), &["plan"], &serde_json::to_vec(&snapshot)?)?;
        assert!(planned.status.success() && planned.stderr.is_empty());
        let result: Value = serde_json::from_slice(&planned.stdout)?;
        assert_eq!(result["warnings"], json!([]));
        let groups = result["groups"].as_array().ok_or("groups")?;
        assert_eq!(groups.len(), if now == 88199 { 1 } else { 2 });
        assert_eq!(groups[0]["name"], "Glimmer.js packages [glimmer]");
        if now == 88200 {
            assert_eq!(groups[1]["name"], "npm runtime (major)");
            assert_eq!(groups[1]["jobs"][0]["updates"][0]["next"], "^2.0.0");
        }
    }
    assert!(fs::read_dir(dir.path())?.next().is_none());
    Ok(())
}

#[test]
fn committed_check_rejects_partial_bundles_without_writes_or_disclosure() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    git(dir, &["init", "-q", "-b", "main"])?;
    let cases = [
        ("renovate.json5", LEGACY, Some("ready")),
        (
            ".renovaterc",
            "{extends:['renovo:recommendedGroups']}",
            Some("current"),
        ),
        (
            "renovate.json",
            r#"{"extends":["renovo:recommendedGroups","config:recommended"],"description":"private fixture"}"#,
            None,
        ),
        (
            "renovate.jsonc",
            "{extends:[':ignoreModulesAndTests','group:recommended'],stabilityDays:1}",
            None,
        ),
        (
            ".renovaterc.json5",
            "{packages:[{extends:['group:monorepos'],packageName:'widget'}]}",
            None,
        ),
        (
            ".renovaterc.jsonc",
            "{stabilityDays:1,minimumReleaseAgeBehaviour:'timestamp-optional'}",
            None,
        ),
    ];
    for (file, contents, _) in cases {
        fs::write(dir.join(file), contents)?;
    }
    git(dir, &["add", "."])?;
    git(dir, &["commit", "-qm", "fixture"])?;
    let base = git(dir, &["rev-parse", "HEAD"])?;
    let refs = git(dir, &["show-ref"])?;
    let objects = git(dir, &["count-objects", "-v"])?;
    let index = fs::read(dir.join(".git/index"))?;
    for (file, contents, status) in cases {
        let out = cli(dir, &["migrate-check", file, &base], &[])?;
        if let Some(status) = status {
            assert!(out.status.success() && out.stderr.is_empty());
            assert_eq!(
                serde_json::from_slice::<Value>(&out.stdout)?,
                json!({"status":status,"revision":base})
            );
        } else {
            assert!(!out.status.success() && out.stdout.is_empty());
            assert_eq!(out.stderr, b"renovo: migration check failed\n");
        }
        assert_eq!(fs::read_to_string(dir.join(file))?, contents);
    }
    assert_eq!(refs, git(dir, &["show-ref"])?);
    assert_eq!(objects, git(dir, &["count-objects", "-v"])?);
    assert_eq!(index, fs::read(dir.join(".git/index"))?);
    Ok(())
}
