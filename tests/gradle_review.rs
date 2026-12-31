use renovo::registry::gradle_review::{Request, inspect};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::process::{Command, Stdio};

const BASE: &str = "1111111111111111111111111111111111111111";
const FILE: &str = "gradle/wrapper/gradle-wrapper.properties";
const NOW: u64 = 1_798_761_600;

fn digest(body: &str) -> String {
    format!("{:x}", Sha256::digest(body.as_bytes()))
}

fn request(rows: Value) -> Value {
    let manifest =
        "distributionUrl=https\\://services.gradle.org/distributions/gradle-8.5.0-bin.zip\n";
    let raw = rows.to_string();
    json!({
        "schema":1,"base":BASE,
        "manifest":{"base":BASE,"file":FILE,"contents":manifest,"sha256":digest(manifest)},
        "metadata":{"base":BASE,"datasource":"gradle-version","package":"gradle",
            "endpoint":"https://services.gradle.org/versions/all","body":raw,"sha256":digest(&raw)},
        "trusted":{"base":BASE,"manifest_sha256":digest(manifest),"metadata_sha256":digest(&raw),
            "now":NOW,"observed_at":NOW,"max_response_age_seconds":60,
            "minimum_release_age_seconds":90,"minimum_release_age_buffer_seconds":10,
            "ignore_deprecated":true,"timestamp_required":true}
    })
}

fn run(request: Value) -> Result<Value, String> {
    let request: Request = serde_json::from_value(request).map_err(|e| e.to_string())?;
    serde_json::to_value(inspect(request)?).map_err(|e| e.to_string())
}

fn row<'a>(report: &'a Value, name: &str) -> &'a Value {
    report["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["version"] == name)
        .unwrap()
}

#[test]
fn exact_current_flags_and_individual_buildtime_age_with_offsets() -> Result<(), String> {
    let report = run(request(json!([
        {"version":"8.5.0","buildTime":"20261201000000+0000"},
        {"version":"8.5.1","broken":true,"buildTime":"20261231235820+0000"},
        {"version":"8.5.2","buildTime":"20270101015821+0200"},
        {"version":"8.5.3","buildTime":"20270101015820+0200"},
        {"version":"8.5.4","buildTime":"20261231195819-0400"},
        {"version":"9.0.0","snapshot":true,"broken":true},
        {"version":"9.1.0","nightly":true}
    ])))?;
    assert_eq!(report["current"]["present"], true);
    assert_eq!(report["current"]["stable"], true);
    assert_eq!(report["current"]["deprecated"], false);
    assert_eq!(report["projection_complete"], true);
    assert_eq!(report["effective_minimum_release_age_seconds"], 100);
    assert_eq!(row(&report, "8.5.1")["status"], "deprecated_target");
    assert_eq!(row(&report, "8.5.2")["published_at"], NOW - 99);
    assert_eq!(row(&report, "8.5.2")["status"], "release_too_young");
    assert_eq!(row(&report, "8.5.3")["published_at"], NOW - 100);
    assert_eq!(row(&report, "8.5.3")["status"], "eligible");
    assert_eq!(row(&report, "8.5.3")["reviewed_eligible"], true);
    assert_eq!(row(&report, "8.5.4")["published_at"], NOW - 101);
    assert_eq!(row(&report, "8.5.4")["reviewed_eligible"], true);
    for version in ["9.0.0", "9.1.0"] {
        assert_eq!(row(&report, version)["status"], "channel_excluded");
        assert_eq!(row(&report, version)["reviewed_eligible"], false);
    }
    assert_eq!(report["executable"], false);
    assert_eq!(report["artifact_complete"], false);
    Ok(())
}

#[test]
fn deprecated_current_policy_and_absent_current_are_distinct() -> Result<(), String> {
    for (current_rows, ignore, present, current_deprecated, eligible, complete) in [
        (
            vec![json!({"version":"8.5.0"})],
            true,
            true,
            Some(false),
            false,
            true,
        ),
        (
            vec![json!({"version":"8.5.0"})],
            false,
            true,
            Some(false),
            true,
            true,
        ),
        (
            vec![json!({"version":"8.5.0","broken":true})],
            true,
            true,
            Some(true),
            true,
            true,
        ),
        (vec![], true, false, None, true, false),
        (
            vec![json!({"version":"08.5.0","broken":true})],
            true,
            true,
            Some(true),
            true,
            false,
        ),
        (
            vec![json!({"version":"8.5.0","snapshot":true})],
            true,
            false,
            None,
            true,
            false,
        ),
    ] {
        let mut rows = current_rows;
        rows.push(json!({"version":"8.5.1","broken":true,"buildTime":"20261231235820+0000"}));
        let mut input = request(json!(rows));
        input["trusted"]["ignore_deprecated"] = json!(ignore);
        let report = run(input)?;
        assert_eq!(report["current"]["present"], present);
        assert_eq!(report["current"]["deprecated"], json!(current_deprecated));
        assert_eq!(report["projection_complete"], complete);
        let target = row(&report, "8.5.1");
        assert_eq!(
            target["status"],
            if eligible {
                "eligible"
            } else {
                "deprecated_target"
            }
        );
        assert_eq!(target["reviewed_eligible"], eligible && complete);
    }
    Ok(())
}

#[test]
fn response_age_and_release_age_are_independent_and_never_grant_from_stale_data()
-> Result<(), String> {
    let rows = json!([
        {"version":"8.5.0"}, {"version":"8.5.1","buildTime":"20261231010000+0000"}
    ]);
    let mut fresh = request(rows.clone());
    fresh["trusted"]["observed_at"] = json!(NOW - 60);
    let report = run(fresh)?;
    assert_eq!(report["response_age_seconds"], 60);
    assert_eq!(report["response_fresh"], true);
    assert_eq!(row(&report, "8.5.1")["reviewed_eligible"], true);
    let mut stale = request(rows);
    stale["trusted"]["observed_at"] = json!(NOW - 61);
    let report = run(stale)?;
    assert_eq!(report["response_age_seconds"], 61);
    assert_eq!(report["response_fresh"], false);
    assert_eq!(report["projection_complete"], false);
    assert_eq!(row(&report, "8.5.1")["status"], "eligible");
    assert_eq!(row(&report, "8.5.1")["reviewed_eligible"], false);

    let mut impossible = request(json!([
        {"version":"8.5.0"}, {"version":"8.5.1","buildTime":"20261231235930+0000"}
    ]));
    impossible["trusted"]["observed_at"] = json!(NOW - 60);
    impossible["trusted"]["minimum_release_age_seconds"] = json!(1);
    impossible["trusted"]["minimum_release_age_buffer_seconds"] = json!(0);
    let report = run(impossible)?;
    assert_eq!(report["response_fresh"], true);
    assert_eq!(report["projection_complete"], false);
    assert_eq!(row(&report, "8.5.1")["after_observation"], true);
    assert_eq!(row(&report, "8.5.1")["reviewed_eligible"], false);
    Ok(())
}

#[test]
fn absent_future_invalid_and_unsupported_labels_remain_explicit() -> Result<(), String> {
    let report = run(request(json!([
        {"version":"8.5.0"}, {"version":"8.5.1"},
        {"version":"8.5.2","buildTime":"20270101000001+0000"},
        {"version":"8.5.3","buildTime":"20260230000000+0000"},
        {"version":"8.5.4","buildTime":"20270102000000+0000"},
        {"version":"8.6-rc-1","buildTime":"20261201000000+0000"}
    ])))?;
    assert_eq!(row(&report, "8.5.1")["status"], "missing_timestamp");
    assert_eq!(row(&report, "8.5.2")["status"], "future_release");
    assert_eq!(row(&report, "8.5.3")["timestamp"], "unsupported");
    assert_eq!(row(&report, "8.5.4")["timestamp"], "out_of_window");
    assert_eq!(row(&report, "8.6-rc-1")["status"], "unsupported_version");
    assert_eq!(report["projection_complete"], false);
    assert!(
        report["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["reviewed_eligible"] == false)
    );

    let mut optional = request(json!([{"version":"8.5.0"}, {"version":"8.5.1"}]));
    optional["trusted"]["timestamp_required"] = json!(false);
    let report = run(optional)?;
    assert_eq!(row(&report, "8.5.1")["reviewed_eligible"], true);
    let mut disabled = request(json!([{"version":"8.5.0"}, {"version":"8.5.1"}]));
    disabled["trusted"]["minimum_release_age_seconds"] = json!(0);
    disabled["trusted"]["minimum_release_age_buffer_seconds"] = json!(u64::MAX);
    let report = run(disabled)?;
    assert_eq!(report["effective_minimum_release_age_seconds"], 0);
    assert_eq!(row(&report, "8.5.1")["reviewed_eligible"], true);
    Ok(())
}

#[test]
fn raw_hash_identity_positional_metadata_flags_and_clock_tampering_fail_closed() {
    let valid = request(json!([
        {"version":"8.5.0"},{"version":"8.5.1","buildTime":"20261231235820+0000"}
    ]));
    for (path, value) in [
        ("/manifest/contents", json!("different")),
        ("/manifest/file", json!("another/gradle-wrapper.properties")),
        (
            "/metadata/endpoint",
            json!("https://example.invalid/versions/all"),
        ),
        ("/metadata/package", json!("other")),
        ("/trusted/metadata_sha256", json!("0".repeat(64))),
        ("/trusted/base", json!("2".repeat(40))),
        ("/trusted/observed_at", json!(NOW + 1)),
        ("/trusted/minimum_release_age_seconds", json!(u64::MAX)),
        ("/trusted", json!([])),
    ] {
        let mut wrong = valid.clone();
        *wrong.pointer_mut(path).unwrap() = value;
        assert!(run(wrong).is_err(), "{path}");
    }
    for raw in [
        r#"[{"version":"8.5.0"},{"version":"8.5.1","snapshot":null}]"#,
        r#"[{"version":"8.5.0"},{"version":"8.5.1","buildTime":42}]"#,
        r#"[{"version":"8.5.0"},{"version":"8.5.1","snapshot":true,"snapsh\u006ft":false}]"#,
        r#"[{"version":"8.5.0"},{"version":"8.5.1","buildTime":"20261231235820+0000"},{"version":"8.5.1","buildTime":"20261231235821+0000"}]"#,
    ] {
        let mut wrong = valid.clone();
        wrong["metadata"]["body"] = json!(raw);
        wrong["metadata"]["sha256"] = json!(digest(raw));
        wrong["trusted"]["metadata_sha256"] = json!(digest(raw));
        assert!(run(wrong).is_err());
    }
}

#[test]
fn actual_cli_projection_and_fail_closed_output() -> Result<(), Box<dyn std::error::Error>> {
    let invoke = |value: &Value| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .arg("inspect-gradle-version-metadata")
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        child
            .stdin
            .take()
            .unwrap()
            .write_all(value.to_string().as_bytes())?;
        child.wait_with_output()
    };
    let mut input =
        request(json!([{"version":"8.5.0"},{"version":"8.5.1","buildTime":"20261231235820+0000"}]));
    let output = invoke(&input)?;
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout)?,
        run(input.clone())?
    );
    input["metadata"]["sha256"] = json!("0".repeat(64));
    let rejected = invoke(&input)?;
    assert!(!rejected.status.success());
    assert!(rejected.stdout.is_empty());
    Ok(())
}
