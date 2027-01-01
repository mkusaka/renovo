//! Ordinary setup runtime updates from fixed in-memory release pages.
//! Workflow YAML is text. These commands neither run it nor update Git.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;
use cli::{invoke, single, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const SOURCE: &[u8] = include_bytes!("../fixtures/actions-runtime-pages.reference.json");
const NOW: u64 = 1_727_740_800;
const FILE: &str = ".github/workflows/runtime.yml";
const NODE: &str = "github-releases:actions/node-versions";
const TAG: &str = "github-tags:actions/setup-node";

fn request(case: &Value, row: &Value) -> Value {
    assert_eq!(case["label"], row["label"]);
    let key = format!("github-releases:{}", case["packageName"].as_str().unwrap());
    let tag = &row["first"]["declarations"][0];
    let reference = format!("github-tags:{}", tag["packageName"].as_str().unwrap());
    let mut rules = vec![json!({"matchDatasources":["github-tags"], "versioning":"loose"})];
    let mut config = case["config"].clone();
    if !config.as_object().unwrap().is_empty() {
        config["matchDatasources"] = json!(["github-releases"]);
        rules.push(config);
    }
    json!({
        "files":{(FILE):case["manifest"],"README.md":"unchanged\n"},
        "releases":{(reference):[tag["currentValue"]]},
        "config":json!({"packageRules":rules}).to_string(), "time":{"now":NOW},
        "github_release_pages":{(key):{
            "observed_at":NOW, "query":row["source"]["query"],
            "payload":{"pageInfo":{"hasNextPage":false,"endCursor":null},"nodes":case["nodes"]}
        }}
    })
}

fn scenario(label: &str) -> Value {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let cases = data["synthetic_cases"].as_array().unwrap();
    let i = cases.iter().position(|c| c["label"] == label).unwrap();
    request(&cases[i], &data["observed"]["rows"][i])
}

#[test]
fn three_runtimes_match_original_ready_edits_preserve_tags_and_replan() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "72809ef793dc3e7d6eac2f6742038d9b3311a8ba85a67d45b88699bb67eb79d1"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    assert_eq!(data["now"], NOW);
    assert_eq!(data["package_file"], FILE);
    let cases = data["synthetic_cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (12, 12));
    for (case, row) in cases.iter().zip(rows) {
        let mut q = request(case, row);
        let group = single(&q);
        let first = &row["first"];
        assert_eq!(first["declarations"][0], row["replan"]["declarations"][0]);
        assert_eq!(first["declarations"][0]["currentValue"], "v5");
        assert_eq!(first["updates"][0]["pending"], false);
        assert_eq!(group["checked_files"], json!([FILE]));
        assert_eq!(
            group["jobs"][0]["updates"][0],
            json!({
                "dep":{"file":FILE,"name":case["packageName"],"manager":"github-actions",
                    "datasource":"github-releases","current":first["declarations"][1]["currentValue"]},
                "next":first["updates"][0]["value"]
            })
        );
        let edited = success(&["patch", group["name"].as_str().unwrap()], &q);
        assert_eq!(edited, json!({(FILE):row["edited"]}));
        q["files"][FILE] = edited[FILE].clone();
        let report = success(&["plan"], &q);
        assert_eq!(report["dependencies"], 2);
        assert_eq!(report["groups"], json!([]));
        assert_eq!(report["warnings"], json!([]));
        assert!(
            row["replan"]["updates"]
                .as_array()
                .unwrap()
                .iter()
                .all(|r| r["pending"] == true)
        );
    }
}

#[test]
fn duplicate_build_order_precedes_age_and_source_flags() {
    for label in ["node/source_prerelease", "node/young"] {
        let mut q = scenario(label);
        assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "20.0.1");
        let rows = q["github_release_pages"][NODE]["payload"]["nodes"]
            .as_array_mut()
            .unwrap();
        assert_eq!(rows[3]["version"], "20.0.2-1");
        assert_eq!(rows[4]["version"], "20.0.2-2");
        rows.swap(3, 4);
        assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "20.0.2");
    }
}

#[test]
fn a_shared_workflow_edits_all_three_inputs_without_touching_the_actions() {
    let mut q = scenario("node/stable");
    let mut text = q["files"][FILE].as_str().unwrap().to_owned();
    for label in ["go/source_prerelease", "python/stable"] {
        let other = scenario(label);
        text.push_str(
            other["files"][FILE]
                .as_str()
                .unwrap()
                .strip_prefix("jobs:\n  test:\n    steps:\n")
                .unwrap(),
        );
        for key in ["github_release_pages", "releases"] {
            q[key]
                .as_object_mut()
                .unwrap()
                .extend(other[key].as_object().unwrap().clone());
        }
    }
    q["files"][FILE] = json!(text);
    q["config"] = json!(
        "{groupName:'runtimes',packageRules:[{matchDatasources:['github-tags'],versioning:'loose'}]}"
    );
    let plan = success(&["plan"], &q);
    assert_eq!(plan["warnings"], json!([]));
    assert_eq!(plan["dependencies"], 6);
    assert_eq!(plan["groups"].as_array().unwrap().len(), 1);
    let group = &plan["groups"][0];
    assert_eq!(group["jobs"][0]["updates"].as_array().unwrap().len(), 3);
    let edited = success(&["patch", group["name"].as_str().unwrap()], &q);
    assert_eq!(
        edited,
        json!({(FILE):text.replace("20.0.0","20.0.2")
        .replace("1.23.1","1.23.2").replace("3.11.4","3.11.6")})
    );
    q["files"][FILE] = edited[FILE].clone();
    assert_eq!(success(&["plan"], &q)["groups"], json!([]));
}

fn both_updates(q: &Value, expected: &str) {
    let plan = success(&["plan"], q);
    assert_eq!(plan["warnings"], json!([]));
    let mut changes = Vec::new();
    for group in plan["groups"].as_array().unwrap() {
        for job in group["jobs"].as_array().unwrap() {
            for change in job["updates"].as_array().unwrap() {
                changes.push((
                    change["dep"]["name"].as_str().unwrap(),
                    change["next"].as_str().unwrap(),
                ));
            }
        }
    }
    changes.sort_unstable();
    assert_eq!(
        changes,
        [
            ("actions/node-versions", expected),
            ("actions/setup-node", "v6")
        ]
    );
}

#[test]
fn a_runtime_age_default_never_delays_a_sibling_tag_in_the_same_manager() {
    let mut q = scenario("node/young");
    q["config"] = json!(
        "{minimumReleaseAge:'1 day',packageRules:[{matchDatasources:['github-tags'],versioning:'loose'}]}"
    );
    q["releases"][TAG] = json!(["v5", "v6"]);
    q["time"]["published"] = json!({(TAG):{"v5":NOW-3*86_400,"v6":NOW-86_400}});
    both_updates(&q, "20.0.1");
    q["time"]["now"] = json!(NOW + 1799);
    both_updates(&q, "20.0.1");
    q["time"]["now"] = json!(NOW + 1800);
    both_updates(&q, "20.0.2");
    q["time"]["now"] = json!(NOW);
    q["config"] = json!(
        "{minimumReleaseAge:'1 day',packageRules:[{matchDatasources:['github-tags'],versioning:'loose'},{matchDepTypes:['uses-with'],minimumReleaseAgeBuffer:null}]}"
    );
    both_updates(&q, "20.0.2");
}

#[test]
fn setup_node_schedule_and_source_stability_both_apply() {
    let mut q = scenario("node/stable");
    let mut latest = q["github_release_pages"][NODE]["payload"]["nodes"][3].clone();
    latest["version"] = json!("22.1.2-5");
    latest["id"] = json!(333);
    q["github_release_pages"][NODE]["payload"]["nodes"]
        .as_array_mut()
        .unwrap()
        .insert(0, latest);
    q["config"] = json!(
        "{separateMajorMinor:false,packageRules:[{matchDatasources:['github-tags'],versioning:'loose'}]}"
    );
    q["time"]["now"] = json!(1_730_160_000);
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "20.0.2");
    q["time"]["now"] = json!(1_730_160_001);
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "22.1.2");
    q["github_release_pages"][NODE]["payload"]["nodes"][0]["isPrerelease"] = json!(true);
    assert_eq!(single(&q)["jobs"][0]["updates"][0]["next"], "20.0.2");
}

#[test]
fn incomplete_owners_and_unsupported_observations_are_held() {
    let mut q = scenario("node/stable");
    for (file, body) in [
        (".github/workflows/actions.lock", "{}\n"),
        (
            FILE,
            "jobs:\n  test:\n    steps:\n      - uses: actions/setup-node@v5\n        with:\n          node-version: '20'\n",
        ),
        (
            FILE,
            "jobs:\n  test:\n    steps:\n      - uses: actions/setup-node@v5\n        with:\n          node-version: '20.0.0' # 20.0.0\n",
        ),
    ] {
        let mut changed = q.clone();
        changed["files"][file] = json!(body);
        let result = invoke(&["plan"], &changed);
        assert!(!result.status.success() && result.stdout.is_empty());
    }
    let mut names = q.clone();
    names["config"] = json!("{packageRules:[{matchDepNames:['node'],enabled:false}]}");
    let result = invoke(&["plan"], &names);
    assert!(!result.status.success() && result.stdout.is_empty());
    q["releases"][TAG] = json!(["v6"]);
    let result = invoke(&["plan"], &q);
    assert!(!result.status.success() && result.stdout.is_empty());
}
