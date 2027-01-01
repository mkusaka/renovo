//! Compare actual declaration decisions, exact buffers and fresh observations.
//! The capture uses both full archives and projected selection data;
//! the independent CLI driver also replays both through the Rust planner.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;
#[path = "support/ordinary_selector.rs"]
mod selector;

use cli::{single, success};
use renovo::{planner, providers, snapshot::Input};
use semver::Version;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const SOURCE: &[u8] = include_bytes!("../fixtures/npm-packument.reference.json");
const PATH: &str = "package.json";
const DENO: &str = "deno.json";

fn request(data: &Value, case: &Value) -> Value {
    let manifest: Value = serde_json::from_str(case["manifest"].as_str().unwrap()).unwrap();
    let path = case
        .get("packageFile")
        .unwrap_or(&data["package_file"])
        .as_str()
        .unwrap();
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
        assert_eq!(path.rsplit('/').next(), Some(PATH));
        for section in ["dependencies", "devDependencies", "optionalDependencies"] {
            if let Some(dependencies) = manifest[section].as_object() {
                for (local, spec) in dependencies {
                    let spec = spec.as_str().unwrap();
                    let name = match spec.strip_prefix("npm:") {
                        Some(target) => target.rsplit_once('@').unwrap().0,
                        None => local.as_str(),
                    };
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

fn alias_data() -> Value {
    projected_data(
        include_bytes!("../fixtures/npm-packument-aliases.reference.json"),
        "b5428e261fcba7ef0b1a5cda6f324e8e63d7e5d98e9b164e0b4d6c1b8960c36e",
        3,
        64,
        3,
        163,
    )
}

#[test]
fn exact_aliases_match_both_source_identities_at_every_edit() {
    let data = alias_data();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (12, 12));
    let mut edits = Vec::new();
    for (case, row) in cases.iter().zip(rows) {
        let body: Value = serde_json::from_str(case["manifest"].as_str().unwrap()).unwrap();
        for owner in row["first"].as_array().unwrap() {
            let section = owner["depType"].as_str().unwrap();
            let local = owner["depName"].as_str().unwrap();
            let package = owner["packageName"].as_str().unwrap();
            let pin = owner["currentValue"].as_str().unwrap();
            assert_eq!(owner["npmPackageAlias"], local != package);
            if local == package {
                assert_eq!(body[section][local], pin);
            } else {
                assert_eq!(body[section][local], format!("npm:{package}@{pin}"));
            }
        }
        edits.push(check_cycle(&data, case, row));
    }
    assert_eq!(edits, [1, 0, 1, 1, 1, 2, 3, 0, 0, 1, 0, 1]);
    assert_eq!(check_resolved_versions(&data), 32);
}

#[test]
fn a_local_rule_can_hold_only_the_scoped_optional_alias() {
    // Native composition: retaining the optional alias should yield the
    // second reference buffer, not the three-owner final buffer.
    let data = alias_data();
    let label = "alias-all-sections";
    let mut q = scenario(&data, label);
    let row = data["observed"]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["label"] == label)
        .unwrap();
    let mut config: Value = serde_json::from_str(q["config"].as_str().unwrap()).unwrap();
    config["packageRules"] = json!([{
        "matchDepNames":["@demo/types"],
        "matchPackageNames":["@types/helmet"],
        "matchDepTypes":["optionalDependencies"],
        "enabled":false
    }]);
    q["config"] = config.to_string().into();
    let plan = success(&["plan"], &q);
    let [group] = plan["groups"].as_array().unwrap().as_slice() else {
        panic!("expected one group with the other aliases: {plan}");
    };
    assert_eq!(plan["warnings"], json!([]));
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

fn multi_data() -> Value {
    projected_data(
        include_bytes!("../fixtures/npm-packument-multi.reference.json"),
        "089eaaf7586881a3d0757d12f9c30bc05a7efe28aedc79eb6b077ad1218a07cb",
        4,
        96,
        3,
        163,
    )
}

fn independent_request(data: &Value, snapshot: &Value) -> Value {
    let mut files = snapshot["files"].as_array().unwrap().iter().map(|label| {
        let case = data["cases"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["label"] == *label)
            .unwrap();
        request(data, case)
    });
    let mut q = files.next().unwrap();
    for file in files {
        assert_eq!(q["config"], file["config"]);
        assert_eq!(q["time"], file["time"]);
        for field in ["files", "npm_packuments"] {
            for (key, value) in file[field].as_object().unwrap() {
                if let Some(existing) = q[field].get(key) {
                    assert_eq!(existing, value);
                } else {
                    q[field][key] = value.clone();
                }
            }
        }
    }
    q
}

fn independent_check(q: &Value, owners: usize, remaining: &[(&Value, &Value)]) {
    let plan = success(&["plan"], q);
    assert_eq!(plan["dependencies"], owners);
    assert_eq!(plan["warnings"], json!([]));
    if remaining.is_empty() {
        assert_eq!(plan["groups"], json!([]));
        return;
    }
    let [group] = plan["groups"].as_array().unwrap().as_slice() else {
        panic!("expected one npm group: {plan}");
    };
    let mut patch = json!({});
    let mut jobs = BTreeMap::<_, BTreeMap<_, _>>::new();
    for (row, edit) in remaining {
        let index = edit["depIndex"].as_u64().unwrap() as usize;
        let dep = &row["first"][index];
        let path = dep["packageFile"].as_str().unwrap();
        let workspace = path.rsplit_once('/').map_or(".", |(dir, _)| dir);
        let name = dep["packageName"].as_str().unwrap();
        let updates = jobs.entry(workspace).or_default();
        assert!(
            updates
                .insert(
                    name,
                    json!({
                        "dep":{"manager":"npm", "datasource":"npm", "file":path,
                               "name":name, "current":dep["currentValue"]},
                        "next":row["replan"][index]["currentValue"],
                    })
                )
                .is_none()
        );
        patch[path] = row["after"].clone();
    }
    let expected: Vec<_> = jobs
        .into_iter()
        .map(|(workspace, updates)| {
            json!({"manager":"npm","workspace":workspace,
            "updates":updates.into_values().collect::<Vec<_>>()})
        })
        .collect();
    assert_eq!(group["jobs"], json!(expected));
    let mut changed: Vec<_> = patch.as_object().unwrap().keys().collect();
    changed.sort_unstable();
    assert_eq!(group["checked_files"], json!(changed));
    assert_eq!(
        success(&["patch", group["name"].as_str().unwrap()], q),
        patch
    );
}

#[test]
fn independent_files_resolve_the_same_name_per_current_at_every_edit_prefix() {
    let data = multi_data();
    let mut edit_counts = Vec::new();
    let mut pin_count = 0;
    for snapshot in data["snapshots"].as_array().unwrap() {
        let mut q = independent_request(&data, snapshot);
        let mut edits = Vec::new();
        let mut owners = 0;
        for label in snapshot["files"].as_array().unwrap() {
            let row = data["observed"]["rows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["label"] == *label)
                .unwrap();
            owners += row["first"].as_array().unwrap().len();
            edits.extend(
                row["edits"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|edit| (row, edit)),
            );
        }
        for (i, (row, edit)) in edits.iter().enumerate() {
            independent_check(&q, owners, &edits[i..]);
            let path = row["first"][0]["packageFile"].as_str().unwrap();
            q["files"][path] = edit["after"].clone();
        }
        independent_check(&q, owners, &[]);
        pin_count += owners;
        edit_counts.push(edits.len());
    }
    assert_eq!(pin_count, 24);
    assert_eq!(edit_counts, [2, 2, 1, 2, 2, 2, 3, 4, 0]);
}

#[test]
fn disabling_one_manifest_keeps_the_other_owner_of_the_same_name() {
    let data = multi_data();
    let mut q = independent_request(&data, &data["snapshots"][0]);
    assert_eq!(q["npm_packuments"].as_object().unwrap().len(), 1);
    let mut config: Value = serde_json::from_str(q["config"].as_str().unwrap()).unwrap();
    config["packageRules"] = json!([{"matchFileNames":["tools/**"],"enabled":false}]);
    q["config"] = config.to_string().into();
    let root = &data["observed"]["rows"][0];
    independent_check(&q, 2, &[(root, &root["edits"][0])]);
    q["files"][PATH] = root["after"].clone();
    independent_check(&q, 2, &[]);
}

const UNSUPPORTED_OBSERVATION: &str = "unsupported npm packument snapshot";

fn config(q: &Value) -> Value {
    serde_json::from_str(q["config"].as_str().unwrap()).unwrap()
}

fn with_manifest(q: &Value, file: &str, edit: impl FnOnce(&mut Value)) -> Value {
    let mut request = q.clone();
    let mut manifest: Value = serde_json::from_str(q["files"][file].as_str().unwrap()).unwrap();
    edit(&mut manifest);
    request["files"][file] = manifest.to_string().into();
    request
}

#[test]
fn supplied_npm_pages_are_not_locks_or_a_workspace_resolver() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let base = scenario(&data, "below-latest");
    let ready = single(&base);
    for (file, content) in [
        (
            "package-lock.json",
            r#"{"name":"demo","lockfileVersion":3,"packages":{}}"#,
        ),
        ("pnpm-workspace.yaml", "packages:\n  - 'packages/*'\n"),
        ("tools/package.json", r#"{"name":"tools","private":true}"#),
    ] {
        let mut q = base.clone();
        q["files"][file] = content.into();
        selector::held(&q, &ready, UNSUPPORTED_OBSERVATION);
    }
    let peer = with_manifest(&base, PATH, |m| {
        m["peerDependencies"] = json!({"react":"^18.0.0"})
    });
    selector::held(&peer, &ready, UNSUPPORTED_OBSERVATION);
    let repeated = with_manifest(&base, PATH, |m| m["devDependencies"] = json!({"q":"1.4.0"}));
    selector::held(&repeated, &ready, UNSUPPORTED_OBSERVATION);
}

#[test]
fn missing_sibling_metadata_does_not_yield_a_partial_same_manifest_edit() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let base = scenario(&data, "combined-age");
    let plan = success(&["plan"], &base);
    let ready = &plan["groups"][0];
    assert_eq!(ready["jobs"][0]["updates"].as_array().unwrap().len(), 2);
    let mut missing = base.clone();
    assert!(
        missing["npm_packuments"]
            .as_object_mut()
            .unwrap()
            .remove("npm:q")
            .is_some()
    );
    selector::held(&missing, ready, UNSUPPORTED_OBSERVATION);

    let mut undated = base.clone();
    let time = &mut undated["npm_packuments"]["npm:q"]["body"]["time"];
    assert!(time.as_object_mut().unwrap().remove("1.4.1").is_some());
    selector::held(&undated, ready, UNSUPPORTED_OBSERVATION);

    let mut discontinued = base.clone();
    discontinued["npm_packuments"]["npm:q"]["body"]["versions"]["1.4.1"]["deprecated"] =
        json!("Package discontinued in this local test");
    selector::held(&discontinued, ready, UNSUPPORTED_OBSERVATION);
    let mut legacy = base.clone();
    legacy["releases"]["npm:q"] = json!(["1.4.0", "1.4.1"]);
    selector::held(&legacy, ready, UNSUPPORTED_OBSERVATION);
}

#[test]
fn aliases_and_ranges_are_root_scoped_even_in_a_tree_of_independent_manifests() {
    for base in [
        scenario(&alias_data(), "alias-direct"),
        scenario(&range_data(), "tilde-cross"),
    ] {
        let ready = single(&base);
        let mut moved = base.clone();
        let files = moved["files"].as_object_mut().unwrap();
        let original = files.remove(PATH).unwrap();
        files.insert("tools/package.json".into(), original);
        selector::held(&moved, &ready, UNSUPPORTED_OBSERVATION);
    }
}

#[test]
fn supplied_ranges_preserve_replace_but_do_not_guess_pin_or_bump_policy() {
    let base = scenario(&range_data(), "tilde-cross");
    let ready = single(&base);
    let mut q = base.clone();
    let mut policy = config(&base);
    policy["rangeStrategy"] = "replace".into();
    q["config"] = policy.to_string().into();
    let group = single(&q);
    assert_eq!(group["jobs"][0]["updates"][0]["next"], "~1.4.0");
    let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
    let old = base["files"][PATH].as_str().unwrap();
    assert_eq!(patch, json!({(PATH):old.replace("~1.2.0","~1.4.0")}));
    q["files"][PATH] = patch[PATH].clone();
    assert_eq!(success(&["plan"], &q)["groups"], json!([]));

    for (strategy, reason) in [
        ("pin", "invalid or unsupported config"),
        ("bump", UNSUPPORTED_OBSERVATION),
    ] {
        let mut q = base.clone();
        let mut global = config(&base);
        global["rangeStrategy"] = strategy.into();
        q["config"] = global.to_string().into();
        selector::held(&q, &ready, reason);
        let mut local = config(&base);
        local["packageRules"] = json!([{"matchPackageNames":["q"],"rangeStrategy":strategy}]);
        q["config"] = local.to_string().into();
        selector::held(&q, &ready, reason);
    }
}

#[test]
fn deno_import_aliases_cannot_share_a_page_or_imply_an_existing_lock() {
    let base = scenario(&deno_data(), "deno-alias");
    let ready = single(&base);
    let locked = with_manifest(&base, DENO, |m| m["lock"] = true.into());
    selector::held(&locked, &ready, UNSUPPORTED_OBSERVATION);
    let mut companion = base.clone();
    companion["files"]["deno.lock"] = r#"{"version":"4","specifiers":{}}"#.into();
    selector::held(&companion, &ready, UNSUPPORTED_OBSERVATION);
    let aliases = with_manifest(&base, DENO, |m| {
        m["imports"]["legacy"] = "npm:q@1.4.0".into()
    });
    selector::held(&aliases, &ready, UNSUPPORTED_OBSERVATION);
    let mut q = base.clone();
    let mut policy = config(&base);
    policy["rangeStrategy"] = "replace".into();
    q["config"] = policy.to_string().into();
    selector::held(&q, &ready, UNSUPPORTED_OBSERVATION);
}

#[test]
fn manager_specific_buffer_can_enable_the_same_declared_pin() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let mut q = scenario(&data, "age-before");
    assert_eq!(success(&["plan"], &q)["groups"], json!([]));
    let mut policy = config(&q);
    policy["npm"] = json!({"minimumReleaseAgeBuffer":"0 seconds"});
    q["config"] = policy.to_string().into();
    let group = single(&q);
    assert_eq!(group["jobs"][0]["updates"][0]["next"], "1.16.0");
    let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
    let old = q["files"][PATH].as_str().unwrap();
    assert_eq!(patch, json!({(PATH):old.replace("1.15.7","1.16.0")}));
    q["files"][PATH] = patch[PATH].clone();
    assert_eq!(success(&["plan"], &q)["groups"], json!([]));
}
