//! Pinned resolveUpdateTypeConfig, extractPackageFile and
//! applyMinimumReleaseAgeToDigestUpdate observations. The original public
//! configuration also requests publication options outside this API.
use renovo::{
    Dependency,
    planner::{
        TimeContext,
        digest::{Status, review},
        plan_with_files,
    },
    providers::{self, digest::Approval},
};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const FILE: &str = ".github/workflows/test.yml";
const TAG: &str = "v1.2.3";
const OLD: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const NEXT: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const META: &[u8] = br#"{"sha":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}"#;
const RULES: &str = r#"{
  minimumReleaseAge:'7 days',minimumReleaseAgeBuffer:null,
  minimumReleaseAgeBehaviour:'timestamp-required',
  patch:{enabled:false},digest:{minimumReleaseAge:'1 day'},pinDigest:{minimumReleaseAge:'2 days'},
  packageRules:[
    {matchManagers:['npm'],matchDepTypes:['dependencies'],matchUpdateTypes:['minor','patch'],groupName:'dependencies',minimumReleaseAge:'7 days'},
    {matchManagers:['npm'],matchDepTypes:['devDependencies'],matchUpdateTypes:['minor','patch'],groupName:'devDependencies',minimumReleaseAge:'7 days'},
    {matchManagers:['github-actions'],matchUpdateTypes:['minor','patch','digest','pinDigest'],groupName:'actions',minimumReleaseAge:'7 days'},
    {matchManagers:['custom.regex'],matchUpdateTypes:['minor','patch'],groupName:'tools',minimumReleaseAge:'7 days'},
    {matchDatasources:['npm'],matchUpdateTypes:['major','minor','patch'],minimumReleaseAge:'7 days'}
  ]
}"#;
fn source(value: &str) -> String {
    format!("jobs:\n  test:\n    steps:\n      - uses: example/widget/install@{value}\n")
}
fn proposal<'a>(body: &str, current: &'a str) -> Approval<'a> {
    Approval {
        file: FILE,
        source_sha256: Sha256::digest(body).into(),
        action: "example/widget/install",
        current,
        next: NEXT,
        occurrences: 1,
    }
}
fn clock(now: u64) -> TimeContext {
    TimeContext {
        now,
        published: BTreeMap::from([(
            "github-digest:example/widget".into(),
            BTreeMap::from([(NEXT.into(), 100)]),
        )]),
    }
}

#[test]
fn exact_tag_and_commit_share_the_public_rule_but_not_patch_defaults() -> Result<(), String> {
    for (raw, current, kind) in [
        (format!("{OLD} # {TAG}"), OLD, "digest"),
        (TAG.to_owned(), TAG, "pinDigest"),
    ] {
        let body = source(&raw);
        let approved = proposal(&body, current);
        for (now, expected) in [(604899, Status::TooRecent), (604900, Status::ChecksPassed)] {
            let result = review(RULES, &body, &approved, TAG, META, &clock(now))?;
            assert_eq!(result.update_type, kind);
            assert_eq!(result.minimum_age_seconds, 604800);
            assert_eq!(result.group, "actions");
            assert_eq!(result.status, expected);
        }
        let mut missing = clock(604900);
        missing.published.clear();
        assert_eq!(
            review(RULES, &body, &approved, TAG, META, &missing)?.status,
            Status::MissingTimestamp
        );
        let specific = "{digest:{enabled:false},pinDigest:{minimumReleaseAge:'7days',minimumReleaseAgeBuffer:'1 hour'},groupName:'{{updateType}} {{depName}}'}";
        let result = review(specific, &body, &approved, TAG, META, &clock(604900))?;
        assert_eq!(result.group, format!("{kind} example/widget"));
        assert_eq!(
            result.status,
            if kind == "digest" {
                Status::Disabled
            } else {
                Status::TooRecent
            }
        );
    }
    Ok(())
}

#[test]
fn source_or_metadata_disagreements_never_yield_a_review() {
    for (raw, current) in [(format!("{OLD} # {TAG}"), OLD), (TAG.to_owned(), TAG)] {
        let body = source(&raw);
        let a = proposal(&body, current);
        let time = clock(700000);
        for stale in [format!("{body}# changed"), source("main"), source("v1.2.0")] {
            assert!(review(RULES, &stale, &a, TAG, META, &time).is_err());
        }
        for malformed in [
            source(&format!("{raw} # other")),
            format!(
                "jobs:\n  test:\n    steps:\n      - run: |\n          uses: example/widget/install@{raw}\n"
            ),
        ] {
            assert!(
                review(
                    RULES,
                    &malformed,
                    &proposal(&malformed, current),
                    TAG,
                    META,
                    &time
                )
                .is_err()
            );
        }
        assert!(
            review(
                RULES,
                &body,
                &Approval {
                    occurrences: 2,
                    ..proposal(&body, current)
                },
                TAG,
                META,
                &time
            )
            .is_err()
        );
        assert!(review(RULES, &body, &a, "v1.2.4", META, &time).is_err());
        let other = format!(r#"{{"sha":"{OLD}"}}"#);
        assert!(review(RULES, &body, &a, TAG, other.as_bytes(), &time).is_err());
        for invalid in [
            "{automerge:true}",
            "{pinDigests:true}",
            "{digest:{automerge:true}}",
            "{extends:['config:best-practices']}",
            "{minimumReleaseAgeBehaviour:'timestamp-optional'}",
        ] {
            assert!(review(invalid, &body, &a, TAG, META, &time).is_err());
        }
    }
}

#[test]
fn public_update_type_rules_keep_custom_and_npm_groups_distinct() -> Result<(), String> {
    let body = r#"{"dependencies":{"app":"1.0.0"},"devDependencies":{"tool":"1.0.0"}}"#;
    let files = BTreeMap::from([("package.json".into(), body.into())]);
    let mut deps = providers::extract("package.json", body)?;
    deps.push(Dependency {
        manager: "custom.regex".into(),
        datasource: "github-releases".into(),
        file: FILE.into(),
        name: "example/tool".into(),
        current: "1.0.0".into(),
    });
    deps.extend(providers::extract(FILE, &source("v1.0.0"))?);
    assert_eq!(deps.len(), 4);
    let mut releases = BTreeMap::new();
    let mut time = clock(604900);
    for dep in &deps {
        let key = format!("{}:{}", dep.datasource, dep.name);
        releases.insert(
            key.clone(),
            vec!["1.0.1".into(), "1.1.0".into(), "1.2.0".into()],
        );
        time.published.insert(
            key,
            BTreeMap::from([
                ("1.0.1".into(), 10),
                ("1.1.0".into(), 100),
                ("1.2.0".into(), 101),
            ]),
        );
    }
    let (groups, warnings) = plan_with_files(
        &[RULES],
        &BTreeMap::new(),
        &deps,
        &releases,
        Some(&time),
        None,
        Some(&files),
    )?;
    assert!(warnings.is_empty());
    let names: Vec<_> = groups.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(
        names,
        ["actions", "dependencies", "devDependencies", "tools"]
    );
    for g in &groups {
        assert_eq!(g.updates.len(), 1);
        assert_eq!(g.updates[0].next.trim_start_matches('v'), "1.1.0");
    }
    Ok(())
}

#[test]
fn offline_cli_reports_policy_only_and_redacts_rejections() -> Result<(), Box<dyn std::error::Error>>
{
    use serde_json::{Value, json};
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let temp = tempfile::tempdir()?;
    let invoke = |bytes: &[u8]| -> std::io::Result<std::process::Output> {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_renovo"));
        cmd.arg("review-digest")
            .current_dir(temp.path())
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
            cmd.env("LLVM_PROFILE_FILE", profile);
        }
        let mut child = cmd.spawn()?;
        child.stdin.take().expect("piped stdin").write_all(bytes)?;
        child.wait_with_output()
    };
    for (raw, current, kind) in [
        (format!("{OLD} # {TAG}"), OLD, "digest"),
        (TAG.to_owned(), TAG, "pinDigest"),
    ] {
        let workflow = source(&raw);
        let input = json!({"schema":1,"file":FILE,"workflow":workflow,
           "action":"example/widget/install","current":current,"next":NEXT,"tag":TAG,
           "metadata":{"sha":NEXT},"config":RULES,"occurrences":1,"now":604900,"published":100,
           "source_sha256":format!("{:x}",Sha256::digest(&workflow))});
        let bytes = serde_json::to_vec(&input)?;
        let out = invoke(&bytes)?;
        assert!(out.status.success() && out.stderr.is_empty());
        assert_eq!(
            serde_json::from_slice::<Value>(&out.stdout)?,
            json!({
                "group":"actions","update_type":kind,"minimum_group_size":1,
                "minimum_age_seconds":604800,"status":"checks_passed"
            })
        );
        let mut invalid = vec![format!("{{\"schema\":1,{}", &input.to_string()[1..])];
        for (key, value) in [
            ("schema", json!(2)),
            ("config", json!("{private_marker:true}")),
            ("source_sha256", json!("1".repeat(64))),
            ("metadata", json!({"sha":NEXT,"private_marker":true})),
            ("private_marker", json!("secret")),
            ("next", json!(OLD)),
        ] {
            let mut item = input.clone();
            item[key] = value;
            invalid.push(item.to_string());
        }
        for bad in invalid {
            let failed = invoke(bad.as_bytes())?;
            assert_eq!(failed.status.code(), Some(1));
            assert!(failed.stdout.is_empty());
            assert_eq!(failed.stderr, b"renovo: invalid digest review\n");
        }
    }
    assert!(temp.path().read_dir()?.next().is_none());
    Ok(())
}

#[test]
fn digest_schedule_uses_the_same_fixed_zone_as_regular_planning() -> Result<(), String> {
    let body = source(TAG);
    let approved = proposal(&body, TAG);
    for (zone, expected) in [
        ("Etc/GMT-9", Status::ChecksPassed),
        ("Etc/GMT+9", Status::OutsideSchedule),
    ] {
        let cfg = format!("{{timezone:'{zone}',schedule:'* 9 * * *'}}");
        assert_eq!(
            review(&cfg, &body, &approved, TAG, META, &clock(0))?.status,
            expected
        );
    }
    Ok(())
}

#[test]
fn migration_buffer_applies_to_digest_only_configs_without_overwriting_pin_override()
-> Result<(), String> {
    let config = renovo::planner::migrate::migrate_with_renovate_age_buffer(
        "{digest:{minimumReleaseAge:'3 days'},pinDigest:{minimumReleaseAge:'1 day',minimumReleaseAgeBuffer:'5 minutes'}}",
    )?;
    for (source_value, current, age) in [
        (format!("{OLD} # {TAG}"), OLD, 261000),
        (TAG.to_owned(), TAG, 86700),
    ] {
        let workflow = source(&source_value);
        let approval = proposal(&workflow, current);
        let before = review(&config, &workflow, &approval, TAG, META, &clock(age + 99))?;
        let at = review(&config, &workflow, &approval, TAG, META, &clock(age + 100))?;
        assert_eq!(before.status, Status::TooRecent);
        assert_eq!(at.status, Status::ChecksPassed);
        assert_eq!(at.minimum_age_seconds, age);
    }
    Ok(())
}

#[test]
fn all_digest_preset_excludes_the_first_pin() -> Result<(), String> {
    for (current, raw, label) in [
        (
            OLD,
            format!("{OLD} # {TAG}"),
            "all digest updates [all-digest]",
        ),
        (TAG, TAG.to_owned(), "github-tags:example/widget"),
    ] {
        let body = source(&raw);
        for config in [
            "{extends:['group:allDigest']}",
            "{extends:['group:allDigest'],packageRules:[{matchPackageNames:['example/widget'],groupSlug:'all-digest'}]}",
        ] {
            let report = review(
                config,
                &body,
                &proposal(&body, current),
                TAG,
                META,
                &clock(3600),
            )?;
            assert_eq!(report.status, Status::ChecksPassed);
            assert_eq!(report.group, label);
        }
        assert_eq!(
            review(
                "{packageRules:[{matchPackageNames:['example/widget'],groupSlug:'all-digest'}]}",
                &body,
                &proposal(&body, current),
                TAG,
                META,
                &clock(3600),
            )
            .unwrap_err(),
            "groupSlug requires a nonempty groupName"
        );
    }
    Ok(())
}

#[test]
fn disable_digest_preset_targets_refreshes_and_respects_local_precedence() -> Result<(), String> {
    for (raw, current, disabled) in [
        (format!("{OLD} # {TAG}"), OLD, Status::Disabled),
        (TAG.into(), TAG, Status::ChecksPassed),
    ] {
        let body = source(&raw);
        let approved = proposal(&body, current);
        let status = |cfg| {
            review(cfg, &body, &approved, TAG, META, &clock(604900)).map(|report| report.status)
        };
        assert_eq!(status("{extends:[':disableDigestUpdates']}")?, disabled);
        assert_eq!(
            status("{extends:[':disableDigestUpdates'],digest:{enabled:true}}")?,
            Status::ChecksPassed
        );
        assert_eq!(
            status("{extends:[':disableDigestUpdates'],pinDigest:{enabled:false}}")?,
            Status::Disabled
        );
    }
    Ok(())
}
