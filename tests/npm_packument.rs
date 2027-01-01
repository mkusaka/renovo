//! Compare actual declaration decisions, exact buffers and fresh observations.
//! The capture uses both full archives and projected selection data;
//! the independent CLI driver also replays both through the Rust planner.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;

use cli::{single, success};
use renovo::{planner, providers, snapshot::Input};
use semver::Version;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/npm-packument.reference.json");
const PATH: &str = "package.json";
const DENO: &str = "deno.json";

fn request(data: &Value, case: &Value) -> Value {
    let manifest: Value = serde_json::from_str(case["manifest"].as_str().unwrap()).unwrap();
    let path = data["package_file"].as_str().unwrap();
    let mut supplied = json!({});
    let mut add = |name: &str| {
        supplied[format!("npm:{name}")] = json!({
            "observed_at":case["now"],
            "query":data["observed"]["catalogs"][name]["query"],
            "body":data["packuments"][name]
        });
    };
    if path == DENO {
        for value in manifest["imports"].as_object().unwrap().values() {
            let spec = value.as_str().unwrap().strip_prefix("npm:").unwrap();
            add(spec.rsplit_once('@').unwrap().0);
        }
    } else {
        assert_eq!(path, PATH);
        for section in ["dependencies", "devDependencies", "optionalDependencies"] {
            if let Some(dependencies) = manifest[section].as_object() {
                for name in dependencies.keys() {
                    add(name);
                }
            }
        }
    }
    json!({
        "files":{(path):case["manifest"],"README.md":"untouched\n"},
        "config":case["config"].to_string(), "time":{"now":case["now"]},
        "releases":{}, "npm_packuments":supplied
    })
}

fn check(q: &Value, row: &Value, remaining: &[Value]) {
    let (path, manager) = if q["files"].get(DENO).is_some() {
        (DENO, "deno")
    } else {
        (PATH, "npm")
    };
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
    assert_eq!(group["checked_files"], json!([path]));
    let [job] = group["jobs"].as_array().unwrap().as_slice() else {
        panic!("expected one manifest job: {group}");
    };
    assert_eq!(job["manager"], manager);
    let updates = job["updates"].as_array().unwrap();
    assert_eq!(updates.len(), remaining.len());
    for source_edit in remaining {
        let index = source_edit["depIndex"].as_u64().unwrap() as usize;
        let original = &row["first"][index];
        let update = updates
            .iter()
            .find(|u| u["dep"]["name"] == original["packageName"])
            .unwrap();
        assert_eq!(update["dep"]["manager"], manager);
        assert_eq!(update["dep"]["file"], path);
        assert_eq!(update["dep"]["datasource"], "npm");
        assert_eq!(update["dep"]["current"], original["currentValue"]);
        assert_eq!(update["next"], row["replan"][index]["currentValue"]);
    }
    let edit = success(&["patch", group["name"].as_str().unwrap()], q);
    assert_eq!(edit, json!({(path):row["after"]}));
}

fn check_cycle(data: &Value, case: &Value, row: &Value) -> usize {
    assert_eq!(case["label"], row["label"]);
    let path = data["package_file"].as_str().unwrap();
    let mut q = request(data, case);
    let edits = row["edits"].as_array().unwrap();
    check(&q, row, edits);
    // Every proper edit prefix should have precisely the unconsumed
    // owners left and still converge to the original final bytes.
    for (i, pair) in edits.windows(2).enumerate() {
        q["files"][path] = pair[0]["after"].clone();
        check(&q, row, &edits[i + 1..]);
    }
    q["files"][path] = row["after"].clone();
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
        2,
        96,
        6,
        2109,
    )
}

fn scoped_data() -> Value {
    projected_data(
        include_bytes!("../fixtures/npm-packument-scoped.reference.json"),
        "4f0099c4475d5aa956ecc261d0f39dbe60add21acaa7325e23b823980a18cac3",
        2,
        48,
        3,
        163,
    )
}

fn projected_data(
    raw: &[u8],
    digest: &str,
    schema: usize,
    requests: usize,
    packages_expected: usize,
    releases_expected: usize,
) -> Value {
    assert_eq!(format!("{:x}", Sha256::digest(raw)), digest);
    let mut data: Value = serde_json::from_slice(raw).unwrap();
    assert_eq!(data["schema"], schema);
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

fn range_data() -> Value {
    projected_data(
        include_bytes!("../fixtures/npm-packument-ranges.reference.json"),
        "185adb7e4b6d194b4b1cbc74d337df921600d87199e6f18e97d279e3f8bd2d8e",
        3,
        92,
        7,
        2126,
    )
}

#[test]
fn unlocked_ranges_preserve_literals_and_all_intermediate_edits() {
    let data = range_data();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (11, 11));
    let mut edits = Vec::new();
    for (case, row) in cases.iter().zip(rows) {
        edits.push(check_cycle(&data, case, row));
    }
    assert_eq!(edits, [0, 1, 0, 0, 1, 6, 2, 0, 6, 1, 1]);
}

fn observed_input(q: &Value) -> Input {
    let mut input: Input = serde_json::from_slice(&serde_json::to_vec(q).unwrap()).unwrap();
    let (policy, _) = planner::prepare_read_only_plan(&input.config, &input.presets).unwrap();
    let path = if input.files.contains_key(DENO) {
        DENO
    } else {
        PATH
    };
    let deps = providers::extract_in_snapshot(path, &input.files).unwrap();
    let (_, node_edits) = policy.with_supplied_releases(&mut input, &deps).unwrap();
    assert!(node_edits.is_none());
    input
}

fn check_resolved_versions(data: &Value) -> usize {
    let path = data["package_file"].as_str().unwrap();
    let mut checked = 0;
    for (case, row) in data["cases"]
        .as_array()
        .unwrap()
        .iter()
        .zip(data["observed"]["rows"].as_array().unwrap())
    {
        let mut q = request(data, case);
        for phase in ["first", "replan"] {
            let input = observed_input(&q);
            let dates = &input.time.as_ref().unwrap().published;
            for owner in row[phase].as_array().unwrap() {
                let key = format!("npm:{}", owner["packageName"].as_str().unwrap());
                let current = owner["current"].as_str().unwrap();
                // The production filter retains current and strictly newer
                // admitted releases. Compare by SemVer, not lexical order.
                let first = input.releases[&key]
                    .iter()
                    .map(|label| Version::parse(label).unwrap())
                    .min()
                    .unwrap();
                assert_eq!(first.to_string(), current, "{phase}: {key}");
                assert!(dates[&key].contains_key(current));
                if key == "npm:typescript" {
                    assert!(!dates[&key].contains_key("3.0.0"));
                    assert_eq!(dates[&key]["3.0.1"], 1_532_967_674);
                }
                checked += 1;
            }
            q["files"][path] = row["after"].clone();
        }
    }
    checked
}

#[test]
fn both_passes_bind_the_resolved_release_not_a_presumed_published_floor() {
    assert_eq!(check_resolved_versions(&range_data()), 46);
}

#[test]
fn different_raw_age_decisions_can_render_the_same_webpack_requirement() {
    // Both original requests change ~3.7.0 to ~3.8.0. Isolate 3.8.1
    // with a native-only policy so its later eligibility is observable.
    let data = range_data();
    for (label, ready) in [("same-text-before", false), ("same-text-after", true)] {
        let mut q = scenario(&data, label);
        let input = observed_input(&q);
        let clock = input.time.as_ref().unwrap();
        let dates = &clock.published["npm:webpack"];
        assert_eq!(dates["3.8.0"], 1_508_231_778);
        assert_eq!(dates["3.8.1"], 1_508_253_757);
        let mut config: Value = serde_json::from_str(q["config"].as_str().unwrap()).unwrap();
        config["allowedVersions"] = ">=3.8.1".into();
        q["config"] = config.to_string().into();
        if ready {
            assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "~3.8.0");
        } else {
            let plan = success(&["plan"], &q);
            assert_eq!(plan["groups"], json!([]));
            assert_eq!(plan["warnings"], json!([]));
        }
    }
}

fn optional_data() -> Value {
    projected_data(
        include_bytes!("../fixtures/npm-packument-optional.reference.json"),
        "f8dc40666e0d2d5bfbfa8eac21d1297a813334aacac28efa42c61851cc037813",
        3,
        64,
        3,
        163,
    )
}

#[test]
fn optional_declarations_preserve_scripts_and_layout_at_every_edit() {
    let data = optional_data();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (8, 8));
    let mut edits = Vec::new();
    for (case, row) in cases.iter().zip(rows) {
        edits.push(check_cycle(&data, case, row));
    }
    assert_eq!(edits, [1, 2, 3, 1, 0, 3, 3, 1]);
    assert_eq!(check_resolved_versions(&data), 32);
}

#[test]
fn optional_dep_type_rule_preserves_only_the_disabled_dependency() {
    // This native policy composes with the supplied data. In the saved
    // source sequence the optional edit was last, despite file order.
    let data = optional_data();
    let mut q = scenario(&data, "optional-reversed");
    let row = data["observed"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["label"] == "optional-reversed")
        .unwrap();
    let mut config: Value = serde_json::from_str(q["config"].as_str().unwrap()).unwrap();
    config["packageRules"] = json!([{
        "matchDepTypes":["optionalDependencies"], "enabled":false
    }]);
    q["config"] = config.to_string().into();
    let plan = success(&["plan"], &q);
    assert_eq!(plan["warnings"], json!([]));
    let [group] = plan["groups"].as_array().unwrap().as_slice() else {
        panic!("expected one group with both non-optional owners: {plan}");
    };
    assert_eq!(group["jobs"].as_array().unwrap().len(), 1);
    assert_eq!(group["jobs"][0]["updates"].as_array().unwrap().len(), 2);
    let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
    assert_eq!(patch, json!({(PATH):row["edits"][1]["after"]}));
    q["files"][PATH] = patch[PATH].clone();
    check(&q, row, &[]);
}

fn deno_data() -> Value {
    projected_data(
        include_bytes!("../fixtures/npm-packument-deno.reference.json"),
        "ed8026f77d0e37b3084df1eb15c591ef614655125f5b097df95fdcabac9bb5fd",
        3,
        48,
        3,
        163,
    )
}

#[test]
fn deno_imports_retain_every_alias_and_use_the_real_npm_name() {
    let data = deno_data();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (8, 8));
    let mut edits = Vec::new();
    for (case, row) in cases.iter().zip(rows) {
        edits.push(check_cycle(&data, case, row));
    }
    assert_eq!(edits, [1, 0, 1, 2, 3, 1, 0, 1]);
    assert_eq!(check_resolved_versions(&data), 24);
}

#[test]
fn deno_age_and_import_policies_apply_to_the_supplied_archive() {
    // Reuse the later file as the expected output for a zero buffer
    // one second earlier. These are native-only policy overrides.
    let data = deno_data();
    let mut q = scenario(&data, "deno-before");
    let later = data["observed"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["label"] == "deno-after")
        .unwrap();
    let mut config: Value = serde_json::from_str(q["config"].as_str().unwrap()).unwrap();
    config["minimumReleaseAgeBuffer"] = "0 seconds".into();
    q["config"] = config.to_string().into();
    check(&q, later, later["edits"].as_array().unwrap());
    config["packageRules"] = json!([{"matchDepTypes":["imports"], "enabled":false}]);
    q["config"] = config.to_string().into();
    check(&q, later, &[]);
}
