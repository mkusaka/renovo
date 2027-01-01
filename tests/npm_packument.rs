//! Compare the actual pin decisions, exact buffers and fresh observations.
//! The capture uses both full archives and projected selection data;
//! the independent CLI driver also replays both through the Rust planner.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;

use cli::{single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/npm-packument.reference.json");
const PATH: &str = "package.json";

fn request(data: &Value, case: &Value) -> Value {
    let manifest: Value = serde_json::from_str(case["manifest"].as_str().unwrap()).unwrap();
    let mut supplied = json!({});
    for section in ["dependencies", "devDependencies"] {
        if let Some(dependencies) = manifest[section].as_object() {
            for name in dependencies.keys() {
                supplied[format!("npm:{name}")] = json!({
                    "observed_at":case["now"],
                    "query":data["observed"]["catalogs"][name]["query"],
                    "body":data["packuments"][name]
                });
            }
        }
    }
    json!({
        "files":{(PATH):case["manifest"],"README.md":"untouched\n"},
        "config":case["config"].to_string(), "time":{"now":case["now"]},
        "releases":{}, "npm_packuments":supplied
    })
}

fn check(q: &Value, row: &Value, remaining: &[Value]) {
    let plan = success(&["plan"], q);
    assert_eq!(plan["dependencies"], row["first"].as_array().unwrap().len());
    assert_eq!(plan["warnings"], json!([]));
    if remaining.is_empty() {
        assert_eq!(plan["groups"], json!([]));
        return;
    }
    let [group] = plan["groups"].as_array().unwrap().as_slice() else {
        panic!("expected a single ready group: {plan}");
    };
    assert_eq!(group["checked_files"], json!([PATH]));
    let [job] = group["jobs"].as_array().unwrap().as_slice() else {
        panic!("expected one manifest job: {group}");
    };
    assert_eq!(job["manager"], "npm");
    let updates = job["updates"].as_array().unwrap();
    assert_eq!(updates.len(), remaining.len());
    for source_edit in remaining {
        let index = source_edit["depIndex"].as_u64().unwrap() as usize;
        let original = &row["first"][index];
        let update = updates
            .iter()
            .find(|u| u["dep"]["name"] == original["packageName"])
            .unwrap();
        assert_eq!(update["dep"]["manager"], "npm");
        assert_eq!(update["dep"]["file"], PATH);
        assert_eq!(update["dep"]["datasource"], "npm");
        assert_eq!(update["dep"]["current"], original["current"]);
        assert_eq!(update["next"], row["replan"][index]["current"]);
    }
    let edit = success(&["patch", group["name"].as_str().unwrap()], q);
    assert_eq!(edit, json!({(PATH):row["after"]}));
}

fn check_cycle(data: &Value, case: &Value, row: &Value) -> usize {
    assert_eq!(case["label"], row["label"]);
    let mut q = request(data, case);
    let edits = row["edits"].as_array().unwrap();
    check(&q, row, edits);
    // Every proper edit prefix should have precisely the unconsumed
    // owners left and still converge to the original final bytes.
    for (i, pair) in edits.windows(2).enumerate() {
        q["files"][PATH] = pair[0]["after"].clone();
        check(&q, row, &edits[i + 1..]);
    }
    q["files"][PATH] = row["after"].clone();
    check(&q, row, &[]);
    edits.len()
}

#[test]
fn exact_packuments_match_pinned_latest_deprecation_and_millisecond_age() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "3ad8895cf10b966b2979bcc30c0d5bc4266b99b5e6a0f83934d90fabe39b0df7"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (9, 9));
    assert_eq!(data["observed"]["requests"], 44);
    let mut distribution = [0; 3];
    for (case, row) in cases.iter().zip(rows) {
        distribution[check_cycle(&data, case, row)] += 1;
    }
    assert_eq!(distribution, [2, 6, 1]);
}

fn scenario(data: &Value, label: &str) -> Value {
    let case = data["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["label"] == label)
        .unwrap();
    request(data, case)
}

#[test]
fn an_explicit_zero_buffer_takes_precedence_over_the_observed_default() {
    // Native composition on the same archived body, not a new source case.
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let mut q = scenario(&data, "age-before");
    let mut config: Value = serde_json::from_str(q["config"].as_str().unwrap()).unwrap();
    config["minimumReleaseAgeBuffer"] = "0 seconds".into();
    q["config"] = config.to_string().into();
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "1.16.0");
}

#[test]
fn a_normal_package_rule_can_keep_a_ready_sibling_unchanged() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let mut q = scenario(&data, "combined-age");
    let mut config: Value = serde_json::from_str(q["config"].as_str().unwrap()).unwrap();
    config["packageRules"] = json!([{"matchPackageNames":["q"],"enabled":false}]);
    q["config"] = config.to_string().into();
    let group = single(&q);
    let update = &group["jobs"][0]["updates"][0];
    assert_eq!(update["dep"]["name"], "coffeelint");
    assert_eq!(update["next"], "1.15.0");
    let expected = q["files"][PATH]
        .as_str()
        .unwrap()
        .replace("1.14.2", "1.15.0");
    let edit = success(&["patch", group["name"].as_str().unwrap()], &q);
    assert_eq!(edit, json!({(PATH):expected}));
    q["files"][PATH] = edit[PATH].clone();
    let fresh = success(&["plan"], &q);
    assert_eq!(fresh["groups"], json!([]));
    assert_eq!(fresh["warnings"], json!([]));
}

fn wider_data() -> Value {
    projected_data(
        include_bytes!("../fixtures/npm-packument-owners.reference.json"),
        "e3e74c1426cf334f517db807e12244c41cef84093ec5fb9b12444b9c987c6f96",
        96,
        6,
        2109,
    )
}

fn scoped_data() -> Value {
    projected_data(
        include_bytes!("../fixtures/npm-packument-scoped.reference.json"),
        "4f0099c4475d5aa956ecc261d0f39dbe60add21acaa7325e23b823980a18cac3",
        48,
        3,
        163,
    )
}

fn projected_data(
    raw: &[u8],
    digest: &str,
    requests: usize,
    packages_expected: usize,
    releases_expected: usize,
) -> Value {
    assert_eq!(format!("{:x}", Sha256::digest(raw)), digest);
    let mut data: Value = serde_json::from_slice(raw).unwrap();
    assert_eq!(data["schema"], 2);
    assert_eq!(
        data["previous_sha256"],
        format!("{:x}", Sha256::digest(SOURCE))
    );
    assert_eq!(data["observed"]["requests"], requests);
    let catalogs = data["observed"]["catalogs"].as_object().unwrap();
    assert_eq!(catalogs.len(), packages_expected);
    let mut packages = json!({});
    let mut count = 0;
    for (name, observation) in catalogs {
        let raw = &observation["raw"];
        let mut versions = json!({});
        let mut times = json!({});
        for release in raw["releases"].as_array().unwrap() {
            let version = release["version"].as_str().unwrap();
            let notice = &data["deprecation_notices"][name][version];
            assert_eq!(
                notice.is_string(),
                release["deprecated"].as_bool().unwrap_or(false)
            );
            assert!(versions.get(version).is_none());
            let mut item = json!({"name": name, "version": version});
            if notice.is_string() {
                item["deprecated"] = notice.clone();
            }
            versions[version] = item;
            times[version] = release["published"].clone();
            count += 1;
        }
        packages[name] = json!({
            "name":name, "dist-tags":raw["tags"], "versions":versions, "time":times
        });
    }
    assert_eq!(count, releases_expected);
    data["packuments"] = packages;
    data
}

#[test]
fn wider_packuments_match_all_source_buffers_and_fresh_scans() {
    let data = wider_data();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (5, 5));
    let mut widths = Vec::new();
    let mut edits = Vec::new();
    for (case, row) in cases.iter().zip(rows) {
        widths.push(row["first"].as_array().unwrap().len());
        edits.push(check_cycle(&data, case, row));
    }
    assert_eq!(widths, [3, 4, 5, 6, 6]);
    assert_eq!(edits, [2, 4, 3, 6, 0]);
}

#[test]
fn ordinary_rules_can_leave_all_three_dev_dependencies_untouched() {
    // Native policy composition on the same six archives. These three
    // disabled updates are the final three source edits, not a new oracle.
    let data = wider_data();
    let mut q = scenario(&data, "six-age");
    let row = data["observed"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["label"] == "six-age")
        .unwrap();
    let mut config: Value = serde_json::from_str(q["config"].as_str().unwrap()).unwrap();
    config["packageRules"] = json!([{
        "matchPackageNames":["typescript", "webpack", "coffeelint"], "enabled":false
    }]);
    q["config"] = config.to_string().into();
    let plan = success(&["plan"], &q);
    assert_eq!(plan["warnings"], json!([]));
    let [group] = plan["groups"].as_array().unwrap().as_slice() else {
        panic!("expected one group with only production dependencies: {plan}");
    };
    assert_eq!(group["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(group["jobs"][0]["updates"].as_array().unwrap().len(), 3);
    let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
    assert_eq!(patch, json!({(PATH):row["edits"][2]["after"]}));
    q["files"][PATH] = patch[PATH].clone();
    check(&q, row, &[]);
}

#[test]
fn scoped_owner_keeps_its_name_across_lookup_edit_and_fresh_scan() {
    let data = scoped_data();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (7, 7));
    let query = &data["observed"]["catalogs"]["@types/helmet"]["query"];
    assert_eq!(query["packageName"], "@types/helmet");
    assert_eq!(query["url"], "https://registry.npmjs.org/@types%2Fhelmet");
    let mut edits = Vec::new();
    for (case, row) in cases.iter().zip(rows) {
        edits.push(check_cycle(&data, case, row));
    }
    assert_eq!(edits, [1, 0, 3, 1, 0, 0, 1]);
}

#[test]
fn scoped_package_rule_matches_the_literal_name_without_hiding_siblings() {
    // Native policy composition, separate from the original worker.
    let data = scoped_data();
    let mut q = scenario(&data, "scope-age");
    let mut config: Value = serde_json::from_str(q["config"].as_str().unwrap()).unwrap();
    config["packageRules"] = json!([{"matchPackageNames":["@types/helmet"], "enabled":false}]);
    q["config"] = config.to_string().into();
    let expected = q["files"][PATH]
        .as_str()
        .unwrap()
        .replace("1.4.0", "1.4.1")
        .replace("1.15.1", "1.16.0");
    let plan = success(&["plan"], &q);
    assert_eq!(plan["warnings"], json!([]));
    let [group] = plan["groups"].as_array().unwrap().as_slice() else {
        panic!("expected one group with two unscoped siblings: {plan}");
    };
    assert_eq!(group["jobs"].as_array().unwrap().len(), 1);
    let updates = group["jobs"][0]["updates"].as_array().unwrap();
    assert_eq!(updates.len(), 2);
    assert!(updates.iter().all(|u| u["dep"]["name"] != "@types/helmet"));
    let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
    assert_eq!(patch, json!({(PATH):expected}));
    q["files"][PATH] = patch[PATH].clone();
    let fresh = success(&["plan"], &q);
    assert_eq!(fresh["groups"], json!([]));
    assert_eq!(fresh["warnings"], json!([]));
}
