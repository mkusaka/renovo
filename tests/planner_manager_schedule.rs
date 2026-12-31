//! Manager schedule precedence through planning and digest review.
use renovo::{
    planner::{
        TimeContext,
        digest::{Status, review},
    },
    providers::digest::Approval,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::Write,
    process::{Command, Output, Stdio},
};

const MONDAY: u64 = 1_704_067_200;

fn invoke(args: &[&str], data: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(data).unwrap();
    child.wait_with_output().unwrap()
}

fn plan(config: &str, now: Option<u64>) -> Output {
    let mut snapshot = json!({
        "config":config,
        "files":{
            "package.json":r#"{"dependencies":{"tool":"1.0.0"}}"#,
            "Cargo.toml":"[package]\nname = \"schedule-fixture\"\nversion = \"0.1.0\"\n[dependencies]\nleaf = \"1.0.0\"\n"
        },
        "releases":{"npm:tool":["1.0.1"],"crate:leaf":["1.0.1"]}
    });
    if let Some(now) = now {
        snapshot["time"] = json!({"now":now,"published":{}});
    }
    invoke(&["plan"], &serde_json::to_vec(&snapshot).unwrap())
}

fn names(output: Output) -> Vec<String> {
    assert!(output.status.success() && output.stderr.is_empty());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["warnings"], json!([]));
    report["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn manager_windows_override_root_until_kind_or_rule_supersedes_them() {
    for (policy, index, expected) in [
        ("npm:{schedule:'* 1 * * MON'}", 0, vec!["crate:leaf"]),
        ("npm:{schedule:'* 1 * * MON'}", 1, vec!["npm:tool"]),
        (
            "npm:{schedule:'* 1 * * MON'},patch:{schedule:['* 2 * * MON']}",
            2,
            vec!["crate:leaf", "npm:tool"],
        ),
        (
            concat!(
                "npm:{schedule:'* 1 * * MON'},patch:{schedule:['* 2 * * MON']},",
                "packageRules:[{matchManagers:['npm'],schedule:['* 3 * * MON']}]"
            ),
            2,
            vec!["crate:leaf"],
        ),
        (
            concat!(
                "npm:{schedule:'* 1 * * MON'},patch:{schedule:['* 2 * * MON']},",
                "packageRules:[{matchManagers:['npm'],schedule:['* 3 * * MON']}]"
            ),
            3,
            vec!["npm:tool"],
        ),
    ] {
        let config = format!("{{schedule:'* 0 * * MON',{policy}}}");
        let now = MONDAY + index * 3600;
        assert_eq!(names(plan(&config, Some(now))), expected, "{config}");
    }
}

#[test]
fn manager_timezone_uses_local_hours_without_changing_other_managers() {
    for npm in [
        "npm:{timezone:'Asia/Tokyo',schedule:'* 9 * * MON'}",
        "npm:{timezone:'Asia/Tokyo'}",
    ] {
        let config = format!("{{timezone:'UTC',schedule:'* 9 * * MON',{npm}}}");
        for (now, expected) in [
            (MONDAY - 1, vec![]),
            (MONDAY, vec!["npm:tool"]),
            (MONDAY + 3599, vec!["npm:tool"]),
            (MONDAY + 3600, vec![]),
            (MONDAY + 9 * 3600 - 1, vec![]),
            (MONDAY + 9 * 3600, vec!["crate:leaf"]),
            (MONDAY + 10 * 3600 - 1, vec!["crate:leaf"]),
            (MONDAY + 10 * 3600, vec![]),
        ] {
            assert_eq!(
                names(plan(&config, Some(now))),
                expected,
                "{config} at {now}"
            );
        }
    }
}

#[test]
fn manager_timezone_can_enter_monday_while_the_root_is_still_on_sunday() {
    let config = "{timezone:'UTC',schedule:'* 0 * * MON',npm:{timezone:'Asia/Tokyo'}}";
    let sunday = MONDAY - 9 * 3600;
    for (now, expected) in [
        (sunday - 1, vec![]),
        (sunday, vec!["npm:tool"]),
        (sunday + 3599, vec!["npm:tool"]),
        (sunday + 3600, vec![]),
        (MONDAY, vec!["crate:leaf"]),
        (MONDAY + 3600, vec![]),
    ] {
        assert_eq!(names(plan(config, Some(now))), expected, "at {now}");
    }
}

#[test]
fn manager_timezone_skips_and_repeats_local_hours_at_dst_transitions() {
    const SPRING: u64 = 1_710_054_000;
    const FALL: u64 = 1_730_613_600;
    for (hour, now, expected) in [
        (1, SPRING - 1, vec!["npm:tool"]),
        (2, SPRING - 1, vec![]),
        (2, SPRING, vec![]),
        (2, SPRING + 3599, vec![]),
        (3, SPRING - 4 * 3600, vec!["crate:leaf"]),
        (3, SPRING - 1, vec![]),
        (3, SPRING, vec!["npm:tool"]),
        (3, SPRING + 3599, vec!["npm:tool"]),
        (3, SPRING + 3600, vec![]),
        (1, FALL - 3601, vec![]),
        (1, FALL - 3600, vec!["npm:tool"]),
        (1, FALL - 1, vec!["npm:tool"]),
        (1, FALL, vec!["npm:tool"]),
        (1, FALL + 3599, vec!["npm:tool"]),
        (1, FALL + 3600, vec![]),
    ] {
        let config = format!(
            "{{timezone:'UTC',schedule:'* {hour} * * SUN',npm:{{timezone:'America/New_York'}}}}"
        );
        assert_eq!(
            names(plan(&config, Some(now))),
            expected,
            "{config} at {now}"
        );
    }
}

#[test]
fn unrestricted_manager_does_not_require_regional_clock_conversion() {
    let cutoff = Some(4_102_444_800);
    for config in [
        "{npm:{timezone:'Asia/Tokyo'}}",
        "{npm:{timezone:'Asia/Tokyo',schedule:[]}}",
    ] {
        assert_eq!(names(plan(config, cutoff)), ["crate:leaf", "npm:tool"]);
    }
    let restricted = "{npm:{timezone:'Asia/Tokyo',schedule:'* 9 * * MON'}}";
    assert!(!plan(restricted, cutoff).status.success());
}

#[test]
fn manager_clear_is_distinct_from_inheritance_and_preserves_migration() {
    assert!(names(plan("{schedule:'* 0 * * MON',npm:{}}", Some(MONDAY + 3600))).is_empty());
    for clear in ["[]", "null", "'at any time'"] {
        let config = format!("{{schedule:'* 0 * * MON',npm:{{schedule:{clear}}}}}");
        assert_eq!(names(plan(&config, Some(MONDAY + 3600))), ["npm:tool"]);
        let migrated = invoke(&["migrate", "--renovate-age-buffer"], config.as_bytes());
        assert!(migrated.status.success() && migrated.stderr.is_empty());
        let source = String::from_utf8(migrated.stdout).unwrap();
        let parsed: Value = serde_json::from_str(&source).unwrap();
        let expected = if clear == "'at any time'" {
            json!("at any time")
        } else {
            serde_json::from_str(clear).unwrap()
        };
        assert_eq!(parsed["npm"]["schedule"], expected);
        assert_eq!(names(plan(&source, Some(MONDAY + 3600))), ["npm:tool"]);
    }
}

#[test]
fn schedule_requires_a_clock_and_invalid_manager_options_remain_rejected() {
    let config = "{npm:{schedule:'* 0 * * MON'}}";
    let manifest = r#"{"dependencies":{"tool":"1.0.0"}}"#;
    let deps = renovo::providers::extract("package.json", manifest).unwrap();
    let releases = BTreeMap::from([("npm:tool".into(), vec!["1.0.1".into()])]);
    assert_eq!(
        renovo::planner::plan(config, &deps, &releases).unwrap_err(),
        "schedule requires a trusted time context"
    );

    let missing = plan(config, None);
    assert_eq!(missing.status.code(), Some(1));
    assert!(missing.stdout.is_empty());
    assert_eq!(missing.stderr, b"renovo: invalid or unsupported config\n");
    assert_eq!(
        names(plan("{npm:{schedule:null}}", None)),
        ["crate:leaf", "npm:tool"]
    );
    for invalid in [
        "{schedule:null}",
        "{patch:{schedule:null}}",
        "{npm:{schedule:[0]}}",
        "{npm:{timezone:'No/Such_Zone'}}",
        "{npm:{timezone:42}}",
        "{npm:{schedule:'17 0 * * MON'}}",
        "{npm:{schedule:'* 0 * * MON',automerge:true}}",
        "{unrecognized:{schedule:'* 0 * * MON'}}",
    ] {
        let output = plan(invalid, Some(MONDAY));
        assert_eq!(output.status.code(), Some(1), "{invalid}");
        assert!(output.stdout.is_empty());
        assert_eq!(output.stderr, b"renovo: invalid or unsupported config\n");
    }
}

#[test]
fn actions_digest_review_obeys_the_manager_window() -> Result<(), String> {
    let workflow = "jobs:\n  test:\n    steps:\n      - uses: example/widget@v1.2.3\n";
    let approval = Approval {
        file: ".github/workflows/test.yml",
        source_sha256: Sha256::digest(workflow).into(),
        action: "example/widget",
        current: "v1.2.3",
        next: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        occurrences: 1,
    };
    let config = "{schedule:'* 0 * * MON','github-actions':{schedule:'* 1 * * MON'}}";
    let metadata = br#"{"sha":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}"#;
    let tokyo = "{schedule:'* 10 * * MON','github-actions':{timezone:'Asia/Tokyo'}}";
    for policy in [config, tokyo] {
        for (now, expected) in [
            (MONDAY + 3599, Status::OutsideSchedule),
            (MONDAY + 3600, Status::ChecksPassed),
        ] {
            let time = TimeContext {
                now,
                published: BTreeMap::new(),
            };
            assert_eq!(
                review(policy, workflow, &approval, "v1.2.3", metadata, &time)?.status,
                expected
            );
        }
    }
    Ok(())
}
