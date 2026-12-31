//! Manager-local release age in offline planning, migration and review.
use renovo::{
    planner::{
        self, TimeContext,
        digest::{Status, review},
        migrate::migrate_with_renovate_age_buffer,
        operations::age,
    },
    providers::{self, digest::Approval},
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

fn plan(config: &str, time: Option<&TimeContext>) -> Result<(Vec<String>, Vec<String>), String> {
    let files: BTreeMap<String, String> = BTreeMap::from([
        (
            "package.json".into(),
            r#"{"dependencies":{"tool":"1.0.0"}}"#.into(),
        ),
        (
            "Cargo.toml".into(),
            "[package]\nname = \"age-fixture\"\nversion = \"0.1.0\"\n[dependencies]\nleaf = \"1.0.0\"\n"
                .into(),
        ),
    ]);
    let mut deps = Vec::new();
    for path in files.keys() {
        deps.extend(providers::extract_in_snapshot(path, &files)?);
    }
    let releases = BTreeMap::from([
        ("npm:tool".into(), vec!["1.0.1".into()]),
        ("crate:leaf".into(), vec!["1.0.1".into()]),
    ]);
    let (groups, warnings) = planner::plan_with_files(
        &[config],
        &BTreeMap::new(),
        &deps,
        &releases,
        time,
        None,
        Some(&files),
    )?;
    Ok((
        groups.into_iter().map(|group| group.name).collect(),
        warnings,
    ))
}

fn clock(elapsed: u64, dated: bool) -> TimeContext {
    let published = if dated {
        BTreeMap::from([
            ("npm:tool".into(), BTreeMap::from([("1.0.1".into(), 100)])),
            ("crate:leaf".into(), BTreeMap::from([("1.0.1".into(), 100)])),
        ])
    } else {
        BTreeMap::new()
    };
    TimeContext {
        now: 100 + elapsed,
        published,
    }
}

#[test]
fn manager_kind_and_rules_override_age_and_buffer_independently() -> Result<(), String> {
    let root = "minimumReleaseAge:'90 seconds',minimumReleaseAgeBuffer:'10 seconds'";
    let manager = "npm:{minimumReleaseAge:'30 seconds',minimumReleaseAgeBuffer:null}";
    let kind = "patch:{minimumReleaseAgeBuffer:'5 seconds'}";
    let rule = "packageRules:[{matchManagers:['npm'],minimumReleaseAge:'15 seconds'}]";
    for (config, boundary) in [
        (format!("{{{root},{manager}}}"), 30),
        (format!("{{{root},{manager},{kind}}}"), 35),
        (format!("{{{root},{manager},{kind},{rule}}}"), 20),
    ] {
        assert_eq!(
            plan(&config, Some(&clock(boundary - 1, true)))?.0,
            Vec::<String>::new()
        );
        assert_eq!(plan(&config, Some(&clock(boundary, true)))?.0, ["npm:tool"]);
        let (groups, warnings) = plan(&config, Some(&clock(100, true)))?;
        assert_eq!(groups, ["crate:leaf", "npm:tool"]);
        assert!(warnings.is_empty());
    }
    let clear = format!("{{{root},npm:{{minimumReleaseAge:null}}}}");
    let (groups, warnings) = plan(&clear, Some(&clock(0, false)))?;
    assert_eq!(groups, ["npm:tool"]);
    assert_eq!(warnings, ["crate:leaf: missing release timestamp"]);
    for invalid in [
        "{npm:{minimumReleaseAge:'1 hour'}}",
        "{npm:{minimumReleaseAgeBehavior:'timestamp-optional'}}",
        "{npm:{minimumReleaseAgeBehaviour:'timestamp-optional'}}",
        "{npm:{minimumReleaseAgeBuffer:[1]}}",
    ] {
        assert!(plan(invalid, None).is_err(), "{invalid}");
    }
    Ok(())
}

#[test]
fn manager_ages_participate_in_migration_and_its_overflow_check() -> Result<(), String> {
    let config = "{npm:{minimumReleaseAge:'1 day'},cargo:{minimumReleaseAgeBuffer:null}}";
    let migration = migrate_with_renovate_age_buffer(config)?;
    let report: Value = serde_json::from_str(&migration).unwrap();
    assert_eq!(report["minimumReleaseAgeBuffer"], "30 minutes");
    assert_eq!(report["npm"]["minimumReleaseAge"], "1 day");
    assert!(report["cargo"]["minimumReleaseAgeBuffer"].is_null());
    assert_eq!(
        plan(&migration, Some(&clock(88199, true)))?.0,
        ["crate:leaf"]
    );
    assert_eq!(
        plan(&migration, Some(&clock(88200, true)))?.0,
        ["crate:leaf", "npm:tool"]
    );
    let invalid = "{npm:{minimumReleaseAge:'18446744073709551615s'}}";
    assert_eq!(
        migrate_with_renovate_age_buffer(invalid).unwrap_err(),
        "release age overflow"
    );
    Ok(())
}

#[test]
fn fixed_inspection_attributes_scoped_ages_and_rejects_unrepresented_managers() -> Result<(), String>
{
    use age::Source;
    for (manager, npm_buffer, action_age) in [
        ("npm:{minimumReleaseAge:'1 day'}", 1800, 0),
        ("npm:{minimumReleaseAgeBuffer:null}", 0, 0),
        ("'github-actions':{minimumReleaseAge:'1 day'}", 1800, 86400),
    ] {
        let config = format!("{{extends:['config:best-practices'],{manager}}}");
        let report = age::inspect(&config)?;
        assert!(!report.full_config_supported);
        assert_eq!(report.decisions.len(), 20);
        for row in report.decisions {
            match row.manager {
                "npm" => {
                    assert_eq!(row.age_source, Source::NpmPreset);
                    assert_eq!(row.effective_seconds, 259200 + npm_buffer);
                }
                "github-actions" => assert_eq!(row.age_seconds, action_age),
                "custom.regex" => assert_eq!(row.effective_seconds, 261000),
                _ => panic!("unexpected manager"),
            }
        }
        let checks = age::inspect_npm_checks(&config)?;
        assert!(!checks.full_config_supported);
        assert_eq!(checks.decisions[0].effective_seconds, 259200 + npm_buffer);
    }
    for manager in [
        "cargo:{minimumReleaseAge:'1 day'}",
        "bundler:{minimumReleaseAgeBuffer:null}",
    ] {
        let config = format!("{{extends:['config:best-practices'],{manager}}}");
        assert!(age::inspect(&config).is_err());
        assert!(age::inspect_npm_checks(&config).is_err());
    }
    Ok(())
}

#[test]
fn digest_review_uses_manager_age_and_buffer() -> Result<(), String> {
    let workflow = "jobs:\n  test:\n    steps:\n      - uses: example/widget@v1.2.3\n";
    let target = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let approval = Approval {
        file: ".github/workflows/test.yml",
        source_sha256: Sha256::digest(workflow).into(),
        action: "example/widget",
        current: "v1.2.3",
        next: target,
        occurrences: 1,
    };
    let config = concat!(
        "{minimumReleaseAge:'90 seconds',minimumReleaseAgeBuffer:'10 seconds',",
        "'github-actions':{minimumReleaseAge:'30 seconds',minimumReleaseAgeBuffer:null}}"
    );
    let metadata = br#"{"sha":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}"#;
    for (now, status) in [(129, Status::TooRecent), (130, Status::ChecksPassed)] {
        let time = TimeContext {
            now,
            published: BTreeMap::from([(
                "github-digest:example/widget".into(),
                BTreeMap::from([(target.into(), 100)]),
            )]),
        };
        let result = review(config, workflow, &approval, "v1.2.3", metadata, &time)?;
        assert_eq!(result.minimum_age_seconds, 30);
        assert_eq!(result.status, status);
    }
    Ok(())
}
