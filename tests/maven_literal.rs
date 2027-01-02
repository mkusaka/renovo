//! Exact pinned ordinary Maven source observations, not a runtime/solver.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;
use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/maven-literal.reference.json");

fn digest(body: &str) -> String {
    format!("{:x}", Sha256::digest(body.as_bytes()))
}

fn input(case: &Value, body: &str) -> Value {
    let mut request = case["request"].clone();
    request["manifest"]["body"] = json!(body);
    request["manifest"]["sha256"] = json!(digest(body));
    request["trusted"]["manifest_sha256"] = request["manifest"]["sha256"].clone();
    let t = &request["trusted"];
    let config = json!({"versioning":"maven", "separateMajorMinor":false,
        "minimumReleaseAge":format!("{} seconds", t["minimum_release_age_seconds"]),
        "minimumReleaseAgeBuffer":format!("{} seconds", t["minimum_release_age_buffer_seconds"]),
        "minimumReleaseAgeBehaviour":"timestamp-required"});
    json!({"files":{"pom.xml":body},"config":config.to_string(),"releases":{},
        "time":{"now":t["now"]},"maven_literal":request})
}

fn no_ready(q: &Value, label: &str) {
    let plan = success(&["plan"], q);
    assert_eq!(plan["dependencies"], 1);
    assert_eq!(plan["groups"], json!([]), "{label}");
    let expected = if label == "missing-required" {
        json!(["maven:org.example:fixture: missing release timestamp"])
    } else {
        json!([])
    };
    assert_eq!(plan["warnings"], expected, "{label}");
}

#[test]
fn twelve_pinned_maven_observations_match_ordinary_literal_and_fresh_replan() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "a67fe4e33c54423cc2bb95f3785272da6f6ac0890992cba235a75d90f6b2b060"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (12, 12));
    let mut edits = 0;
    for (case, row) in cases.iter().zip(rows) {
        let label = case["label"].as_str().unwrap();
        assert_eq!(row["label"], label);
        let before = case["request"]["manifest"]["body"].as_str().unwrap();
        let after = row["after"].as_str().unwrap();
        let q = input(case, before);
        if before == after {
            no_ready(&q, label);
        } else {
            let group = single(&q);
            assert_eq!(group["checked_files"], json!(["pom.xml"]));
            let job = &group["jobs"][0];
            assert_eq!(job["manager"], "maven");
            let update = &job["updates"][0];
            assert_eq!(
                update["dep"],
                json!({"file":"pom.xml","manager":"maven","datasource":"maven",
                "name":"org.example:fixture","current":case["current"]})
            );
            assert_eq!(update["next"], row["fresh"]["currentValue"]);
            let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
            assert_eq!(patch, json!({"pom.xml":after}));
            edits += 1;
        }
        no_ready(&input(case, after), label);
    }
    assert_eq!(edits, 7);
}
