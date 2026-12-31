//! The narrow Node policy uses a verified locked current, not a manifest floor.
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{Seek, Write};
use std::process::Command;

const START26: u64 = 1_793_145_600;
const START27: u64 = 1_823_990_400;
const FILE: &str = "package.json";
const LOCK: &str = "package-lock.json";
const LOOKUP: &str = "npm:@types/node";

fn config(ignore: bool) -> Value {
    json!({
        "separateMajorMinor":true,"separateMinorPatch":true,"groupSingleUpdates":true,
        "ignoreUnstable":ignore,
        "packageRules":[
            {"matchManagers":["npm"],"matchDatasources":["npm"],"matchPackageNames":["@types/node"],
             "matchDepTypes":["devDependencies"],"versioning":"node-locked-pin","rangeStrategy":"pin"},
            {"matchUpdateTypes":["major"],"groupName":"node-major"},
            {"matchUpdateTypes":["minor"],"groupName":"node-minor"},
            {"matchUpdateTypes":["patch"],"groupName":"node-patch"}
        ]
    })
}

fn snapshot(now: u64, versions: &[&str], ignore: bool, requirement: &str) -> Value {
    let manifest =
        json!({"name":"demo","version":"1.0.0","devDependencies":{"@types/node":requirement}});
    let integrity = format!("sha512-{}", STANDARD.encode([1; 64]));
    let lock = json!({
        "name":"demo","version":"1.0.0","lockfileVersion":3,"requires":true,
        "packages":{"":manifest,"node_modules/@types/node":{
            "version":"26.6.12","resolved":"https://registry.npmjs.org/@types/node/-/node-26.6.12.tgz",
            "integrity":integrity,"dev":true
        }}
    });
    json!({"files":{(FILE):manifest.to_string(), (LOCK):lock.to_string()},
           "config":config(ignore).to_string(),"releases":{(LOOKUP):versions},"time":{"now":now}})
}

fn run(args: &[&str], snapshot: &Value) -> Result<Value, String> {
    let mut file = tempfile::tempfile().map_err(|err| err.to_string())?;
    file.write_all(snapshot.to_string().as_bytes())
        .map_err(|err| err.to_string())?;
    file.rewind().map_err(|err| err.to_string())?;
    let output = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .args(args)
        .stdin(file)
        .output()
        .map_err(|err| err.to_string())?;
    if !output.status.success() {
        assert!(output.stdout.is_empty());
        return Err(String::from_utf8_lossy(&output.stderr).to_string());
    }
    assert!(output.stderr.is_empty());
    serde_json::from_slice(&output.stdout).map_err(|err| err.to_string())
}

fn groups(report: &Value) -> BTreeMap<&str, &str> {
    let mut result = BTreeMap::new();
    for group in report["groups"].as_array().unwrap() {
        let [job] = group["jobs"].as_array().unwrap().as_slice() else {
            panic!("expected one job");
        };
        let [update] = job["updates"].as_array().unwrap().as_slice() else {
            panic!("expected one update");
        };
        assert_eq!(update["dep"]["name"], "@types/node");
        assert_eq!(update["dep"]["file"], FILE);
        assert!(
            result
                .insert(
                    group["name"].as_str().unwrap(),
                    update["next"].as_str().unwrap()
                )
                .is_none()
        );
    }
    result
}

#[test]
fn actual_lock_not_declared_floor_and_current_release_presence() -> Result<(), String> {
    for requirement in ["^26.6.11", "~26.6.11"] {
        let old = snapshot(START26 + 1, &["26.6.11", "26.6.12"], true, requirement);
        let report = run(&["plan"], &old)?;
        assert!(report["warnings"].as_array().unwrap().is_empty());
        assert!(
            groups(&report).is_empty(),
            "current lock must not be emitted as an update"
        );
        let present = snapshot(
            START26 + 1,
            &["26.6.12", "26.7.0-alpha.1"],
            true,
            requirement,
        );
        assert!(groups(&run(&["plan"], &present)?).is_empty());
        let absent = snapshot(
            START26 + 1,
            &["26.6.11", "26.7.0-alpha.1"],
            true,
            requirement,
        );
        assert_eq!(
            groups(&run(&["plan"], &absent)?),
            BTreeMap::from([("node-minor", "26.7.0-alpha.1")])
        );
        for (only, expected) in [
            (
                "26.6.11",
                BTreeMap::from([("node-major (major)", "27.0.0")]),
            ),
            (
                "26.6.13",
                BTreeMap::from([
                    ("node-major (major)", "27.0.0"),
                    ("node-patch (patch)", "26.6.13"),
                ]),
            ),
        ] {
            let sole = snapshot(START27 + 1, &[only, "27.0.0"], true, requirement);
            assert_eq!(groups(&run(&["plan"], &sole)?), expected);
        }
    }
    Ok(())
}

#[test]
fn strict_lts_edges_and_ignored_unstable_policy_select_exact_pin() -> Result<(), String> {
    let releases = [
        "26.6.11",
        "26.6.12",
        "26.6.13",
        "26.7.0-alpha.1",
        "27.0.0",
        "28.0.0",
    ];
    for now in [START26 - 1, START26] {
        let result = run(&["plan"], &snapshot(now, &releases, true, "^26.6.11"))?;
        assert_eq!(
            groups(&result),
            BTreeMap::from([
                ("node-minor", "26.7.0-alpha.1"),
                ("node-patch (patch)", "26.6.13")
            ])
        );
    }
    for now in [START26 + 1, START27 - 1, START27] {
        let result = run(&["plan"], &snapshot(now, &releases, true, "^26.6.11"))?;
        assert_eq!(
            groups(&result),
            BTreeMap::from([("node-patch (patch)", "26.6.13")])
        );
    }
    let result = run(
        &["plan-renovate-defaults"],
        &snapshot(START27 + 1, &releases, true, "^26.6.11"),
    )?;
    assert_eq!(
        groups(&result),
        BTreeMap::from([
            ("node-major (major)", "27.0.0"),
            ("node-patch (patch)", "26.6.13")
        ])
    );
    let result = run(&["plan"], &snapshot(START26, &releases, false, "^26.6.11"))?;
    assert_eq!(
        groups(&result),
        BTreeMap::from([
            ("node-major (major)", "28.0.0"),
            ("node-minor", "26.7.0-alpha.1"),
            ("node-patch (patch)", "26.6.13")
        ])
    );
    Ok(())
}

#[test]
fn age_filter_still_applies_after_node_stability() -> Result<(), String> {
    let now = START26 + 1000;
    let mut input = snapshot(now, &["26.6.12", "26.6.13"], true, "^26.6.11");
    let mut policy = config(true);
    policy["minimumReleaseAge"] = json!("90 seconds");
    policy["minimumReleaseAgeBuffer"] = json!("10 seconds");
    input["config"] = json!(policy.to_string());
    input["time"]["published"] = json!({(LOOKUP):{"26.6.13":now-99}});
    assert!(groups(&run(&["plan"], &input)?).is_empty());
    input["time"]["published"][LOOKUP]["26.6.13"] = json!(now - 100);
    assert_eq!(
        groups(&run(&["plan"], &input)?),
        BTreeMap::from([("node-patch (patch)", "26.6.13")])
    );
    input["time"]["published"][LOOKUP] = json!({});
    let report = run(&["plan"], &input)?;
    assert!(groups(&report).is_empty());
    assert_eq!(
        report["warnings"],
        json!(["npm:@types/node: missing release timestamp"])
    );
    Ok(())
}

#[test]
fn ordinary_evidence_and_patch_paths_and_unverified_scope_fail_closed() {
    let input = snapshot(START26 + 1, &["26.6.12", "26.6.13"], true, "^26.6.11");
    for args in [&["plan-evidence"][..], &["patch", "node-patch"][..]] {
        assert!(run(args, &input).is_err());
    }
    for key in ["time", "files"] {
        let mut wrong = input.clone();
        wrong.as_object_mut().unwrap().remove(key);
        assert!(run(&["plan"], &wrong).is_err(), "{key}");
    }
    let mut no_lock = input.clone();
    no_lock["files"].as_object_mut().unwrap().remove(LOCK);
    assert!(run(&["plan"], &no_lock).is_err());
    let mut wrong_scope = no_lock;
    wrong_scope["files"]["other/package-lock.json"] = input["files"][LOCK].clone();
    assert!(run(&["plan"], &wrong_scope).is_err());
    let mut competing = input.clone();
    competing["files"]["yarn.lock"] = json!("");
    assert!(run(&["plan"], &competing).is_err());
    let mut stale = input.clone();
    stale["files"][LOCK] = json!(
        input["files"][LOCK]
            .as_str()
            .unwrap()
            .replace("^26.6.11", "^25.0.0")
    );
    assert!(run(&["plan"], &stale).is_err());
    let mut invalid = input.clone();
    invalid["releases"][LOOKUP] = json!(["26.6.12", "v26.6.13"]);
    assert!(run(&["plan"], &invalid).is_err());
    for bad in [
        json!({"versioning":"node-locked-pin","rangeStrategy":"pin"}),
        json!({"versioning":"node","rangeStrategy":"pin"}),
        json!({"npm":{"rangeStrategy":"pin"}}),
        json!({"packageRules":[{"matchPackageNames":["*"],"versioning":"node-locked-pin","rangeStrategy":"pin"}]}),
        json!({"packageRules":[{"matchPackageNames":["@types/node"],"versioning":"node"}]}),
        json!({"packageRules":[{"matchPackageNames":["@types/node"],"rangeStrategy":"pin"}]}),
    ] {
        let mut invalid = input.clone();
        invalid["config"] = json!(bad.to_string());
        assert!(run(&["plan"], &invalid).is_err());
    }
}
