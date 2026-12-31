//! Page completeness must not widen the broker's one-page authorization.
use renovo::{planner, providers, registry};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::Write,
    process::{Command, Stdio},
};

const PACKAGE: &str = "quay.io/team/fixture";

fn page(number: usize, additional: bool, tags: &[&str]) -> Value {
    json!({
        "request_page":number, "package":PACKAGE,
        "response":{
            "page":number, "has_additional":additional,
            "tags":tags.iter().map(|name|json!({"name":name})).collect::<Vec<_>>()
        }
    })
}

fn request(pages: Vec<Value>) -> Value {
    json!({"schema":1,"package":PACKAGE,"pages":pages})
}

fn releases(input: &Value) -> Result<Vec<String>, String> {
    registry::planning_quay_pages(PACKAGE, &serde_json::to_vec(input).unwrap())
}

#[test]
fn complete_pages_keep_last_observed_tag_and_replan_without_changes() -> Result<(), String> {
    let catalog = request(vec![
        page(1, true, &["1.3", "v1.3"]),
        page(2, true, &["1.3"]),
        page(3, false, &[]),
    ]);
    assert_eq!(releases(&catalog)?, ["v1.3", "1.3"]);
    let source = format!("FROM {PACKAGE}:1.2\n");
    let deps = providers::extract("Dockerfile", &source)?;
    let versions = BTreeMap::from([(format!("docker:{PACKAGE}"), releases(&catalog)?)]);
    let cfg = "{versioning:'docker',separateMajorMinor:false}";
    let groups = planner::plan(cfg, &deps, &versions)?;
    let update = &groups[0].updates[0];
    assert_eq!(update.next, "1.3");
    let edited = providers::edit(&source, update)?;
    let after = providers::extract("Dockerfile", &edited)?;
    assert!(planner::plan(cfg, &after, &versions)?.is_empty());

    let empty = request(vec![page(1, false, &[])]);
    assert!(releases(&empty)?.is_empty());
    Ok(())
}

#[test]
fn inconsistent_page_number_identity_and_completion_are_rejected() {
    let valid = request(vec![page(1, true, &["1.3"]), page(2, false, &["1.4"])]);
    for (pointer, replacement) in [
        ("/schema", json!(2)),
        ("/package", json!("quay.io/team/different")),
        ("/pages/0/package", json!("quay.io/team/different")),
        ("/pages/1/request_page", json!(1)),
        ("/pages/1/response/page", json!(3)),
        ("/pages/1/response/page", Value::Null),
        ("/pages/0/response/has_additional", json!(false)),
        ("/pages/1/response/has_additional", json!(true)),
        ("/pages/0/response/tags", json!([])),
        ("/pages/1/response/tags/0/name", json!("bad\nname")),
        ("/pages/1/response/tags/0/name", json!(false)),
        ("/pages/1/response/tags", json!(["1.4"])),
    ] {
        let mut bad = valid.clone();
        *bad.pointer_mut(pointer).unwrap() = replacement;
        assert!(releases(&bad).is_err(), "{pointer}");
    }
    for pages in [
        vec![],
        vec![page(1, true, &["1.2"])],
        vec![page(1, false, &["1.2"; 101])],
        (1..=129).map(|n| page(n, n < 129, &["1.2"])).collect(),
    ] {
        assert!(releases(&request(pages)).is_err());
    }
    for package in [
        "team/fixture",
        "quay.io:443/team/fixture",
        "quay.io/../fixture",
        "quay.io/team/extra/path",
    ] {
        assert!(
            registry::planning_quay_pages(package, &serde_json::to_vec(&valid).unwrap()).is_err()
        );
    }
}

#[test]
fn optional_response_page_may_be_absent_but_duplicate_keys_never_pass() -> Result<(), String> {
    let mut valid = request(vec![page(1, true, &["1.3"]), page(2, false, &[])]);
    for entry in valid["pages"].as_array_mut().unwrap() {
        entry["response"].as_object_mut().unwrap().remove("page");
    }
    assert_eq!(releases(&valid)?, ["1.3"]);
    let raw = serde_json::to_string(&valid).unwrap();
    let invalid = raw.replace(
        "\"name\":\"1.3\"",
        "\"name\":\"bad\",\"n\\u0061me\":\"1.3\"",
    );
    assert_ne!(invalid, raw);
    assert!(registry::planning_quay_pages(PACKAGE, invalid.as_bytes()).is_err());
    let array = r#"{"schema":1,"package":"quay.io/team/fixture","pages":[[1,"quay.io/team/fixture",{"page":1,"has_additional":false,"tags":[]}]]}"#;
    assert!(registry::planning_quay_pages(PACKAGE, array.as_bytes()).is_err());
    Ok(())
}

#[test]
fn cli_never_emits_partial_catalog_on_missing_page() {
    for (input, expected) in [
        (
            request(vec![page(1, true, &["1.3"]), page(2, false, &["1.4"])]),
            Some(["1.3", "1.4"]),
        ),
        (request(vec![page(1, true, &["1.3"])]), None),
    ] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .env_clear()
            .args(["releases-quay-catalog", PACKAGE])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        cmd.stdin
            .take()
            .unwrap()
            .write_all(&serde_json::to_vec(&input).unwrap())
            .unwrap();
        let result = cmd.wait_with_output().unwrap();
        if let Some(names) = expected {
            assert!(result.status.success() && result.stderr.is_empty());
            assert_eq!(
                serde_json::from_slice::<Vec<String>>(&result.stdout).unwrap(),
                names
            );
        } else {
            assert!(!result.status.success() && result.stdout.is_empty());
            assert_eq!(result.stderr, b"renovo: invalid metadata\n");
        }
    }
}
