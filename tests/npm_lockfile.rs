use renovo::lockfile::validate_request;
use serde_json::{Value, json};

fn request() -> Value {
    let integrity = format!("sha512-{}==", "A".repeat(86));
    let lock = |version: &str| {
        json!({
        "lockfileVersion":3,
        "packages":{
            "":{"devDependencies":{"demo":version}},
            "node_modules/demo":{
                "version":version, "resolved":format!("https://example.invalid/demo-{version}.tgz"), "integrity":integrity, "dev":true
            }
        }
    }).to_string()
    };
    json!({
        "file":"web/package.json",
        "original_manifest":r#"{"devDependencies":{"demo":"1.0.0"}}"#,
        "original_lock":lock("1.0.0"),
        "candidate_lock":lock("1.0.1"),
        "trusted":[{"package":"demo","version":"1.0.1","resolved":"https://example.invalid/demo-1.0.1.tgz","integrity":integrity}]
    })
}

fn check(value: Value) -> Result<Value, String> {
    validate_request(&serde_json::to_vec(&value).unwrap())
}

#[test]
fn validates_against_reconstructed_target_without_echoing_content() {
    assert_eq!(
        check(request()).unwrap(),
        json!({"schema":1,"verified":true,"updates":1})
    );
}

#[test]
fn rejects_unrelated_files_unknown_fields_and_missing_grants() {
    for path in ["../package.json", "web/Gemfile", ".git/package.json"] {
        let mut input = request();
        input["file"] = path.into();
        assert!(check(input).is_err());
    }
    let mut input = request();
    input["trusted"] = json!([]);
    assert!(check(input).is_err());
    let mut input = request();
    input["edited_manifest"] = "worker supplied input".into();
    assert!(check(input).is_err());
}

#[test]
fn rejects_worker_changes_outside_the_plan() {
    let mut input = request();
    let mut lock: Value = serde_json::from_str(input["candidate_lock"].as_str().unwrap()).unwrap();
    lock["packages"]["node_modules/demo"]["dev"] = false.into();
    input["candidate_lock"] = lock.to_string().into();
    assert!(check(input).is_err());
}
