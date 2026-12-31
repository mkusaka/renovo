use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::process::{Command, Output, Stdio};

const NOW: u64 = 1_798_761_600;
const BASE: &str = "1111111111111111111111111111111111111111";
const ENDPOINT: &str = "https://repo.maven.apache.org/maven2/org/example/fixture";

fn sha(raw: &str) -> String {
    format!("{:x}", Sha256::digest(raw.as_bytes()))
}

fn seal(request: &mut Value) {
    for key in ["manifest", "metadata"] {
        request[key]["sha256"] = json!(sha(request[key]["body"].as_str().unwrap()));
    }
    let mut roster = Vec::new();
    for pom in request["poms"].as_array_mut().unwrap() {
        pom["sha256"] = json!(sha(pom["body"].as_str().unwrap()));
        roster.push(json!([
            pom["version"],
            pom["endpoint"],
            pom["status"],
            pom["observed_at"],
            pom["last_modified"],
            pom["sha256"]
        ]));
    }
    request["trusted"]["manifest_sha256"] = request["manifest"]["sha256"].clone();
    request["trusted"]["metadata_sha256"] = request["metadata"]["sha256"].clone();
    request["trusted"]["pom_observations_sha256"] =
        json!(sha(&serde_json::to_string(&roster).unwrap()));
}

fn pom(version: &str, timestamp: &str) -> Value {
    json!({"version":version, "endpoint":format!("{ENDPOINT}/{version}/fixture-{version}.pom"),
        "status":200,"observed_at":NOW,"last_modified":timestamp,
        "body":format!("<project><groupId>org.example</groupId><artifactId>fixture</artifactId><version>{version}</version></project>")})
}

fn fixture() -> Value {
    let mut request = json!({
        "schema":1,"base":BASE,
        "manifest":{"base":BASE,"file":"pom.xml","body":"<project><dependencies><dependency><groupId>org.example</groupId><artifactId>fixture</artifactId><version>1.0.0</version></dependency></dependencies></project>"},
        "metadata":{"base":BASE,"package":"org.example:fixture","endpoint":format!("{ENDPOINT}/maven-metadata.xml"),"status":200,"body":"<metadata><groupId>org.example</groupId><artifactId>fixture</artifactId><versioning><versions><version>1.0.0</version><version>1.0.1</version></versions><lastUpdated>20010101000000</lastUpdated></versioning></metadata>"},
        "poms":[pom("1.0.0","Thu, 31 Dec 2026 23:00:00 GMT"),pom("1.0.1","Thu, 31 Dec 2026 23:58:20 GMT")],
        "trusted":{"base":BASE,"now":NOW,"metadata_observed_at":NOW,"max_response_age_seconds":60,
            "minimum_release_age_seconds":90,"minimum_release_age_buffer_seconds":10,"timestamp_required":true}
    });
    seal(&mut request);
    request
}

fn run(input: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg("inspect-maven-coordinate-metadata")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn report(input: &Value) -> Value {
    let output = run(input);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    for field in ["full_config_supported", "artifact_complete", "executable"] {
        assert_eq!(report[field], false);
    }
    report
}

fn rejected(input: &Value) {
    let output = run(input);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(output.stderr, b"renovo: invalid reviewed Maven metadata\n");
}

#[test]
fn exact_source_receipts_status_and_freshness_are_not_interchangeable() {
    let base = fixture();
    let result = report(&base);
    assert_eq!(result["projection_complete"], true);
    assert_eq!(result["rows"][0]["status"], "not_upgrade");
    assert_eq!(result["rows"][1]["status"], "eligible");
    assert_eq!(result["rows"][1]["published_at"], NOW - 100);
    assert_eq!(result["rows"][1]["reviewed_eligible"], true);
    assert_eq!(result["matching_current_labels"], 1);
    for (status, expected, complete) in [(404, "not_found", true), (403, "unverified_pom", false)] {
        let mut input = base.clone();
        input["poms"][1]["status"] = json!(status);
        input["poms"][1]["body"] = json!("");
        input["poms"][1]["last_modified"] = Value::Null;
        seal(&mut input);
        let result = report(&input);
        assert_eq!(result["rows"][1]["status"], expected);
        assert_eq!(result["rows"][1]["reviewed_eligible"], false);
        assert_eq!(result["projection_complete"], complete);
    }
    let mut stale = base.clone();
    stale["trusted"]["metadata_observed_at"] = json!(NOW - 61);
    let result = report(&stale);
    assert_eq!(result["response_fresh"], false);
    assert_eq!(result["projection_complete"], false);
    assert_eq!(result["rows"][1]["status"], "eligible");
    assert_eq!(result["rows"][1]["reviewed_eligible"], false);
    stale["trusted"]["metadata_observed_at"] = json!(NOW - 60);
    assert_eq!(report(&stale)["projection_complete"], true);
    let mut missing = base.clone();
    missing["poms"][1]["last_modified"] = Value::Null;
    seal(&mut missing);
    let result = report(&missing);
    assert_eq!(result["rows"][1]["status"], "missing_timestamp");
    assert_eq!(result["projection_complete"], false);
    missing["trusted"]["timestamp_required"] = json!(false);
    assert_eq!(report(&missing)["rows"][1]["reviewed_eligible"], true);
}

#[test]
fn mismatched_scopes_and_unreviewed_observations_fail_closed() {
    let base = fixture();
    for edit in [
        ("manifest", "sha256", json!("wrong")),
        (
            "metadata",
            "endpoint",
            json!("https://example.invalid/maven-metadata.xml"),
        ),
        ("metadata", "package", json!("other:fixture")),
        (
            "trusted",
            "base",
            json!("2222222222222222222222222222222222222222"),
        ),
        ("trusted", "pom_observations_sha256", json!("wrong")),
    ] {
        let (a, b, v) = edit;
        let mut input = base.clone();
        input[a][b] = v;
        rejected(&input);
    }
    for index in 0..5 {
        let mut input = base.clone();
        match index {
            0 => {
                input["poms"].as_array_mut().unwrap().swap(0, 1);
            }
            1 => {
                input["poms"][1]["body"] = json!(
                    "<project><groupId>wrong</groupId><artifactId>fixture</artifactId><version>1.0.1</version></project>"
                )
            }
            2 => input["poms"][1]["observed_at"] = json!(NOW + 1),
            3 => {
                input["poms"].as_array_mut().unwrap().pop();
            }
            4 => input["poms"][1]["status"] = json!(503),
            _ => unreachable!(),
        }
        seal(&mut input);
        rejected(&input);
    }
}
