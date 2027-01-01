//! One asdf file, one to three distinct observed packages and one grouped
//! patch. The source comparisons use every intermediate edit as input.
#[path = "support/ordinary_literal_cli.rs"]
mod cli;

use cli::{invoke, success};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

const SOURCE: &[u8] = include_bytes!("../fixtures/asdf-mixed-releases.reference.json");
const SUBSETS: &[u8] = include_bytes!("../fixtures/asdf-release-subsets.reference.json");
const FILE: &str = ".tool-versions";
const TF: &str = "github-releases:hashicorp/terraform";
const TG: &str = "github-releases:gruntwork-io/terragrunt";
const NOW: u64 = 1_727_740_800;

fn request(data: &Value, case: &Value, row: &Value) -> Value {
    assert_eq!(case["label"], row["label"]);
    let mut q = json!({
        "files":{(FILE):case["manifest"],"README.md":"unchanged\n"},
        "config":case["config"].to_string(),"releases":{},"time":{"now":NOW}
    });
    if row["source"].get("node").is_some() {
        q["node_index"] = data["node_index"].clone();
        q["node_index"]["observed_at"] = json!(NOW);
    }
    let pages = case["pages"].as_object().unwrap();
    if !pages.is_empty() {
        q["github_release_pages"] = json!({});
    }
    for (repo, nodes) in pages {
        q["github_release_pages"][format!("github-releases:{repo}")] = json!({
            "observed_at":NOW,"query":row["source"][repo]["query"],
            "payload":{"pageInfo":{"hasNextPage":false,"endCursor":null},"nodes":nodes}
        });
    }
    q
}

fn scenario(label: &str) -> Value {
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    let i = data["cases"]
        .as_array()
        .unwrap()
        .iter()
        .position(|c| c["label"] == label)
        .unwrap();
    request(&data, &data["cases"][i], &data["observed"]["rows"][i])
}

fn group(q: &Value, count: usize) -> Value {
    counted_group(q, 3, count)
}

fn counted_group(q: &Value, dependencies: usize, count: usize) -> Value {
    let plan = success(&["plan"], q);
    assert_eq!(plan["warnings"], json!([]));
    assert_eq!(plan["dependencies"], dependencies);
    let [group] = plan["groups"].as_array().unwrap().as_slice() else {
        panic!("expected one ready group: {plan}")
    };
    assert_eq!(group["checked_files"], json!([FILE]));
    let [job] = group["jobs"].as_array().unwrap().as_slice() else {
        panic!("expected one asdf job: {group}")
    };
    assert_eq!(job["manager"], "asdf");
    assert_eq!(job["updates"].as_array().unwrap().len(), count);
    group.clone()
}

fn targets(q: &Value, count: usize) -> BTreeMap<String, String> {
    let group = group(q, count);
    group["jobs"][0]["updates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| {
            (
                u["dep"]["name"].as_str().unwrap().to_owned(),
                u["next"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn all_source_edits_and_intermediate_pins_converge_to_the_same_exact_manifest() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SOURCE)),
        "568705952d864b80a3f257827e17d9b344d1665c1337660cf102d7700ce8c143"
    );
    let data: Value = serde_json::from_slice(SOURCE).unwrap();
    assert_eq!(data["now"], NOW);
    assert_eq!(data["package_file"], FILE);
    assert_eq!(data["observed"]["pages"], 24);
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (4, 4));
    for (case, row) in cases.iter().zip(rows) {
        ordered_edits(&data, case, row, 3);
    }
}

fn ordered_edits(data: &Value, case: &Value, row: &Value, n: usize) {
    let mut q = request(data, case, row);
    let first = row["first"].as_array().unwrap();
    let edits = row["edits"].as_array().unwrap();
    assert_eq!((first.len(), edits.len()), (n, n));
    for i in 0..n {
        let group = counted_group(&q, n, n - i);
        let updates = group["jobs"][0]["updates"].as_array().unwrap();
        for source in &first[i..] {
            let ready = &source["updates"][0];
            assert_eq!(ready["pending"], false);
            assert!(updates.contains(&json!({
                "dep":{"manager":"asdf","datasource":source["datasource"],"file":FILE,
                       "name":source["packageName"],"current":source["currentValue"]},
                "next":ready["value"]
            })));
        }
        let result = success(&["patch", group["name"].as_str().unwrap()], &q);
        assert_eq!(result, json!({(FILE):edits[n - 1]}));
        q["files"][FILE] = edits[i].clone();
    }
    let after = success(&["plan"], &q);
    assert_eq!(after["dependencies"], n);
    assert_eq!(after["warnings"], json!([]));
    assert_eq!(after["groups"], json!([]));
    assert!(
        row["replan"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|r| r["updates"].as_array().unwrap())
            .all(|u| u["pending"] == true)
    );
}

#[test]
fn all_single_tool_and_pair_edits_match_the_reindexed_source_rows() {
    assert_eq!(
        format!("{:x}", Sha256::digest(SUBSETS)),
        "83ed4b07e8e55a144ee42317a9cb475ee4551e4e9969a2e92d0e379809026605"
    );
    let data: Value = serde_json::from_slice(SUBSETS).unwrap();
    assert_eq!(data["now"], NOW);
    assert_eq!(data["package_file"], FILE);
    assert_eq!(
        data["full_manifest_sha256"],
        format!("{:x}", Sha256::digest(SOURCE))
    );
    assert_eq!(data["observed"]["pages"], 72);
    let cases = data["cases"].as_array().unwrap();
    let rows = data["observed"]["rows"].as_array().unwrap();
    assert_eq!((cases.len(), rows.len()), (24, 24));
    let mut counts = [0, 0];
    for (case, row) in cases.iter().zip(rows) {
        let n = case["tools"].as_array().unwrap().len();
        assert!((1..=2).contains(&n));
        counts[n - 1] += 1;
        assert_eq!(row["source"].as_object().unwrap().len(), n);
        ordered_edits(&data, case, row, n);
    }
    assert_eq!(counts, [12, 12]);
}

#[test]
fn terragrunt_alone_uses_the_page_age_buffer_without_a_node_index() {
    let mut q = scenario("age");
    q["files"][FILE] = json!("terragrunt 0.43.2 # keep\n");
    q.as_object_mut().unwrap().remove("node_index");
    q["github_release_pages"]
        .as_object_mut()
        .unwrap()
        .remove(TF);
    q["config"] = json!("{minimumReleaseAge:'1 day'}");
    for (elapsed, expected) in [(1_799, "0.43.3"), (1_800, "0.43.4")] {
        q["time"]["now"] = json!(NOW + elapsed);
        let selected = cli::single(&q);
        assert_eq!(selected["jobs"][0]["updates"][0]["next"], expected);
        let edit = success(&["patch", selected["name"].as_str().unwrap()], &q);
        assert_eq!(edit[FILE], format!("terragrunt {expected} # keep\n"));
    }
}

#[test]
fn an_unrelated_terraform_page_does_not_activate_label_only_asdf() {
    let mut q = scenario("stable");
    q["files"][FILE] = json!("nodejs 14.15.0\n");
    q["files"][".terraform-version"] = json!("1.3.3\n");
    q.as_object_mut().unwrap().remove("node_index");
    q["github_release_pages"]
        .as_object_mut()
        .unwrap()
        .remove(TG);
    q["releases"]["node-version:node"] = json!(["14.15.0"]);
    let selected = cli::single(&q);
    let update = &selected["jobs"][0]["updates"][0];
    assert_eq!(update["dep"]["manager"], "terraform-version");
    let edit = success(&["patch", selected["name"].as_str().unwrap()], &q);
    assert_eq!(edit, json!({".terraform-version":"1.3.5\n"}));
    q["files"][".terraform-version"] = edit[".terraform-version"].clone();
    assert_eq!(success(&["plan"], &q)["groups"], json!([]));
}

#[test]
fn independent_repository_age_and_stability_apply_within_one_manager() {
    let mut q = scenario("age");
    q["config"] = json!(
        "{groupName:'tools',separateMajorMinor:false,minimumReleaseAge:'1 day',packageRules:[{matchPackageNames:['hashicorp/terraform'],ignoreUnstable:false}]}"
    );
    let mut expected = BTreeMap::from([
        ("node".to_owned(), "14.17.6".to_owned()),
        ("hashicorp/terraform".to_owned(), "1.3.5".to_owned()),
        ("gruntwork-io/terragrunt".to_owned(), "0.43.3".to_owned()),
    ]);
    for offset in [0, 1799] {
        q["time"]["now"] = json!(NOW + offset);
        assert_eq!(targets(&q, 3), expected);
    }
    q["time"]["now"] = json!(NOW + 1800);
    expected.insert("gruntwork-io/terragrunt".to_owned(), "0.43.4".to_owned());
    assert_eq!(targets(&q, 3), expected);
    q["time"]["now"] = json!(NOW);
    q["config"] = json!(
        "{groupName:'tools',separateMajorMinor:false,minimumReleaseAge:'1 day',minimumReleaseAgeBuffer:null,packageRules:[{matchPackageNames:['hashicorp/terraform'],ignoreUnstable:false}]}"
    );
    assert_eq!(targets(&q, 3), expected);
}

#[test]
fn a_disabled_package_remains_in_the_buffer_but_not_in_the_patch_set() {
    let mut q = scenario("stable");
    q["config"] = json!(
        "{groupName:'tools',packageRules:[{matchPackageNames:['hashicorp/terraform'],enabled:false}]}"
    );
    let group = group(&q, 2);
    let result = success(&["patch", group["name"].as_str().unwrap()], &q);
    let original = q["files"][FILE].as_str().unwrap();
    assert_eq!(
        result,
        json!({(FILE):original.replace("14.15.0","14.17.6").replace("0.43.2","0.43.4")})
    );
    q["files"][FILE] = result[FILE].clone();
    assert_eq!(success(&["plan"], &q)["groups"], json!([]));
}

fn held(q: &Value) {
    let result = invoke(&["plan"], q);
    assert!(
        !result.status.success() && result.stdout.is_empty(),
        "{:?}",
        q["files"]
    );
}

#[test]
fn an_observation_is_not_shared_with_another_file_or_inferred_from_a_label() {
    let q = scenario("stable");
    for (name, value) in [
        (".nvmrc", "14.15.0\n"),
        ("other/.node-version", "14.15.0\n"),
        (".terraform-version", "1.3.3\n"),
        ("other/.terragrunt-version", "0.43.2\n"),
        ("other/.tool-versions", "nodejs 14.15.0\n"),
    ] {
        let mut other = q.clone();
        other["files"][name] = json!(value);
        held(&other);
    }
    for key in [TF, TG] {
        let mut missing = q.clone();
        missing["github_release_pages"]
            .as_object_mut()
            .unwrap()
            .remove(key);
        missing["releases"][key] = json!(["1.3.5", "0.43.4"]);
        held(&missing);
    }
    let mut missing = q.clone();
    missing.as_object_mut().unwrap().remove("node_index");
    missing["releases"]["node-version:node"] = json!(["14.17.6"]);
    held(&missing);
    let mut missing = q.clone();
    missing
        .as_object_mut()
        .unwrap()
        .remove("github_release_pages");
    held(&missing);

    // In the two-tool case, omitting Node is legitimate. Supplying a
    // label instead of one of the two declared pages is not.
    let mut pair = q;
    pair["files"][FILE] = json!("terraform 1.3.3\nterragrunt 0.43.2\n");
    pair.as_object_mut().unwrap().remove("node_index");
    pair["github_release_pages"]
        .as_object_mut()
        .unwrap()
        .remove(TG);
    pair["releases"][TG] = json!(["0.43.4"]);
    held(&pair);
}

#[test]
fn fallback_versions_aliases_and_ignored_or_ambiguous_rows_are_held() {
    let q = scenario("stable");
    let text = q["files"][FILE].as_str().unwrap();
    for body in [
        text.replace("nodejs", "node"),
        text.replace("14.15.0", "14.15.0 14.14.0"),
        text.replace("Node.js", "renovate: ignore"),
        text.replace("Node.js", "also 14.15.0"),
        text.replace("terraform   ", "terraform\t"),
        text.replace("1.3.3", "1.3.2"),
        format!("{text}terraform 1.3.4\n"),
        format!("{text}python 3.11.4\n"),
    ] {
        let mut held_case = q.clone();
        held_case["files"][FILE] = json!(body);
        held(&held_case);
    }
    let mut names = q;
    names["config"] = json!("{packageRules:[{matchDepNames:['terraform'],enabled:false}]}");
    held(&names);
}

#[test]
fn only_the_pending_terragrunt_pin_becomes_ready_when_its_buffer_expires() {
    let mut q = scenario("age");
    let initial = group(&q, 3);
    let edits = success(&["patch", initial["name"].as_str().unwrap()], &q);
    q["files"][FILE] = edits[FILE].clone();
    // The first lookup already included one day of the three-day age.
    q["time"]["now"] = json!(NOW + 2 * 86_400 + 1_799);
    assert_eq!(success(&["plan"], &q)["groups"], json!([]));
    q["time"]["now"] = json!(NOW + 2 * 86_400 + 1_800);
    let last = cli::single(&q);
    let update = &last["jobs"][0]["updates"][0];
    assert_eq!(update["dep"]["name"], "gruntwork-io/terragrunt");
    assert_eq!(update["dep"]["current"], "0.43.3");
    assert_eq!(update["next"], "0.43.4");
    let final_edit = success(&["patch", last["name"].as_str().unwrap()], &q);
    let expected = edits[FILE].as_str().unwrap().replace("0.43.3", "0.43.4");
    assert_eq!(final_edit, json!({(FILE):expected}));
    q["files"][FILE] = final_edit[FILE].clone();
    assert_eq!(success(&["plan"], &q)["groups"], json!([]));
}
