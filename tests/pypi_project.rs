//! The archived source exercised the actual PyPI adapter, extraction,
//! lookup, edit and fresh lookup. Replay those records through the CLI.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;

use cli::{invoke, single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/pypi-project.reference.json");

fn request(data: &Value, case: &Value) -> Value {
    let key = format!("pypi:{}", case["packageName"].as_str().unwrap());
    let project = case["project"].as_str().unwrap();
    let file = case["packageFile"].as_str().unwrap();
    json!({
        "files":{(file):case["manifest"],"README.md":"unchanged\n"},
        "config":case["config"].to_string(),
        "releases":{},
        "time":{"now":case["now"]},
        "pypi_projects":{(key):{
            "observed_at":case["now"],
            "query":data["observed"]["catalogs"][project]["query"],
            "body":data["projects"][project]
        }}
    })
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

fn unchanged(q: &Value, count: usize) {
    let plan = success(&["plan"], q);
    assert_eq!(plan["dependencies"], count);
    assert_eq!(plan["warnings"], json!([]));
    assert_eq!(plan["groups"], json!([]));
}

#[test]
fn project_pins_match_all_fifteen_original_results_and_fresh_manifests() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "fb3e006f171ed55610cad74336598ae17e054159871a431d8cffc5054905ea1f"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (15, 15));
    assert_eq!(data["observed"]["requests"], 30);
    let mut edits = 0;
    for (case, row) in cases.iter().zip(rows) {
        assert_eq!(case["label"], row["label"]);
        let file = case["packageFile"].as_str().unwrap();
        let mut q = request(&data, case);
        if row["after"] == case["manifest"] {
            unchanged(&q, 1);
        } else {
            let group = single(&q);
            assert_eq!(group["checked_files"], json!([file]));
            let job = &group["jobs"][0];
            assert_eq!(job["manager"], case["manager"]);
            let update = &job["updates"][0];
            assert_eq!(update["dep"]["name"], case["packageName"]);
            assert_eq!(update["dep"]["current"], case["current"]);
            assert_eq!(update["next"], row["replan"]["currentVersion"]);
            let edited = success(&["patch", group["name"].as_str().unwrap()], &q);
            assert_eq!(edited, json!({(file):row["after"]}));
            q["files"][file] = edited[file].clone();
            edits += 1;
        }
        unchanged(&q, 1);
    }
    assert_eq!(edits, 12);
}

#[test]
fn a_mixed_release_stays_available_but_its_upgrade_depends_on_the_current_pin() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let body = &data["projects"]["azure-latest-mixed"];
    let available = success(&["releases", "pypi"], body);
    let labels = available.as_array().unwrap();
    assert!(labels.iter().any(|v| v == "0.1.6"));
    assert!(labels.iter().any(|v| v == "0.1.7"));

    let mut q = scenario(&data, "latest-mixed:pipenv");
    unchanged(&q, 1);
    let deprecated = scenario(&data, "current-mixed:pipenv");
    assert_eq!(
        single(&deprecated)["jobs"][0]["updates"][0]["next"],
        "0.1.7"
    );

    // The existing label-only input has no per-version yanked flag.
    q.as_object_mut().unwrap().remove("pypi_projects");
    q["releases"]["pypi:azure-cli-monitor"] = available;
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "0.1.7");
}

#[test]
fn the_observed_age_buffer_respects_an_explicit_zero() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let mut q = scenario(&data, "ordinary:pip_requirements");
    // The latest upload is 394 minutes old. The observed default is 30
    // minutes; version 0.1.6 is deprecated, leaving no ready update.
    q["config"] = json!({"minimumReleaseAge":"380 minutes"})
        .to_string()
        .into();
    unchanged(&q, 1);
    q["config"] = json!({"minimumReleaseAge":"380 minutes","minimumReleaseAgeBuffer":"0 minutes"})
        .to_string()
        .into();
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "0.1.7");
}

const MULTIPLE: &[u8] = include_bytes!("../fixtures/pypi-project-multiple.reference.json");

fn multiple_request(single_data: &Value, case: &Value) -> Value {
    let path = case["packageFile"].as_str().unwrap();
    let mut projects = json!({});
    for pin in case["pins"].as_array().unwrap() {
        let project = pin["project"].as_str().unwrap();
        let key = format!("pypi:{}", pin["packageName"].as_str().unwrap());
        projects[key] = json!({
            "observed_at":case["now"],
            "query":single_data["observed"]["catalogs"][project]["query"],
            "body":single_data["projects"][project]
        });
    }
    json!({
        "files":{(path):case["manifest"],"README.md":"unchanged\n"},
        "config":case["config"].to_string(),"time":{"now":case["now"]},
        "releases":{},"pypi_projects":projects
    })
}

// Source edit order is observed, not a requirement on the planner's
// internal order. Check every ready member, then compare the file bytes.
fn check_pair(q: &Value, case: &Value, row: &Value, remaining: &[Value]) {
    let report = success(&["plan"], q);
    assert_eq!(report["dependencies"], 2);
    assert_eq!(report["warnings"], json!([]));
    if remaining.is_empty() {
        assert_eq!(report["groups"], json!([]));
        return;
    }
    let path = case["packageFile"].as_str().unwrap();
    let groups = report["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 1);
    let group = &groups[0];
    assert_eq!(group["checked_files"], json!([path]));
    assert_eq!(group["jobs"].as_array().unwrap().len(), 1);
    let job = &group["jobs"][0];
    assert_eq!(job["manager"], case["manager"]);
    let updates = job["updates"].as_array().unwrap();
    assert_eq!(updates.len(), remaining.len());
    for edit in remaining {
        let index = edit["depIndex"].as_u64().unwrap() as usize;
        let pin = &case["pins"][index];
        let update = updates
            .iter()
            .find(|u| u["dep"]["name"] == pin["packageName"])
            .unwrap();
        assert_eq!(update["dep"]["file"], path);
        assert_eq!(update["dep"]["manager"], case["manager"]);
        assert_eq!(update["dep"]["datasource"], "pypi");
        assert_eq!(update["dep"]["current"], pin["current"]);
        assert_eq!(update["next"], row["replan"][index]["currentVersion"]);
    }
    let edit = success(&["patch", group["name"].as_str().unwrap()], q);
    assert_eq!(edit, json!({(path):row["after"]}));
}

#[test]
fn paired_pins_match_the_source_initial_intermediate_and_fresh_scans() {
    assert_eq!(
        format!("{:x}", Sha256::digest(MULTIPLE)),
        "f55d2253410627029e8933b1b00c39f4742750ce1f1047db0d826d6e5398ad07"
    );
    let data: Value = serde_json::from_slice(MULTIPLE).unwrap();
    assert_eq!(
        data["single_pin_sha256"],
        format!("{:x}", Sha256::digest(SOURCE))
    );
    let single_data: Value = serde_json::from_slice(SOURCE).unwrap();
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (15, 15));
    assert_eq!(data["observed"]["requests"], 60);
    let mut distribution = [0; 3];
    for (case, row) in cases.iter().zip(rows) {
        assert_eq!(case["label"], row["label"]);
        let path = case["packageFile"].as_str().unwrap();
        let mut q = multiple_request(&single_data, case);
        let edits = row["edits"].as_array().unwrap();
        distribution[edits.len()] += 1;
        check_pair(&q, case, row, edits);
        if edits.len() == 2 {
            q["files"][path] = edits[0]["after"].clone();
            check_pair(&q, case, row, &edits[1..]);
        }
        q["files"][path] = row["after"].clone();
        check_pair(&q, case, row, &[]);
    }
    assert_eq!(distribution, [3, 3, 9]);
}

#[test]
fn a_normal_package_rule_can_keep_one_pin_without_losing_its_sibling() {
    // Native-only composition, separate from the source comparisons.
    let data: Value = serde_json::from_slice(MULTIPLE).unwrap();
    let single_data: Value = serde_json::from_slice(SOURCE).unwrap();
    let mut count = 0;
    for case in data["cases"].as_array().unwrap() {
        if !case["label"].as_str().unwrap().starts_with("age:") {
            continue;
        }
        let mut q = multiple_request(&single_data, case);
        let mut config = case["config"].clone();
        config["packageRules"] = json!([{"matchPackageNames":["numpy"],"enabled":false}]);
        q["config"] = config.to_string().into();
        let group = single(&q);
        let update = &group["jobs"][0]["updates"][0];
        assert_eq!(update["dep"]["name"], "azure-cli-monitor");
        assert_eq!(update["next"], "0.1.5");
        let path = case["packageFile"].as_str().unwrap();
        let edited = success(&["patch", group["name"].as_str().unwrap()], &q);
        let expected = case["manifest"]
            .as_str()
            .unwrap()
            .replace("==0.1.4", "==0.1.5");
        assert_eq!(edited, json!({(path):expected}));
        q["files"][path] = edited[path].clone();
        unchanged(&q, 2);
        count += 1;
    }
    assert_eq!(count, 3);
}

#[test]
fn ordinary_python_lock_and_manifest_layouts_do_not_infer_missing_owners() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let q = scenario(&data, "ordinary:pip_requirements");
    let manifest = q["files"]["requirements.txt"].as_str().unwrap();
    let mut locked = q.clone();
    locked["files"]["uv.lock"] = json!("version = 1\n");
    let mut comment = q.clone();
    comment["files"]["requirements.txt"] = json!(format!("# pinned dependencies\n{manifest}"));
    let mut mixed = q.clone();
    mixed["files"]["requirements.txt"] = json!(format!("{manifest}numpy>=1.5.0\n"));
    let mut pep = scenario(&data, "ordinary:pep621");
    pep["files"]["pyproject.toml"] = json!(
        pep["files"]["pyproject.toml"]
            .as_str()
            .unwrap()
            .replace("[project]\n", "[project]\nversion = '0.1.0'\n")
    );
    let mut pipenv = scenario(&data, "ordinary:pipenv");
    pipenv["files"]["Pipfile"] = json!(format!(
        "{}\n[dev-packages]\npytest = \"==8.0.0\"\n",
        pipenv["files"]["Pipfile"].as_str().unwrap()
    ));
    // For each valid ordinary layout, the archived one-owner lookup is
    // insufficient for the stricter supplied-project route.
    for (description, input) in [
        ("lock", locked),
        ("comment", comment),
        ("mixed range", mixed),
        ("project metadata", pep),
        ("dev packages", pipenv),
    ] {
        let out = invoke(&["plan"], &input);
        assert!(
            !out.status.success() && out.stdout.is_empty(),
            "{description}"
        );
    }
}

#[test]
fn an_independent_npm_label_does_not_change_a_supplied_python_selection() {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let mut q = scenario(&data, "ordinary:pip_requirements");
    let expected = single(&q)["jobs"][0]["updates"][0].clone();
    q["files"]["package.json"] = json!("{\"dependencies\":{\"q\":\"1.4.0\"}}\n");
    q["releases"]["npm:q"] = json!(["1.4.0", "1.4.1"]);
    let report = success(&["plan"], &q);
    assert_eq!(report["dependencies"], 2);
    assert_eq!(report["warnings"], json!([]));
    let mut updates = report["groups"].as_array().unwrap().iter().flat_map(|g| {
        g["jobs"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|j| j["updates"].as_array().unwrap().iter())
    });
    assert!(updates.clone().any(|u| u == &expected));
    assert!(updates.any(|u| u["dep"]["name"] == "q" && u["next"] == "1.4.1"));
}

const POETRY: &[u8] = include_bytes!("../fixtures/pypi-poetry.reference.json");

#[test]
fn supplied_poetry_exact_pins_match_recovered_source_and_intermediate_edits() {
    assert_eq!(
        format!("{:x}", Sha256::digest(POETRY)),
        "8a1bb02c0917f178fce733c30bf9a658cbe464d4fbebb1cf4219e5064df62f77"
    );
    let data: Value = serde_json::from_slice(POETRY).unwrap();
    let original: Value = serde_json::from_slice(SOURCE).unwrap();
    assert_eq!(
        data["single_pin_sha256"],
        format!("{:x}", Sha256::digest(SOURCE))
    );
    assert_eq!(data["observed"]["requests"], 30);
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (10, 10));
    let mut files = 0;
    let mut edits = 0;
    for (case, row) in cases.iter().zip(rows) {
        let file = "pyproject.toml";
        assert_eq!(case["label"], row["label"]);
        assert_eq!(case["manager"], "poetry");
        if case["pins"].is_array() {
            let mut q = multiple_request(&original, case);
            let ready = row["edits"].as_array().unwrap();
            check_pair(&q, case, row, ready);
            if ready.len() == 2 {
                q["files"][file] = ready[0]["after"].clone();
                check_pair(&q, case, row, &ready[1..]);
            }
            q["files"][file] = row["after"].clone();
            check_pair(&q, case, row, &[]);
            files += usize::from(!ready.is_empty());
            edits += ready.len();
        } else {
            let mut q = request(&original, case);
            if row["after"] != case["manifest"] {
                let group = single(&q);
                assert_eq!(group["checked_files"], json!([file]));
                let job = &group["jobs"][0];
                assert_eq!(job["manager"], "poetry");
                let update = &job["updates"][0];
                assert_eq!(update["dep"]["name"], case["packageName"]);
                assert_eq!(update["dep"]["current"], case["current"]);
                assert_eq!(update["next"], row["replan"]["currentVersion"]);
                let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
                assert_eq!(patch, json!({(file):row["after"]}));
                q["files"][file] = patch[file].clone();
                files += 1;
                edits += 1;
            }
            unchanged(&q, 1);
        }
    }
    assert_eq!((files, edits), (8, 11));

    let case = cases
        .iter()
        .find(|c| c["label"] == "single:ordinary:poetry")
        .unwrap();
    let q = request(&original, case);
    for name in ["poetry.lock", "pyproject.lock", "poetry.toml"] {
        let mut unreviewed = q.clone();
        unreviewed["files"][name] = json!("unchanged\n");
        assert!(!invoke(&["plan"], &unreviewed).status.success());
    }
    let mut metadata = q.clone();
    metadata["files"]["pyproject.toml"] = json!(format!(
        "{}\n[tool.poetry.group.dev.dependencies]\npytest = \"==8.0.0\"\n",
        case["manifest"].as_str().unwrap()
    ));
    assert!(!invoke(&["plan"], &metadata).status.success());
}

const PEP723: &[u8] = include_bytes!("../fixtures/pypi-pep723.reference.json");

#[test]
fn supplied_opt_in_pep723_exact_pins_match_source_and_intermediate_edits() {
    assert_eq!(
        format!("{:x}", Sha256::digest(PEP723)),
        "f2a4c530cf820d76808310f30be7ad623db7dc8bbd2d526577557b83018eae73"
    );
    let data: Value = serde_json::from_slice(PEP723).unwrap();
    let original: Value = serde_json::from_slice(SOURCE).unwrap();
    assert_eq!(
        data["single_pin_sha256"],
        format!("{:x}", Sha256::digest(SOURCE))
    );
    assert_eq!(data["observed"]["requests"], 30);
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (10, 10));
    let mut files = 0;
    let mut edits = 0;
    for (case, row) in cases.iter().zip(rows) {
        let file = "script.py";
        assert_eq!(case["label"], row["label"]);
        assert_eq!(case["manager"], "pep723");
        if case["pins"].is_array() {
            let mut q = multiple_request(&original, case);
            let ready = row["edits"].as_array().unwrap();
            check_pair(&q, case, row, ready);
            if ready.len() == 2 {
                q["files"][file] = ready[0]["after"].clone();
                check_pair(&q, case, row, &ready[1..]);
            }
            q["files"][file] = row["after"].clone();
            check_pair(&q, case, row, &[]);
            files += usize::from(!ready.is_empty());
            edits += ready.len();
        } else {
            let mut q = request(&original, case);
            if row["after"] != case["manifest"] {
                let group = single(&q);
                assert_eq!(group["checked_files"], json!([file]));
                let job = &group["jobs"][0];
                assert_eq!(job["manager"], "pep723");
                let update = &job["updates"][0];
                assert_eq!(update["dep"]["name"], case["packageName"]);
                assert_eq!(update["dep"]["current"], case["current"]);
                assert_eq!(update["next"], row["replan"]["currentVersion"]);
                let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
                assert_eq!(patch, json!({(file):row["after"]}));
                q["files"][file] = patch[file].clone();
                files += 1;
                edits += 1;
            }
            unchanged(&q, 1);
        }
    }
    assert_eq!((files, edits), (8, 11));

    let case = cases
        .iter()
        .find(|c| c["label"] == "single:ordinary:pep723")
        .unwrap();
    let q = request(&original, case);
    let mut no_opt_in = q.clone();
    no_opt_in["config"] = json!("{}");
    assert!(!invoke(&["plan"], &no_opt_in).status.success());
    for name in ["script.py.lock", "uv.lock"] {
        let mut unreviewed = q.clone();
        unreviewed["files"][name] = json!("unchanged\n");
        assert!(!invoke(&["plan"], &unreviewed).status.success());
    }
    let mut additional = q.clone();
    additional["files"]["script.py"] = json!(format!(
        "{}\nprint('unobserved project code')\n",
        case["manifest"].as_str().unwrap()
    ));
    assert!(!invoke(&["plan"], &additional).status.success());
}

const SETUP_CFG: &[u8] = include_bytes!("../fixtures/pypi-setup-cfg.reference.json");

#[test]
fn supplied_setup_cfg_exact_pins_match_source_and_intermediate_edits() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SETUP_CFG)),
        "0880fe1b4fa4488718a08d0334b705be5c236d8026669c07c6824ed7183fe7e4"
    );
    let data: Value = serde_json::from_slice(SETUP_CFG).unwrap();
    let original: Value = serde_json::from_slice(SOURCE).unwrap();
    assert_eq!(
        data["single_pin_sha256"],
        format!("{:x}", Sha256::digest(SOURCE))
    );
    assert_eq!(data["observed"]["requests"], 30);
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (10, 10));
    let mut files = 0;
    let mut edits = 0;
    for (case, row) in cases.iter().zip(rows) {
        let file = "setup.cfg";
        assert_eq!(case["label"], row["label"]);
        assert_eq!(case["manager"], "setup-cfg");
        if case["pins"].is_array() {
            let mut q = multiple_request(&original, case);
            let ready = row["edits"].as_array().unwrap();
            check_pair(&q, case, row, ready);
            if ready.len() == 2 {
                q["files"][file] = ready[0]["after"].clone();
                check_pair(&q, case, row, &ready[1..]);
            }
            q["files"][file] = row["after"].clone();
            check_pair(&q, case, row, &[]);
            files += usize::from(!ready.is_empty());
            edits += ready.len();
        } else {
            let mut q = request(&original, case);
            if row["after"] != case["manifest"] {
                let group = single(&q);
                assert_eq!(group["checked_files"], json!([file]));
                let job = &group["jobs"][0];
                assert_eq!(job["manager"], "setup-cfg");
                let update = &job["updates"][0];
                assert_eq!(update["dep"]["name"], case["packageName"]);
                assert_eq!(update["dep"]["current"], case["current"]);
                assert_eq!(update["next"], row["replan"]["currentVersion"]);
                let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
                assert_eq!(patch, json!({(file):row["after"]}));
                q["files"][file] = patch[file].clone();
                files += 1;
                edits += 1;
            }
            unchanged(&q, 1);
        }
    }
    assert_eq!((files, edits), (8, 11));

    let case = cases
        .iter()
        .find(|c| c["label"] == "single:ordinary:setup-cfg")
        .unwrap();
    let q = request(&original, case);
    for name in ["Pipfile.lock", "uv.lock"] {
        let mut unreviewed = q.clone();
        unreviewed["files"][name] = json!("unchanged\n");
        assert!(!invoke(&["plan"], &unreviewed).status.success());
    }
    let mut additional = q.clone();
    additional["files"]["setup.cfg"] = json!(format!(
        "{}\n[options.extras_require]\nother =\n    numpy==1.5.0\n",
        case["manifest"].as_str().unwrap()
    ));
    assert!(!invoke(&["plan"], &additional).status.success());
}

const HOMEASSISTANT: &[u8] = include_bytes!("../fixtures/pypi-homeassistant.reference.json");

#[test]
fn supplied_homeassistant_exact_pins_match_source_and_intermediate_edits() {
    assert_eq!(
        format!("{:x}", Sha256::digest(HOMEASSISTANT)),
        "11b3ecf2807e3c9cd4c6bf1e6bf95b775658a9aab60f2085a0f7c428a882d422"
    );
    let data: Value = serde_json::from_slice(HOMEASSISTANT).unwrap();
    let original: Value = serde_json::from_slice(SOURCE).unwrap();
    assert_eq!(
        data["single_pin_sha256"],
        format!("{:x}", Sha256::digest(SOURCE))
    );
    assert_eq!(data["observed"]["requests"], 30);
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (10, 10));
    let mut files = 0;
    let mut edits = 0;
    for (case, row) in cases.iter().zip(rows) {
        let file = "custom_components/example/manifest.json";
        assert_eq!(case["label"], row["label"]);
        assert_eq!(case["manager"], "homeassistant-manifest");
        if case["pins"].is_array() {
            let mut q = multiple_request(&original, case);
            let ready = row["edits"].as_array().unwrap();
            check_pair(&q, case, row, ready);
            if ready.len() == 2 {
                q["files"][file] = ready[0]["after"].clone();
                check_pair(&q, case, row, &ready[1..]);
            }
            q["files"][file] = row["after"].clone();
            check_pair(&q, case, row, &[]);
            files += usize::from(!ready.is_empty());
            edits += ready.len();
        } else {
            let mut q = request(&original, case);
            if row["after"] != case["manifest"] {
                let group = single(&q);
                assert_eq!(group["checked_files"], json!([file]));
                let job = &group["jobs"][0];
                assert_eq!(job["manager"], "homeassistant-manifest");
                let update = &job["updates"][0];
                assert_eq!(update["dep"]["name"], case["packageName"]);
                assert_eq!(update["dep"]["current"], case["current"]);
                assert_eq!(update["next"], row["replan"]["currentVersion"]);
                let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
                assert_eq!(patch, json!({(file):row["after"]}));
                q["files"][file] = patch[file].clone();
                files += 1;
                edits += 1;
            }
            unchanged(&q, 1);
        }
    }
    assert_eq!((files, edits), (8, 11));

    let case = cases
        .iter()
        .find(|c| c["label"] == "single:ordinary:homeassistant-manifest")
        .unwrap();
    let q = request(&original, case);
    for name in ["Pipfile.lock", "uv.lock"] {
        let mut unreviewed = q.clone();
        unreviewed["files"][name] = json!("unchanged\n");
        assert!(!invoke(&["plan"], &unreviewed).status.success());
    }
    let mut additional = q.clone();
    let mut value: Value = serde_json::from_str(case["manifest"].as_str().unwrap()).unwrap();
    value["domain"] = Value::Null;
    additional["files"]["custom_components/example/manifest.json"] =
        json!(serde_json::to_string_pretty(&value).unwrap());
    assert!(!invoke(&["plan"], &additional).status.success());
}

const HOMEASSISTANT_ROOT: &[u8] =
    include_bytes!("../fixtures/pypi-homeassistant-root-held.reference.json");

#[test]
fn supplied_homeassistant_root_exact_pins_match_source_and_intermediate_edits() {
    assert_eq!(
        format!("{:x}", Sha256::digest(HOMEASSISTANT_ROOT)),
        "7ca88fc8e11a2accdd1a4f538128b94593df424580b9d2d5f3cb3496d76cbfc0"
    );
    let data: Value = serde_json::from_slice(HOMEASSISTANT_ROOT).unwrap();
    let original: Value = serde_json::from_slice(SOURCE).unwrap();
    assert_eq!(
        data["single_pin_sha256"],
        format!("{:x}", Sha256::digest(SOURCE))
    );
    assert_eq!(data["observed"]["requests"], 30);
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (10, 10));
    let mut files = 0;
    let mut edits = 0;
    for (case, row) in cases.iter().zip(rows) {
        let file = "manifest.json";
        assert_eq!(case["label"], row["label"]);
        assert_eq!(case["manager"], "homeassistant-manifest");
        if case["pins"].is_array() {
            let mut q = multiple_request(&original, case);
            let ready = row["edits"].as_array().unwrap();
            check_pair(&q, case, row, ready);
            if ready.len() == 2 {
                q["files"][file] = ready[0]["after"].clone();
                check_pair(&q, case, row, &ready[1..]);
            }
            q["files"][file] = row["after"].clone();
            check_pair(&q, case, row, &[]);
            files += usize::from(!ready.is_empty());
            edits += ready.len();
        } else {
            let mut q = request(&original, case);
            if row["after"] != case["manifest"] {
                let group = single(&q);
                assert_eq!(group["checked_files"], json!([file]));
                let job = &group["jobs"][0];
                assert_eq!(job["manager"], "homeassistant-manifest");
                let update = &job["updates"][0];
                assert_eq!(update["dep"]["name"], case["packageName"]);
                assert_eq!(update["dep"]["current"], case["current"]);
                assert_eq!(update["next"], row["replan"]["currentVersion"]);
                let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
                assert_eq!(patch, json!({(file):row["after"]}));
                q["files"][file] = patch[file].clone();
                files += 1;
                edits += 1;
            }
            unchanged(&q, 1);
        }
    }
    assert_eq!((files, edits), (8, 11));

    let case = cases
        .iter()
        .find(|c| c["label"] == "single:ordinary:homeassistant-manifest")
        .unwrap();
    let q = request(&original, case);
    for name in ["Pipfile.lock", "uv.lock"] {
        let mut unreviewed = q.clone();
        unreviewed["files"][name] = json!("unchanged\n");
        assert!(!invoke(&["plan"], &unreviewed).status.success());
    }
    let mut additional = q.clone();
    let mut value: Value = serde_json::from_str(case["manifest"].as_str().unwrap()).unwrap();
    value["domain"] = Value::Null;
    additional["files"]["manifest.json"] = json!(serde_json::to_string_pretty(&value).unwrap());
    assert!(!invoke(&["plan"], &additional).status.success());

    let controls: Value = serde_json::from_slice(include_bytes!(
        "../fixtures/pypi-homeassistant-root-controls.reference.json"
    ))
    .unwrap();
    for c in controls["inputs"].as_array().unwrap() {
        let payload = json!({"files":{"manifest.json":c["text"]},"config":"{}","releases":{}});
        assert_eq!(success(&["extract"], &payload), json!([]));
    }
}

const HOMEASSISTANT_LAYOUT: &[u8] =
    include_bytes!("../fixtures/pypi-homeassistant-layout.reference.json");

#[test]
fn supplied_homeassistant_layout_exact_pins_match_source_and_intermediate_edits() {
    assert_eq!(
        format!("{:x}", Sha256::digest(HOMEASSISTANT_LAYOUT)),
        "cddaee1fa7f1532b96addfb5cdc1ecd42aa64a3d432b9b5871376194e63ddde2"
    );
    let data: Value = serde_json::from_slice(HOMEASSISTANT_LAYOUT).unwrap();
    let original: Value = serde_json::from_slice(SOURCE).unwrap();
    assert_eq!(
        data["single_pin_sha256"],
        format!("{:x}", Sha256::digest(SOURCE))
    );
    assert_eq!(data["observed"]["requests"], 30);
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (10, 10));
    let mut files = 0;
    let mut edits = 0;
    for (case, row) in cases.iter().zip(rows) {
        let file = case["packageFile"].as_str().unwrap();
        assert_eq!(case["label"], row["label"]);
        assert_eq!(case["manager"], "homeassistant-manifest");
        assert!(case["layout"].is_string());
        if case["pins"].is_array() {
            let mut q = multiple_request(&original, case);
            let ready = row["edits"].as_array().unwrap();
            check_pair(&q, case, row, ready);
            if ready.len() == 2 {
                q["files"][file] = ready[0]["after"].clone();
                check_pair(&q, case, row, &ready[1..]);
            }
            q["files"][file] = row["after"].clone();
            check_pair(&q, case, row, &[]);
            files += usize::from(!ready.is_empty());
            edits += ready.len();
        } else {
            let mut q = request(&original, case);
            if row["after"] != case["manifest"] {
                let group = single(&q);
                assert_eq!(group["checked_files"], json!([file]));
                let job = &group["jobs"][0];
                assert_eq!(job["manager"], "homeassistant-manifest");
                let update = &job["updates"][0];
                assert_eq!(update["dep"]["name"], case["packageName"]);
                assert_eq!(update["dep"]["current"], case["current"]);
                assert_eq!(update["next"], row["replan"]["currentVersion"]);
                let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
                assert_eq!(patch, json!({(file):row["after"]}));
                q["files"][file] = patch[file].clone();
                files += 1;
                edits += 1;
            }
            unchanged(&q, 1);
        }
    }
    assert_eq!((files, edits), (8, 11));

    let case = cases
        .iter()
        .find(|c| c["packageFile"] == "manifest.json")
        .unwrap();
    let mut q = request(&original, case);
    let mut value: Value = serde_json::from_str(case["manifest"].as_str().unwrap()).unwrap();
    value["iot_class"] = json!("unobserved");
    q["files"]["manifest.json"] = json!(serde_json::to_string_pretty(&value).unwrap());
    assert!(!invoke(&["plan"], &q).status.success());
}

const PIP_SETUP: &[u8] = include_bytes!("../fixtures/pypi-pip-setup.reference.json");

#[test]
fn supplied_pip_setup_exact_pins_match_source_and_intermediate_edits() {
    assert_eq!(
        format!("{:x}", Sha256::digest(PIP_SETUP)),
        "5f64e436746d71dc43d88c7c38d357bd6def604e46e929cd3f009c19337a0c3e"
    );
    let data: Value = serde_json::from_slice(PIP_SETUP).unwrap();
    let original: Value = serde_json::from_slice(SOURCE).unwrap();
    assert_eq!(
        data["single_pin_sha256"],
        format!("{:x}", Sha256::digest(SOURCE))
    );
    assert_eq!(data["observed"]["requests"], 30);
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (10, 10));
    let mut files = 0;
    let mut edits = 0;
    for (case, row) in cases.iter().zip(rows) {
        let file = "setup.py";
        assert_eq!(case["label"], row["label"]);
        assert_eq!(case["manager"], "pip_setup");
        if case["pins"].is_array() {
            let mut q = multiple_request(&original, case);
            let ready = row["edits"].as_array().unwrap();
            check_pair(&q, case, row, ready);
            if ready.len() == 2 {
                q["files"][file] = ready[0]["after"].clone();
                check_pair(&q, case, row, &ready[1..]);
            }
            q["files"][file] = row["after"].clone();
            check_pair(&q, case, row, &[]);
            files += usize::from(!ready.is_empty());
            edits += ready.len();
        } else {
            let mut q = request(&original, case);
            if row["after"] != case["manifest"] {
                let group = single(&q);
                assert_eq!(group["checked_files"], json!([file]));
                let job = &group["jobs"][0];
                assert_eq!(job["manager"], "pip_setup");
                let update = &job["updates"][0];
                assert_eq!(update["dep"]["name"], case["packageName"]);
                assert_eq!(update["dep"]["current"], case["current"]);
                assert_eq!(update["next"], row["replan"]["currentVersion"]);
                let patch = success(&["patch", group["name"].as_str().unwrap()], &q);
                assert_eq!(patch, json!({(file):row["after"]}));
                q["files"][file] = patch[file].clone();
                files += 1;
                edits += 1;
            }
            unchanged(&q, 1);
        }
    }
    assert_eq!((files, edits), (8, 11));

    let case = cases
        .iter()
        .find(|c| c["label"] == "single:ordinary:pip_setup")
        .unwrap();
    let q = request(&original, case);
    for name in ["Pipfile.lock", "uv.lock"] {
        let mut unreviewed = q.clone();
        unreviewed["files"][name] = json!("unchanged\n");
        assert!(!invoke(&["plan"], &unreviewed).status.success());
    }
    let mut additional = q.clone();
    additional["files"]["setup.py"] = json!(format!(
        "{}\ntests_require = [\n    \"numpy==1.5.0\",\n]\n",
        case["manifest"].as_str().unwrap()
    ));
    assert!(!invoke(&["plan"], &additional).status.success());
}
