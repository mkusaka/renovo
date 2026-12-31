//! CLI boundaries: migration emits configuration, whereas a read-only
//! repository check validates support without disclosing configuration.
use serde_json::{Value, json};
use std::{
    fs,
    io::{Seek, Write},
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
    // Option errors may exit before reading stdin. Prepare all bytes before
    // spawning so those negative cases do not race a write into a closed pipe.
    let mut input = tempfile::tempfile()?;
    input.write_all(data)?;
    input.rewind()?;
    let mut command = Command::new(env!("CARGO_BIN_EXE_renovo"));
    command
        .args(args)
        .current_dir(dir)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").ok_or("missing PATH")?)
        .stdin(input)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Instrumented children otherwise write default.profraw in the directory
    // being checked for migration side effects. Keep the test runner's sink.
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", profile);
    }
    Ok(command.output()?)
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

#[test]
fn inspect_config_reads_raw_json5_and_returns_only_counts() -> Result<()> {
    let dir = tempfile::tempdir()?;
    for (input, counts) in [
        (
            r#"{
                // secret-comment
                minimumReleaseAge:'7days',
                packageRules:[{matchDepTypes:'devDependencies',groupName:'secret-label'}],
            }"#,
            [0, 0, 0, 0],
        ),
        (
            r#"{
                extends:['group:allNonMajor','config:best-practices','local:secret-name'],
                'secret-option':'secret-value',
                packageRules:[
                    {matchManagers:['npm'],automerge:true},
                    {extends:['local:secret-rule'],automerge:true,privateFlag:'secret-flag'},
                ],
            }"#,
            [1, 3, 3, 0],
        ),
        ("{description:'secret-value',", [0, 0, 0, 1]),
        ("{enabled:true,enabled:false}", [0, 0, 0, 1]),
        ("{schedule:'secret-expression'}", [0, 0, 0, 1]),
    ] {
        let result = cli(dir.path(), &["inspect-config"], input.as_bytes())?;
        assert!(result.status.success() && result.stderr.is_empty());
        let [root, rules, presets, malformed] = counts;
        let report: Value = serde_json::from_slice(&result.stdout)?;
        assert_eq!(
            report,
            json!({
                "unsupported_root_keys":root,
                "unsupported_rule_keys":rules,
                "unresolved_extends":presets,
                "malformed_config":malformed
            })
        );
        assert!(!std::str::from_utf8(&result.stdout)?.contains("secret"));
    }
    let result = cli(dir.path(), &["inspect-config"], b"secret-marker\xff")?;
    assert!(!result.status.success() && result.stdout.is_empty());
    assert_eq!(result.stderr, b"renovo: invalid configuration\n");
    assert!(fs::read_dir(dir.path())?.next().is_none());
    Ok(())
}

#[test]
fn npm_plan_groups_runtime_and_development_at_the_age_cutoff() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let body = json!({
        "dependencies":{"runtime-a":"1.0.0","runtime-b":"1.0.0"},
        "devDependencies":{"tool-a":"1.0.0","tool-b":"1.0.0"}
    });
    let mut input = json!({
        "files":{"package.json":body.to_string()},
        "config":r#"{
            minimumReleaseAge:'7days',
            packageRules:[
                {matchManagers:['npm'],matchDepTypes:['dependencies'],groupName:'runtime'},
                {matchManagers:['npm'],matchDepTypes:['devDependencies'],groupName:'development'},
            ],
        }"#,
        "releases":{},
        "time":{"now":604900,"published":{}}
    });
    for package in ["runtime-a", "runtime-b", "tool-a", "tool-b"] {
        let key = format!("npm:{package}");
        input["releases"][&key] = json!(["1.1.0", "1.2.0"]);
        input["time"]["published"][&key] = json!({"1.1.0":100,"1.2.0":101});
    }
    let result = cli(dir.path(), &["plan"], &serde_json::to_vec(&input)?)?;
    assert!(result.status.success() && result.stderr.is_empty());
    let report: Value = serde_json::from_slice(&result.stdout)?;
    assert_eq!(report["warnings"], json!([]));
    assert_eq!(report["dependencies"], 4);
    let groups = report["groups"].as_array().ok_or("missing groups")?;
    assert_eq!(groups.len(), 2);
    for (group, label, names) in [
        (&groups[0], "development", ["tool-a", "tool-b"]),
        (&groups[1], "runtime", ["runtime-a", "runtime-b"]),
    ] {
        assert_eq!(group["name"], label);
        let jobs = group["jobs"].as_array().ok_or("missing jobs")?;
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0]["manager"], "npm");
        let updates = jobs[0]["updates"].as_array().ok_or("missing updates")?;
        assert_eq!(updates.len(), 2);
        for (update, name) in updates.iter().zip(names) {
            assert_eq!(update["dep"]["name"], name);
            assert_eq!(update["next"], "1.1.0");
        }
    }
    input["time"] = Value::Null;
    let missing = cli(dir.path(), &["plan"], &serde_json::to_vec(&input)?)?;
    assert!(!missing.status.success() && missing.stdout.is_empty());
    assert_eq!(missing.stderr, b"renovo: invalid or unsupported config\n");
    Ok(())
}

#[test]
fn pinned_age_buffer_is_a_standalone_explicit_conversion() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let plain = cli(dir.path(), &["migrate"], b"{stabilityDays:1}")?;
    assert!(plain.status.success());
    let converted = cli(
        dir.path(),
        &["migrate", "--renovate-age-buffer"],
        b"{stabilityDays:1}",
    )?;
    assert!(converted.status.success() && converted.stderr.is_empty());
    let original: Value = serde_json::from_slice(&plain.stdout)?;
    let buffered: Value = serde_json::from_slice(&converted.stdout)?;
    assert_eq!(original, json!({"minimumReleaseAge":"1 day"}));
    assert_eq!(
        buffered,
        json!({"minimumReleaseAge":"1 day","minimumReleaseAgeBuffer":"30 minutes"})
    );
    for (config, now, expected) in [
        (&original, 86400, 1),
        (&buffered, 86400, 0),
        (&buffered, 88199, 0),
        (&buffered, 88200, 1),
    ] {
        let snapshot = json!({
            "files":{"package.json":r#"{"dependencies":{"demo":"1.0.0"}}"#},
            "config":config.to_string(),
            "releases":{"npm:demo":["1.0.1"]},
            "time":{"now":now,"published":{"npm:demo":{"1.0.1":0}}}
        });
        let output = cli(dir.path(), &["plan"], &serde_json::to_vec(&snapshot)?)?;
        assert!(output.status.success() && output.stderr.is_empty());
        let plan: Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(plan["warnings"], json!([]));
        assert_eq!(
            plan["groups"].as_array().ok_or("missing groups")?.len(),
            expected
        );
    }
    for invalid in [
        "{extends:['config:best-practices'],minimumReleaseAge:'1 day'}",
        "{minimumReleaseAge:'illegal',private_marker:true}",
        "{minimumReleaseAgeBuffer:'-1 hour'}",
        "{minimumReleaseAge:'18446744073709551615 seconds'}",
        "{major:{minimumReleaseAge:'1 day'},packageRules:[{minimumReleaseAgeBuffer:'18446744073709551615 seconds'}]}",
        "{minimumReleaseAgeBuffer:null,minimumReleaseAgeBuffer:'30 minutes'}",
        "{minimumReleaseAgeBehaviour:'timestamp-optional'}",
    ] {
        let out = cli(
            dir.path(),
            &["migrate", "--renovate-age-buffer"],
            invalid.as_bytes(),
        )?;
        assert_eq!(out.status.code(), Some(1));
        assert!(out.stdout.is_empty());
        assert_eq!(out.stderr, b"renovo: migration failed\n");
    }
    let typo = cli(dir.path(), &["migrate", "--renovate-age-buffers"], b"{}")?;
    assert!(!typo.status.success() && typo.stdout.is_empty());
    assert!(fs::read_dir(dir.path())?.next().is_none());
    Ok(())
}

#[test]
fn explicit_buffers_and_scoped_ages_follow_pinned_renovate_thresholds() -> Result<()> {
    use renovo::{
        planner::{TimeContext, migrate::migrate_with_renovate_age_buffer, plan_at},
        providers,
    };
    use std::collections::BTreeMap;
    // Pinned getConfig, mergeChildConfig, resolveUpdateTypeConfig and
    // checkMinimumReleaseAge. Candidate order is major, minor, patch.
    let deps = providers::extract("package.json", r#"{"dependencies":{"demo":"1.0.0"}}"#)?;
    for (input, root_buffer, limits) in [
        ("{}", None, [0u64, 0, 0]),
        ("{stabilityDays:0}", None, [0, 0, 0]),
        (
            "{minimumReleaseAge:'1 day'}",
            Some(json!("30 minutes")),
            [88200, 88200, 88200],
        ),
        (
            "{minimumReleaseAge:'1 day',minimumReleaseAgeBuffer:null}",
            Some(Value::Null),
            [86400, 86400, 86400],
        ),
        (
            "{minimumReleaseAge:'1 day',minimumReleaseAgeBuffer:'0 seconds'}",
            Some(json!("0 seconds")),
            [86400, 86400, 86400],
        ),
        (
            "{minimumReleaseAge:'1 day',minimumReleaseAgeBuffer:'1 hour'}",
            Some(json!("1 hour")),
            [90000, 90000, 90000],
        ),
        (
            "{major:{minimumReleaseAge:'1 day'},minor:{minimumReleaseAge:'1 day',minimumReleaseAgeBuffer:null},packageRules:[{matchManagers:['npm'],matchUpdateTypes:['patch'],minimumReleaseAge:'7days'}]}",
            Some(json!("30 minutes")),
            [88200, 86400, 606600],
        ),
        (
            "{minimumReleaseAge:'1 day',packageRules:[{matchUpdateTypes:['patch'],minimumReleaseAgeBuffer:null},{matchUpdateTypes:['minor'],minimumReleaseAge:null},{matchUpdateTypes:['major'],minimumReleaseAgeBuffer:'1 hour'}]}",
            Some(json!("30 minutes")),
            [90000, 0, 86400],
        ),
    ] {
        let migrated = migrate_with_renovate_age_buffer(input)?;
        assert_eq!(migrate_with_renovate_age_buffer(&migrated)?, migrated);
        let doc: Value = serde_json::from_str(&migrated)?;
        assert_eq!(doc.get("minimumReleaseAgeBuffer"), root_buffer.as_ref());
        for (version, threshold) in ["2.0.0", "1.1.0", "1.0.1"].into_iter().zip(limits) {
            let releases = BTreeMap::from([("npm:demo".into(), vec![version.into()])]);
            for now in [threshold.saturating_sub(1_u64), threshold] {
                let ctx = TimeContext {
                    now,
                    published: BTreeMap::from([(
                        "npm:demo".into(),
                        BTreeMap::from([(version.into(), 0)]),
                    )]),
                };
                let (groups, warnings) =
                    plan_at(&[&migrated], &BTreeMap::new(), &deps, &releases, Some(&ctx))?;
                assert!(warnings.is_empty());
                assert_eq!(!groups.is_empty(), now >= threshold, "{input} {version}");
            }
        }
    }
    Ok(())
}

#[test]
fn npm_auto_migration_is_scoped_idempotent_and_composable() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let convert = |args: &[&str], body: &[u8]| cli(dir.path(), args, body);
    let flags = ["migrate", "--npm-auto", "--renovate-age-buffer"];
    let converted = convert(&flags, b"{stabilityDays:1}")?;
    assert!(converted.status.success());
    let doc: Value = serde_json::from_slice(&converted.stdout)?;
    assert_eq!(doc["minimumReleaseAgeBuffer"], "30 minutes");
    assert_eq!(doc["npm"]["rangeStrategy"], "auto");
    assert!(doc.get("rangeStrategy").is_none());
    assert_eq!(
        convert(
            &["migrate", "--renovate-age-buffer", "--npm-auto"],
            &converted.stdout
        )?
        .stdout,
        converted.stdout
    );
    for config in [
        b"{rangeStrategy:'bump'}".as_slice(),
        b"{npm:{rangeStrategy:'replace'}}",
    ] {
        let plain = convert(&["migrate"], config)?;
        assert!(plain.status.success());
        assert_eq!(
            convert(&["migrate", "--npm-auto"], config)?.stdout,
            plain.stdout
        );
    }
    for args in [
        vec!["migrate", "--npm-auto", "--npm-auto"],
        vec!["migrate", "--npm-auto", "--unknown"],
        vec!["plan", "--npm-auto"],
    ] {
        let invalid = convert(&args, b"{}")?;
        assert!(!invalid.status.success() && invalid.stdout.is_empty());
    }
    let refused = convert(
        &["migrate", "--npm-auto"],
        b"{extends:['config:best-practices']}",
    )?;
    assert!(!refused.status.success() && refused.stdout.is_empty());
    Ok(())
}

#[test]
fn legacy_positive_package_wildcards_migrate_and_preserve_exclusions() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let dir = temporary.path();
    git(dir, &["init", "-q", "-b", "main"])?;
    let cases = [
        (
            "renovate.json5",
            "{packageRules:[{packagePattern:'*',groupName:'all'}]}",
            json!(["*"]),
            vec!["@scope/demo", "blocked", "demo"],
        ),
        (
            "renovate.jsonc",
            "{packageRules:[{packagePatterns:['*'],groupName:'all'}]}",
            json!(["*"]),
            vec!["@scope/demo", "blocked", "demo"],
        ),
        (
            "renovate.json",
            "{packageRules:[{packagePatterns:['*','^only-'],excludePackageNames:['blocked'],groupName:'all'}]}",
            json!(["*", "/^only-/", "!blocked"]),
            vec!["@scope/demo", "demo"],
        ),
    ];
    for (path, config, _, _) in &cases {
        fs::write(dir.join(path), config)?;
    }
    git(dir, &["add", "."])?;
    git(dir, &["commit", "-qm", "legacy wildcard fixtures"])?;
    let base = git(dir, &["rev-parse", "HEAD"])?;
    for (path, config, selectors, expected) in cases {
        let migration = cli(dir, &["migrate"], config.as_bytes())?;
        assert!(migration.status.success() && migration.stderr.is_empty());
        let migrated: Value = serde_json::from_slice(&migration.stdout)?;
        assert_eq!(migrated["packageRules"][0]["matchPackageNames"], selectors);
        let same = cli(dir, &["migrate"], &migration.stdout)?;
        assert!(same.status.success());
        assert_eq!(same.stdout, migration.stdout);

        let request = json!({
            "files": {"package.json":r#"{"dependencies":{"@scope/demo":"1.0.0","demo":"1.0.0","blocked":"1.0.0"}}"#},
            "config": String::from_utf8(migration.stdout)?,
            "releases": {"npm:@scope/demo":["1.1.0"],"npm:demo":["1.1.0"],"npm:blocked":["1.1.0"]},
        });
        let output = cli(dir, &["plan"], &serde_json::to_vec(&request)?)?;
        assert!(output.status.success() && output.stderr.is_empty());
        let plan: Value = serde_json::from_slice(&output.stdout)?;
        assert_eq!(plan["warnings"], json!([]));
        let groups = plan["groups"].as_array().ok_or("missing plan groups")?;
        let all = groups
            .iter()
            .find(|group| group["name"] == "all")
            .ok_or("missing wildcard group")?;
        let mut names = all["jobs"][0]["updates"]
            .as_array()
            .ok_or("missing wildcard updates")?
            .iter()
            .map(|update| update["dep"]["name"].as_str().ok_or("missing name"))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        names.sort_unstable();
        assert_eq!(names, expected);
        if names.len() == 2 {
            assert!(groups.iter().any(|group| {
                group["name"] == "npm:blocked"
                    && group["jobs"][0]["updates"][0]["dep"]["name"] == "blocked"
            }));
        }

        let check = cli(dir, &["migrate-check", path, &base], &[])?;
        assert!(check.status.success() && check.stderr.is_empty());
        assert_eq!(
            serde_json::from_slice::<Value>(&check.stdout)?,
            json!({"status":"ready","revision":base})
        );
    }
    Ok(())
}

#[test]
fn ordinary_exact_npm_plan_admits_optional_timestamps_without_enabling_patch() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let dir = temporary.path();
    let config = "{minimumReleaseAge:'1 day',minimumReleaseAgeBehaviour:'timestamp-optional'}";
    let mut request = json!({
        "config": config,
        "files": {"package.json":r#"{"dependencies":{"demo":"1.0.0"}}"#},
        "releases": {"npm:demo":["1.0.1"]},
        "time": {"now":86400,"published":{}},
    });
    for (published, ready) in [
        (json!({}), true),
        (json!({"npm:demo":{"1.0.1":1}}), false),
        (json!({"npm:demo":{"1.0.1":0}}), true),
    ] {
        request["time"]["published"] = published;
        let result = cli(dir, &["plan"], &serde_json::to_vec(&request)?)?;
        assert!(result.status.success() && result.stderr.is_empty());
        let report: Value = serde_json::from_slice(&result.stdout)?;
        assert_eq!(report["warnings"], json!([]));
        assert_eq!(
            !report["groups"]
                .as_array()
                .ok_or("missing groups")?
                .is_empty(),
            ready
        );
    }
    for command in [&["patch", "npm:demo"][..], &["plan-evidence"][..]] {
        let result = cli(dir, command, &serde_json::to_vec(&request)?)?;
        assert_eq!(result.status.code(), Some(1));
        assert!(result.stdout.is_empty());
        assert_eq!(result.stderr, b"renovo: invalid or unsupported config\n");

        let mut required = request.clone();
        required["config"] = json!(config.replace("timestamp-optional", "timestamp-required"));
        let control = cli(dir, command, &serde_json::to_vec(&required)?)?;
        assert!(control.status.success() && control.stderr.is_empty());
        assert!(!control.stdout.is_empty());
    }
    let mut no_clock = request.clone();
    no_clock
        .as_object_mut()
        .ok_or("missing snapshot object")?
        .remove("time");
    let missing_clock = cli(dir, &["plan"], &serde_json::to_vec(&no_clock)?)?;
    assert_eq!(missing_clock.status.code(), Some(1));
    assert!(missing_clock.stdout.is_empty());
    request["files"]["package.json"] = json!(r#"{"dependencies":{"demo":"^1.0.0"}}"#);
    let range = cli(dir, &["plan"], &serde_json::to_vec(&request)?)?;
    assert_eq!(range.status.code(), Some(1));
    assert!(range.stdout.is_empty());
    request["files"]["package.json"] = json!(r#"{"dependencies":{"demo":"1.0.0"}}"#);
    request["config"] = json!(
        "{minimumReleaseAgeBehaviour:'timestamp-optional',patch:{minimumReleaseAgeBehaviour:'timestamp-required'}}"
    );
    let scoped = cli(dir, &["plan"], &serde_json::to_vec(&request)?)?;
    assert_eq!(scoped.status.code(), Some(1));
    assert!(scoped.stdout.is_empty());
    Ok(())
}

#[test]
fn optional_timestamp_cli_scope_uses_decoded_config_and_direct_npm_identity() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let dir = temporary.path();
    let config = "{minimumReleaseAge:'1 day',minimumReleaseAgeBehaviour:'timestamp-optional'}";
    let request = json!({
        "config": config,
        "files": {"package.json":r#"{"dependencies":{"demo":"1.0.0"}}"#},
        "releases": {"npm:demo":["1.0.1"]},
        "time": {"now":86400,"published":{}},
    });
    let original = cli(dir, &["plan"], &serde_json::to_vec(&request)?)?;
    assert!(original.status.success() && original.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&original.stdout)?["groups"][0]["name"],
        "npm:demo"
    );
    for escaped in [
        r#"{minimumReleaseAge:'1 day','minimumReleaseAgeBehavi\u006fur':'timestamp-optional'}"#,
        r#"{minimumReleaseAge:'1 day',minimumReleaseAgeBehaviour:'timestamp-\u006fptional'}"#,
        r#"{minimumReleaseAge:'1 day','minimumReleaseAgeBehavi\u006fur':'timestamp-\u006fptional'}"#,
    ] {
        let mut variant = request.clone();
        variant["config"] = json!(escaped);
        let plan = cli(dir, &["plan"], &serde_json::to_vec(&variant)?)?;
        assert!(plan.status.success() && plan.stderr.is_empty());
        assert_eq!(plan.stdout, original.stdout);
    }
    let mut alias = request.clone();
    alias["files"]["package.json"] = json!(r#"{"dependencies":{"local-demo":"npm:demo@1.0.0"}}"#);
    let mut range = request.clone();
    range["files"]["package.json"] = json!(r#"{"dependencies":{"demo":"~1.0.0"}}"#);
    let mut mixed = request.clone();
    mixed["files"]["Cargo.toml"] = json!(
        "[package]\nname = \"example\"\nversion = \"0.1.0\"\n[dependencies]\nother = \"1.0.0\"\n"
    );
    mixed["releases"]["crate:other"] = json!(["2.0.0"]);
    let mut duplicate = request.clone();
    duplicate["config"] = json!(
        r#"{minimumReleaseAge:'1 day',minimumReleaseAgeBehaviour:'timestamp-required','minimumReleaseAgeBehavi\u006fur':'timestamp-optional'}"#
    );
    let mut preset = request;
    preset["config"] = json!("{extends:['local:optional']}");
    preset["presets"] = json!({"local:optional":config});
    for (label, variant) in [
        ("alias", alias),
        ("range", range),
        ("mixed managers", mixed),
        ("duplicate keys", duplicate),
        ("preset-only policy", preset),
    ] {
        let plan = cli(dir, &["plan"], &serde_json::to_vec(&variant)?)?;
        assert_eq!(plan.status.code(), Some(1), "{label}");
        assert!(plan.stdout.is_empty(), "{label}");
        assert_eq!(
            String::from_utf8(plan.stderr)?,
            "renovo: invalid or unsupported config\n",
            "{label}"
        );
    }
    Ok(())
}

#[test]
fn optional_npm_timestamp_plan_honors_scoped_ages_and_ignores() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let dir = temporary.path();
    let root = "minimumReleaseAge:'1 day',minimumReleaseAgeBuffer:'30 minutes'";
    let manager = "npm:{minimumReleaseAge:'1 day',minimumReleaseAgeBuffer:'30 minutes'}";
    let cases = [
        (root, None, true),
        (root, Some(1), false),
        (root, Some(0), true),
        (manager, None, true),
        (manager, Some(1), false),
        (manager, Some(0), true),
        ("minimumReleaseAge:'1 day'", Some(90000), false),
        ("minimumReleaseAge:null", Some(90000), true),
        ("minimumReleaseAge:'1 day',ignoreDeps:['demo']", None, false),
    ];
    let request = |options: &str, timestamp: Option<u64>| {
        let published =
            timestamp.map_or_else(|| json!({}), |stamp| json!({"npm:demo":{"1.0.1":stamp}}));
        json!({
            "config": format!("{{minimumReleaseAgeBehaviour:'timestamp-optional',{options}}}"),
            "files": {"package.json":r#"{"dependencies":{"demo":"1.0.0"}}"#},
            "releases": {"npm:demo":["1.0.1"]},
            "time": {"now":88200,"published":published},
        })
    };
    for (options, timestamp, ready) in cases {
        let result = cli(
            dir,
            &["plan"],
            &serde_json::to_vec(&request(options, timestamp))?,
        )?;
        assert!(
            result.status.success() && result.stderr.is_empty(),
            "{options}"
        );
        let report: Value = serde_json::from_slice(&result.stdout)?;
        assert_eq!(report["warnings"], json!([]));
        assert_eq!(report["dependencies"], 1);
        let groups = report["groups"].as_array().ok_or("missing groups")?;
        assert_eq!(groups.len(), usize::from(ready), "{options}, {timestamp:?}");
        if ready {
            assert_eq!(
                groups[0],
                json!({
                    "name":"npm:demo",
                    "checked_files":["package.json"],
                    "jobs":[{"manager":"npm","workspace":".","updates":[{
                        "dep":{"manager":"npm","datasource":"npm","name":"demo","current":"1.0.0","file":"package.json"},
                        "next":"1.0.1"
                    }]}]
                })
            );
        }
    }
    for behaviour in ["timestamp-required", "timestamp-optional"] {
        let options = format!(
            "minimumReleaseAge:'1 day',packageRules:[{{matchPackageNames:['demo'],minimumReleaseAgeBehaviour:'{behaviour}'}}]"
        );
        let input = request(&options, None);
        let result = cli(dir, &["plan"], &serde_json::to_vec(&input)?)?;
        assert_eq!(result.status.code(), Some(1));
        assert!(result.stdout.is_empty());
        assert_eq!(result.stderr, b"renovo: invalid or unsupported config\n");
    }
    Ok(())
}

#[test]
fn optional_npm_timestamp_plan_rejects_unsupported_raw_declarations() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let dir = temporary.path();
    let config = "{minimumReleaseAge:'1 day',minimumReleaseAgeBehaviour:'timestamp-optional'}";
    let cases = [
        (
            "unpinned registry alias",
            r#"{"dependencies":{"demo":"1.0.0","alias":"npm:@hapi/hapi@latest"}}"#,
        ),
        (
            "shorthand npm alias",
            r#"{"dependencies":{"demo":"1.0.0","alias":"npm:18.3.0"}}"#,
        ),
        (
            "escaped alias prefix",
            r#"{"dependencies":{"demo":"1.0.0","alias":"n\u0070m:@hapi/hapi@18.3.0"}}"#,
        ),
        (
            "escaped alias separator",
            r#"{"devDependencies":{"demo":"1.0.0","alias":"npm\u003a@hapi/hapi@18.3.0"}}"#,
        ),
        (
            "compound range",
            r#"{"dependencies":{"demo":"1.0.0","range":">=1.0.0 <2.0.0"}}"#,
        ),
        (
            "caret range",
            r#"{"devDependencies":{"demo":"1.0.0","range":"^1.0.0"}}"#,
        ),
    ];
    for (label, manifest) in cases {
        let request = json!({
            "config": config,
            "files": {"package.json":manifest},
            "releases": {"npm:demo":["1.0.1"]},
            "time": {"now":86400,"published":{}},
        });
        let result = cli(dir, &["plan"], &serde_json::to_vec(&request)?)?;
        assert_eq!(result.status.code(), Some(1), "{label}");
        assert!(result.stdout.is_empty(), "{label}");
        assert_eq!(
            result.stderr, b"renovo: invalid or unsupported config\n",
            "{label}"
        );
    }
    Ok(())
}

#[test]
fn only_direct_root_disabled_automerge_is_accepted_for_read_only_plan() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let dir = temporary.path();
    let request = json!({
        "config": "{}",
        "files": {"package.json":r#"{"dependencies":{"demo":"1.0.0"}}"#},
        "releases": {"npm:demo":["1.0.1"]},
    });
    let control = cli(dir, &["plan"], &serde_json::to_vec(&request)?)?;
    assert!(control.status.success() && control.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&control.stdout)?["groups"][0]["name"],
        "npm:demo"
    );

    for config in [
        "{automerge:false}",
        "{automerge:false,platformAutomerge:false}",
    ] {
        let mut variant = request.clone();
        variant["config"] = json!(config);
        let payload = serde_json::to_vec(&variant)?;
        let plan = cli(dir, &["plan"], &payload)?;
        assert!(plan.status.success() && plan.stderr.is_empty(), "{config}");
        assert_eq!(plan.stdout, control.stdout);
        for command in [&["patch", "npm:demo"][..], &["plan-evidence"][..]] {
            let result = cli(dir, command, &payload)?;
            assert_eq!(result.status.code(), Some(1), "{command:?}");
            assert!(result.stdout.is_empty());
            assert_eq!(result.stderr, b"renovo: invalid or unsupported config\n");
        }
    }

    for config in [
        "{automerge:true,platformAutomerge:false}",
        "{enabled:false,automerge:true}",
        "{automerge:false,packageRules:[{matchManagers:['cargo'],enabled:false,automerge:true}]}",
        "{platformAutomerge:false}",
        "{automerge:false,platformAutomerge:true}",
        "{automerge:'false'}",
        "{automerge:false,automergeType:'pr'}",
        "{automerge:false,automerge:true}",
        r#"{"automerge":false,"automerge":false}"#,
        r#"{automerge:false,'auto\u006derge':true}"#,
        r#"{"automerge":false,"platformAutomerge":false,"platformAutomerge":true}"#,
        "{automerge:false,npm:{automerge:false}}",
        "{automerge:false,patch:{automerge:false}}",
        "{automerge:false,packageRules:[{matchManagers:['npm'],groupName:'unsafe',automerge:false}]}",
        "{automerge:false,packageRules:[{matchManagers:['npm'],groupName:'unsafe',automerge:true}]}",
        "{automerge:false,dependencyDashboardApproval:true}",
        "{extends:['local:disabled']}",
        "{automerge:false,extends:['local:disabled']}",
        "{automerge:false,extends:['local:enabled']}",
        "{automerge:false,extends:['local:indirect']}",
        "{automerge:false,packageRules:[{extends:['local:enabled'],matchManagers:['npm']}]}",
        "{automerge:false,extends:['config:best-practices']}",
    ] {
        let mut variant = request.clone();
        variant["config"] = json!(config);
        variant["presets"] = json!({
            "local:disabled":"{automerge:false}",
            "local:enabled":"{automerge:true}",
            "local:indirect":"{extends:['local:enabled']}",
        });
        let result = cli(dir, &["plan"], &serde_json::to_vec(&variant)?)?;
        assert_eq!(result.status.code(), Some(1), "{config}");
        assert!(result.stdout.is_empty(), "{config}");
        assert_eq!(
            result.stderr, b"renovo: invalid or unsupported config\n",
            "{config}"
        );
    }

    let mut allowed = request.clone();
    allowed["config"] = json!("{extends:['local:group'],automerge:false}");
    allowed["presets"] = json!({"local:group":"{groupName:'approved grouping'}"});
    let plan = cli(dir, &["plan"], &serde_json::to_vec(&allowed)?)?;
    assert!(plan.status.success() && plan.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&plan.stdout)?["groups"][0]["name"],
        "approved grouping"
    );

    let disabled = b"{automerge:false,platformAutomerge:false}";
    let inspected = cli(dir, &["inspect-config"], disabled)?;
    assert!(inspected.status.success() && inspected.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&inspected.stdout)?,
        json!({"unsupported_root_keys":2,"unsupported_rule_keys":0,
               "unresolved_extends":0,"malformed_config":0})
    );
    let migrated = cli(dir, &["migrate"], disabled)?;
    assert!(migrated.status.success() && migrated.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&migrated.stdout)?,
        json!({"automerge":false,"platformAutomerge":false})
    );
    git(dir, &["init", "-q", "-b", "main"])?;
    fs::write(dir.join("renovate.json5"), disabled)?;
    git(dir, &["add", "renovate.json5"])?;
    git(dir, &["commit", "-qm", "disabled automerge fixture"])?;
    let base = git(dir, &["rev-parse", "HEAD"])?;
    let checked = cli(dir, &["migrate-check", "renovate.json5", &base], &[])?;
    assert_eq!(checked.status.code(), Some(1));
    assert!(checked.stdout.is_empty());
    assert_eq!(checked.stderr, b"renovo: migration check failed\n");

    for command in [&["patch", "npm:demo"][..], &["plan-evidence"][..]] {
        let result = cli(dir, command, &serde_json::to_vec(&request)?)?;
        assert!(
            result.status.success() && result.stderr.is_empty(),
            "{command:?}"
        );
    }
    Ok(())
}

#[test]
fn legacy_role_and_update_selectors_apply_to_dev_patch_only() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let dir = temporary.path();
    for config in [
        "{packageRules:[{depTypeList:['devDependencies'],updateTypes:['patch'],groupName:'tools'}]}",
        "{packageRules:[{depTypeList:'devDependencies',updateTypes:'patch',groupName:'tools'}]}",
    ] {
        let output = cli(dir, &["migrate"], config.as_bytes())?;
        assert!(output.status.success() && output.stderr.is_empty());
        let policy = String::from_utf8(output.stdout)?;
        let decoded: Value = serde_json::from_str(&policy)?;
        assert!(decoded["packageRules"][0].get("depTypeList").is_none());
        assert!(decoded["packageRules"][0].get("updateTypes").is_none());
        let again = cli(dir, &["migrate"], policy.as_bytes())?;
        assert_eq!(again.stdout, policy.as_bytes());
        let snapshot = json!({
            "config":policy,
            "files":{"package.json":r#"{"dependencies":{"runtime":"1.0.0"},"devDependencies":{"builder":"1.0.0","lint":"1.0.0"}}"#},
            "releases":{"npm:runtime":["1.0.1"],"npm:builder":["1.0.1"],"npm:lint":["1.1.0"]}
        });
        let plan = cli(dir, &["plan"], &serde_json::to_vec(&snapshot)?)?;
        assert!(plan.status.success() && plan.stderr.is_empty());
        let report: Value = serde_json::from_slice(&plan.stdout)?;
        assert_eq!(report["warnings"], json!([]));
        let groups = report["groups"].as_array().ok_or("missing groups")?;
        assert_eq!(groups.len(), 3);
        for (label, name) in [
            ("npm:runtime", "runtime"),
            ("tools", "builder"),
            ("npm:lint", "lint"),
        ] {
            let group = groups
                .iter()
                .find(|group| group["name"] == label)
                .ok_or("missing group")?;
            assert_eq!(group["jobs"][0]["updates"][0]["dep"]["name"], name);
        }
    }
    for conflict in [
        "{packageRules:[{depTypeList:['devDependencies'],matchDepTypes:['dependencies']}]}",
        "{packageRules:[{matchDepTypes:['dependencies'],depTypeList:['devDependencies']}]}",
        "{packageRules:[{updateTypes:['patch'],matchUpdateTypes:['minor']}]}",
        "{packageRules:[{matchUpdateTypes:['minor'],updateTypes:['patch']}]}",
    ] {
        let result = cli(dir, &["migrate"], conflict.as_bytes())?;
        assert_eq!(result.status.code(), Some(1));
        assert!(result.stdout.is_empty());
    }
    for invalid in [
        "{packageRules:[{depTypeList:[],groupName:'tools'}]}",
        "{packageRules:[{updateTypes:[true],groupName:'tools'}]}",
        "{packageRules:[{updateTypes:['/*/'],groupName:'tools'}]}",
        "{npm:{packageRules:[{depTypeList:['devDependencies'],updateTypes:['patch'],groupName:'tools'}]}}",
    ] {
        let migrated = cli(dir, &["migrate"], invalid.as_bytes())?;
        assert!(migrated.status.success());
        let input = json!({"config":String::from_utf8(migrated.stdout)?,"files":{},"releases":{}});
        let result = cli(dir, &["plan"], &serde_json::to_vec(&input)?)?;
        assert_eq!(result.status.code(), Some(1), "{invalid}");
        assert_eq!(result.stderr, b"renovo: invalid or unsupported config\n");
    }
    Ok(())
}

#[test]
fn legacy_selector_repository_migration_preserves_evidence_boundary() -> Result<()> {
    let temporary = tempfile::tempdir()?;
    let dir = temporary.path();
    let config = "renovate.json5";
    let commented = "renovate.jsonc";
    let legacy = "{packageRules:[{depTypeList:['devDependencies'],updateTypes:['patch'],groupName:'tools'}]}";
    let package = r#"{"dependencies":{"runtime":"1.0.0"},"devDependencies":{"builder":"1.0.0"}}"#;
    git(dir, &["init", "-q", "-b", "main"])?;
    fs::write(dir.join(config), legacy)?;
    fs::write(
        dir.join(commented),
        format!("// preserve this policy note\n{legacy}\n"),
    )?;
    fs::write(dir.join("package.json"), package)?;
    git(dir, &["add", "."])?;
    git(dir, &["commit", "-qm", "legacy selector fixture"])?;
    let base = git(dir, &["rev-parse", "HEAD"])?;
    let index = fs::read(dir.join(".git/index"))?;
    let refs = git(dir, &["show-ref"])?;
    let objects = git(dir, &["count-objects", "-v"])?;
    for (path, status) in [(config, "ready"), (commented, "review_comments")] {
        let checked = cli(dir, &["migrate-check", path, &base], &[])?;
        assert!(checked.status.success() && checked.stderr.is_empty());
        assert_eq!(
            serde_json::from_slice::<Value>(&checked.stdout)?,
            json!({"status":status,"revision":base})
        );
    }
    let annotated = cli(dir, &["migrate-branch", commented, &base], &[])?;
    assert_eq!(annotated.status.code(), Some(1));
    assert!(annotated.stdout.is_empty());
    assert_eq!(git(dir, &["show-ref"])?, refs);
    assert_eq!(git(dir, &["count-objects", "-v"])?, objects);

    let mut snapshot = json!({
        "config":legacy,"files":{"package.json":package},
        "releases":{"npm:runtime":["1.0.1"],"npm:builder":["1.0.1"]},
    });
    let denied = cli(dir, &["plan-evidence"], &serde_json::to_vec(&snapshot)?)?;
    assert_eq!(denied.status.code(), Some(1));
    assert!(denied.stdout.is_empty());
    assert_eq!(denied.stderr, b"renovo: invalid or unsupported config\n");

    let created = cli(dir, &["migrate-branch", config, &base], &[])?;
    assert!(created.status.success() && created.stderr.is_empty());
    let branch: Value = serde_json::from_slice(&created.stdout)?;
    assert_eq!(branch["created"], true);
    let commit = branch["commit"]
        .as_str()
        .ok_or("missing migration commit")?;
    assert_eq!(git(dir, &["rev-parse", &format!("{commit}^")])?, base);
    assert_eq!(
        git(
            dir,
            &["diff-tree", "--no-commit-id", "--name-only", "-r", commit]
        )?,
        config
    );
    assert_eq!(git(dir, &["rev-parse", "HEAD"])?, base);
    assert_eq!(git(dir, &["status", "--porcelain"])?, "");
    assert_eq!(fs::read(dir.join(".git/index"))?, index);

    let migrated = git(dir, &["show", &format!("{commit}:{config}")])?;
    assert_eq!(
        serde_json::from_str::<Value>(&migrated)?,
        json!({"packageRules":[
            {"matchDepTypes":["devDependencies"],"matchUpdateTypes":["patch"],"groupName":"tools"}
        ]})
    );
    snapshot["config"] = json!(migrated);
    let evidence = cli(dir, &["plan-evidence"], &serde_json::to_vec(&snapshot)?)?;
    assert!(evidence.status.success() && evidence.stderr.is_empty());
    let report: Value = serde_json::from_slice(&evidence.stdout)?;
    assert_eq!(report["complete"], true);
    assert_eq!(report["warnings"], json!([]));
    let groups = report["groups"].as_array().ok_or("missing plan groups")?;
    assert_eq!(groups.len(), 2);
    for (group, name) in groups.iter().zip(["npm:runtime", "tools"]) {
        assert_eq!(group["name"], name);
    }
    let repeated = cli(dir, &["migrate-branch", config, &base], &[])?;
    assert!(repeated.status.success() && repeated.stderr.is_empty());
    let replay: Value = serde_json::from_slice(&repeated.stdout)?;
    assert_eq!(replay["created"], false);
    assert_eq!(replay["commit"], commit);
    Ok(())
}
