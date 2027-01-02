//! Offline ordinary original source parity gates. The compact request fixture
//! contains exact previously measured original source data and canonical
//! hashes of independent pinned source expectations, not native golden output.
use renovo::planner::operations::composite::{
    complete_tree_artifact, complete_tree_candidate, complete_tree_source,
};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Seek, Write},
    path::Path,
    process::Command,
    sync::OnceLock,
};

const RAW: &str = include_str!("support/original_complete_tree_cases.json");
const RAW_SHA: &str = "4f72665824c4bf9e4e8e48d26111c7bf287465559c50997bb408dd764243b0f9";
const PI: &str = "pi-speed-mode";
const ESLINT: &str = "eslint-plugin-with-tsc-error";
fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}
fn frozen() -> &'static Value {
    static FIXTURE: OnceLock<Value> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        assert_eq!(sha(RAW.as_bytes()), RAW_SHA);
        serde_json::from_str(RAW).unwrap()
    })
}
fn canonical(v: &Value) -> Value {
    match v {
        Value::Object(m) => {
            let ordered = m
                .iter()
                .map(|(k, v)| (k.clone(), canonical(v)))
                .collect::<BTreeMap<_, _>>();
            Value::Object(ordered.into_iter().collect())
        }
        Value::Array(a) => Value::Array(a.iter().map(canonical).collect()),
        _ => v.clone(),
    }
}
fn hash(v: &Value) -> String {
    sha(&serde_json::to_vec(&canonical(v)).unwrap())
}
fn array(v: &Value) -> &[Value] {
    v.as_array().expect("array")
}
fn text(v: &Value) -> &str {
    v.as_str().expect("string")
}
fn project(v: &Value, keys: &Value) -> Value {
    let mut out = Map::new();
    for key in array(keys) {
        let key = text(key);
        out.insert(
            key.to_owned(),
            v.get(key)
                .unwrap_or_else(|| panic!("missing expected source field {key}"))
                .clone(),
        );
    }
    Value::Object(out)
}
fn rows(v: &Value, keys: &Value) -> Value {
    Value::Array(array(v).iter().map(|r| project(r, keys)).collect())
}
fn want_hash(actual: &Value, expected: &Value, label: &str) {
    assert_eq!(hash(actual), text(expected), "{label}");
}
fn source_request(project_name: &str) -> Value {
    let root = frozen();
    let source = &root["projects"][project_name];
    let mut profile = source["profile"].clone();
    profile["recommended_groups"] = root["recommended_groups"].clone();
    json!({"schema":1,"profile":profile,"workflow":source["workflow"],"project":project_name,"tree_fixture":root["tree_fixture"]})
}
fn candidate_request(project_name: &str, case: &Value) -> Value {
    let source = &frozen()["projects"][project_name];
    json!({"schema":1,"extraction":source_request(project_name),"observed":case["observed"],"trusted":source["trusted"]})
}
fn check_extraction(report: &Value, expected: &Value) {
    assert_eq!(report["finite_fixed_tree_extraction_complete"], true);
    for key in [
        "generalized_manager_discovery_complete",
        "full_tree_candidate_scope_complete",
        "actual_registry_verified",
        "artifact_complete",
        "executable",
    ] {
        assert_eq!(report[key], false, "{key}");
    }
    assert_eq!(report["source_declaration_count"], expected["declarations"]);
    assert_eq!(
        report["source_lookup_eligible_count"],
        expected["lookup_eligible"]
    );
    assert_eq!(
        report["source_extraction_skip_count"],
        expected["skip_count"]
    );
    want_hash(
        &rows(&report["inventory"], &expected["inventory_keys"]),
        &expected["inventory_sha256"],
        "source extraction inventory",
    );
    want_hash(
        &rows(&report["manager_matches"], &expected["match_keys"]),
        &expected["matches_sha256"],
        "source manager matching",
    );
    want_hash(
        &rows(&report["package_files"], &expected["file_keys"]),
        &expected["package_files_sha256"],
        "source package-file owners",
    );
}
fn check_candidates(actual: &Value, expected: &Value) {
    assert_eq!(
        actual["finite_complete_tree_source_candidate_complete"],
        true
    );
    for key in [
        "full_config_supported",
        "full_repository_plan",
        "actual_registry_verified",
        "artifact_complete",
        "executable",
    ] {
        assert_eq!(actual[key], false, "{key}");
    }
    let flat = array(&actual["flattened"]);
    assert_eq!(flat.len() as u64, expected["flattened"].as_u64().unwrap());
    assert!(flat.iter().all(|p| p["executable"] == false));
    want_hash(
        &rows(&actual["flattened"], &expected["flat_keys"]),
        &expected["flattened_sha256"],
        "source flattened members",
    );
    let branches = array(&actual["branches"]);
    assert_eq!(
        branches.len() as u64,
        expected["branches"].as_u64().unwrap()
    );
    let mut members = 0usize;
    let mut projected = Vec::new();
    for branch in branches {
        assert_eq!(branch["finite_membership_complete"], true);
        assert_eq!(branch["merge_authorized"], false);
        assert_eq!(branch["executable"], false);
        let mut p = project(branch, &expected["branch_keys"]);
        let selected = array(&branch["member_indices"]);
        members += selected.len();
        p["members"] = Value::Array(
            selected
                .iter()
                .map(|i| {
                    project(
                        &flat[usize::try_from(i.as_u64().unwrap()).unwrap()],
                        &expected["member_keys"],
                    )
                })
                .collect(),
        );
        projected.push(p);
    }
    assert_eq!(members as u64, expected["members"].as_u64().unwrap());
    want_hash(
        &Value::Array(projected),
        &expected["branches_sha256"],
        "actual source branch/members/order",
    );
    let mut occurrences = Vec::new();
    for row in array(&actual["occurrence_reviews"]) {
        assert_eq!(row["complete"], true);
        let mut p = project(row, &expected["occurrence_keys"]);
        p["proposals"] = rows(&row["proposals"], &expected["update_keys"]);
        occurrences.push(p);
    }
    want_hash(
        &Value::Array(occurrences),
        &expected["occurrences_sha256"],
        "source lookup proposals",
    );
    want_hash(
        &actual["membership_drops"],
        &expected["drops_sha256"],
        "source collision/pending handling",
    );
    let responses = array(&actual["responses"]);
    assert_eq!(
        responses.len() as u64,
        expected["responses"].as_u64().unwrap()
    );
    assert!(
        responses
            .iter()
            .all(|r| r["status"] == "reviewed_finite" && r["actual_registry_verified"] == false)
    );
}
fn check_source_literals(project_name: &str) {
    let source = &frozen()["projects"][project_name];
    for (index, case) in array(&source["cases"]).iter().enumerate() {
        let q = candidate_request(project_name, case);
        let actual = serde_json::to_value(
            complete_tree_artifact::inspect(serde_json::from_value(q.clone()).unwrap()).unwrap(),
        )
        .unwrap();
        let candidates = &actual["candidates"];
        let expected = &case["expected"];
        check_extraction(&candidates["extraction"], &source["expected_extraction"]);
        check_candidates(candidates, expected);
        assert_eq!(actual["finite_complete_tree_literal_review_complete"], true);
        assert_eq!(
            actual["all_source_literal_sequences_complete"],
            expected["all_literal_sequences_complete"]
        );
        assert_eq!(actual["artifact_complete"], false);
        assert_eq!(actual["executable"], false);
        let literal = &actual["source_literal_artifact_witness"];
        assert!(
            array(literal)
                .iter()
                .all(|b| !array(&b["operational_holds"]).is_empty()
                    && b["artifact_complete"] == false
                    && b["executable"] == false)
        );
        want_hash(
            &rows(literal, &expected["literal_keys"]),
            &expected["literals_sha256"],
            "source literal steps and exact file bytes",
        );
        if index == 0 {
            // The direct public library wrappers must reproduce the same
            // underlying source and candidate results, not only the nested
            // typed literal path. One documented ordinary case for each.
            if project_name == ESLINT {
                let direct = serde_json::to_value(
                    complete_tree_source::inspect(
                        serde_json::from_value(q["extraction"].clone()).unwrap(),
                    )
                    .unwrap(),
                )
                .unwrap();
                assert_eq!(direct, candidates["extraction"]);
            } else {
                let direct = serde_json::to_value(
                    complete_tree_candidate::inspect(serde_json::from_value(q).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(direct, *candidates);
            }
        }
    }
}
#[test]
fn frozen_original_eslint_source_candidate_and_literals() {
    check_source_literals(ESLINT);
}
#[test]
fn frozen_original_pi_source_candidate_and_literals() {
    check_source_literals(PI);
}

// The actual local Git endpoints depend on current working directory. A
// separate CLI subprocess avoids mutating the integration test process's cwd
// and retains only normal PATH plus the trusted coverage runner profile path.
// No checkout, package install, source execution, remote or provider action.
fn git(repo: &Path, args: &[&str], input: &[u8]) -> Vec<u8> {
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(input).unwrap();
    file.rewind().unwrap();
    let output = Command::new("git")
        .current_dir(repo)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("HOME", repo)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env(
            "GIT_CONFIG_GLOBAL",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env(
            "GIT_CONFIG_SYSTEM",
            if cfg!(windows) { "NUL" } else { "/dev/null" },
        )
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .env("GIT_AUTHOR_NAME", "Renovo fixture")
        .env("GIT_AUTHOR_EMAIL", "fixture@example.invalid")
        .env("GIT_COMMITTER_NAME", "Renovo fixture")
        .env("GIT_COMMITTER_EMAIL", "fixture@example.invalid")
        .env("GIT_AUTHOR_DATE", "2000-01-01T00:00:00+00:00")
        .env("GIT_COMMITTER_DATE", "2000-01-01T00:00:00+00:00")
        .args([
            "-c",
            if cfg!(windows) {
                "core.hooksPath=NUL"
            } else {
                "core.hooksPath=/dev/null"
            },
        ])
        .args(args)
        .stdin(file)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}
fn id(repo: &Path, args: &[&str], input: &[u8]) -> String {
    String::from_utf8(git(repo, args, input))
        .unwrap()
        .trim()
        .to_owned()
}
fn make_tree(
    repo: &Path,
    blobs: &BTreeMap<String, String>,
    dirs: &BTreeMap<String, String>,
    prefix: &str,
) -> String {
    let mut entries = Vec::new();
    let mut subdirs = std::collections::BTreeSet::new();
    for (path, blob) in blobs {
        let Some(rest) = path.strip_prefix(prefix) else {
            continue;
        };
        if let Some((sub, _)) = rest.split_once('/') {
            subdirs.insert(sub.to_owned());
        } else {
            entries.extend_from_slice(format!("100644 blob {blob}\t{rest}\0").as_bytes());
        }
    }
    for dir in subdirs {
        let key = format!("{prefix}{dir}");
        let child = make_tree(repo, blobs, dirs, &format!("{key}/"));
        assert_eq!(&child, dirs.get(&key).expect("known source dir"));
        entries.extend_from_slice(format!("040000 tree {child}\t{dir}\0").as_bytes());
    }
    id(repo, &["mktree", "-z"], &entries)
}
fn fixture_git(repo: &Path, project_name: &str, expected: &Value) {
    let root = frozen();
    let source = &root["projects"][project_name];
    let profile = &source["profile"];
    let metadata: Value = serde_json::from_str(text(&root["tree_fixture"])).unwrap();
    let original = &metadata["repositories"][project_name];
    let remaining: Value = serde_json::from_str(include_str!(
        "../fixtures/original-complete-tree-source/remaining-blobs.reference.json"
    ))
    .unwrap();
    let mut files = BTreeMap::from([
        (
            "package.json".to_owned(),
            text(&profile["manifest"]).to_owned(),
        ),
        (
            "renovate.json5".to_owned(),
            text(&profile["config"]).to_owned(),
        ),
        (
            text(&profile["basis"]["lock_path"]).to_owned(),
            text(&profile["lock"]).to_owned(),
        ),
    ]);
    if !source["workflow"].is_null() {
        assert!(
            files
                .insert(
                    text(&source["workflow"]["path"]).to_owned(),
                    text(&source["workflow"]["contents"]).to_owned()
                )
                .is_none()
        );
    }
    for entries in [
        &original["additional_files"],
        &remaining["repositories"][project_name]["remaining_files"],
    ] {
        for r in array(entries) {
            assert!(
                files
                    .insert(text(&r["path"]).to_owned(), text(&r["content"]).to_owned())
                    .is_none()
            );
        }
    }
    assert_eq!(files.len(), 20);
    let format = if project_name == PI {
        "--object-format=sha256"
    } else {
        "--object-format=sha1"
    };
    git(
        repo,
        &["init", "--quiet", "--initial-branch=main", format],
        b"",
    );
    let mut blobs = BTreeMap::new();
    let mut dirs = BTreeMap::new();
    for row in array(&original["rows"]) {
        let path = text(&row["path"]);
        let expected_sha = text(&row["sha"]);
        assert!(
            path.split('/')
                .all(|p| !matches!(p, "" | "." | ".." | ".git"))
        );
        match text(&row["type"]) {
            "blob" => {
                assert_eq!(row["mode"], "100644");
                let value = files.get(path).expect("original source blob");
                assert_eq!(value.len() as u64, row["size"].as_u64().unwrap());
                let actual = id(repo, &["hash-object", "-w", "--stdin"], value.as_bytes());
                assert_eq!(actual, expected_sha);
                assert!(blobs.insert(path.to_owned(), actual).is_none());
            }
            "tree" => {
                assert_eq!(row["mode"], "040000");
                assert!(
                    dirs.insert(path.to_owned(), expected_sha.to_owned())
                        .is_none()
                );
            }
            _ => panic!("unknown fixture mode"),
        }
    }
    assert_eq!(blobs.len(), files.len());
    let tree = make_tree(repo, &blobs, &dirs, "");
    assert_eq!(tree, text(&expected["source_tree"]));
    let local = id(
        repo,
        &["commit-tree", &tree],
        b"Inert original pinned source tree fixture\n",
    );
    assert_eq!(local, text(&expected["local_base"]));
    assert_ne!(local, text(&expected["source_base"]));
    git(repo, &["update-ref", "refs/heads/main", &local], b"");
    git(repo, &["read-tree", &local], b"");
}
fn invoke(repo: &Path, mode: &str, args: &[&str], request: &Value) -> Value {
    let mut file = tempfile::tempfile().unwrap();
    serde_json::to_writer(&mut file, request).unwrap();
    file.rewind().unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_renovo"));
    cmd.current_dir(repo)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .arg(mode)
        .args(args)
        .stdin(file);
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        cmd.env("LLVM_PROFILE_FILE", profile);
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success() && out.stderr.is_empty(),
        "{mode}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}
fn root_state(repo: &Path) -> (String, Vec<u8>, Vec<u8>) {
    assert_eq!(fs::read_dir(repo).unwrap().count(), 1);
    assert!(repo.join(".git").is_dir());
    (
        id(repo, &["rev-parse", "HEAD"], b""),
        git(repo, &["ls-files", "--stage", "-z"], b""),
        fs::read(repo.join(".git/index")).unwrap(),
    )
}
fn roster(repo: &Path, revision: &str) -> BTreeMap<String, String> {
    git(repo, &["ls-tree", "-r", "-z", revision], b"")
        .split(|b| *b == 0)
        .filter(|r| !r.is_empty())
        .map(|r| {
            let s = std::str::from_utf8(r).unwrap();
            let (meta, path) = s.split_once('\t').unwrap();
            (path.into(), meta.into())
        })
        .collect()
}
// The archived Node 24 train changes one shared response; reuse the
// already pinned Pi source, policy and all twelve other response keys.
fn pi_node24_request() -> (Value, Value) {
    const RAW: &str = include_str!("support/original_pi_node24_case.json");
    assert_eq!(
        sha(RAW.as_bytes()),
        "861ac4bc88162111fb8205def003ccfb5d2f0c8f24014aaa39a4e87e33cfe8a1"
    );
    let fixture: Value = serde_json::from_str(RAW).unwrap();
    let source = &frozen()["projects"][PI];
    let case = array(&source["cases"])
        .iter()
        .find(|c| c["name"] == "common_currents")
        .unwrap();
    let mut candidate = candidate_request(PI, case);
    let receipt = &fixture["receipt"];
    for base in [
        "/extraction/profile/basis/base",
        "/extraction/workflow/basis/base",
        "/observed/basis/base",
        "/trusted/policy/basis/base",
    ] {
        *candidate.pointer_mut(base).unwrap() = receipt["source_base"].clone();
    }
    let responses = candidate["observed"]["responses"].as_array_mut().unwrap();
    assert_eq!(responses.len(), 13);
    let node = responses
        .iter_mut()
        .find(|r| r["key"] == fixture["node"]["key"])
        .unwrap();
    *node = fixture["node"].clone();
    let request = json!({"schema":1,"candidate_request":candidate,
                         "local_base":receipt["local_base"],"source_tree":receipt["source_tree"]});
    (request, fixture)
}

#[test]
fn frozen_original_pi_node24_all_candidates_and_literals() {
    let (request, fixture) = pi_node24_request();
    let candidate = serde_json::from_value(request["candidate_request"].clone()).unwrap();
    let result = serde_json::to_value(complete_tree_artifact::inspect(candidate).unwrap()).unwrap();
    let expected = &fixture["expected"];
    let actual = &result["candidates"];
    check_extraction(
        &actual["extraction"],
        &frozen()["projects"][PI]["expected_extraction"],
    );
    check_candidates(actual, expected);
    assert_eq!(
        actual["observation_sha256"],
        fixture["receipt"]["source_observation_sha256"]
    );
    assert_eq!(
        actual["trusted_sha256"],
        fixture["receipt"]["source_trusted_sha256"]
    );
    assert_eq!(result["finite_complete_tree_literal_review_complete"], true);
    assert_eq!(result["all_source_literal_sequences_complete"], false);
    assert_eq!(result["artifact_complete"], false);
    assert_eq!(result["executable"], false);
    want_hash(
        &rows(
            &result["source_literal_artifact_witness"],
            &expected["literal_keys"],
        ),
        &expected["literals_sha256"],
        "entire Pi Node 24 original literal sequence",
    );
}

#[test]
fn frozen_original_pi_node24_one_file_local_lifecycle() {
    let (request, fixture) = pi_node24_request();
    let receipt = &fixture["receipt"];
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    fixture_git(repo, PI, receipt);
    let initial = root_state(repo);
    let before = roster(repo, &initial.0);
    assert_eq!(before.len(), 20);
    let run = |action: &str, args: &[&str]| {
        invoke(
            repo,
            &format!("{action}-original-pi-node24"),
            args,
            &request,
        )
    };
    assert_eq!(run("verify", &[]), *receipt);
    assert_eq!(root_state(repo), initial);
    let review = text(&receipt["review_sha256"]);
    let first = run("branch", &[review]);
    assert_eq!(first["local"]["created"], true);
    assert_eq!(first["source_branch"], "renovate/node-24.x");
    for key in [
        "runtime_verified",
        "whole_artifact_complete",
        "remote_stage",
    ] {
        assert_eq!(first[key], false);
    }
    let commit = text(&first["local"]["commit"]);
    let target = text(&receipt["target_tree"]);
    assert_eq!(
        id(repo, &["rev-parse", &format!("{commit}^{{tree}}")], b""),
        target
    );
    assert_eq!(
        id(repo, &["rev-parse", &format!("{commit}^")], b""),
        initial.0
    );
    let after = roster(repo, commit);
    assert!(before.keys().eq(after.keys()));
    let changed = before
        .iter()
        .filter_map(|(k, v)| (after.get(k) != Some(v)).then_some(k.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(changed, [".node-version"]);
    assert_eq!(
        git(repo, &["show", &format!("{commit}:.node-version")], b""),
        b"24.22.3\n"
    );
    let args = [review, target, commit];
    let stage = run("stage-check", &args);
    assert_eq!(stage["files"], 1);
    assert_eq!(stage["reviewed_only"], true);
    assert_eq!(stage["remote_stage"], false);
    let again = run("branch", &[review]);
    assert_eq!(again["local"]["created"], false);
    assert_eq!(again["local"]["commit"], commit);
    assert_eq!(run("withdraw", &args)["withdrawn"], true);
    assert_eq!(root_state(repo), initial);
    assert_eq!(run("restore", &args)["restored"], true);
    assert_eq!(run("stage-check", &args), stage);
    assert_eq!(root_state(repo), initial);
}

// Exact response mappings from the pinned datasource feed both consumers.
// This cargo fixture keeps only input fields read by the source schema.
// The independent comparator additionally exercises the unmodified index.
fn check_node_index(historical: bool) {
    const RAW: &str = include_str!("support/original_node_index_cases.json");
    assert_eq!(
        sha(RAW.as_bytes()),
        "b22264ebf0c1525c1622547efedddccf5ccdbcd73f5d619941c0098807122948"
    );
    let fixture: Value = serde_json::from_str(RAW).unwrap();
    let (request, verified) = pi_node24_request();
    let mut checked = 0;
    for case in array(&fixture["cases"]) {
        if (case["name"] == "upstream_six") != historical {
            continue;
        }
        let key = &verified["node"]["key"];
        let mut q = request["candidate_request"].clone();
        let responses = q["observed"]["responses"].as_array_mut().unwrap();
        let node = responses.iter_mut().find(|r| r["key"] == *key).unwrap();
        node["response"] = case["response"].clone();
        let request = serde_json::from_value(q).unwrap();
        let result =
            serde_json::to_value(complete_tree_artifact::inspect(request).unwrap()).unwrap();
        let actual = &result["candidates"];
        check_extraction(
            &actual["extraction"],
            &frozen()["projects"][PI]["expected_extraction"],
        );
        assert_eq!(actual["node_index_projection"], case["projection"]);
        let incoming = array(&actual["responses"])
            .iter()
            .find(|r| r["key"] == *key)
            .unwrap();
        assert_eq!(incoming["response_sha256"], case["input_row_sha256"]);
        assert_eq!(incoming["actual_registry_verified"], false);
        assert_ne!(
            actual["observation_sha256"],
            verified["receipt"]["source_observation_sha256"]
        );
        assert_eq!(
            actual["trusted_sha256"],
            verified["receipt"]["source_trusted_sha256"]
        );
        assert_eq!(result["artifact_complete"], false);
        assert_eq!(result["executable"], false);
        if historical {
            // Only v14/16 in this real old fixture: no v24 current row.
            let node = array(&actual["occurrence_reviews"])
                .iter()
                .find(|r| r["manager"] == "nodenv")
                .unwrap();
            assert_eq!(node["hold_reason"], "held_nodenv_current_not_observed");
            assert_eq!(
                actual["finite_complete_tree_source_candidate_complete"],
                false
            );
            assert_eq!(
                result["finite_complete_tree_literal_review_complete"],
                false
            );
            assert!(array(&result["source_literal_artifact_witness"]).is_empty());
        } else {
            let expected = &case["expected"];
            check_candidates(actual, expected);
            assert_eq!(result["finite_complete_tree_literal_review_complete"], true);
            assert_eq!(
                result["all_source_literal_sequences_complete"],
                expected["all_literal_sequences_complete"]
            );
            want_hash(
                &rows(
                    &result["source_literal_artifact_witness"],
                    &expected["literal_keys"],
                ),
                &expected["literals_sha256"],
                "complete source Node index literal sequences",
            );
        }
        checked += 1;
    }
    assert_eq!(checked, if historical { 1 } else { 3 });
}

#[test]
fn frozen_original_pi_node_index_historical_mapping() {
    check_node_index(true);
}

#[test]
fn frozen_original_pi_node_index_lts_and_release_age() {
    check_node_index(false);
}

fn check_typed_local(project_name: &str) {
    let source = &frozen()["projects"][project_name];
    let receipt = &source["expected_pin_receipt"];
    let case = array(&source["cases"])
        .iter()
        .find(|c| c["name"] == "common_currents")
        .unwrap();
    let mut candidate = candidate_request(project_name, case);
    let base = text(&receipt["source_base"]);
    candidate["extraction"]["profile"]["basis"]["base"] = json!(base);
    if !candidate["extraction"]["workflow"].is_null() {
        candidate["extraction"]["workflow"]["basis"]["base"] = json!(base);
    }
    candidate["observed"]["basis"]["base"] = json!(base);
    candidate["trusted"]["policy"]["basis"]["base"] = json!(base);
    let request = json!({"schema":1,"candidate_request":candidate,"local_base":receipt["local_base"],"source_tree":receipt["source_tree"]});
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    fixture_git(repo, project_name, receipt);
    let initial = root_state(repo);
    let baseline = roster(repo, &initial.0);
    assert_eq!(baseline.len(), 20);
    let suffix = if project_name == PI {
        "original-tree-pins"
    } else {
        "original-eslint-tree-pins"
    };
    let run =
        |prefix: &str, args: &[&str]| invoke(repo, &format!("{prefix}-{suffix}"), args, &request);
    assert_eq!(run("verify", &[]), *receipt);
    let digest = text(&receipt["review_sha256"]);
    let branch = run("branch", &[digest]);
    let local = &branch["local"];
    assert_eq!(local["created"], true);
    assert_eq!(branch["source_branch"], receipt["source_branch"]);
    assert_eq!(branch["whole_artifact_complete"], false);
    assert_eq!(branch["remote_stage"], false);
    let commit = text(&local["commit"]);
    let tree = id(repo, &["rev-parse", &format!("{commit}^{{tree}}")], b"");
    assert_eq!(tree, text(&source["expected_pin_target_tree"]));
    let actual = roster(repo, commit);
    assert_eq!(actual.len(), baseline.len());
    let changed = actual
        .iter()
        .filter_map(|(k, v)| (baseline.get(k) != Some(v)).then_some(k.as_str()))
        .collect::<Vec<_>>();
    let lock = if project_name == PI {
        "pnpm-lock.yaml"
    } else {
        "yarn.lock"
    };
    assert_eq!(changed, vec!["package.json", lock]);
    for (path, digest_key) in [
        ("package.json", "candidate_manifest_sha256"),
        (lock, "candidate_lock_sha256"),
    ] {
        let contents = git(repo, &["show", &format!("{commit}:{path}")], b"");
        assert_eq!(sha(&contents), text(&receipt[digest_key]));
    }
    let stage = run("stage-check", &[digest, &tree, commit]);
    assert_eq!(stage["files"], 2);
    assert_eq!(stage["reviewed_only"], true);
    assert_eq!(stage["remote_stage"], false);
    let retry = run("branch", &[digest]);
    assert_eq!(retry["local"]["created"], false);
    assert_eq!(retry["local"]["commit"], commit);
    assert_eq!(run("withdraw", &[digest, &tree, commit])["withdrawn"], true);
    assert_eq!(run("restore", &[digest, &tree, commit])["restored"], true);
    assert_eq!(run("stage-check", &[digest, &tree, commit]), stage);
    assert_eq!(root_state(repo), initial);
}
#[test]
fn frozen_original_pi_typed_local_component() {
    check_typed_local(PI);
}
#[test]
fn frozen_original_eslint_typed_local_component() {
    check_typed_local(ESLINT);
}

// Supplementary independently fixed positive receipts. The original fixture
// and four ordinary tests above are unchanged; both new requests reconstruct
// from the same frozen cases, with source observation identity as measured.
const EXTRA_RAW: &str = include_str!("support/original_complete_tree_extra_cases.json");
const EXTRA_SHA: &str = "6f047a600f50780300b9a153d46cb590a18ed38d513f083a81092e1ca495c751";
fn extra_frozen() -> &'static Value {
    static FIXTURE: OnceLock<Value> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        assert_eq!(sha(EXTRA_RAW.as_bytes()), EXTRA_SHA);
        let v: Value = serde_json::from_str(EXTRA_RAW).unwrap();
        assert_eq!(v["original_fixture_sha256"], RAW_SHA);
        v
    })
}
fn extra_eslint_candidate(case_name: &str, receipt: &Value) -> Value {
    let source = &frozen()["projects"][ESLINT];
    let case = array(&source["cases"])
        .iter()
        .find(|case| case["name"] == case_name)
        .unwrap();
    let mut candidate = candidate_request(ESLINT, case);
    assert!(candidate["extraction"]["workflow"].is_null());
    let base = &receipt["source_base"];
    candidate["extraction"]["profile"]["basis"]["base"] = base.clone();
    candidate["observed"]["basis"]["base"] = base.clone();
    candidate["trusted"]["policy"]["basis"]["base"] = base.clone();
    candidate
}

#[test]
fn frozen_original_eslint_mixed_typed_local_component() {
    let expected = &extra_frozen()["mixed"];
    let receipt = &expected["receipt"];
    let mut candidate = extra_eslint_candidate("common_currents", receipt);
    let responses = candidate["observed"]["responses"].as_array_mut().unwrap();
    let mut matching = responses.iter_mut().filter(|row| {
        row["key"]["datasource"] == "github-tags"
            && row["key"]["package_name"] == receipt["action_name"]
    });
    let response = matching.next().unwrap();
    assert!(matching.next().is_none());
    let releases = response["response"]["response"]["raw_releases"]
        .as_array_mut()
        .unwrap();
    assert_eq!(releases.len(), 1);
    assert_eq!(releases[0]["tag"], receipt["action_ref"]);
    assert_eq!(releases[0]["digest"], expected["synthetic_action_digest"]);
    releases[0]["digest"] = receipt["action_commit"].clone();
    let request = json!({"schema":1,"candidate_request":candidate,"local_base":receipt["local_base"],"source_tree":receipt["source_tree"]});
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    fixture_git(repo, ESLINT, receipt);
    let initial = root_state(repo);
    let baseline = roster(repo, &initial.0);
    assert_eq!(baseline.len(), 20);
    let run = |prefix: &str, args: &[&str]| {
        invoke(
            repo,
            &format!("{prefix}-original-eslint-mixed-tree-pins"),
            args,
            &request,
        )
    };
    assert_eq!(run("verify", &[]), *receipt);
    let digest = text(&receipt["review_sha256"]);
    let branch = run("branch", &[digest]);
    let local = &branch["local"];
    assert_eq!(local["created"], true);
    assert_eq!(branch["source_branch"], receipt["source_branch"]);
    assert_eq!(branch["whole_artifact_complete"], false);
    assert_eq!(branch["remote_stage"], false);
    let commit = text(&local["commit"]);
    let tree = id(repo, &["rev-parse", &format!("{commit}^{{tree}}")], b"");
    assert_eq!(tree, text(&expected["target_tree"]));
    let actual = roster(repo, commit);
    assert_eq!(actual.len(), baseline.len());
    let changed = actual
        .iter()
        .filter_map(|(k, v)| (baseline.get(k) != Some(v)).then_some(k.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(
        changed,
        vec![".github/workflows/build.yml", "package.json", "yarn.lock"]
    );
    for (path, key) in [
        (".github/workflows/build.yml", "candidate_workflow_sha256"),
        ("package.json", "candidate_manifest_sha256"),
        ("yarn.lock", "candidate_lock_sha256"),
    ] {
        assert_eq!(
            sha(&git(repo, &["show", &format!("{commit}:{path}")], b"")),
            text(&receipt[key])
        );
    }
    let stage = run("stage-check", &[digest, &tree, commit]);
    assert_eq!(stage["files"], 3);
    assert_eq!(stage["reviewed_only"], true);
    assert_eq!(stage["remote_stage"], false);
    assert_eq!(stage["action_runtime_verified"], false);
    assert_eq!(stage["post_update_worker_executed"], false);
    let retry = run("branch", &[digest]);
    assert_eq!(retry["local"]["created"], false);
    assert_eq!(retry["local"]["commit"], commit);
    assert_eq!(run("withdraw", &[digest, &tree, commit])["withdrawn"], true);
    assert_eq!(run("restore", &[digest, &tree, commit])["restored"], true);
    assert_eq!(run("stage-check", &[digest, &tree, commit]), stage);
    assert_eq!(root_state(repo), initial);
}

#[test]
fn frozen_original_eslint_historical_range_readonly_component() {
    use renovo::planner::operations::composite::original_historical_range;
    let receipt = &extra_frozen()["historical"]["receipt"];
    let candidate = extra_eslint_candidate("historical_compare_versions_6_1_0", receipt);
    let archive = include_str!(
        "../fixtures/original-complete-tree-source/historical-eslint-compare-versions-archives.reference.json"
    );
    assert_eq!(
        sha(archive.as_bytes()),
        text(&receipt["archive_reference_sha256"])
    );
    let request = json!({"schema":1,"candidate_request":candidate,"archive_reference":archive});
    let direct = serde_json::to_value(
        original_historical_range::verify(serde_json::from_value(request.clone()).unwrap())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(direct, *receipt);
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        invoke(
            dir.path(),
            "verify-original-eslint-historical-range",
            &[],
            &request
        ),
        *receipt
    );
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

// The separately approved historical local component has a different exact
// branch/tree and approval from every existing locked-current pin receipt.
// Its target and digest came from the independent source/object oracle.
#[test]
fn frozen_original_eslint_historical_range_local_component() {
    const BASE: &str = "70283b74d66f9d9255af58ba76c19005acaed634";
    const TARGET: &str = "28beb0f423e870c7cb6390195ae0d390c640da4f";
    const REVIEW: &str = "457d2c68106e8bd9671461ec8dd8ebb2be359087fad3ff990e690e940d6ac5ef";
    let component = &extra_frozen()["historical"]["receipt"];
    let candidate = extra_eslint_candidate("historical_compare_versions_6_1_0", component);
    let archive = include_str!(
        "../fixtures/original-complete-tree-source/historical-eslint-compare-versions-archives.reference.json"
    );
    assert_eq!(
        sha(archive.as_bytes()),
        text(&component["archive_reference_sha256"])
    );
    let request = json!({
        "schema":1, "component_request":{"schema":1,"candidate_request":candidate,"archive_reference":archive},
        "local_base": BASE, "source_tree":component["source_tree"]
    });
    let wanted = json!({
        "schema":1, "source_branch":component["source_branch"], "local_base":BASE,
        "source_tree":component["source_tree"], "target_tree":TARGET, "component":component,
        "review_sha256":REVIEW, "local_tree_component_complete":true,
        "source_post_update_complete":false, "runtime_verified":false,
        "whole_artifact_complete":false, "remote_stage":false
    });
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    fixture_git(
        repo,
        ESLINT,
        &json!({"local_base":BASE,"source_tree":component["source_tree"],"source_base":component["source_base"]}),
    );
    let initial = root_state(repo);
    let baseline = roster(repo, BASE);
    assert_eq!(baseline.len(), 20);
    let run = |prefix: &str, args: &[&str]| {
        invoke(
            repo,
            &format!("{prefix}-original-eslint-historical-tree-range"),
            args,
            &request,
        )
    };
    assert_eq!(run("verify", &[]), wanted);
    let branch = run("branch", &[REVIEW]);
    let local = &branch["local"];
    assert_eq!(local["created"], true);
    assert_eq!(branch["source_branch"], component["source_branch"]);
    assert_eq!(branch["whole_artifact_complete"], false);
    assert_eq!(branch["remote_stage"], false);
    let commit = text(&local["commit"]);
    assert_eq!(
        id(repo, &["show", "--no-patch", "--format=%T %P", commit], b""),
        format!("{TARGET} {BASE}")
    );
    let candidate = roster(repo, commit);
    assert_eq!(candidate.len(), 20);
    let changed = candidate
        .iter()
        .filter_map(|(k, v)| (baseline.get(k) != Some(v)).then_some(k.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(changed, vec!["package.json", "yarn.lock"]);
    for (path, key) in [
        ("package.json", "candidate_manifest_sha256"),
        ("yarn.lock", "candidate_lock_sha256"),
    ] {
        assert_eq!(
            sha(&git(repo, &["show", &format!("{commit}:{path}")], b"")),
            text(&component[key])
        );
    }
    let stage = run("stage-check", &[REVIEW, TARGET, commit]);
    assert_eq!(stage["files"], 2);
    assert_eq!(stage["reviewed_only"], true);
    assert_eq!(stage["source_post_update_complete"], false);
    assert_eq!(stage["runtime_verified"], false);
    assert_eq!(stage["remote_stage"], false);
    let retry = run("branch", &[REVIEW]);
    assert_eq!(retry["local"]["created"], false);
    assert_eq!(retry["local"]["commit"], commit);
    assert_eq!(
        run("withdraw", &[REVIEW, TARGET, commit])["withdrawn"],
        true
    );
    assert_eq!(run("restore", &[REVIEW, TARGET, commit])["restored"], true);
    assert_eq!(run("stage-check", &[REVIEW, TARGET, commit]), stage);
    assert_eq!(root_state(repo), initial);
}

// Two complete original common-current readonly controller positives. Small,
// independent source roster expectations reuse all prior raw input fixtures.
const WHOLE_RAW: &str = include_str!("support/original_whole_lifecycle_cases.json");
const WHOLE_SHA: &str = "32ba29d9c4177431e4d620c8fd708ecaaf9ea235dc563a9f68e4c38cdb615ee0";
fn whole_frozen() -> &'static Value {
    static FIXTURE: OnceLock<Value> = OnceLock::new();
    FIXTURE.get_or_init(|| {
        assert_eq!(sha(WHOLE_RAW.as_bytes()), WHOLE_SHA);
        let value: Value = serde_json::from_str(WHOLE_RAW).unwrap();
        assert_eq!(value["original_fixture_sha256"], RAW_SHA);
        assert_eq!(value["extra_fixture_sha256"], EXTRA_SHA);
        value
    })
}

fn assert_original_static_body(project: &str, repo: &Path, mut request: Value, original: &Value) {
    const RAW: &str =
        include_str!("../fixtures/original-complete-tree-source/branch-static-body.reference.json");
    assert_eq!(
        sha(RAW.as_bytes()),
        "34f1c1785eea2783f3c2d8572a6e2e4ab6a7897ca1de89c0faac03f20b0a4253"
    );
    let fixture: Value = serde_json::from_str(RAW).unwrap();
    assert_eq!(fixture["scenario"], "common_currents");
    assert_eq!(fixture["static_template_only"], true);
    assert_eq!(fixture["synthetic_release_catalog"], true);
    let expected = &fixture["projects"][project];
    assert_eq!(original["source_base"], expected["commit"]);
    assert_eq!(original["source_tree"], expected["tree"]);
    request["include_static_pr_body"] = json!(true);
    let mut rendered = invoke(repo, "inspect-original-whole-lifecycle", &[], &request);
    let sources = array(&expected["branches"]);
    let rows = rendered["source_roster"].as_array_mut().unwrap();
    assert_eq!(rows.len(), sources.len());
    for (row, source) in rows.iter_mut().zip(sources) {
        assert_eq!(row["source_branch"], source["source_branch"]);
        assert_eq!(source["member_count"], array(&row["source_members"]).len());
        let observed = row
            .as_object_mut()
            .unwrap()
            .remove("static_pr_body")
            .unwrap();
        assert_eq!(
            observed,
            json!({
                "status":"observed_static_template_only",
                "local_body":source["local_body"], "github_body":source["github_body"],
                "dynamic_enrichment_checked":false, "full_pr_body_checked":false,
                "remote_stage":false,
                "holds":["dynamic_pr_enrichment_unobserved","existing_pr_context_unobserved",
                         "publication_not_authorized"],
            }),
            "{}",
            row["source_branch"]
        );
    }
    // A body-only request must not imply include_presentation or alter
    // the controller's admission, holds, or any previous report fields.
    assert_eq!(&rendered, original);
}

fn assert_original_source_presentation(
    project: &str,
    repo: &Path,
    mut request: Value,
    original: &Value,
) {
    const RAW: &str = include_str!(
        "../fixtures/original-complete-tree-source/branch-presentation.reference.json"
    );
    assert_eq!(
        sha(RAW.as_bytes()),
        "ad43171a9c377d25d9e88bf414a7aeb8f0755201d6eebb1902c48ad2f30206c6"
    );
    let fixture: Value = serde_json::from_str(RAW).unwrap();
    assert_eq!(fixture["scenario"], "common_currents");
    assert_eq!(fixture["synthetic_release_catalog"], true);
    let expected = &fixture["projects"][project];
    assert_eq!(original["source_base"], expected["commit"]);
    assert_eq!(original["source_tree"], expected["tree"]);
    let expected_branches = array(&expected["branches"]);
    assert_eq!(
        array(&original["source_roster"]).len(),
        expected_branches.len()
    );
    request["include_presentation"] = json!(true);
    let mut enriched = invoke(repo, "inspect-original-whole-lifecycle", &[], &request);
    let mut member_total = 0;
    for (row, source) in enriched["source_roster"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .zip(expected_branches)
    {
        let observation = row.as_object_mut().unwrap().remove("presentation").unwrap();
        assert_eq!(row["source_branch"], source["source_branch"]);
        assert_eq!(observation["status"], "observed_source_metadata");
        assert_eq!(observation["metadata"], *source, "{}", row["source_branch"]);
        assert_eq!(observation["full_pr_body_checked"], false);
        assert_eq!(observation["remote_stage"], false);
        assert_eq!(
            array(&row["source_members"]).len(),
            array(&source["members"]).len()
        );
        member_total += array(&source["members"]).len();
    }
    assert_eq!(member_total, if project == PI { 7 } else { 13 });
    // Removing only the opt-in observations preserves the default wire
    // shape, including every original decision and hold.
    assert_eq!(&enriched, original);
}

fn check_whole_original_lifecycle(project: &str) {
    let expected = &whole_frozen()["projects"][project];
    let source = &frozen()["projects"][project];
    let receipt = &source["expected_pin_receipt"];
    let case = array(&source["cases"])
        .iter()
        .find(|case| case["name"] == "common_currents")
        .unwrap();
    let mut baseline = candidate_request(project, case);
    let base = &receipt["source_base"];
    baseline["extraction"]["profile"]["basis"]["base"] = base.clone();
    if !baseline["extraction"]["workflow"].is_null() {
        baseline["extraction"]["workflow"]["basis"]["base"] = base.clone();
    }
    baseline["observed"]["basis"]["base"] = base.clone();
    baseline["trusted"]["policy"]["basis"]["base"] = base.clone();

    let (kind, suffix) = if project == PI {
        ("pi_pins", "original-tree-pins")
    } else {
        ("eslint_definitelytyped", "original-eslint-tree-pins")
    };
    let mut components = vec![(
        kind,
        suffix,
        receipt.clone(),
        baseline.clone(),
        text(&source["expected_pin_target_tree"]).to_owned(),
    )];
    if project == ESLINT {
        let mixed = &extra_frozen()["mixed"];
        let mixed_receipt = &mixed["receipt"];
        let mut candidate = baseline.clone();
        let responses = candidate["observed"]["responses"].as_array_mut().unwrap();
        let mut matching = responses.iter_mut().filter(|row| {
            row["key"]["datasource"] == "github-tags"
                && row["key"]["package_name"] == mixed_receipt["action_name"]
        });
        let response = matching.next().unwrap();
        assert!(matching.next().is_none());
        let releases = response["response"]["response"]["raw_releases"]
            .as_array_mut()
            .unwrap();
        assert_eq!(releases.len(), 1);
        assert_eq!(releases[0]["digest"], mixed["synthetic_action_digest"]);
        assert_eq!(releases[0]["tag"], mixed_receipt["action_ref"]);
        releases[0]["digest"] = mixed_receipt["action_commit"].clone();
        components.push((
            "eslint_mixed",
            "original-eslint-mixed-tree-pins",
            mixed_receipt.clone(),
            candidate,
            text(&mixed["target_tree"]).to_owned(),
        ));
    }
    assert_eq!(
        components.len() as u64,
        expected["typed_component_count"].as_u64().unwrap()
    );
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path();
    fixture_git(repo, project, receipt);
    let initial = root_state(repo);
    let mut stages = Vec::new();
    let mut evidence = BTreeMap::new();
    for (kind, suffix, receipt, candidate, target) in components {
        let request = json!({
            "schema":1, "candidate_request":candidate,
            "local_base":receipt["local_base"], "source_tree":receipt["source_tree"]
        });
        let review = text(&receipt["review_sha256"]);
        let branch = invoke(repo, &format!("branch-{suffix}"), &[review], &request);
        assert_eq!(branch["local"]["created"], true);
        let commit = text(&branch["local"]["commit"]);
        let actual_tree = id(repo, &["rev-parse", &format!("{commit}^{{tree}}")], b"");
        assert_eq!(actual_tree, target);
        stages.push(json!({"kind":kind,"request":request,"review_sha256":review,
                           "target_tree":target,"local_commit":commit}));
        let observation = &receipt["source_observation_sha256"];
        let same = observation == &expected["report"]["baseline_observation_sha256"];
        assert!(
            evidence.insert(
                text(&receipt["source_branch"]).to_owned(),
                json!({"kind":kind,"review_sha256":review,"source_observation_sha256":observation,
                       "exact_baseline_observation":same,"target_tree":target,"local_commit":commit,
                       "receipt":receipt}),
            ).is_none()
        );
    }
    assert_eq!(root_state(repo), initial);
    let refs = git(
        repo,
        &["for-each-ref", "--format=%(refname) %(objectname)"],
        b"",
    );
    let actual_refs: BTreeMap<&str, &str> = std::str::from_utf8(&refs)
        .unwrap()
        .lines()
        .map(|line| line.split_once(' ').unwrap())
        .collect();
    assert_eq!(actual_refs.len(), stages.len() + 1);
    let request = json!({"schema":1,"candidate_request":baseline,"components":stages});
    let report = invoke(repo, "inspect-original-whole-lifecycle", &[], &request);
    assert_original_static_body(project, repo, request.clone(), &report);
    assert_original_source_presentation(project, repo, request, &report);
    for (key, value) in expected["report"].as_object().unwrap() {
        assert_eq!(&report[key], value, "{key}");
    }
    let source_rows = array(&report["source_roster"]);
    let expected_rows = array(&expected["source_roster"]);
    assert_eq!(source_rows.len(), expected_rows.len());
    for (actual, want) in source_rows.iter().zip(expected_rows) {
        for key in [
            "source_branch",
            "source_literal_sequence_complete",
            "controller_action",
            "holds",
        ] {
            assert_eq!(actual[key], want[key]);
        }
        assert_eq!(
            array(&actual["source_members"]).len() as u64,
            want["member_count"].as_u64().unwrap()
        );
        want_hash(
            &rows(&actual["source_members"], &want["member_keys"]),
            &want["members_sha256"],
            "exact original source membership",
        );
        if let Some(component) = evidence.get(text(&actual["source_branch"])) {
            assert_eq!(&actual["local_component"], component);
        } else {
            assert!(actual["local_component"].is_null());
        }
    }
    assert_eq!(
        report["actual_fixture_refs"],
        serde_json::to_value(actual_refs).unwrap()
    );
    let lifecycle = &report["represented_lifecycle"];
    assert_eq!(lifecycle["expected_base"], receipt["local_base"]);
    assert!(lifecycle["dashboard_update"].is_null());
    let represented = evidence.keys().map(|group| {
        let merge = if project == PI {
            json!({"status":"disabled_by_trusted_policy","mode":"renovo_managed_pr"})
        } else {
            json!({"status":"member_opt_out","mode":null})
        };
        json!({"group":group,"number":null,"expected_head":null,"action":"hold_incomplete","merge_intent":merge})
    }).collect::<Vec<_>>();
    assert_eq!(lifecycle["decisions"], json!(represented));
    let maintenance = &report["maintenance"];
    assert_eq!(maintenance["source_proposal"], true);
    assert_eq!(maintenance["old_lock_graph_checked"], true);
    assert_eq!(maintenance["artifact_complete"], false);
    assert_eq!(
        maintenance["proposal"]["schedule_window"],
        expected["maintenance_window"]
    );
    assert_eq!(
        maintenance["proposal"]["source_schedule"],
        json!(["* 0-3 * * 1"])
    );
    assert_eq!(
        maintenance["proposal"]["lock_path"],
        report["maintenance_lock_owner"]
    );
    let (concurrent, hourly) = if project == PI { (10, 2) } else { (0, 0) };
    assert_eq!(
        maintenance["root_policy"],
        json!({"repository_concurrent_limit":concurrent,"repository_hourly_limit":hourly,
               "trusted_concurrent_limit":3,"trusted_hourly_limit":1,"open_prs":2,"created_this_hour":0,
               "remaining_prs":1,"room_for_one":true,"dashboard_display_intent":true,
               "approval_required":false,"approval_conflict":false,"executable":false})
    );
    assert_eq!(
        git(
            repo,
            &["for-each-ref", "--format=%(refname) %(objectname)"],
            b""
        ),
        refs
    );
    assert_eq!(root_state(repo), initial);
}

#[test]
fn frozen_original_eslint_whole_lifecycle_controller() {
    check_whole_original_lifecycle(ESLINT);
}

#[test]
fn frozen_original_pi_whole_lifecycle_controller() {
    check_whole_original_lifecycle(PI);
}

// Pinned pr_limits_oracle source timestamps: strict UTC-hour start, inclusive
// now and distinct creation events even when their timestamps repeat. Only
// the typed original group is represented in this deliberately scoped
// ordinary synthetic lifecycle ledger; no live PRs or provider actions.
fn check_original_source_utc_hour(project: &str) {
    use renovo::reconcile::lifecycle;
    const HOUR: u64 = 1_704_067_200;
    const NOW: u64 = HOUR + 1800;
    let source = &frozen()["projects"][project];
    let receipt = &source["expected_pin_receipt"];
    let selected = array(&receipt["selected"]);
    let updates = selected
        .iter()
        .map(|row| {
            let fields = array(row);
            json!({"dep":{"file":"package.json","manager":"npm","datasource":"npm",
                      "name":fields[0],"current":fields[1]},"next":fields[2]})
        })
        .collect::<Vec<_>>();
    let group = json!({"name":receipt["source_branch"],"updates":updates});
    let current = receipt["local_base"].clone();
    let config = &source["profile"]["config"];
    assert_eq!(
        sha(text(config).as_bytes()),
        text(&receipt["config_sha256"])
    );
    let snapshot = json!({
        "base":current,"complete":true,"desired":[group],"open":[],
        "policy":{"dependencyDashboard":true,"automerge":false,"prConcurrentLimit":0,"prHourlyLimit":0},
        "repository_lifecycle_policy":{"base":current,"config":config,"config_sha256":receipt["config_sha256"]},
    });
    // Independently observed event arrays from the fixed-source quota oracle.
    // Scope concurrent usage here is intentionally zero, isolating hourly
    // behavior against the exact original root config.
    for (times, count) in [
        (vec![], 0),
        (vec![HOUR - 1, HOUR, HOUR + 1], 1),
        (vec![HOUR + 1, NOW], 2),
        (vec![HOUR + 1], 1),
        (vec![HOUR + 1, HOUR + 1, NOW], 3),
    ] {
        let mut req = snapshot.clone();
        req["source_utc_hour_observation"] = json!({"now":NOW,"created_prs":times});
        let actual =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
                .unwrap();
        assert_eq!(
            actual["source_utc_hour_usage"],
            json!({
                "now":NOW,"hour_start":HOUR,"created_this_hour":count
            })
        );
        let expected = if project == PI && count >= 2 {
            "hold_quota"
        } else {
            "create"
        };
        assert_eq!(actual["decisions"][0]["action"], expected);
        let mut legacy = snapshot.clone();
        legacy["created_last_hour"] = json!(count);
        let old = serde_json::to_value(
            lifecycle::evaluate(&serde_json::to_vec(&legacy).unwrap()).unwrap(),
        )
        .unwrap();
        assert!(old.get("source_utc_hour_usage").is_none());
        let mut comparable = actual;
        comparable
            .as_object_mut()
            .unwrap()
            .remove("source_utc_hour_usage");
        assert_eq!(old, comparable);
    }
}

#[test]
fn frozen_original_eslint_source_utc_hour_quota() {
    check_original_source_utc_hour(ESLINT);
}

#[test]
fn frozen_original_pi_source_utc_hour_quota() {
    check_original_source_utc_hour(PI);
}

// Fixed positive source-auto mode/branch reuse cases. The observed source
// group and past original local candidate commit are exact; PR number and
// platform/branch facts belong only to this deliberately scoped ledger.
const REBASE_RAW: &str = include_str!("support/original_source_auto_rebase_cases.json");
const REBASE_SHA: &str = "ae5649eca9c9cb663a7fecb1ad29698466e5943b7274c42912f7c8e61fc7fd15";
fn check_original_source_auto_rebase(project: &str) {
    use renovo::reconcile::lifecycle;
    assert_eq!(sha(REBASE_RAW.as_bytes()), REBASE_SHA);
    let expected: Value = serde_json::from_str(REBASE_RAW).unwrap();
    assert_eq!(expected["original_fixture_sha256"], RAW_SHA);
    let source = &frozen()["projects"][project];
    let receipt = &source["expected_pin_receipt"];
    let source_auto = project == PI;
    let mut updates = Vec::new();
    let mut members = Vec::new();
    for row in array(&receipt["selected"]) {
        let fields = array(row);
        updates.push(
            json!({"dep":{"file":"package.json","manager":"npm","datasource":"npm",
                                   "name":fields[0],"current":fields[1]},"next":fields[2]}),
        );
        members.push(json!({"file":"package.json","manager":"npm","datasource":"npm",
                            "name":fields[0],"current":fields[1],"next":fields[2],
                            "automerge":source_auto,"platform_automerge":!source_auto,"automerge_type":"pr"}));
    }
    let group_name = &receipt["source_branch"];
    let group = json!({"name":group_name,"updates":updates});
    let base = &receipt["local_base"];
    let head = &expected["heads"][project];
    let config = &source["profile"]["config"];
    assert_eq!(
        sha(text(config).as_bytes()),
        text(&receipt["config_sha256"])
    );
    let mut count = 0;
    for case in array(&expected["cases"])
        .iter()
        .filter(|c| c["project"] == project)
    {
        count += 1;
        let mut snapshot = json!({
            "base":base,"complete":true,"desired":[group],
            "open":[{"number":7,"group":group,"head":head,"bot_owned":true,"manually_edited":false}],
            "policy":{"dependencyDashboard":true,"automerge":false,"sourceAutoRebase":true,
                      "prConcurrentLimit":0,"prHourlyLimit":0},
            "repository_lifecycle_policy":{"base":base,"config":config,"config_sha256":receipt["config_sha256"]},
            "group_merge_intents":[{"base":base,"group":group_name,"members":members}],
            "created_last_hour":0,
            "checks":[{"number":7,"head":head,"base":base,"behind":case["behind"],
                       "required_checks_passed":true,
                       "mergeable":!case["observation"]["conflicted"].as_bool().unwrap(),
                       "reviews_satisfied":true,"draft":false,"rebase_pending":case["expected"]["pending"],
                       "source_auto_rebase":case["observation"]}]
        });
        let report = serde_json::to_value(
            lifecycle::evaluate(&serde_json::to_vec(&snapshot).unwrap()).unwrap(),
        )
        .unwrap();
        let [item] = array(&report["decisions"]) else {
            panic!("single scoped ordinary decision")
        };
        assert_eq!(&item["group"], group_name);
        assert_eq!(&item["expected_head"], head);
        assert_eq!(item["action"], case["action"], "{}", case["name"]);
        assert_eq!(item["source_auto_rebase"], case["expected"]);
        let merge = if source_auto {
            json!({"status":"disabled_by_trusted_policy","mode":"renovo_managed_pr"})
        } else {
            json!({"status":"member_opt_out","mode":null})
        };
        assert_eq!(item["merge_intent"], merge);

        // Same ordinary state under unchanged old opt-in/default makes no
        // source-derived rebase request, and has no new review field.
        snapshot["policy"]
            .as_object_mut()
            .unwrap()
            .remove("sourceAutoRebase");
        snapshot["checks"][0]
            .as_object_mut()
            .unwrap()
            .remove("source_auto_rebase");
        let legacy = serde_json::to_value(
            lifecycle::evaluate(&serde_json::to_vec(&snapshot).unwrap()).unwrap(),
        )
        .unwrap();
        assert_eq!(legacy["decisions"][0]["action"], "unchanged");
        assert!(legacy["decisions"][0].get("source_auto_rebase").is_none());
    }
    assert_eq!(count, 6);
}

#[test]
fn frozen_original_eslint_source_auto_rebase_intent() {
    check_original_source_auto_rebase(ESLINT);
}

#[test]
fn frozen_original_pi_source_auto_rebase_intent() {
    check_original_source_auto_rebase(PI);
}

// The same exact independently measured source presentation identities drive
// these ordinary closed-history positives, with a scoped synthetic ledger.
// No real PR creation, reopening, source project runtime, or remote operation.
const CLOSED_RAW: &str = include_str!(
    "../fixtures/original-complete-tree-source/closed-history-presentations.reference.json"
);
const CLOSED_SHA: &str = "222080099b5c9f9f68808f6cceefe0eed5507a9ccfe6843c74846a8f2833a4c3";

fn check_original_source_closed_history(project: &str) {
    use renovo::reconcile::lifecycle;
    assert_eq!(sha(CLOSED_RAW.as_bytes()), CLOSED_SHA);
    assert_eq!(
        CLOSED_RAW,
        include_str!("../src/reconcile/lifecycle/source_closed_history_presentations.json")
    );
    let table: Value = serde_json::from_str(CLOSED_RAW).unwrap();
    assert_eq!(table["original_fixture_sha256"], RAW_SHA);
    assert_eq!(array(&table["source_rows"]).len(), 8);
    let source = &frozen()["projects"][project];
    let receipt = &source["expected_pin_receipt"];
    let base = &receipt["local_base"];
    let config = &source["profile"]["config"];
    assert_eq!(
        sha(text(config).as_bytes()),
        text(&receipt["config_sha256"])
    );
    let mut count = 0;
    for row in array(&table["entries"])
        .iter()
        .filter(|row| &row["local_base"] == base)
    {
        let recreate = row["recreate_closed"].as_bool().unwrap();
        let mut cases = vec![(
            Vec::new(),
            if recreate {
                "source_recreation_allowed"
            } else {
                "no_matching_closed_pr"
            },
            "create",
            Value::Null,
        )];
        let mut closed = json!({"number":12,"branch":row["branch"],"pr_title":row["pr_title"],
            "target_branch":row["target_branch"],"state":"closed","readback":"closed","readback_number":12});
        if recreate {
            cases.push((
                vec![closed.clone()],
                "source_recreation_allowed",
                "create",
                Value::Null,
            ));
            if let Some(other) = array(&table["entries"]).iter().find(|other| {
                other["source_observation_sha256"] == row["source_observation_sha256"]
                    && other["source_presentation_sha256"] == row["source_presentation_sha256"]
                    && other["branch"] != row["branch"]
                    && other["pr_title"] == row["pr_title"]
                    && other["target_branch"] == row["target_branch"]
            }) {
                closed["branch"] = other["branch"].clone();
                cases.push((
                    vec![closed],
                    "source_recreation_allowed",
                    "create",
                    Value::Null,
                ));
            }
        } else {
            assert_eq!(row["branch"], "renovate/compare-versions-6.x");
            cases.push((
                vec![closed.clone()],
                "matching_closed_pr",
                "hold_closed",
                json!(12),
            ));
            closed["readback"] = json!("missing");
            closed["readback_number"] = Value::Null;
            cases.push((vec![closed], "matching_pr_missing", "create", json!(12)));
        }
        for (history, status, intent, number) in cases {
            count += 1;
            let mut snapshot = json!({
                "base":base,"complete":true,"desired":[row["group"]],"open":[],
                "policy":{"dependencyDashboard":true,"automerge":false,"prConcurrentLimit":0,"prHourlyLimit":0},
                "repository_lifecycle_policy":{"base":base,"config":config,"config_sha256":receipt["config_sha256"]},
                "created_last_hour":0,
                "source_closed_history":{"base":base,"target_branch":row["target_branch"],
                    "source_observation_sha256":row["source_observation_sha256"],
                    "source_presentation_sha256":row["source_presentation_sha256"],"complete":true,"closed":history}
            });
            let mut report = serde_json::to_value(
                lifecycle::evaluate(&serde_json::to_vec(&snapshot).unwrap()).unwrap(),
            )
            .unwrap();
            let item = &report["decisions"][0];
            assert_eq!(array(&report["decisions"]).len(), 1);
            assert_eq!(item["group"], row["group"]["name"]);
            assert_eq!(item["number"], Value::Null);
            assert_eq!(item["expected_head"], Value::Null);
            assert_eq!(item["action"], intent);
            assert_eq!(
                item["source_closed_history"],
                json!({
                    "status":status,"source_observation_sha256":row["source_observation_sha256"],
                    "source_presentation_sha256":row["source_presentation_sha256"],
                    "source_branch":row["branch"],"target_branch":row["target_branch"],"pr_title":row["pr_title"],
                    "recreate_closed":recreate,"matched_closed_number":number
                })
            );
            snapshot
                .as_object_mut()
                .unwrap()
                .remove("source_closed_history");
            let legacy = serde_json::to_value(
                lifecycle::evaluate(&serde_json::to_vec(&snapshot).unwrap()).unwrap(),
            )
            .unwrap();
            assert_eq!(legacy["decisions"][0]["action"], "create");
            assert!(
                legacy["decisions"][0]
                    .get("source_closed_history")
                    .is_none()
            );
            if intent == "create" {
                report["decisions"][0]
                    .as_object_mut()
                    .unwrap()
                    .remove("source_closed_history");
                assert_eq!(report, legacy);
            } else {
                assert_eq!(report["dashboard_update"], Value::Null);
            }
        }
    }
    assert_eq!(count, if project == ESLINT { 9 } else { 2 });
}

#[test]
fn frozen_original_eslint_source_closed_history() {
    check_original_source_closed_history(ESLINT);
}

#[test]
fn frozen_original_pi_source_closed_history() {
    check_original_source_closed_history(PI);
}

// Exact fixed original current-pin source Groups and ordinary complete
// existing-branch observations. The manual request can produce only a
// read-only intent after all admitted ordinary prerequisites.
const MANUAL_REBASE_RAW: &str = include_str!("support/original_source_manual_rebase_cases.json");
const MANUAL_REBASE_SHA: &str = "9716012321c0581558d02bfa6d20506d14d84119b51ab0f384cc2540e47b3ba9";

fn check_original_source_manual_rebase(project: &str) {
    use renovo::reconcile::lifecycle;
    assert_eq!(sha(MANUAL_REBASE_RAW.as_bytes()), MANUAL_REBASE_SHA);
    let expected: Value = serde_json::from_str(MANUAL_REBASE_RAW).unwrap();
    assert_eq!(expected["original_fixture_sha256"], RAW_SHA);
    assert_eq!(expected["presentation_table_sha256"], CLOSED_SHA);
    let source = &frozen()["projects"][project];
    let receipt = &source["expected_pin_receipt"];
    let scope = &expected["scope"][project];
    let source_auto = project == PI;
    let mut updates = Vec::new();
    let mut members = Vec::new();
    for row in array(&receipt["selected"]) {
        let fields = array(row);
        updates.push(
            json!({"dep":{"file":"package.json","manager":"npm","datasource":"npm",
                                   "name":fields[0],"current":fields[1]},"next":fields[2]}),
        );
        members.push(json!({"file":"package.json","manager":"npm","datasource":"npm",
                            "name":fields[0],"current":fields[1],"next":fields[2],
                            "automerge":source_auto,"platform_automerge":!source_auto,"automerge_type":"pr"}));
    }
    let group_name = &receipt["source_branch"];
    let group = json!({"name":group_name,"updates":updates});
    let base = &receipt["local_base"];
    let head = &scope["local_head"];
    let config = &source["profile"]["config"];
    assert_eq!(&scope["local_base"], base);
    assert_eq!(
        &scope["source_observation_sha256"],
        &receipt["source_observation_sha256"]
    );
    assert_eq!(
        sha(text(config).as_bytes()),
        text(&receipt["config_sha256"])
    );
    let mut count = 0;
    for case in array(&expected["cases"])
        .iter()
        .chain(array(&expected["ordinary_holds"]))
        .filter(|c| c["project"] == project)
    {
        count += 1;
        let mut snapshot = json!({
            "base":base,"complete":true,"desired":[group],
            "open":[{"number":7,"group":group,"head":head,"bot_owned":true,"manually_edited":false}],
            "policy":{"dependencyDashboard":true,"automerge":false,"sourceAutoRebase":true,
                      "prConcurrentLimit":0,"prHourlyLimit":0},
            "repository_lifecycle_policy":{"base":base,"config":config,"config_sha256":receipt["config_sha256"]},
            "group_merge_intents":[{"base":base,"group":group_name,"members":members}],
            "created_last_hour":0,
            "checks":[{"number":7,"head":head,"base":base,"behind":false,
                "required_checks_passed":true,"mergeable":true,"reviews_satisfied":true,
                "draft":false,"rebase_pending":false,
                "source_auto_rebase":{"source_mode":"auto","keep_updated":false,"merge_queue":false,
                    "force_up_to_date":false,"conflicted":false,"branch_modified":false},
                "source_manual_rebase":{"number":7,"head":head,"base":base,
                    "source_observation_sha256":scope["source_observation_sha256"],
                    "source_presentation_sha256":scope["source_presentation_sha256"],
                    "target_branch":scope["target_branch"],"complete":true,"title":case["title"],
                    "labels":case["labels"],"rebase_checkbox":case["checkbox"],"branch_exists":true,
                    "pr_open":true,"target_branch_unchanged":true,"internal_checks_satisfied":true,
                    "schedule_allows_update":true,"commit_quota_available":true}}]
        });
        match case.get("ordinary_state").and_then(Value::as_str) {
            Some("already_pending") => snapshot["checks"][0]["rebase_pending"] = json!(true),
            Some("modified_branch") => {
                snapshot["checks"][0]["source_auto_rebase"]["branch_modified"] = json!(true)
            }
            Some("waiting_internal_checks") => {
                snapshot["checks"][0]["source_manual_rebase"]["internal_checks_satisfied"] =
                    json!(false)
            }
            Some("outside_schedule") => {
                snapshot["checks"][0]["source_manual_rebase"]["schedule_allows_update"] =
                    json!(false)
            }
            None => {}
            Some(other) => panic!("unexpected ordinary state {other}"),
        }
        let mut report = serde_json::to_value(
            lifecycle::evaluate(&serde_json::to_vec(&snapshot).unwrap()).unwrap(),
        )
        .unwrap();
        let [item] = array(&report["decisions"]) else {
            panic!("single ordinary source manual rebase decision")
        };
        assert_eq!(&item["group"], group_name);
        assert_eq!(&item["expected_head"], head);
        assert_eq!(item["number"], 7);
        assert_eq!(item["action"], case["action"]);
        assert_eq!(
            item["source_manual_rebase"],
            json!({
                "status":case["status"],"signal":case["signal"],
                "source_user_rebase_requested":case["source_user_rebase_requested"],
                "label_removed":false,"executable":false
            })
        );
        snapshot["checks"][0]
            .as_object_mut()
            .unwrap()
            .remove("source_manual_rebase");
        let legacy = serde_json::to_value(
            lifecycle::evaluate(&serde_json::to_vec(&snapshot).unwrap()).unwrap(),
        )
        .unwrap();
        assert_eq!(legacy["decisions"][0]["action"], "unchanged");
        assert!(legacy["decisions"][0].get("source_manual_rebase").is_none());
        if case["action"] == "unchanged" {
            report["decisions"][0]
                .as_object_mut()
                .unwrap()
                .remove("source_manual_rebase");
            assert_eq!(report, legacy);
        }
    }
    assert_eq!(count, 10);
}

#[test]
fn frozen_original_eslint_source_manual_rebase_intent() {
    check_original_source_manual_rebase(ESLINT);
}

#[test]
fn frozen_original_pi_source_manual_rebase_intent() {
    check_original_source_manual_rebase(PI);
}

// The independent actual ordinary source helper output is held separately
// from runtime input-only metadata. Complete source branch rosters and
// detected dependencies are rendered as a read-only ordinary body, while
// existing dashboard publication/hold/empty behavior remains unchanged.
const DASHBOARD_BODY_RAW: &str = include_str!("support/original_source_dashboard_bodies.json");
const DASHBOARD_BODY_SHA: &str = "6c7ca0dc214a643e2fa5764a3568bafed29709e462c91eeb524ed010f5d0490d";

fn check_original_ordinary_dashboard(name: &str) {
    use renovo::reconcile::lifecycle;
    assert_eq!(sha(DASHBOARD_BODY_RAW.as_bytes()), DASHBOARD_BODY_SHA);
    let fixture: Value = serde_json::from_str(DASHBOARD_BODY_RAW).unwrap();
    assert_eq!(
        fixture["metadata_sha256"],
        "14749012d409b75ac580a1428b2600a7fdd5a38998bbd7980a1fc583093a35fb"
    );
    assert_eq!(
        fixture["input_sha256"],
        "a55088e462cf9743344ac4406781d2704ba3a826ec8bc67ecb896825cf220847"
    );
    let row = array(&fixture["rows"])
        .iter()
        .find(|r| r["name"] == name)
        .unwrap();
    let mut request = row["request"].clone();
    let mut report =
        serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&request).unwrap()).unwrap())
            .unwrap();
    let dashboard = report
        .as_object_mut()
        .unwrap()
        .remove("source_dashboard")
        .unwrap();
    assert_eq!(
        sha(text(&row["ordinary_body"]).as_bytes()),
        text(&row["ordinary_body_sha256"])
    );
    assert_eq!(
        dashboard,
        json!({
            "status":"ready_finite_ordinary",
            "source_observation_sha256":request["source_dashboard"]["source_observation_sha256"],
            "source_branch_count":row["source_branch_count"],
            "source_occurrence_count":row["source_occurrence_count"],
            "title":row["title"],"ordinary_body":row["ordinary_body"],
            "ordinary_body_complete":true,"full_live_dashboard_complete":false,
            "actual_issue_operation":false
        })
    );
    request.as_object_mut().unwrap().remove("source_dashboard");
    let prior =
        serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&request).unwrap()).unwrap())
            .unwrap();
    assert_eq!(report, prior);
    if name == "eslint_historical_closed" {
        assert_eq!(report["decisions"][0]["action"], "hold_closed");
        assert_eq!(report["dashboard_update"], Value::Null);
    }
}

#[test]
fn frozen_original_eslint_ordinary_dashboard_body() {
    check_original_ordinary_dashboard("eslint_common");
}

#[test]
fn frozen_original_pi_ordinary_dashboard_body() {
    check_original_ordinary_dashboard("pi_common");
}

#[test]
fn frozen_original_eslint_historical_closed_dashboard_body() {
    check_original_ordinary_dashboard("eslint_historical_closed");
}

// Fixed ordinary cached/fresh display observations for the same three
// source body rosters. Checkboxes never confer provider operation approval.
const DASHBOARD_REFRESH_RAW: &str =
    include_str!("support/original_source_dashboard_refresh_cases.json");
const DASHBOARD_REFRESH_SHA: &str =
    "f3e852805c8ca16fbff89811b727c7aa4612536301d4d5b091feac905db75b98";

fn check_original_dashboard_refresh(project: &str, scenario: &str, count: usize) {
    use renovo::reconcile::lifecycle;
    assert_eq!(sha(DASHBOARD_REFRESH_RAW.as_bytes()), DASHBOARD_REFRESH_SHA);
    let fixture: Value = serde_json::from_str(DASHBOARD_REFRESH_RAW).unwrap();
    assert_eq!(fixture["original_body_fixture_sha256"], DASHBOARD_BODY_SHA);
    let rows: Vec<_> = array(&fixture["cases"])
        .iter()
        .filter(|r| {
            r["request"]["source_dashboard"]["project"] == project
                && r["request"]["source_dashboard"]["scenario"] == scenario
        })
        .collect();
    assert_eq!(rows.len(), count);
    for row in rows {
        let mut request = row["request"].clone();
        let mut report = serde_json::to_value(
            lifecycle::evaluate(&serde_json::to_vec(&request).unwrap()).unwrap(),
        )
        .unwrap();
        let refresh = report["source_dashboard"]
            .as_object_mut()
            .unwrap()
            .remove("refresh")
            .unwrap();
        assert_eq!(refresh, row["expected"], "{}", row["name"]);
        request["source_dashboard"]
            .as_object_mut()
            .unwrap()
            .remove("refresh");
        let prior = serde_json::to_value(
            lifecycle::evaluate(&serde_json::to_vec(&request).unwrap()).unwrap(),
        )
        .unwrap();
        assert_eq!(report, prior);
        if scenario == "historical_compare_versions_6_1_0" {
            assert_eq!(report["dashboard_update"], Value::Null);
            assert_eq!(report["decisions"][0]["action"], "hold_closed");
        }
    }
}

#[test]
fn frozen_original_eslint_ordinary_dashboard_refresh() {
    check_original_dashboard_refresh(ESLINT, "common_currents", 4);
}

#[test]
fn frozen_original_pi_ordinary_dashboard_refresh() {
    check_original_dashboard_refresh(PI, "common_currents", 1);
}

#[test]
fn frozen_original_eslint_historical_dashboard_refresh() {
    check_original_dashboard_refresh(ESLINT, "historical_compare_versions_6_1_0", 2);
}

// Ordinary trusted stop-updating facts are checked before existing auto,
// manual and desired-group update intentions. Scoped synthetic observations
// preserve all previous behavior when the stop label is absent.
const STOP_UPDATING_RAW: &str = include_str!("support/original_source_stop_updating_cases.json");
const STOP_UPDATING_SHA: &str = "81fe71787fde1ff21ba8e8212ffbc980959040095d555f0ed468e489f097307e";

fn check_original_stop_updating(project: &str) {
    use renovo::reconcile::lifecycle;
    assert_eq!(sha(STOP_UPDATING_RAW.as_bytes()), STOP_UPDATING_SHA);
    let fixture: Value = serde_json::from_str(STOP_UPDATING_RAW).unwrap();
    assert_eq!(fixture["original_fixture_sha256"], RAW_SHA);
    assert_eq!(fixture["presentation_table_sha256"], CLOSED_SHA);
    let rows: Vec<_> = array(&fixture["cases"])
        .iter()
        .chain(array(&fixture["ordinary_holds"]))
        .filter(|row| row["project"] == project)
        .collect();
    assert_eq!(rows.len(), 7);
    for case in rows {
        let mut request = case["request"].clone();
        let mut report = serde_json::to_value(
            lifecycle::evaluate(&serde_json::to_vec(&request).unwrap()).unwrap(),
        )
        .unwrap();
        let [item] = array(&report["decisions"]) else {
            panic!("single ordinary stop decision")
        };
        assert_eq!(item["action"], case["action"], "{}", case["name"]);
        assert_eq!(item["source_stop_updating"], case["expected"]);
        if text(&case["kind"]).starts_with("manual") {
            let manual = &mut request["checks"][0]["source_manual_rebase"];
            manual["labels"]
                .as_array_mut()
                .unwrap()
                .retain(|label| label != "stop-updating");
        } else {
            request["checks"][0]
                .as_object_mut()
                .unwrap()
                .remove("source_stop_updating");
        }
        let prior = serde_json::to_value(
            lifecycle::evaluate(&serde_json::to_vec(&request).unwrap()).unwrap(),
        )
        .unwrap();
        assert_eq!(prior["decisions"][0]["action"], case["legacy_action"]);
        assert!(prior["decisions"][0].get("source_stop_updating").is_none());
        if case["expected"]["status"] == "not_set" {
            report["decisions"][0]
                .as_object_mut()
                .unwrap()
                .remove("source_stop_updating");
            assert_eq!(report, prior);
        }
    }
}

#[test]
fn frozen_original_eslint_source_stop_updating_intent() {
    check_original_stop_updating(ESLINT);
}

#[test]
fn frozen_original_pi_source_stop_updating_intent() {
    check_original_stop_updating(PI);
}

// The exact same seven original ordinary application Groups are ready in
// all_ready and pending in mixed_age. The lifecycle recomputes the existing
// sealed candidate once per snapshot; no caller pending boolean is accepted.
const INTERNAL_CHECKS_DATA: &str =
    include_str!("../src/planner/operations/composite/original_internal_checks_data.json");
const INTERNAL_CHECKS_DATA_SHA: &str =
    "b2785bb4dc65a3aee8668e0395d0a213fcb747fb1fdf43a888c29aca042d1131";
const INTERNAL_CHECKS_CONTROLS: &str =
    include_str!("support/original_source_internal_checks_controls.json");
const INTERNAL_CHECKS_CONTROL_SHA: &str =
    "eff96344a7dd19ed92251b2010381d514890a6359bce55012dae23264320eb8b";

const APP_INTERNAL_CHECKS_DATA: &str =
    include_str!("../src/planner/operations/composite/original_app_internal_checks_data.json");
const APP_INTERNAL_CHECKS_SHA: &str =
    "9c7a7df5579170893edb0f3fec5550d4b221025284e8cdb6105e48c15a4745e2";

fn app_internal_table() -> Value {
    assert_eq!(
        sha(APP_INTERNAL_CHECKS_DATA.as_bytes()),
        APP_INTERNAL_CHECKS_SHA
    );
    let table: Value = serde_json::from_str(APP_INTERNAL_CHECKS_DATA).unwrap();
    assert_eq!(table["raw_fixture_sha256"], RAW_SHA);
    assert_eq!(table["prior_pairs_sha256"], INTERNAL_CHECKS_DATA_SHA);
    table
}

fn app_internal_summary(point: &Value) -> Value {
    json!({
        "status":"reviewed_finite_ordinary","source_observation_sha256":point["observation_sha256"],
        "source_scenario":point["scenario"],"source_branch_count":point["source_branch_count"],
        "source_pending_count":point["source_pending_count"],"source_roster_order":point["source_roster_order"],
        "represented_app_groups":array(&point["groups"]).len(),
        "represented_app_members":array(&point["groups"]).iter().map(|g|array(&g["members"]).len()).sum::<usize>(),
        "unrepresented_source_branches":point["unrepresented"],
        "unrepresented_pending_branches":array(&point["unrepresented"]).iter()
            .filter(|b|b["source_pending"]==true).map(|b|b["source_branch"].clone()).collect::<Vec<_>>(),
        "actual_registry_verified":false,"executable":false,"complete_source_dashboard":false
    })
}

fn app_internal_review(point: &Value, pending: Option<bool>) -> Value {
    json!({"status":match pending{Some(true)=>"pending",Some(false)=>"ready",None=>"unrepresented"},
        "source_observation_sha256":point["observation_sha256"],"source_pending":pending,"executable":false})
}

fn app_candidate_request(project_name: &str, scenario: &str, source_base: &Value) -> Value {
    let original = &frozen()["projects"][project_name];
    let case = array(&original["cases"])
        .iter()
        .find(|c| c["name"] == scenario)
        .unwrap();
    let mut candidate = candidate_request(project_name, case);
    candidate["extraction"]["profile"]["basis"]["base"] = source_base.clone();
    if !candidate["extraction"]["workflow"].is_null() {
        candidate["extraction"]["workflow"]["basis"]["base"] = source_base.clone();
    }
    candidate["observed"]["basis"]["base"] = source_base.clone();
    candidate["trusted"]["policy"]["basis"]["base"] = source_base.clone();
    candidate
}

fn check_original_source_internal_checks(project_name: &str) {
    use renovo::reconcile::lifecycle;
    assert_eq!(
        sha(INTERNAL_CHECKS_DATA.as_bytes()),
        INTERNAL_CHECKS_DATA_SHA
    );
    assert_eq!(
        sha(INTERNAL_CHECKS_CONTROLS.as_bytes()),
        INTERNAL_CHECKS_CONTROL_SHA
    );
    let table: Value = serde_json::from_str(INTERNAL_CHECKS_DATA).unwrap();
    let controls: Value = serde_json::from_str(INTERNAL_CHECKS_CONTROLS).unwrap();
    assert_eq!(table["raw_fixture_sha256"], RAW_SHA);
    assert_eq!(controls["original_fixture_sha256"], RAW_SHA);
    assert_eq!(controls["source_table_sha256"], INTERNAL_CHECKS_DATA_SHA);
    let scope = array(&table["scopes"])
        .iter()
        .find(|p| p["project"] == project_name)
        .unwrap();
    let control = array(&controls["controls"])
        .iter()
        .find(|p| p["project"] == project_name)
        .unwrap();
    let app = app_internal_table();
    let app_scope = array(&app["scopes"])
        .iter()
        .find(|s| s["project"] == project_name)
        .unwrap();
    let original = &frozen()["projects"][project_name];
    let receipt = &original["expected_pin_receipt"];
    let base = &scope["local_base"];
    let source_base = &scope["source_base"];
    let head = &control["head"];
    let pairs = array(&scope["pairs"]);
    assert_eq!(pairs.len(), if project_name == PI { 3 } else { 4 });
    for (scenario, mixed) in [("all_ready", false), ("mixed_age", true)] {
        let point = array(&app_scope["scenarios"])
            .iter()
            .find(|p| p["scenario"] == scenario)
            .unwrap();
        let candidate = app_candidate_request(project_name, scenario, source_base);
        let observed = &scope[format!("{scenario}_observation_sha256")];
        assert_eq!(observed, &point["observation_sha256"]);
        for existing in [false, true] {
            let mut desired: Vec<_> = pairs.iter().map(|p| p["group"].clone()).collect();
            let (open, checks) = if existing {
                desired.truncate(2);
                let mut prior = desired[0].clone();
                prior["updates"][0]["dep"]["current"] = control["existing_prior_current"].clone();
                (
                    json!([{"number":7,"group":prior,"head":head,"bot_owned":true,"manually_edited":false},
                    {"number":8,"group":desired[1],"head":head,"bot_owned":true,"manually_edited":false}]),
                    json!([{"number":8,"head":head,"base":base,"behind":true,"required_checks_passed":true,
                    "mergeable":true,"reviews_satisfied":true,"draft":false}]),
                )
            } else {
                if mixed {
                    desired.push(control["unrepresented_group"].clone());
                }
                (json!([]), json!([]))
            };
            let mut request = json!({
                "base":base,"complete":true,"desired":desired,"open":open,"checks":checks,
                "policy":{"dependencyDashboard":true,"automerge":false,"prConcurrentLimit":0,"prHourlyLimit":0,
                          "rebaseWhenBehind":existing},
                "repository_lifecycle_policy":{"base":base,"config":original["profile"]["config"],
                     "config_sha256":receipt["config_sha256"]},
                "created_last_hour":0,"source_internal_checks":{"candidate_request":candidate,
                    "expected_observation_sha256":observed,"complete":true,"ordinary_unpend_request_absent":true}
            });
            let mut report = serde_json::to_value(
                lifecycle::evaluate(&serde_json::to_vec(&request).unwrap()).unwrap(),
            )
            .unwrap();
            assert_eq!(
                report
                    .as_object_mut()
                    .unwrap()
                    .remove("source_internal_checks_summary")
                    .unwrap(),
                app_internal_summary(point)
            );
            assert_eq!(report["dashboard_update"], Value::Null);
            request
                .as_object_mut()
                .unwrap()
                .remove("source_internal_checks");
            let mut old = serde_json::to_value(
                lifecycle::evaluate(&serde_json::to_vec(&request).unwrap()).unwrap(),
            )
            .unwrap();
            if existing {
                let mut actions: Vec<_> = array(&old["decisions"])
                    .iter()
                    .map(|d| text(&d["action"]))
                    .collect();
                actions.sort_unstable();
                assert_eq!(actions, ["rebase", "update"]);
            }
            let mut ready_request = request.clone();
            ready_request["desired"]
                .as_array_mut()
                .unwrap()
                .retain(|g| {
                    array(&point["groups"])
                        .iter()
                        .any(|p| p["group"]["name"] == g["name"] && p["pending"] == false)
                });
            let ready_prior = serde_json::to_value(
                lifecycle::evaluate(&serde_json::to_vec(&ready_request).unwrap()).unwrap(),
            )
            .unwrap();
            for item in report["decisions"].as_array_mut().unwrap() {
                let name = item["group"].clone();
                let represented = array(&point["groups"])
                    .iter()
                    .find(|p| p["group"]["name"] == name);
                let pending = represented.map(|p| p["pending"].as_bool().unwrap());
                assert_eq!(
                    item.as_object_mut()
                        .unwrap()
                        .remove("source_internal_checks")
                        .unwrap(),
                    app_internal_review(point, pending)
                );
                if pending == Some(false) {
                    let previous = array(&ready_prior["decisions"])
                        .iter()
                        .find(|d| d["group"] == name)
                        .unwrap();
                    assert_eq!(&*item, previous);
                } else {
                    assert_eq!(item["action"], "hold_checks");
                }
            }
            if !mixed {
                old["dashboard_update"] = Value::Null;
                assert_eq!(report, old);
            }
        }
    }
}

#[test]
fn frozen_original_eslint_source_internal_checks_intent() {
    check_original_source_internal_checks(ESLINT);
}

#[test]
fn frozen_original_pi_source_internal_checks_intent() {
    check_original_source_internal_checks(PI);
}

// Generalized exact ordinary app source roster: all measured pure app
// Groups, no lock-only/runtime/cross-lane Group fabrication, and exact
// changed membership/target identity from ready to mixed-age source.
fn app_internal_snapshot(
    project_name: &str,
    scope: &Value,
    point: &Value,
    groups: &[Value],
    open: Value,
) -> Value {
    let original = &frozen()["projects"][project_name];
    let receipt = &original["expected_pin_receipt"];
    let candidate = app_candidate_request(
        project_name,
        text(&point["scenario"]),
        &scope["source_base"],
    );
    let order: Vec<_> = groups.iter().map(|g| g["name"].clone()).collect();
    json!({"base":scope["local_base"],"complete":true,"desired":groups,"open":open,
        "pr_creation_order":order,"policy":{"dependencyDashboard":true,"automerge":false,
        "prConcurrentLimit":0,"prHourlyLimit":0},
        "repository_lifecycle_policy":{"base":scope["local_base"],"config":original["profile"]["config"],
            "config_sha256":receipt["config_sha256"]},"created_last_hour":0,
        "source_internal_checks":{"candidate_request":candidate,
            "expected_observation_sha256":point["observation_sha256"],"complete":true,"ordinary_unpend_request_absent":true}})
}

fn check_all_original_app_internal_checks(project_name: &str) {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let scope = array(&app["scopes"])
        .iter()
        .find(|s| s["project"] == project_name)
        .unwrap();
    let mut counts = (0, 0, 0);
    for point in array(&scope["scenarios"]) {
        let groups = array(&point["groups"]);
        let desired: Vec<_> = groups.iter().map(|g| g["group"].clone()).collect();
        let mut request = app_internal_snapshot(project_name, scope, point, &desired, json!([]));
        let mut report = serde_json::to_value(
            lifecycle::evaluate(&serde_json::to_vec(&request).unwrap()).unwrap(),
        )
        .unwrap();
        assert_eq!(
            report
                .as_object_mut()
                .unwrap()
                .remove("source_internal_checks_summary")
                .unwrap(),
            app_internal_summary(point)
        );
        assert_eq!(report["dashboard_update"], Value::Null);
        request
            .as_object_mut()
            .unwrap()
            .remove("source_internal_checks");
        request["desired"].as_array_mut().unwrap().retain(|d| {
            groups
                .iter()
                .any(|g| g["group"] == *d && g["pending"] == false)
        });
        let ready_order: Vec<_> = array(&request["desired"])
            .iter()
            .map(|g| g["name"].clone())
            .collect();
        request["pr_creation_order"] = json!(ready_order);
        let old = serde_json::to_value(
            lifecycle::evaluate(&serde_json::to_vec(&request).unwrap()).unwrap(),
        )
        .unwrap();
        assert_eq!(array(&report["decisions"]).len(), groups.len());
        for item in report["decisions"].as_array_mut().unwrap() {
            let group = groups
                .iter()
                .find(|g| g["group"]["name"] == item["group"])
                .unwrap();
            let pending = group["pending"].as_bool().unwrap();
            assert_eq!(
                item.as_object_mut()
                    .unwrap()
                    .remove("source_internal_checks")
                    .unwrap(),
                app_internal_review(point, Some(pending))
            );
            if pending {
                assert_eq!(item["action"], "hold_checks");
                counts.1 += 1;
            } else {
                let previous = array(&old["decisions"])
                    .iter()
                    .find(|d| d["group"] == item["group"])
                    .unwrap();
                assert_eq!(&*item, previous);
                counts.0 += 1;
            }
        }
        counts.2 += groups
            .iter()
            .map(|g| array(&g["members"]).len())
            .sum::<usize>();
    }
    assert_eq!(
        counts,
        if project_name == ESLINT {
            (21, 4, 31)
        } else {
            (10, 3, 26)
        }
    );
    let mixed = array(&scope["scenarios"])
        .iter()
        .find(|p| p["scenario"] == "mixed_age")
        .unwrap();
    let transitions: Vec<_> = array(&app["membership_transitions"])
        .iter()
        .filter(|t| t["project"] == project_name)
        .collect();
    assert_eq!(
        transitions.len(),
        if project_name == ESLINT { 2 } else { 1 }
    );
    let controls: Value = serde_json::from_str(INTERNAL_CHECKS_CONTROLS).unwrap();
    let control = array(&controls["controls"])
        .iter()
        .find(|c| c["project"] == project_name)
        .unwrap();
    let desired: Vec<_> = transitions.iter().map(|t| t["current"].clone()).collect();
    let previous: Vec<_> = transitions
        .iter()
        .enumerate()
        .map(|(i, t)| {
            json!({"number":20+i,"group":t["previous"],
        "head":control["head"],"bot_owned":true,"manually_edited":false})
        })
        .collect();
    let mut request = app_internal_snapshot(project_name, scope, mixed, &desired, json!(previous));
    let mut report =
        serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&request).unwrap()).unwrap())
            .unwrap();
    assert_eq!(
        report
            .as_object_mut()
            .unwrap()
            .remove("source_internal_checks_summary")
            .unwrap(),
        app_internal_summary(mixed)
    );
    for item in report["decisions"].as_array_mut().unwrap() {
        assert_eq!(
            item.as_object_mut()
                .unwrap()
                .remove("source_internal_checks")
                .unwrap(),
            app_internal_review(mixed, Some(false))
        );
        assert_eq!(item["action"], "update");
    }
    request
        .as_object_mut()
        .unwrap()
        .remove("source_internal_checks");
    let mut old =
        serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&request).unwrap()).unwrap())
            .unwrap();
    old["dashboard_update"] = Value::Null;
    assert_eq!(report, old);
    let previous_desired: Vec<_> = transitions.iter().map(|t| t["previous"].clone()).collect();
    let req = app_internal_snapshot(project_name, scope, mixed, &previous_desired, json!([]));
    let report =
        serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
            .unwrap();
    assert_eq!(
        report["source_internal_checks_summary"],
        app_internal_summary(mixed)
    );
    for item in array(&report["decisions"]) {
        assert_eq!(item["action"], "hold_checks");
        assert_eq!(
            item["source_internal_checks"],
            app_internal_review(mixed, None)
        );
    }
    assert_eq!(report["dashboard_update"], Value::Null);
}

#[test]
fn frozen_original_eslint_all_app_source_internal_checks_intent() {
    check_all_original_app_internal_checks(ESLINT);
}

#[test]
fn frozen_original_pi_all_app_source_internal_checks_intent() {
    check_all_original_app_internal_checks(PI);
}

#[test]
fn frozen_original_pi_source_priority_admits_first_ready_groups_with_hourly_limit() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let scope = array(&app["scopes"])
        .iter()
        .find(|s| s["project"] == PI)
        .unwrap();
    for point in array(&scope["scenarios"]) {
        let scenario = text(&point["scenario"]);
        let groups = array(&point["groups"]);
        let desired: Vec<_> = groups.iter().map(|g| g["group"].clone()).collect();
        let expected_order: Vec<&str> = if scenario == "common_currents" {
            vec!["renovate/pin-dependencies"]
        } else {
            vec![
                "renovate/pin-dependencies",
                "renovate/npm-non-major-development-dependencies",
                "renovate/earendil-works-pi-coding-agent-2.x",
                "renovate/oxfmt-1.x",
                "renovate/major-oxlint-monorepo",
                "renovate/typescript-8.x",
            ]
        };
        for usage in 0..=2 {
            let mut request = app_internal_snapshot(PI, scope, point, &desired, json!([]));
            request["pr_creation_order"] = json!(expected_order);
            request["created_last_hour"] = json!(usage);
            let explicit = serde_json::to_value(
                lifecycle::evaluate(&serde_json::to_vec(&request).unwrap()).unwrap(),
            )
            .unwrap();
            request.as_object_mut().unwrap().remove("pr_creation_order");
            let automatic = serde_json::to_value(
                lifecycle::evaluate(&serde_json::to_vec(&request).unwrap()).unwrap(),
            )
            .unwrap();
            assert_eq!(automatic, explicit);
            let mut creates: Vec<_> = array(&automatic["decisions"])
                .iter()
                .filter(|row| row["action"] == "create")
                .map(|row| text(&row["group"]))
                .collect();
            let mut expected = expected_order
                .iter()
                .copied()
                .take(2 - usage)
                .collect::<Vec<_>>();
            creates.sort_unstable();
            expected.sort_unstable();
            assert_eq!(creates, expected);
        }
    }
}

#[test]
fn frozen_original_source_member_merge_intent_matches_explicit_policy() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    for project in [ESLINT, PI] {
        let scope = array(&app["scopes"])
            .iter()
            .find(|s| s["project"] == project)
            .unwrap();
        let point = array(&scope["scenarios"])
            .iter()
            .find(|p| p["scenario"] == "common_currents")
            .unwrap();
        let group = array(&point["groups"])[0]["group"].clone();
        let source_auto = project == PI;
        let members: Vec<_> = array(&group["updates"]).iter().map(|u| json!({
            "file":u["dep"]["file"],"manager":u["dep"]["manager"],"datasource":u["dep"]["datasource"],
            "name":u["dep"]["name"],"current":u["dep"]["current"],"next":u["next"],
            "automerge":source_auto,"platform_automerge":!source_auto,"automerge_type":"pr"
        })).collect();
        for trusted in [false, true] {
            let mut req = app_internal_snapshot(
                project,
                scope,
                point,
                std::slice::from_ref(&group),
                json!([]),
            );
            req["policy"]["automerge"] = json!(trusted);
            req["group_merge_intents"] =
                json!([{"base":scope["local_base"],"group":group["name"],"members":members}]);
            let explicit = serde_json::to_value(
                lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap(),
            )
            .unwrap();
            req.as_object_mut().unwrap().remove("group_merge_intents");
            req["source_group_merge_intents"] = json!(true);
            let derived = serde_json::to_value(
                lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap(),
            )
            .unwrap();
            assert_eq!(derived, explicit);
            let item = &array(&derived["decisions"])[0];
            assert_eq!(
                item["merge_intent"],
                if source_auto {
                    json!({"status":if trusted {"requested"} else {"disabled_by_trusted_policy"},"mode":"renovo_managed_pr"})
                } else {
                    json!({"status":"member_opt_out","mode":null})
                }
            );
        }
    }
}

#[test]
fn frozen_original_pi_advanced_source_closed_history_uses_actual_recreation_flags() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let scope = array(&app["scopes"])
        .iter()
        .find(|s| s["project"] == PI)
        .unwrap();
    let point = array(&scope["scenarios"])
        .iter()
        .find(|p| p["scenario"] == "all_ready")
        .unwrap();
    let names = ["renovate/pin-dependencies", "renovate/oxfmt-1.x"];
    let groups: Vec<_> = names
        .iter()
        .map(|name| {
            array(&point["groups"])
                .iter()
                .find(|g| g["group"]["name"] == *name)
                .unwrap()["group"]
                .clone()
        })
        .collect();
    let mut req = app_internal_snapshot(PI, scope, point, &groups, json!([]));
    let presentation = "11419196a8afd5d358a826b95f5c6e450f38fbd3d025203db92ecd6b4301e8dd";
    req["source_closed_history"] = json!({"base":scope["local_base"],"target_branch":"main",
        "source_observation_sha256":point["observation_sha256"],"source_presentation_sha256":presentation,"complete":true,
        "closed":[{"number":17,"branch":names[0],"pr_title":"Pin dependencies","target_branch":"main","state":"closed","readback":"closed","readback_number":17},
                  {"number":18,"branch":names[1],"pr_title":"Update dependency oxfmt to v1","target_branch":"main","state":"closed","readback":"closed","readback_number":18}]});
    let report =
        serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
            .unwrap();
    let pin = array(&report["decisions"])
        .iter()
        .find(|r| r["group"] == names[0])
        .unwrap();
    let major = array(&report["decisions"])
        .iter()
        .find(|r| r["group"] == names[1])
        .unwrap();
    assert_eq!(pin["action"], "create");
    assert_eq!(
        pin["source_closed_history"]["status"],
        "source_recreation_allowed"
    );
    assert_eq!(pin["source_closed_history"]["recreate_closed"], true);
    assert_eq!(major["action"], "hold_closed");
    assert_eq!(
        major["source_closed_history"]["status"],
        "matching_closed_pr"
    );
    assert_eq!(major["source_closed_history"]["matched_closed_number"], 18);
    assert_eq!(report["dashboard_update"], Value::Null);
}

#[test]
fn frozen_original_pi_advanced_manual_and_stop_label_intents() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let scope = array(&app["scopes"])
        .iter()
        .find(|s| s["project"] == PI)
        .unwrap();
    let point = array(&scope["scenarios"])
        .iter()
        .find(|p| p["scenario"] == "all_ready")
        .unwrap();
    let group = array(&point["groups"])
        .iter()
        .find(|g| g["group"]["name"] == "renovate/oxfmt-1.x")
        .unwrap()["group"]
        .clone();
    let rebase: Value = serde_json::from_str(REBASE_RAW).unwrap();
    let head = &rebase["heads"][PI];
    let base = &scope["local_base"];
    let mut req = app_internal_snapshot(
        PI,
        scope,
        point,
        std::slice::from_ref(&group),
        json!([{
        "number":17,"group":group,"head":head,"bot_owned":true,"manually_edited":false}]),
    );
    req["policy"]["sourceAutoRebase"] = json!(true);
    req["source_group_merge_intents"] = json!(true);
    let presentation = "11419196a8afd5d358a826b95f5c6e450f38fbd3d025203db92ecd6b4301e8dd";
    req["checks"] = json!([{"number":17,"head":head,"base":base,"behind":false,"required_checks_passed":true,"mergeable":true,"reviews_satisfied":true,"draft":false,
        "source_auto_rebase":{"source_mode":"auto","keep_updated":false,"merge_queue":false,"force_up_to_date":false,"conflicted":false,"branch_modified":false},
        "source_manual_rebase":{"number":17,"head":head,"base":base,"source_observation_sha256":point["observation_sha256"],
            "source_presentation_sha256":presentation,"target_branch":"main","complete":true,"title":"Update dependency oxfmt to v1","labels":["rebase"],"rebase_checkbox":false,
            "branch_exists":true,"pr_open":true,"target_branch_unchanged":true,"internal_checks_satisfied":true,"schedule_allows_update":true,"commit_quota_available":true,"dashboard_request_absent":true}}]);
    let report =
        serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
            .unwrap();
    let item = &array(&report["decisions"])[0];
    assert_eq!(item["action"], "rebase");
    assert_eq!(
        item["source_manual_rebase"],
        json!({"status":"ready","signal":"label","source_user_rebase_requested":true,"label_removed":false,"executable":false})
    );
    req["checks"][0]["source_manual_rebase"]["labels"] = json!(["rebase", "stop-updating"]);
    let report =
        serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
            .unwrap();
    let item = &array(&report["decisions"])[0];
    assert_eq!(item["action"], "unchanged");
    assert_eq!(
        item["source_stop_updating"],
        json!({"status":"stop_updating","source_stop_requested":true,"label_operation":false,"executable":false})
    );
    assert!(item.get("source_manual_rebase").is_none());
    assert_eq!(report["dashboard_update"], Value::Null);
}

#[test]
fn frozen_original_pi_advanced_dashboard_body_and_ordinary_result_consistency() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let scope = array(&app["scopes"])
        .iter()
        .find(|s| s["project"] == PI)
        .unwrap();
    let point = array(&scope["scenarios"])
        .iter()
        .find(|p| p["scenario"] == "all_ready")
        .unwrap();
    let groups: Vec<_> = array(&point["groups"])
        .iter()
        .map(|g| g["group"].clone())
        .collect();
    let pin = groups
        .iter()
        .find(|g| g["name"] == "renovate/pin-dependencies")
        .unwrap();
    let old: Value = serde_json::from_str(REBASE_RAW).unwrap();
    let head = &old["heads"][PI];
    let base = &scope["local_base"];
    let mut req = app_internal_snapshot(
        PI,
        scope,
        point,
        &groups,
        json!([{"number":200,"group":pin,"head":head,"bot_owned":true,"manually_edited":false}]),
    );
    req.as_object_mut().unwrap().remove("pr_creation_order");
    req["created_last_hour"] = json!(2);
    let closed = "renovate/earendil-works-pi-coding-agent-2.x";
    let branches: Vec<_> = array(&point["source_roster_order"])
        .iter()
        .map(|branch| {
            let (result, number) = if branch == closed {
                ("already-existed", Some(1001))
            } else if branch == "renovate/pin-dependencies" {
                ("done", Some(200))
            } else if groups.iter().any(|g| g["name"] == *branch) {
                ("pr-limit-reached", None)
            } else {
                ("not-scheduled", None)
            };
            json!({"source_branch":branch,"result":result,"pr_number":number,"blocked_by":null})
        })
        .collect();
    req["source_closed_history"] = json!({"base":base,"target_branch":"main","source_observation_sha256":point["observation_sha256"],
        "source_presentation_sha256":"11419196a8afd5d358a826b95f5c6e450f38fbd3d025203db92ecd6b4301e8dd","complete":true,
        "closed":[{"number":1001,"branch":closed,"pr_title":"Update dependency @earendil-works/pi-coding-agent to v2","target_branch":"main","state":"closed","readback":"closed","readback_number":1001}]});
    req["source_dashboard"] = json!({"project":PI,"scenario":"all_ready","base":base,"source_observation_sha256":point["observation_sha256"],
        "complete":true,"ordinary_repo_problems_absent":true,"ordinary_config_migration_absent":true,"branches":branches});
    let report =
        serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
            .unwrap();
    let dashboard = &report["source_dashboard"];
    assert_eq!(dashboard["status"], "ready_finite_ordinary");
    assert_eq!(dashboard["source_branch_count"], 20);
    assert_eq!(dashboard["source_occurrence_count"], 30);
    assert_eq!(
        sha(text(&dashboard["ordinary_body"]).as_bytes()),
        "76ae4a39f5c6a0732151b6755b106cb00d336e8c7532b1983a3c17da6a4d60e7"
    );
    assert_eq!(dashboard["full_live_dashboard_complete"], false);
    assert_eq!(dashboard["actual_issue_operation"], false);
    assert_eq!(report["dashboard_update"], Value::Null);
    // The same synthetic old quota roster no longer describes the ordinary
    // current decision after the caller supplies available hourly capacity.
    req["created_last_hour"] = json!(0);
    let report =
        serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
            .unwrap();
    assert_eq!(
        report["source_dashboard"]["status"],
        "ordinary_source_action_unobserved"
    );
    assert_eq!(report["source_dashboard"]["ordinary_body"], Value::Null);
    assert_eq!(report["dashboard_update"], Value::Null);
}

#[test]
fn frozen_original_pi_advanced_dashboard_refresh_drops_old_quota_marker_when_pr_exists() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let scope = array(&app["scopes"])
        .iter()
        .find(|s| s["project"] == PI)
        .unwrap();
    let point = array(&scope["scenarios"])
        .iter()
        .find(|p| p["scenario"] == "all_ready")
        .unwrap();
    let groups: Vec<_> = array(&point["groups"])
        .iter()
        .map(|g| g["group"].clone())
        .collect();
    let pin = groups
        .iter()
        .find(|g| g["name"] == "renovate/pin-dependencies")
        .unwrap();
    let newly_open = "renovate/npm-non-major-development-dependencies";
    let new_group = groups.iter().find(|g| g["name"] == newly_open).unwrap();
    let old: Value = serde_json::from_str(REBASE_RAW).unwrap();
    let head = &old["heads"][PI];
    let base = &scope["local_base"];
    let mut req = app_internal_snapshot(
        PI,
        scope,
        point,
        &groups,
        json!([{"number":200,"group":pin,"head":head,"bot_owned":true,"manually_edited":false}]),
    );
    req.as_object_mut().unwrap().remove("pr_creation_order");
    req["created_last_hour"] = json!(2);
    let closed = "renovate/earendil-works-pi-coding-agent-2.x";
    let branches: Vec<_> = array(&point["source_roster_order"])
        .iter()
        .map(|branch| {
            let (result, number) = if branch == closed {
                ("already-existed", Some(1001))
            } else if branch == "renovate/pin-dependencies" {
                ("done", Some(200))
            } else if groups.iter().any(|g| g["name"] == *branch) {
                ("pr-limit-reached", None)
            } else {
                ("not-scheduled", None)
            };
            json!({"source_branch":branch,"result":result,"pr_number":number,"blocked_by":null})
        })
        .collect();
    req["source_closed_history"] = json!({"base":base,"target_branch":"main","source_observation_sha256":point["observation_sha256"],
        "source_presentation_sha256":"11419196a8afd5d358a826b95f5c6e450f38fbd3d025203db92ecd6b4301e8dd","complete":true,
        "closed":[{"number":1001,"branch":closed,"pr_title":"Update dependency @earendil-works/pi-coding-agent to v2","target_branch":"main","state":"closed","readback":"closed","readback_number":1001}]});
    req["source_dashboard"] = json!({"project":PI,"scenario":"all_ready","base":base,"source_observation_sha256":point["observation_sha256"],
        "complete":true,"ordinary_repo_problems_absent":true,"ordinary_config_migration_absent":true,"branches":branches});
    let before =
        serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
            .unwrap();
    let previous = text(&before["source_dashboard"]["ordinary_body"]);
    assert_eq!(
        sha(previous.as_bytes()),
        "76ae4a39f5c6a0732151b6755b106cb00d336e8c7532b1983a3c17da6a4d60e7"
    );
    let mark = |body: &str, comment: &str| {
        let old = format!(" - [ ] <!-- {comment} -->");
        assert_eq!(body.matches(old.as_str()).count(), 1);
        body.replacen(old.as_str(), &format!(" - [x] <!-- {comment} -->"), 1)
    };
    let cached = mark(previous, &format!("recreate-branch={closed}"));
    let fresh = mark(&cached, &format!("unlimit-branch={newly_open}"));
    req["open"].as_array_mut().unwrap().push(json!({"number":800,"group":new_group,"head":head,"bot_owned":true,"manually_edited":false}));
    let row = req["source_dashboard"]["branches"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|r| r["source_branch"] == newly_open)
        .unwrap();
    row["result"] = json!("done");
    row["pr_number"] = json!(800);
    req["source_dashboard"]["refresh"] = json!({"previous_branches":branches,"readback":{"complete":true,
        "cached":{"issue_number":42,"body":cached,"body_sha256":sha(cached.as_bytes())},
        "fresh":{"issue_number":42,"body":fresh,"body_sha256":sha(fresh.as_bytes())}}});
    let report =
        serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
            .unwrap();
    let dashboard = &report["source_dashboard"];
    assert_eq!(dashboard["status"], "ready_finite_ordinary");
    let current = text(&dashboard["ordinary_body"]);
    assert_eq!(
        sha(current.as_bytes()),
        "dc59c77b5177aea797ca1724f79ba553cdcd2e5b4abef78c98b9ab739898443f"
    );
    assert_eq!(
        dashboard["refresh"],
        json!({"status":"would_update","issue_number":42,"would_update":true,"proposed_ordinary_body":current,
        "checked_branches":[{"source_branch":newly_open,"action":"unlimit","carried":false}],"actual_issue_operation":false,"operation_authorized":false})
    );
    assert_eq!(dashboard["full_live_dashboard_complete"], false);
    assert_eq!(report["dashboard_update"], Value::Null);
}

#[test]
fn frozen_original_pi_source_branch_limit_distinguishes_existing_branch_without_pr() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let scope = array(&app["scopes"])
        .iter()
        .find(|s| s["project"] == PI)
        .unwrap();
    let point = array(&scope["scenarios"])
        .iter()
        .find(|p| p["scenario"] == "all_ready")
        .unwrap();
    let desired: Vec<_> = array(&point["groups"])
        .iter()
        .map(|g| g["group"].clone())
        .collect();
    let names: Vec<_> = array(&point["source_roster_order"])
        .iter()
        .map(text)
        .collect();
    let pin = "renovate/pin-dependencies";
    let dev = "renovate/npm-non-major-development-dependencies";
    let later = "renovate/earendil-works-pi-coding-agent-2.x";
    for (count, omit_pin) in [(9, false), (10, true)] {
        let existing: Vec<_> = names
            .iter()
            .copied()
            .filter(|n| !omit_pin || *n != pin)
            .take(count)
            .collect();
        let branches: Vec<_> = names
            .iter()
            .map(|name| json!({"source_branch":name,"exists":existing.contains(name)}))
            .collect();
        let mut req = app_internal_snapshot(PI, scope, point, &desired, json!([]));
        req.as_object_mut().unwrap().remove("pr_creation_order");
        req["source_branch_capacity"] = json!({"base":scope["local_base"],"source_observation_sha256":point["observation_sha256"],"complete":true,
            "ordinary_dashboard_request_absent":true,"branches":branches});
        let report =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
                .unwrap();
        let items = array(&report["decisions"]);
        let item = |name: &str| items.iter().find(|r| r["group"] == name).unwrap();
        assert_eq!(
            report["source_branch_capacity_summary"]["observed_existing_branches"],
            count
        );
        assert_eq!(
            report["source_branch_capacity_summary"]["reserved_new_branch_intents"],
            if omit_pin { 0 } else { 1 }
        );
        assert_eq!(
            item(pin)["action"],
            if omit_pin { "hold_quota" } else { "create" }
        );
        assert_eq!(
            item(pin)["source_branch_capacity"]["status"],
            if omit_pin {
                "branch_limit_reached"
            } else {
                "existing_branch"
            }
        );
        assert_eq!(item(dev)["action"], "create");
        assert_eq!(
            item(dev)["source_branch_capacity"]["new_branch_reserved"],
            !omit_pin
        );
        assert_eq!(
            item(later)["action"],
            if omit_pin { "create" } else { "hold_quota" }
        );
        assert_eq!(
            item(later)["source_branch_capacity"]["status"],
            if omit_pin {
                "existing_branch"
            } else {
                "branch_limit_reached"
            }
        );
        assert_eq!(report["dashboard_update"], Value::Null);
    }
}

#[test]
fn frozen_original_pi_singleton_nodenv_ordinary_intent() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let scope = array(&app["scopes"])
        .iter()
        .find(|s| s["project"] == PI)
        .unwrap();
    let points: Value = serde_json::from_str(include_str!(
        "../src/planner/operations/composite/original_singleton_nodenv_data.json"
    ))
    .unwrap();
    for row in array(&points) {
        let point = array(&scope["scenarios"])
            .iter()
            .find(|p| p["observation_sha256"] == row["source_observation_sha256"])
            .unwrap();
        let group = json!({"name":row["name"],"updates":[{"dep":{"current":row["current"],
            "datasource":"node-version","file":".node-version","manager":"nodenv","name":"node"},
            "next":row["target"]}]});
        let mut req = app_internal_snapshot(PI, scope, point, &[group], json!([]));
        let run = |req: &Value| {
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(req).unwrap()).unwrap())
                .unwrap()
        };
        let old = run(&req);
        assert_eq!(old["decisions"][0]["action"], "hold_checks");
        assert!(
            old["source_internal_checks_summary"]
                .get("source_nodenv")
                .is_none()
        );
        req["source_internal_checks"]["include_original_singleton_nodenv"] = json!(true);
        req["source_group_merge_intents"] = json!(true);
        let new = run(&req);
        assert_eq!(new["decisions"][0]["action"], "create");
        assert_eq!(
            new["decisions"][0]["source_internal_checks"]["status"],
            "ready"
        );
        assert_eq!(
            new["decisions"][0]["merge_intent"]["status"],
            "disabled_by_trusted_policy"
        );
        assert_eq!(
            new["source_internal_checks_summary"]["represented_app_groups"],
            old["source_internal_checks_summary"]["represented_app_groups"]
        );
        assert_eq!(
            new["source_internal_checks_summary"]["source_nodenv"]["local_artifact_equivalent"],
            false
        );
        let roster = array(&point["source_roster_order"]);
        let existing: Vec<_> = roster
            .iter()
            .filter(|n| **n != row["name"])
            .take(10)
            .collect();
        assert_eq!(existing.len(), 10);
        let branches: Vec<_> = roster
            .iter()
            .map(|n| json!({"source_branch":n,"exists":existing.contains(&n)}))
            .collect();
        req["source_branch_capacity"] = json!({"base":scope["local_base"],"source_observation_sha256":point["observation_sha256"],
            "complete":true,"ordinary_dashboard_request_absent":true,"branches":branches});
        let held = run(&req);
        assert_eq!(held["decisions"][0]["action"], "hold_quota");
        assert_eq!(
            held["decisions"][0]["source_branch_capacity"]["source_branch_limit"],
            10
        );
        assert_eq!(
            held["decisions"][0]["source_branch_capacity"]["status"],
            "branch_limit_reached"
        );
        assert_eq!(held["dashboard_update"], Value::Null);
    }
}

#[test]
fn frozen_original_pure_actions_ordinary_occurrence_receipt() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let points: Value = serde_json::from_str(include_str!(
        "../src/planner/operations/composite/original_pure_actions_data.json"
    ))
    .unwrap();
    let mut checked = (0, 0);
    for scope in array(&app["scopes"]) {
        let project = text(&scope["project"]);
        for point in array(&scope["scenarios"]) {
            let selected: Vec<_> = array(&points)
                .iter()
                .filter(|p| p["source_observation_sha256"] == point["observation_sha256"])
                .collect();
            if selected.is_empty() {
                continue;
            }
            let desired: Vec<_> = selected
                .iter()
                .map(|r| {
                    let updates: Vec<_> = array(&r["members"])
                        .iter()
                        .map(|m| {
                            json!({"dep":{"current":m["old_literal"],"datasource":"github-tags",
                        "file":m["file"],"manager":"github-actions","name":m["name"]},
                        "next":m["new_literal"]})
                        })
                        .collect();
                    checked.1 += updates.len();
                    json!({"name":r["name"],"updates":updates})
                })
                .collect();
            let mut req = app_internal_snapshot(project, scope, point, &desired, json!([]));
            let run = |req: &Value| {
                serde_json::to_value(
                    lifecycle::evaluate(&serde_json::to_vec(req).unwrap()).unwrap(),
                )
                .unwrap()
            };
            let old = run(&req);
            assert!(
                old["source_internal_checks_summary"]
                    .get("source_pure_actions")
                    .is_none()
            );
            assert!(
                array(&old["decisions"])
                    .iter()
                    .all(|r| r["action"] == "hold_checks")
            );
            req["source_internal_checks"]["include_original_pure_actions"] = json!(true);
            req["source_group_merge_intents"] = json!(true);
            let actual = run(&req);
            let summary = &actual["source_internal_checks_summary"];
            assert_eq!(
                summary["source_pure_actions"]["represented_groups"],
                selected.len()
            );
            assert_eq!(
                summary["source_pure_actions"]["actual_workflow_verified"],
                false
            );
            assert_eq!(
                summary["source_pure_actions"]["local_artifact_equivalent"],
                false
            );
            assert_eq!(
                summary["represented_app_groups"],
                old["source_internal_checks_summary"]["represented_app_groups"]
            );
            let mut available = if project == PI { 2 } else { selected.len() };
            assert_eq!(array(&actual["decisions"]).len(), selected.len());
            for r in selected {
                let row = array(&actual["decisions"])
                    .iter()
                    .find(|row| row["group"] == r["name"])
                    .unwrap();
                let pending = r["pending"] == true;
                let expected = if pending {
                    "hold_checks"
                } else if available > 0 {
                    available -= 1;
                    "create"
                } else {
                    "hold_quota"
                };
                assert_eq!(row["action"], expected);
                assert_eq!(row["source_internal_checks"]["source_pending"], pending);
                assert_eq!(
                    row["merge_intent"]["status"],
                    if project == PI {
                        "disabled_by_trusted_policy"
                    } else {
                        "member_opt_out"
                    }
                );
                checked.0 += 1;
            }
            assert_eq!(actual["dashboard_update"], Value::Null);
        }
    }
    assert_eq!(checked, (10, 24));
}

#[test]
fn frozen_original_eslint_mixed_pin_ordinary_receipt() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let scope = array(&app["scopes"])
        .iter()
        .find(|s| s["project"] == ESLINT)
        .unwrap();
    let points: Value = serde_json::from_str(include_str!(
        "../src/planner/operations/composite/original_mixed_pin_data.json"
    ))
    .unwrap();
    for point in array(&scope["scenarios"]) {
        let row = array(&points)
            .iter()
            .find(|r| r["source_observation_sha256"] == point["observation_sha256"])
            .unwrap();
        let updates:Vec<_>=array(&row["members"]).iter().map(|m|json!({"dep":{"current":m["old_literal"],
            "datasource":m["datasource"],"file":m["file"],"manager":m["manager"],"name":m["name"]},"next":m["new_literal"]})).collect();
        assert_eq!(updates.len(), 10);
        let desired = json!({"name":row["name"],"updates":updates});
        let mut req = app_internal_snapshot(ESLINT, scope, point, &[desired], json!([]));
        let run = |req: &Value| {
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(req).unwrap()).unwrap())
                .unwrap()
        };
        let old = run(&req);
        assert_eq!(old["decisions"][0]["action"], "hold_checks");
        assert!(
            old["source_internal_checks_summary"]
                .get("source_mixed_pin")
                .is_none()
        );
        req["source_internal_checks"]["include_original_mixed_pin"] = json!(true);
        req["source_group_merge_intents"] = json!(true);
        let actual = run(&req);
        let s = &actual["source_internal_checks_summary"];
        assert_eq!(
            s["represented_app_groups"],
            old["source_internal_checks_summary"]["represented_app_groups"]
        );
        assert_eq!(s["source_mixed_pin"]["represented_members"], 10);
        assert_eq!(s["source_mixed_pin"]["local_artifact_equivalent"], false);
        assert_eq!(actual["decisions"][0]["action"], "create");
        assert_eq!(
            actual["decisions"][0]["source_internal_checks"]["status"],
            "ready"
        );
        assert_eq!(
            actual["decisions"][0]["merge_intent"]["status"],
            "member_opt_out"
        );
        assert_eq!(actual["dashboard_update"], Value::Null);
    }
}

#[test]
fn frozen_original_pi_package_manager_ordinary_receipt() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let scope = array(&app["scopes"])
        .iter()
        .find(|s| s["project"] == PI)
        .unwrap();
    let points: Value = serde_json::from_str(include_str!(
        "../src/planner/operations/composite/original_package_manager_data.json"
    ))
    .unwrap();
    let mut count = 0;
    for point in array(&scope["scenarios"]) {
        let selected: Vec<_> = array(&points)
            .iter()
            .filter(|r| r["source_observation_sha256"] == point["observation_sha256"])
            .collect();
        if selected.is_empty() {
            continue;
        }
        let desired:Vec<_>=selected.iter().map(|r|json!({"name":r["name"],"updates":[{"dep":{"current":r["old_literal"],
            "datasource":"npm","file":"package.json","manager":"npm","name":"pnpm"},"next":r["new_literal"]}]})).collect();
        let mut req = app_internal_snapshot(PI, scope, point, &desired, json!([]));
        let run = |req: &Value| {
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(req).unwrap()).unwrap())
                .unwrap()
        };
        let old = run(&req);
        assert!(
            array(&old["decisions"])
                .iter()
                .all(|i| i["action"] == "hold_checks")
        );
        assert!(
            old["source_internal_checks_summary"]
                .get("source_package_manager")
                .is_none()
        );
        req["source_internal_checks"]["include_original_package_manager"] = json!(true);
        req["source_group_merge_intents"] = json!(true);
        let got = run(&req);
        let s = &got["source_internal_checks_summary"];
        assert_eq!(
            s["represented_app_groups"],
            old["source_internal_checks_summary"]["represented_app_groups"]
        );
        assert_eq!(
            s["source_package_manager"]["represented_groups"],
            selected.len()
        );
        assert_eq!(
            s["source_package_manager"]["tool_lock_graph_verified"],
            false
        );
        assert_eq!(
            s["source_package_manager"]["actual_runtime_verified"],
            false
        );
        assert_eq!(
            s["source_package_manager"]["local_artifact_equivalent"],
            false
        );
        for r in selected {
            let item = array(&got["decisions"])
                .iter()
                .find(|i| i["group"] == r["name"])
                .unwrap();
            let pending = r["pending"] == true;
            assert_eq!(
                item["action"],
                if pending { "hold_checks" } else { "create" }
            );
            assert_eq!(item["source_internal_checks"]["source_pending"], pending);
            assert_eq!(item["merge_intent"]["status"], "disabled_by_trusted_policy");
            count += 1;
        }
        assert_eq!(got["dashboard_update"], Value::Null);
    }
    assert_eq!(count, 4);
}

#[test]
fn frozen_original_pi_regex_ordinary_receipt() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let scope = array(&app["scopes"])
        .iter()
        .find(|s| s["project"] == PI)
        .unwrap();
    let points: Value = serde_json::from_str(include_str!(
        "../src/planner/operations/composite/original_regex_ordinary_data.json"
    ))
    .unwrap();
    let mut count = 0;
    for point in array(&scope["scenarios"]) {
        let selected: Vec<_> = array(&points)
            .iter()
            .filter(|r| r["source_observation_sha256"] == point["observation_sha256"])
            .collect();
        if selected.is_empty() {
            continue;
        }
        let desired:Vec<_>=selected.iter().map(|r|json!({"name":r["name"],"updates":[{"dep":{"current":r["old_literal"],
            "datasource":"github-releases","file":".github/workflows/workflow-lint.yml","manager":"regex","name":"jdx/jactionlint"},"next":r["new_literal"]}]})).collect();
        let mut req = app_internal_snapshot(PI, scope, point, &desired, json!([]));
        let run = |req: &Value| {
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(req).unwrap()).unwrap())
                .unwrap()
        };
        let old = run(&req);
        assert!(
            array(&old["decisions"])
                .iter()
                .all(|i| i["action"] == "hold_checks")
        );
        assert!(
            old["source_internal_checks_summary"]
                .get("source_regex_ordinary")
                .is_none()
        );
        req["source_internal_checks"]["include_original_regex_ordinary"] = json!(true);
        req["source_group_merge_intents"] = json!(true);
        let got = run(&req);
        let s = &got["source_internal_checks_summary"];
        assert_eq!(
            s["represented_app_groups"],
            old["source_internal_checks_summary"]["represented_app_groups"]
        );
        assert_eq!(
            s["source_regex_ordinary"]["represented_groups"],
            selected.len()
        );
        assert_eq!(s["source_regex_ordinary"]["actual_tool_verified"], false);
        assert_eq!(
            s["source_regex_ordinary"]["local_artifact_equivalent"],
            false
        );
        for r in selected {
            let item = array(&got["decisions"])
                .iter()
                .find(|i| i["group"] == r["name"])
                .unwrap();
            let pending = r["pending"] == true;
            assert_eq!(
                item["action"],
                if pending { "hold_checks" } else { "create" }
            );
            assert_eq!(item["source_internal_checks"]["source_pending"], pending);
            assert_eq!(item["merge_intent"]["status"], "disabled_by_trusted_policy");
            count += 1;
        }
        assert_eq!(got["dashboard_update"], Value::Null);
    }
    assert_eq!(count, 4);
}

#[test]
fn frozen_original_eslint_mixed_app_node_ordinary_transition() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let scope = array(&app["scopes"])
        .iter()
        .find(|s| s["project"] == ESLINT)
        .unwrap();
    let points: Value = serde_json::from_str(include_str!(
        "../src/planner/operations/composite/original_mixed_app_node_data.json"
    ))
    .unwrap();
    let group = |row: &Value| {
        let updates:Vec<_>=array(&row["members"]).iter().map(|m|json!({"dep":{"current":m["current"],
            "datasource":m["datasource"],"file":m["file"],"manager":m["manager"],"name":m["name"]},"next":m["target"]})).collect();
        json!({"name":row["name"],"updates":updates})
    };
    let previous = group(&array(&points)[0]);
    let mut count = 0;
    for point in array(&scope["scenarios"]) {
        let Some(row) = array(&points)
            .iter()
            .find(|r| r["source_observation_sha256"] == point["observation_sha256"])
        else {
            continue;
        };
        let desired = group(row);
        let mut req = app_internal_snapshot(ESLINT, scope, point, &[desired], json!([]));
        let run = |req: &Value| {
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(req).unwrap()).unwrap())
                .unwrap()
        };
        let old = run(&req);
        assert_eq!(old["decisions"][0]["action"], "hold_checks");
        assert!(
            old["source_internal_checks_summary"]
                .get("source_mixed_app_node")
                .is_none()
        );
        req["source_internal_checks"]["include_original_mixed_app_node"] = json!(true);
        req["source_group_merge_intents"] = json!(true);
        let report = run(&req);
        let s = &report["source_internal_checks_summary"];
        assert_eq!(
            s["represented_app_groups"],
            old["source_internal_checks_summary"]["represented_app_groups"]
        );
        assert_eq!(
            s["source_mixed_app_node"]["represented_members"],
            array(&row["members"]).len()
        );
        assert_eq!(
            s["source_mixed_app_node"]["local_artifact_equivalent"],
            false
        );
        assert_eq!(report["decisions"][0]["action"], "create");
        assert_eq!(
            report["decisions"][0]["source_internal_checks"]["status"],
            "ready"
        );
        assert_eq!(
            report["decisions"][0]["merge_intent"]["status"],
            "member_opt_out"
        );
        assert_eq!(report["dashboard_update"], Value::Null);
        count += 1;
        if point["scenario"] == "mixed_age" {
            req["open"] = json!([{"number":7,"group":previous,"head":"b5a7c6a5342dc4a79023f94fe421c262b8825a10","bot_owned":true,"manually_edited":false}]);
            let got = run(&req);
            assert_eq!(got["decisions"][0]["action"], "update");
            assert_eq!(
                got["decisions"][0]["source_internal_checks"]["status"],
                "ready"
            );
            req["desired"] = json!([previous]);
            let got = run(&req);
            assert_eq!(got["decisions"][0]["action"], "hold_checks");
            assert_eq!(
                got["decisions"][0]["source_internal_checks"]["status"],
                "unrepresented"
            );
            count += 2;
        }
    }
    assert_eq!(count, 4);
}

#[test]
fn frozen_original_pi_remaining_ordinary_receipts() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let scope = array(&app["scopes"])
        .iter()
        .find(|s| s["project"] == PI)
        .unwrap();
    let points: Value = serde_json::from_str(include_str!(
        "../src/planner/operations/composite/original_remaining_ordinary_data.json"
    ))
    .unwrap();
    let group = |r: &Value| {
        let updates:Vec<_>=array(&r["members"]).iter().map(|m|json!({"dep":{"current":m["current_identity"],
            "datasource":m["datasource"],"file":m["file"],"manager":m["manager"],"name":m["name"]},"next":m["next_identity"]})).collect();
        json!({"name":r["name"],"updates":updates})
    };
    let mut count = (0, 0);
    for point in array(&scope["scenarios"]) {
        let selected: Vec<_> = array(&points)
            .iter()
            .filter(|r| r["source_observation_sha256"] == point["observation_sha256"])
            .collect();
        if selected.is_empty() {
            continue;
        }
        let desired: Vec<_> = selected.iter().map(|r| group(r)).collect();
        let mut req = app_internal_snapshot(PI, scope, point, &desired, json!([]));
        let run = |req: &Value| {
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(req).unwrap()).unwrap())
                .unwrap()
        };
        let old = run(&req);
        assert!(
            array(&old["decisions"])
                .iter()
                .all(|i| i["action"] == "hold_checks")
        );
        assert!(
            old["source_internal_checks_summary"]
                .get("source_remaining_ordinary")
                .is_none()
        );
        req["source_internal_checks"]["include_original_remaining_ordinary"] = json!(true);
        req["source_group_merge_intents"] = json!(true);
        let got = run(&req);
        let s = &got["source_internal_checks_summary"];
        assert_eq!(
            s["represented_app_groups"],
            old["source_internal_checks_summary"]["represented_app_groups"]
        );
        assert_eq!(
            s["source_remaining_ordinary"]["represented_groups"],
            selected.len()
        );
        assert_eq!(
            s["source_remaining_ordinary"]["actual_workflow_verified"],
            false
        );
        assert_eq!(
            s["source_remaining_ordinary"]["actual_runtime_verified"],
            false
        );
        assert_eq!(
            s["source_remaining_ordinary"]["local_artifact_equivalent"],
            false
        );
        let mut available = 2;
        for r in &selected {
            let item = array(&got["decisions"])
                .iter()
                .find(|i| i["group"] == r["name"])
                .unwrap();
            let pending = r["pending"] == true;
            let action = if pending {
                "hold_checks"
            } else if available > 0 {
                available -= 1;
                "create"
            } else {
                "hold_quota"
            };
            assert_eq!(item["action"], action);
            assert_eq!(item["source_internal_checks"]["source_pending"], pending);
            assert_eq!(item["merge_intent"]["status"], "disabled_by_trusted_policy");
            count.0 += 1;
            count.1 += array(&r["members"]).len();
        }
        assert_eq!(got["dashboard_update"], Value::Null);
        if point["scenario"] == "mixed_age" {
            let current = selected
                .iter()
                .find(|r| r["name"] == "renovate/github-actions-non-major-updates")
                .unwrap();
            let previous = array(&points)
                .iter()
                .find(|r| {
                    r["name"] == "renovate/github-actions-non-major-updates"
                        && r["source_observation_sha256"] != point["observation_sha256"]
                })
                .unwrap();
            let desired = group(current);
            let open = json!([{"number":7,"group":group(previous),"head":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa","bot_owned":true,"manually_edited":false}]);
            let mut req = app_internal_snapshot(PI, scope, point, &[desired], open);
            req["source_internal_checks"]["include_original_remaining_ordinary"] = json!(true);
            req["source_group_merge_intents"] = json!(true);
            let updated = run(&req);
            assert_eq!(updated["decisions"][0]["action"], "update");
            assert_eq!(
                updated["decisions"][0]["source_internal_checks"]["status"],
                "ready"
            );
        }
    }
    assert_eq!(count, (5, 25));
}

#[test]
fn frozen_original_combined_ordinary_lifecycle_rosters() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let cases: Value = serde_json::from_str(include_str!(
        "support/original_combined_ordinary_cases.json"
    ))
    .unwrap();
    let mut totals = (0, 0, 0, 0);
    for c in array(&cases) {
        let project = text(&c["project"]);
        let scope = array(&app["scopes"])
            .iter()
            .find(|s| s["project"] == project)
            .unwrap();
        let point = array(&scope["scenarios"])
            .iter()
            .find(|p| p["scenario"] == c["scenario"])
            .unwrap();
        let desired: Vec<_> = array(&c["roster"])
            .iter()
            .map(|r| r["group"].clone())
            .collect();
        let mut req = app_internal_snapshot(project, scope, point, &desired, json!([]));
        req.as_object_mut().unwrap().remove("pr_creation_order");
        for flag in [
            "include_original_singleton_nodenv",
            "include_original_pure_actions",
            "include_original_mixed_pin",
            "include_original_package_manager",
            "include_original_regex_ordinary",
            "include_original_mixed_app_node",
            "include_original_remaining_ordinary",
        ] {
            req["source_internal_checks"][flag] = json!(true);
        }
        req["source_group_merge_intents"] = json!(true);
        let ledger = array(&c["ledgers"])
            .iter()
            .find(|l| l["name"] == "none")
            .unwrap();
        let branches: Vec<_> = array(&c["source_roster_order"])
            .iter()
            .map(|n| json!({"source_branch":n,"exists":false}))
            .collect();
        req["source_branch_capacity"] = json!({"base":scope["local_base"],"source_observation_sha256":point["observation_sha256"],
            "complete":true,"ordinary_dashboard_request_absent":true,"branches":branches});
        let got =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
                .unwrap();
        let s = &got["source_internal_checks_summary"];
        assert_eq!(s["source_roster_order"], c["source_roster_order"]);
        assert_eq!(s["source_pending_count"], c["source_pending_count"]);
        assert_eq!(s["represented_app_groups"], c["app_groups"]);
        assert_eq!(s["represented_app_members"], c["app_members"]);
        assert_eq!(s["unrepresented_source_branches"], c["unsupported"]);
        assert_eq!(
            got["source_branch_capacity_summary"]["observed_existing_branches"],
            0
        );
        assert_eq!(
            got["source_branch_capacity_summary"]["reserved_new_branch_intents"],
            ledger["reserved"]
        );
        assert_eq!(array(&got["decisions"]).len(), desired.len());
        for e in array(&ledger["results"]) {
            let r = array(&c["roster"])
                .iter()
                .find(|r| r["name"] == e["name"])
                .unwrap();
            let item = array(&got["decisions"])
                .iter()
                .find(|i| i["group"] == e["name"])
                .unwrap();
            assert_eq!(item["action"], e["action"]);
            assert_eq!(
                item["source_internal_checks"]["source_pending"],
                r["pending"]
            );
            assert_eq!(
                item["merge_intent"]["status"],
                if r["automerge"] == true {
                    "disabled_by_trusted_policy"
                } else {
                    "member_opt_out"
                }
            );
            let b = &item["source_branch_capacity"];
            assert_eq!(b["status"], e["status"]);
            assert_eq!(b["source_branch_exists"], e["exists"]);
            assert_eq!(b["source_branch_limit"], r["branch_limit"]);
            assert_eq!(b["reserved_before"], e["reserved_before"]);
            assert_eq!(b["new_branch_reserved"], e["new_branch_reserved"]);
        }
        assert_eq!(got["dashboard_update"], Value::Null);
        totals.0 += desired.len();
        totals.1 += desired
            .iter()
            .map(|g| array(&g["updates"]).len())
            .sum::<usize>();
        totals.2 += array(&c["unsupported"]).len();
        totals.3 += array(&c["unsupported"])
            .iter()
            .map(|u| u["member_count"].as_u64().unwrap())
            .sum::<u64>();
    }
    assert_eq!(totals, (69, 155, 10, 13));
}

#[test]
fn frozen_original_extension_ordinary_closed_history() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let cases: Value = serde_json::from_str(include_str!(
        "support/original_combined_ordinary_cases.json"
    ))
    .unwrap();
    let ext: Value = serde_json::from_str(include_str!(
        "../src/reconcile/lifecycle/source_extension_history_data.json"
    ))
    .unwrap();
    let mut totals = (0, 0);
    for c in array(&cases) {
        let project = text(&c["project"]);
        let scope = array(&app["scopes"])
            .iter()
            .find(|s| s["project"] == project)
            .unwrap();
        let point = array(&scope["scenarios"])
            .iter()
            .find(|p| p["scenario"] == c["scenario"])
            .unwrap();
        let entries: Vec<_> = array(&ext["entries"])
            .iter()
            .filter(|e| e["source_observation_sha256"] == c["source_observation_sha256"])
            .collect();
        if entries.is_empty() {
            continue;
        }
        let desired: Vec<_> = entries.iter().map(|e| e["group"].clone()).collect();
        let mut req = app_internal_snapshot(project, scope, point, &desired, json!([]));
        req.as_object_mut().unwrap().remove("pr_creation_order");
        for flag in [
            "include_original_singleton_nodenv",
            "include_original_pure_actions",
            "include_original_mixed_pin",
            "include_original_package_manager",
            "include_original_regex_ordinary",
            "include_original_mixed_app_node",
            "include_original_remaining_ordinary",
        ] {
            req["source_internal_checks"][flag] = json!(true);
        }
        let closed:Vec<_>=entries.iter().enumerate().map(|(i,e)|json!({"number":10+i,"branch":e["branch"],"pr_title":e["pr_title"],
            "target_branch":e["target_branch"],"state":"closed","readback":"closed","readback_number":10+i})).collect();
        req["source_closed_history"] = json!({"base":scope["local_base"],"target_branch":entries[0]["target_branch"],
            "source_observation_sha256":c["source_observation_sha256"],"source_presentation_sha256":entries[0]["source_presentation_sha256"],
            "complete":true,"closed":closed});
        let got =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
                .unwrap();
        let mut available = if project == PI { 2 } else { entries.len() };
        for name in array(&c["known_order"]) {
            let Some(e) = entries.iter().find(|e| e["branch"] == *name) else {
                continue;
            };
            let r = array(&c["roster"])
                .iter()
                .find(|r| r["name"] == *name)
                .unwrap();
            let row = array(&got["decisions"])
                .iter()
                .find(|r| r["group"] == *name)
                .unwrap();
            let allow = e["recreate_closed"] == true;
            let expected = if !allow {
                "hold_closed"
            } else if r["pending"] == true {
                "hold_checks"
            } else if available > 0 {
                available -= 1;
                "create"
            } else {
                "hold_quota"
            };
            assert_eq!(row["action"], expected);
            assert_eq!(
                row["source_closed_history"]["status"],
                if allow {
                    "source_recreation_allowed"
                } else {
                    "matching_closed_pr"
                }
            );
            assert_eq!(row["source_closed_history"]["recreate_closed"], allow);
            assert_eq!(row["source_closed_history"]["pr_title"], e["pr_title"]);
            totals.0 += 1;
            totals.1 += usize::from(allow);
        }
        assert_eq!(got["dashboard_update"], Value::Null);
    }
    assert_eq!(totals, (31, 7));
}

#[test]
fn frozen_original_combined_dashboard_refresh_for_all_ordinary_groups() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let cases: Value = serde_json::from_str(include_str!(
        "support/original_combined_ordinary_cases.json"
    ))
    .unwrap();
    let dashboard: Value = serde_json::from_str(include_str!(
        "support/original_combined_dashboard_cases.json"
    ))
    .unwrap();
    let heads: Value = serde_json::from_str(REBASE_RAW).unwrap();
    let mut total = 0;
    for row in array(&dashboard) {
        let project = text(&row["project"]);
        let scope = array(&app["scopes"])
            .iter()
            .find(|s| s["project"] == project)
            .unwrap();
        let point = array(&scope["scenarios"])
            .iter()
            .find(|p| p["scenario"] == row["scenario"])
            .unwrap();
        let c = array(&cases)
            .iter()
            .find(|c| c["project"] == project && c["scenario"] == row["scenario"])
            .unwrap();
        let desired: Vec<_> = array(&c["roster"])
            .iter()
            .map(|r| r["group"].clone())
            .collect();
        let ledger = &row["ledger"];
        let open: Vec<_> = ledger["open_numbers"].as_object().unwrap().iter().map(|(name, number)| {
            let group = desired.iter().find(|g| g["name"] == *name).unwrap();
            json!({"number":number,"group":group,"head":heads["heads"][project],"bot_owned":true,"manually_edited":false})
        }).collect();
        let mut req = app_internal_snapshot(project, scope, point, &desired, json!(open));
        req.as_object_mut().unwrap().remove("pr_creation_order");
        req["created_last_hour"] = ledger["created_last_hour"].clone();
        for flag in [
            "include_original_singleton_nodenv",
            "include_original_pure_actions",
            "include_original_mixed_pin",
            "include_original_package_manager",
            "include_original_regex_ordinary",
            "include_original_mixed_app_node",
            "include_original_remaining_ordinary",
        ] {
            req["source_internal_checks"][flag] = json!(true);
        }
        req["source_closed_history"] = json!({"base":scope["local_base"],"target_branch":"main",
            "source_observation_sha256":row["source_observation_sha256"],"source_presentation_sha256":row["source_presentation_sha256"],
            "complete":true,"closed":ledger["closed"]});
        req["source_dashboard"] = json!({"project":project,"scenario":row["scenario"],"base":scope["local_base"],
            "source_observation_sha256":row["source_observation_sha256"],"complete":true,"ordinary_repo_problems_absent":true,
            "ordinary_config_migration_absent":true,"include_original_extensions":true,"branches":ledger["branches"],
            "refresh":{"previous_branches":row["previous_branches"],"readback":row["readback"]}});
        let got =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
                .unwrap();
        let d = &got["source_dashboard"];
        assert_eq!(
            d["status"], "ready_finite_ordinary",
            "{project}:{}",
            row["scenario"]
        );
        assert_eq!(
            sha(text(&d["ordinary_body"]).as_bytes()),
            text(&row["body_sha256"])
        );
        assert_eq!(d["refresh"]["status"], "would_update");
        assert_eq!(
            sha(text(&d["refresh"]["proposed_ordinary_body"]).as_bytes()),
            text(&row["proposed_sha256"])
        );
        assert_eq!(d["refresh"]["checked_branches"], row["checked_branches"]);
        assert_eq!(d["full_live_dashboard_complete"], false);
        assert_eq!(d["actual_issue_operation"], false);
        assert_eq!(d["refresh"]["operation_authorized"], false);
        assert_eq!(got["dashboard_update"], Value::Null);
        assert_eq!(array(&got["decisions"]).len(), desired.len());
        total += desired.len();
    }
    assert_eq!(total, 69);
}

#[test]
fn frozen_original_combined_source_auto_rebase_intent_for_all_ordinary_groups() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let cases: Value = serde_json::from_str(include_str!(
        "support/original_combined_ordinary_cases.json"
    ))
    .unwrap();
    let heads: Value = serde_json::from_str(REBASE_RAW).unwrap();
    let mut totals = (0, 0, 0);
    for c in array(&cases) {
        let project = text(&c["project"]);
        let scope = array(&app["scopes"])
            .iter()
            .find(|s| s["project"] == project)
            .unwrap();
        let point = array(&scope["scenarios"])
            .iter()
            .find(|p| p["scenario"] == c["scenario"])
            .unwrap();
        let desired: Vec<_> = array(&c["roster"])
            .iter()
            .map(|r| r["group"].clone())
            .collect();
        let head = &heads["heads"][project];
        let open: Vec<_> = desired.iter().enumerate().map(|(i, group)| {
            json!({"number":i+1,"group":group,"head":head,"bot_owned":true,"manually_edited":false})
        }).collect();
        let mut req = app_internal_snapshot(project, scope, point, &desired, json!(open));
        req.as_object_mut().unwrap().remove("pr_creation_order");
        for flag in [
            "include_original_singleton_nodenv",
            "include_original_pure_actions",
            "include_original_mixed_pin",
            "include_original_package_manager",
            "include_original_regex_ordinary",
            "include_original_mixed_app_node",
            "include_original_remaining_ordinary",
        ] {
            req["source_internal_checks"][flag] = json!(true);
        }
        req["source_group_merge_intents"] = json!(true);
        req["policy"]["sourceAutoRebase"] = json!(true);
        req["checks"] = json!(desired.iter().enumerate().map(|(i, _)| json!({"number":i+1,
            "head":head,"base":scope["local_base"],"behind":true,"required_checks_passed":true,"mergeable":true,
            "reviews_satisfied":true,"draft":false,"rebase_pending":false,"source_auto_rebase":{"source_mode":"auto",
            "keep_updated":false,"merge_queue":false,"force_up_to_date":false,"conflicted":false,"branch_modified":false}})).collect::<Vec<_>>());
        let got =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
                .unwrap();
        assert_eq!(got["dashboard_update"], Value::Null);
        assert_eq!(
            got["source_internal_checks_summary"]["unrepresented_source_branches"],
            c["unsupported"]
        );
        assert_eq!(array(&got["decisions"]).len(), desired.len());
        for r in array(&c["roster"]) {
            let item = array(&got["decisions"])
                .iter()
                .find(|item| item["group"] == r["name"])
                .unwrap();
            if r["pending"] == true {
                assert_eq!(item["action"], "hold_checks");
                assert_eq!(item["source_auto_rebase"], Value::Null);
                totals.0 += 1;
            } else if r["automerge"] == true {
                assert_eq!(item["action"], "rebase");
                assert_eq!(
                    item["source_auto_rebase"]["effective_mode"],
                    "behind-base-branch"
                );
                assert_eq!(item["source_auto_rebase"]["reason"], "source_automerge");
                assert_eq!(item["source_auto_rebase"]["source_automerge"], true);
                totals.1 += 1;
            } else {
                assert_eq!(item["action"], "unchanged");
                assert_eq!(item["source_auto_rebase"]["effective_mode"], "conflicted");
                assert_eq!(item["source_auto_rebase"]["reason"], "default_conflicted");
                assert_eq!(item["source_auto_rebase"]["source_automerge"], false);
                totals.2 += 1;
            }
        }
    }
    assert_eq!(totals, (12, 30, 27));
}

#[test]
fn frozen_original_ordinary_dashboard_display_categories() {
    use renovo::reconcile::lifecycle;
    let raw = include_str!("support/original_dashboard_category_cases.json");
    assert_eq!(
        sha(raw.as_bytes()),
        "132a3fc18bef5bd6c2e783a688b36460e8033da389d7e1f3512c5c63f9b5c54c"
    );
    let cases: Value = serde_json::from_str(raw).unwrap();
    for c in array(&cases) {
        let req = &c["request"];
        let mut got =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(req).unwrap()).unwrap())
                .unwrap();
        let d = got
            .as_object_mut()
            .unwrap()
            .remove("source_dashboard")
            .unwrap();
        assert_eq!(d["status"], "ready_finite_ordinary");
        assert_eq!(
            sha(text(&d["ordinary_body"]).as_bytes()),
            text(&c["body_sha256"])
        );
        assert_eq!(d["ordinary_body_complete"], true);
        assert_eq!(d["full_live_dashboard_complete"], false);
        assert_eq!(d["actual_issue_operation"], false);
        let mut prior = req.clone();
        prior.as_object_mut().unwrap().remove("source_dashboard");
        assert_eq!(
            got,
            serde_json::to_value(
                lifecycle::evaluate(&serde_json::to_vec(&prior).unwrap()).unwrap()
            )
            .unwrap()
        );
    }
    assert_eq!(array(&cases).len(), 8);
}

#[test]
fn frozen_original_combined_dashboard_ordinary_selection_and_branch_capacity() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let cases: Value = serde_json::from_str(include_str!(
        "support/original_combined_ordinary_cases.json"
    ))
    .unwrap();
    let raw = include_str!("support/original_dashboard_selection_cases.json");
    assert_eq!(
        sha(raw.as_bytes()),
        "6566e3339b195f522430b902737e195f16d5c110844f093e8efe5fb509cdb973"
    );
    let dashboard: Value = serde_json::from_str(raw).unwrap();
    let heads: Value = serde_json::from_str(REBASE_RAW).unwrap();
    let mut branch_limited = 0;
    let mut selected = 0;
    for row in array(&dashboard) {
        let project = text(&row["project"]);
        let scope = array(&app["scopes"])
            .iter()
            .find(|s| s["project"] == project)
            .unwrap();
        let point = array(&scope["scenarios"])
            .iter()
            .find(|p| p["scenario"] == row["scenario"])
            .unwrap();
        let c = array(&cases)
            .iter()
            .find(|c| c["project"] == project && c["scenario"] == row["scenario"])
            .unwrap();
        let desired: Vec<_> = array(&c["roster"])
            .iter()
            .map(|r| r["group"].clone())
            .collect();
        let ledger = &row["ledger"];
        let open:Vec<_>=ledger["open_numbers"].as_object().unwrap().iter().map(|(name,number)| {
            let group=desired.iter().find(|g|g["name"]==*name).unwrap();
            json!({"number":number,"group":group,"head":heads["heads"][project],"bot_owned":true,"manually_edited":false})
        }).collect();
        let mut req = app_internal_snapshot(project, scope, point, &desired, json!(open));
        req.as_object_mut().unwrap().remove("pr_creation_order");
        req["created_last_hour"] = ledger["created_last_hour"].clone();
        for flag in [
            "include_original_singleton_nodenv",
            "include_original_pure_actions",
            "include_original_mixed_pin",
            "include_original_package_manager",
            "include_original_regex_ordinary",
            "include_original_mixed_app_node",
            "include_original_remaining_ordinary",
        ] {
            req["source_internal_checks"][flag] = json!(true);
        }
        req["source_closed_history"] = json!({"base":scope["local_base"],"target_branch":"main",
            "source_observation_sha256":row["source_observation_sha256"],"source_presentation_sha256":row["source_presentation_sha256"],
            "complete":true,"closed":ledger["closed"]});
        if !row["capacity"].is_null() {
            let existing = array(&row["capacity"]);
            let branches: Vec<_> = array(&c["source_roster_order"])
                .iter()
                .map(|n| json!({"source_branch":n,"exists":existing.contains(n)}))
                .collect();
            req["source_branch_capacity"] = json!({"base":scope["local_base"],"source_observation_sha256":row["source_observation_sha256"],
                "complete":true,"ordinary_dashboard_request_absent":true,"branches":branches});
        }
        req["source_dashboard"] = json!({"project":project,"scenario":row["scenario"],"base":scope["local_base"],
            "source_observation_sha256":row["source_observation_sha256"],"complete":true,"ordinary_repo_problems_absent":true,
            "ordinary_config_migration_absent":true,"include_original_extensions":true,"branches":ledger["branches"],
            "refresh":{"previous_branches":row["previous_branches"],"readback":row["readback"]}});
        let got =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
                .unwrap();
        let d = &got["source_dashboard"];
        assert_eq!(d["status"], "ready_finite_ordinary");
        assert_eq!(
            sha(text(&d["ordinary_body"]).as_bytes()),
            text(&row["body_sha256"])
        );
        assert_eq!(
            sha(text(&d["refresh"]["proposed_ordinary_body"]).as_bytes()),
            text(&row["proposed_sha256"])
        );
        assert_eq!(d["refresh"]["checked_branches"], row["checked_branches"]);
        assert_eq!(d["refresh"]["operation_authorized"], false);
        assert_eq!(d["full_live_dashboard_complete"], false);
        assert_eq!(d["actual_issue_operation"], false);
        assert_eq!(got["dashboard_update"], Value::Null);
        for n in array(&row["branch_quota_display"]) {
            let item = array(&got["decisions"])
                .iter()
                .find(|r| r["group"] == *n)
                .unwrap();
            assert_eq!(item["action"], "hold_quota");
            assert_eq!(
                item["source_branch_capacity"]["status"],
                "branch_limit_reached"
            );
            branch_limited += 1;
        }
        selected += array(&d["refresh"]["checked_branches"]).len();
    }
    assert!(branch_limited > 0 && selected > 0);
    assert_eq!(array(&dashboard).len(), 4);
}

#[test]
fn frozen_original_combined_ordinary_current_and_previous_memberships() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let cases: Value = serde_json::from_str(include_str!(
        "support/original_combined_ordinary_cases.json"
    ))
    .unwrap();
    let heads: Value = serde_json::from_str(REBASE_RAW).unwrap();
    let mut totals = (0, 0, 0);
    let signature = |row: &Value| {
        let mut raw: Vec<_> = array(&row["group"]["updates"])
            .iter()
            .map(|u| serde_json::to_string(u).unwrap())
            .collect();
        raw.sort_unstable();
        raw
    };
    for project in [ESLINT, PI] {
        let scope = array(&app["scopes"])
            .iter()
            .find(|s| s["project"] == project)
            .unwrap();
        let prior = array(&cases)
            .iter()
            .find(|r| r["project"] == project && r["scenario"] == "all_ready")
            .unwrap();
        let current = array(&cases)
            .iter()
            .find(|r| r["project"] == project && r["scenario"] == "mixed_age")
            .unwrap();
        let point = array(&scope["scenarios"])
            .iter()
            .find(|p| p["scenario"] == "mixed_age")
            .unwrap();
        let head = &heads["heads"][project];
        let open:Vec<_>=array(&prior["roster"]).iter().enumerate().map(|(i,r)|json!({"number":i+1,"group":r["group"],"head":head,"bot_owned":true,"manually_edited":false})).collect();
        let desired: Vec<_> = array(&current["roster"])
            .iter()
            .map(|r| r["group"].clone())
            .collect();
        let mut req = app_internal_snapshot(project, scope, point, &desired, json!(open));
        req.as_object_mut().unwrap().remove("pr_creation_order");
        for flag in [
            "include_original_singleton_nodenv",
            "include_original_pure_actions",
            "include_original_mixed_pin",
            "include_original_package_manager",
            "include_original_regex_ordinary",
            "include_original_mixed_app_node",
            "include_original_remaining_ordinary",
        ] {
            req["source_internal_checks"][flag] = json!(true);
        }
        let got =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
                .unwrap();
        assert_eq!(array(&got["decisions"]).len(), desired.len());
        assert_eq!(got["dashboard_update"], Value::Null);
        assert_eq!(
            got["source_internal_checks_summary"]["unrepresented_source_branches"],
            current["unsupported"]
        );
        for row in array(&current["roster"]) {
            let old = array(&prior["roster"])
                .iter()
                .find(|r| r["name"] == row["name"])
                .unwrap();
            let item = array(&got["decisions"])
                .iter()
                .find(|r| r["group"] == row["name"])
                .unwrap();
            assert_eq!(item["expected_head"], *head);
            let action = if row["pending"] == true {
                totals.0 += 1;
                "hold_checks"
            } else if signature(row) != signature(old) {
                totals.1 += 1;
                "update"
            } else {
                totals.2 += 1;
                "unchanged"
            };
            assert_eq!(item["action"], action);
        }
    }
    assert_eq!(totals, (12, 10, 11));
}

#[test]
fn frozen_original_common_source_groups_expand_under_ordinary_quota() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let cases: Value = serde_json::from_str(include_str!(
        "support/original_combined_ordinary_cases.json"
    ))
    .unwrap();
    let heads: Value = serde_json::from_str(REBASE_RAW).unwrap();
    let mut totals = (0, 0, 0, 0, 0);
    for project in [ESLINT, PI] {
        let scope = array(&app["scopes"])
            .iter()
            .find(|s| s["project"] == project)
            .unwrap();
        let prior = array(&cases)
            .iter()
            .find(|r| r["project"] == project && r["scenario"] == "common_currents")
            .unwrap();
        let head = &heads["heads"][project];
        let open:Vec<_>=array(&prior["roster"]).iter().enumerate().map(|(i,r)|json!({"number":i+1,"group":r["group"],"head":head,"bot_owned":true,"manually_edited":false})).collect();
        for scenario in ["all_ready", "mixed_age"] {
            let current = array(&cases)
                .iter()
                .find(|r| r["project"] == project && r["scenario"] == scenario)
                .unwrap();
            let point = array(&scope["scenarios"])
                .iter()
                .find(|p| p["scenario"] == scenario)
                .unwrap();
            let desired: Vec<_> = array(&current["roster"])
                .iter()
                .map(|r| r["group"].clone())
                .collect();
            let mut req = app_internal_snapshot(project, scope, point, &desired, json!(open));
            req.as_object_mut().unwrap().remove("pr_creation_order");
            req["created_last_hour"] = json!(0);
            for flag in [
                "include_original_singleton_nodenv",
                "include_original_pure_actions",
                "include_original_mixed_pin",
                "include_original_package_manager",
                "include_original_regex_ordinary",
                "include_original_mixed_app_node",
                "include_original_remaining_ordinary",
            ] {
                req["source_internal_checks"][flag] = json!(true);
            }
            let branches:Vec<_>=array(&current["source_roster_order"]).iter().map(|n|json!({"source_branch":n,"exists":open.iter().any(|pr|pr["group"]["name"]==*n)})).collect();
            req["source_branch_capacity"] = json!({"base":scope["local_base"],"source_observation_sha256":current["source_observation_sha256"],
                "complete":true,"ordinary_dashboard_request_absent":true,"branches":branches});
            let got = serde_json::to_value(
                lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap(),
            )
            .unwrap();
            assert_eq!(got["dashboard_update"], Value::Null);
            assert_eq!(
                got["source_internal_checks_summary"]["unrepresented_source_branches"],
                current["unsupported"]
            );
            assert_eq!(
                got["source_branch_capacity_summary"]["observed_existing_branches"],
                open.len()
            );
            let mut available = if project == PI { 2 } else { desired.len() };
            let mut reserved = 0;
            for n in array(&current["known_order"]) {
                let row = array(&current["roster"])
                    .iter()
                    .find(|r| r["name"] == *n)
                    .unwrap();
                let item = array(&got["decisions"])
                    .iter()
                    .find(|r| r["group"] == *n)
                    .unwrap();
                let prior_pr = open.iter().find(|pr| pr["group"]["name"] == *n);
                let action = if row["pending"] == true {
                    totals.0 += 1;
                    "hold_checks"
                } else if let Some(pr) = prior_pr {
                    assert_eq!(item["number"], pr["number"]);
                    if row["group"] == pr["group"] {
                        totals.1 += 1;
                        "unchanged"
                    } else {
                        totals.2 += 1;
                        "update"
                    }
                } else if available > 0 {
                    available -= 1;
                    totals.3 += 1;
                    "create"
                } else {
                    totals.4 += 1;
                    "hold_quota"
                };
                assert_eq!(item["action"], action);
                if prior_pr.is_none() {
                    assert_eq!(item["source_branch_capacity"]["status"], "opening_fits");
                    assert_eq!(item["source_branch_capacity"]["reserved_before"], reserved);
                    assert_eq!(
                        item["source_branch_capacity"]["new_branch_reserved"],
                        action == "create"
                    );
                    if action == "create" {
                        reserved += 1;
                    }
                }
            }
            assert_eq!(
                got["source_branch_capacity_summary"]["reserved_new_branch_intents"],
                reserved
            );
        }
    }
    assert_eq!(totals, (12, 4, 2, 25, 23));
}

#[test]
fn frozen_original_pi_expanded_ordinary_utc_hour_and_branch_capacity_composition() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let cases: Value = serde_json::from_str(include_str!(
        "support/original_combined_ordinary_cases.json"
    ))
    .unwrap();
    let heads: Value = serde_json::from_str(REBASE_RAW).unwrap();
    let scope = array(&app["scopes"])
        .iter()
        .find(|s| s["project"] == PI)
        .unwrap();
    let prior = array(&cases)
        .iter()
        .find(|r| r["project"] == PI && r["scenario"] == "common_currents")
        .unwrap();
    let open:Vec<_>=array(&prior["roster"]).iter().enumerate().map(|(i,r)|json!({"number":i+1,"group":r["group"],"head":heads["heads"][PI],"bot_owned":true,"manually_edited":false})).collect();
    let start = 1_704_067_200_u64;
    let now = start + 1800;
    let mut totals = (0, 0, 0, 0, 0, 0);
    for scenario in ["all_ready", "mixed_age"] {
        let current = array(&cases)
            .iter()
            .find(|r| r["project"] == PI && r["scenario"] == scenario)
            .unwrap();
        let point = array(&scope["scenarios"])
            .iter()
            .find(|p| p["scenario"] == scenario)
            .unwrap();
        let desired: Vec<_> = array(&current["roster"])
            .iter()
            .map(|r| r["group"].clone())
            .collect();
        for name in ["before_limit_10", "at_limit_10"] {
            let ledger = array(&current["ledgers"])
                .iter()
                .find(|r| r["name"] == name)
                .unwrap();
            let existing = array(&ledger["existing"]);
            for (events, count) in [
                (vec![start - 1, start, start + 1], 1),
                (vec![start + 1, now], 2),
            ] {
                let mut req = app_internal_snapshot(PI, scope, point, &desired, json!(open));
                req.as_object_mut().unwrap().remove("pr_creation_order");
                req.as_object_mut().unwrap().remove("created_last_hour");
                req["source_utc_hour_observation"] = json!({"now":now,"created_prs":events});
                for flag in [
                    "include_original_singleton_nodenv",
                    "include_original_pure_actions",
                    "include_original_mixed_pin",
                    "include_original_package_manager",
                    "include_original_regex_ordinary",
                    "include_original_mixed_app_node",
                    "include_original_remaining_ordinary",
                ] {
                    req["source_internal_checks"][flag] = json!(true);
                }
                let branches: Vec<_> = array(&current["source_roster_order"])
                    .iter()
                    .map(|n| json!({"source_branch":n,"exists":existing.contains(n)}))
                    .collect();
                req["source_branch_capacity"] = json!({"base":scope["local_base"],"source_observation_sha256":current["source_observation_sha256"],
                    "complete":true,"ordinary_dashboard_request_absent":true,"branches":branches});
                let got = serde_json::to_value(
                    lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap(),
                )
                .unwrap();
                assert_eq!(
                    got["source_utc_hour_usage"],
                    json!({"now":now,"hour_start":start,"created_this_hour":count})
                );
                assert_eq!(got["dashboard_update"], Value::Null);
                let mut available = 2 - count;
                let mut reserved = 0;
                for n in array(&current["known_order"]) {
                    let row = array(&current["roster"])
                        .iter()
                        .find(|r| r["name"] == *n)
                        .unwrap();
                    let item = array(&got["decisions"])
                        .iter()
                        .find(|r| r["group"] == *n)
                        .unwrap();
                    let present = existing.contains(n);
                    let old = open.iter().any(|r| r["group"]["name"] == *n);
                    let status = if present {
                        "existing_branch"
                    } else if existing.len() + reserved >= 10 {
                        "branch_limit_reached"
                    } else {
                        "opening_fits"
                    };
                    let action = if row["pending"] == true {
                        totals.0 += 1;
                        "hold_checks"
                    } else if old {
                        totals.1 += 1;
                        "unchanged"
                    } else if available == 0 || status == "branch_limit_reached" {
                        totals.2 += 1;
                        "hold_quota"
                    } else {
                        available -= 1;
                        totals.3 += 1;
                        if present {
                            totals.4 += 1;
                        }
                        "create"
                    };
                    assert_eq!(item["action"], action);
                    if !old {
                        let cap = &item["source_branch_capacity"];
                        assert_eq!(cap["status"], status);
                        assert_eq!(cap["reserved_before"], reserved);
                        let take = action == "create" && !present;
                        assert_eq!(cap["new_branch_reserved"], take);
                        if take {
                            reserved += 1;
                        }
                        if status == "branch_limit_reached" {
                            totals.5 += 1;
                        }
                    }
                }
                assert_eq!(
                    got["source_branch_capacity_summary"]["reserved_new_branch_intents"],
                    reserved
                );
            }
        }
    }
    assert_eq!(totals, (28, 8, 104, 4, 2, 48));
}

#[test]
fn frozen_original_combined_source_maintenance_facts_retains_worker_hold() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let cases: Value = serde_json::from_str(include_str!(
        "support/original_combined_ordinary_cases.json"
    ))
    .unwrap();
    let mut totals = (0, 0, 0);
    for c in array(&cases) {
        let project = text(&c["project"]);
        let scope = array(&app["scopes"])
            .iter()
            .find(|s| s["project"] == project)
            .unwrap();
        let point = array(&scope["scenarios"])
            .iter()
            .find(|p| p["scenario"] == c["scenario"])
            .unwrap();
        let desired: Vec<_> = array(&c["roster"])
            .iter()
            .map(|r| r["group"].clone())
            .collect();
        let mut req = app_internal_snapshot(project, scope, point, &desired, json!([]));
        req.as_object_mut().unwrap().remove("pr_creation_order");
        for flag in [
            "include_original_singleton_nodenv",
            "include_original_pure_actions",
            "include_original_mixed_pin",
            "include_original_package_manager",
            "include_original_regex_ordinary",
            "include_original_mixed_app_node",
            "include_original_remaining_ordinary",
        ] {
            req["source_internal_checks"][flag] = json!(true);
        }
        let before =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
                .unwrap();
        req["source_internal_checks"]["include_original_maintenance_facts"] = json!(true);
        let mut got =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
                .unwrap();
        let summary = got["source_internal_checks_summary"]
            .as_object_mut()
            .unwrap();
        let m = summary.remove("source_maintenance").unwrap();
        assert_eq!(got, before);
        assert_eq!(m["status"], "reviewed_source_maintenance_facts");
        assert_eq!(m["represented_as_ordinary_group"], false);
        assert_eq!(m["maintenance_worker_verified"], false);
        assert_eq!(m["local_artifact_equivalent"], false);
        assert_eq!(m["executable"], false);
        let facts = &m["facts"];
        assert_eq!(
            facts["source_observation_sha256"],
            c["source_observation_sha256"]
        );
        assert_eq!(facts["source_branch"], "renovate/lock-file-maintenance");
        assert_eq!(facts["source_pending"], false);
        let expected = if project == PI {
            json!(["pnpm-workspace.yaml", "package.json"])
        } else {
            json!(["package.json"])
        };
        assert_eq!(facts["source_member_files"], expected);
        assert_eq!(
            facts["lock_owner"],
            if project == PI {
                "pnpm-lock.yaml"
            } else {
                "yarn.lock"
            }
        );
        assert_eq!(facts["lock_owner_count"], 1);
        let policy = &facts["source_policy_review"];
        assert_eq!(policy["finite_maintenance_policy_complete"], true);
        assert_eq!(policy["source_proposal"], true);
        assert_eq!(policy["artifact_complete"], false);
        assert_eq!(policy["executable"], false);
        assert_eq!(
            policy["proposal"]["source_schedule"],
            json!(["* 0-3 * * 1"])
        );
        assert_eq!(policy["proposal"]["schedule_window"], "outside_window");
        assert_eq!(policy["proposal"]["source_recreate_when"], "always");
        assert_eq!(policy["proposal"]["source_automerge"], project == PI);
        assert_eq!(
            got["source_internal_checks_summary"]["unrepresented_source_branches"],
            c["unsupported"]
        );
        totals.0 += 1;
        totals.1 += array(&expected).len();
        totals.2 += desired.len();
    }
    assert_eq!(totals, (6, 9, 69));
}

#[test]
fn frozen_original_combined_source_held_literal_facts_never_admit_worker() {
    use renovo::reconcile::lifecycle;
    let app = app_internal_table();
    let cases: Value = serde_json::from_str(include_str!(
        "support/original_combined_ordinary_cases.json"
    ))
    .unwrap();
    let mut totals = (0, 0, 0);
    for c in array(&cases) {
        let project = text(&c["project"]);
        let scope = array(&app["scopes"])
            .iter()
            .find(|s| s["project"] == project)
            .unwrap();
        let point = array(&scope["scenarios"])
            .iter()
            .find(|p| p["scenario"] == c["scenario"])
            .unwrap();
        let desired: Vec<_> = array(&c["roster"])
            .iter()
            .map(|r| r["group"].clone())
            .collect();
        let mut req = app_internal_snapshot(project, scope, point, &desired, json!([]));
        req.as_object_mut().unwrap().remove("pr_creation_order");
        for flag in [
            "include_original_singleton_nodenv",
            "include_original_pure_actions",
            "include_original_mixed_pin",
            "include_original_package_manager",
            "include_original_regex_ordinary",
            "include_original_mixed_app_node",
            "include_original_remaining_ordinary",
            "include_original_maintenance_facts",
        ] {
            req["source_internal_checks"][flag] = json!(true);
        }
        let before =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
                .unwrap();
        req["source_internal_checks"]["include_original_held_literal_facts"] = json!(true);
        let mut got =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
                .unwrap();
        let held = got["source_internal_checks_summary"]
            .as_object_mut()
            .unwrap()
            .remove("source_held_literal_facts")
            .unwrap();
        assert_eq!(got, before);
        assert_eq!(
            held["source_observation_sha256"],
            c["source_observation_sha256"]
        );
        assert_eq!(held["represented_as_ordinary_groups"], false);
        assert_eq!(held["worker_verified"], false);
        assert_eq!(held["local_artifact_equivalent"], false);
        assert_eq!(held["executable"], false);
        assert_eq!(
            got["source_internal_checks_summary"]["unrepresented_source_branches"],
            c["unsupported"]
        );
        let facts = array(&held["facts"]);
        if project == ESLINT {
            assert_eq!(held["status"], "no_fixed_held_literal_facts");
            assert!(facts.is_empty());
        } else {
            assert_eq!(held["status"], "reviewed_source_held_literal_facts");
            assert_eq!(
                facts.len(),
                if c["scenario"] == "common_currents" {
                    2
                } else {
                    1
                }
            );
            for row in facts {
                assert_eq!(row["executable"], false);
                assert_eq!(row["lock_worker_executed"], false);
                assert_eq!(row["artifact_complete"], false);
                let steps = array(&row["steps"]);
                assert_eq!(steps.len(), 1);
                if row["source_branch"] == "renovate/jdx-jactionlint-replacement" {
                    assert_eq!(steps[0]["name"], "jdx/jactionlint");
                    assert_eq!(steps[0]["new_name"], "jdx/arbitre");
                    assert_eq!(steps[0]["new_value"], "v3.0.0");
                    assert_eq!(steps[0]["status"], "changed");
                    assert_eq!(row["source_literal_sequence_complete"], true);
                    assert_eq!(
                        row["changed_files"],
                        json!([{
                            "path":".github/workflows/workflow-lint.yml",
                            "before_sha256":"d85ba15b483d0486bec8b91c3d21a7a272b622771cda4a0f91c148f394222ec9",
                            "after_sha256":"695f2a789f10d3a7dc3951658c8426ba66d2a5690d28ba8a7af5b3435729035e"
                        }])
                    );
                    assert!(
                        array(&row["operational_holds"])
                            .contains(&json!("held_regex_renamed_directive_but_old_tool_commands"))
                    );
                    totals.0 += 1;
                } else {
                    assert_eq!(
                        row["source_branch"],
                        "renovate/github-actions-non-major-updates"
                    );
                    assert_eq!(steps[0]["type"], "pinDigest");
                    assert_eq!(steps[0]["error_kind"], "Error");
                    assert_eq!(steps[0]["status"], "held_source_literal_edit_failed");
                    assert_eq!(row["source_literal_sequence_complete"], false);
                    assert!(array(&row["changed_files"]).is_empty());
                    assert!(
                        array(&row["operational_holds"])
                            .contains(&json!("held_source_literal_edit_failed"))
                    );
                    totals.1 += 1;
                }
            }
        }
        totals.2 += desired.len();
    }
    assert_eq!(totals, (3, 1, 69));
}

#[test]
fn frozen_original_combined_ordinary_branch_presentation() {
    use renovo::reconcile::lifecycle;
    let raw = include_str!(
        "../fixtures/original-complete-tree-source/combined-branch-presentation.reference.json"
    );
    assert_eq!(
        sha(raw.as_bytes()),
        "d307de8efe642070c21327208f8e4c3f58de12c013a5dec00e23ed70a704302b"
    );
    let source: Value = serde_json::from_str(raw).unwrap();
    let app = app_internal_table();
    let cases: Value = serde_json::from_str(include_str!(
        "support/original_combined_ordinary_cases.json"
    ))
    .unwrap();
    let mut totals = (0, 0, 0, 0);
    for c in array(&cases) {
        let project = text(&c["project"]);
        let scope = array(&app["scopes"])
            .iter()
            .find(|s| s["project"] == project)
            .unwrap();
        let point = array(&scope["scenarios"])
            .iter()
            .find(|p| p["scenario"] == c["scenario"])
            .unwrap();
        let expected = array(&source["scopes"])
            .iter()
            .find(|s| s["project"] == project && s["scenario"] == c["scenario"])
            .unwrap();
        let groups: Vec<_> = array(&c["roster"])
            .iter()
            .map(|r| r["group"].clone())
            .collect();
        let mut req = app_internal_snapshot(project, scope, point, &groups, json!([]));
        req.as_object_mut().unwrap().remove("pr_creation_order");
        for flag in [
            "include_original_singleton_nodenv",
            "include_original_pure_actions",
            "include_original_mixed_pin",
            "include_original_package_manager",
            "include_original_regex_ordinary",
            "include_original_mixed_app_node",
            "include_original_remaining_ordinary",
            "include_original_maintenance_facts",
            "include_original_held_literal_facts",
        ] {
            req["source_internal_checks"][flag] = json!(true);
        }
        let before =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
                .unwrap();
        req["source_internal_checks"]["include_original_branch_presentation"] = json!(true);
        let mut got =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
                .unwrap();
        let display = got["source_internal_checks_summary"]
            .as_object_mut()
            .unwrap()
            .remove("source_presentation")
            .unwrap();
        assert_eq!(got, before);
        assert_eq!(
            got["source_internal_checks_summary"]["unrepresented_source_branches"],
            c["unsupported"]
        );
        assert_eq!(
            display["source_observation_sha256"],
            expected["observation_sha256"]
        );
        assert_eq!(display["status"], "reviewed_ordinary_source_presentation");
        assert_eq!(display["ordinary_presentations"], groups.len());
        for flag in [
            "full_pr_body_checked",
            "actual_badges_checked",
            "remote_stage",
            "executable",
        ] {
            assert_eq!(display[flag], false);
        }
        let native_candidate = serde_json::to_value(
            complete_tree_candidate::inspect(
                serde_json::from_value(req["source_internal_checks"]["candidate_request"].clone())
                    .unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
        let rows = array(&display["rows"]);
        assert_eq!(rows.len(), array(&expected["rows"]).len());
        assert_eq!(rows.len(), array(&native_candidate["branches"]).len());
        for ((row, source), branch) in rows
            .iter()
            .zip(array(&expected["rows"]))
            .zip(array(&native_candidate["branches"]))
        {
            let expected = &source["presentation"];
            assert_eq!(row["source_branch"], expected["source_branch"]);
            assert_eq!(row["source_branch"], branch["name"]);
            let member_count = array(&expected["members"]).len();
            assert_eq!(row["member_count"], member_count);
            if source["ordinary_group_represented"] == true {
                assert_eq!(row["status"], "observed_source_metadata");
                let mut metadata = row["metadata"].clone();
                let members = metadata["members"].as_array_mut().unwrap();
                assert_eq!(members.len(), member_count);
                assert_eq!(array(&branch["member_indices"]).len(), member_count);
                for (member, index) in members.iter_mut().zip(array(&branch["member_indices"])) {
                    let ordinal = member
                        .as_object_mut()
                        .unwrap()
                        .remove("occurrence_ordinal")
                        .unwrap();
                    assert_eq!(
                        ordinal,
                        native_candidate["flattened"][index.as_u64().unwrap() as usize]["occurrence_ordinal"]
                    );
                }
                assert_eq!(
                    &metadata, expected,
                    "{project} {} {}",
                    c["scenario"], row["source_branch"]
                );
                totals.0 += 1;
                totals.1 += member_count;
            } else {
                assert_eq!(row["status"], "held_unrepresented_source_presentation");
                assert!(row.get("metadata").is_none());
                totals.2 += 1;
                totals.3 += member_count;
            }
        }
    }
    assert_eq!(totals, (69, 155, 10, 13));
}

#[test]
fn frozen_original_combined_ordinary_pr_pure_sections() {
    use renovo::reconcile::lifecycle;
    let raw = include_str!("support/original_combined_pr_pure_sections_cases.json");
    assert_eq!(
        sha(raw.as_bytes()),
        "d21cc867a3374f987e25eb1becd2ad94abb0ea2c83d163a4e3d8f2cab7e857df"
    );
    let source: Value = serde_json::from_str(raw).unwrap();
    assert_eq!(
        source["source_sha256"],
        "c9cae58b255cb57350e839221098f3e911cba1604f41cb881f09dfa25f9b042e"
    );
    let app = app_internal_table();
    let cases: Value = serde_json::from_str(include_str!(
        "support/original_combined_ordinary_cases.json"
    ))
    .unwrap();
    let mut totals = (0, 0, 0, 0);
    for c in array(&cases) {
        let project = text(&c["project"]);
        let scope = array(&app["scopes"])
            .iter()
            .find(|s| s["project"] == project)
            .unwrap();
        let point = array(&scope["scenarios"])
            .iter()
            .find(|p| p["scenario"] == c["scenario"])
            .unwrap();
        let expected = array(&source["scopes"])
            .iter()
            .find(|s| s["project"] == project && s["scenario"] == c["scenario"])
            .unwrap();
        let groups: Vec<_> = array(&c["roster"])
            .iter()
            .map(|r| r["group"].clone())
            .collect();
        let mut req = app_internal_snapshot(project, scope, point, &groups, json!([]));
        req.as_object_mut().unwrap().remove("pr_creation_order");
        for flag in [
            "include_original_singleton_nodenv",
            "include_original_pure_actions",
            "include_original_mixed_pin",
            "include_original_package_manager",
            "include_original_regex_ordinary",
            "include_original_mixed_app_node",
            "include_original_remaining_ordinary",
            "include_original_maintenance_facts",
            "include_original_held_literal_facts",
            "include_original_branch_presentation",
        ] {
            req["source_internal_checks"][flag] = json!(true);
        }
        let before =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
                .unwrap();
        req["source_internal_checks"]["include_original_pr_pure_sections"] = json!(true);
        let mut got =
            serde_json::to_value(lifecycle::evaluate(&serde_json::to_vec(&req).unwrap()).unwrap())
                .unwrap();
        let view = got["source_internal_checks_summary"]
            .as_object_mut()
            .unwrap()
            .remove("source_pr_pure_sections")
            .unwrap();
        assert_eq!(got, before);
        assert_eq!(
            got["source_internal_checks_summary"]["unrepresented_source_branches"],
            c["unsupported"]
        );
        assert_eq!(view["status"], "reviewed_ordinary_source_pure_sections");
        assert_eq!(
            view["source_observation_sha256"],
            expected["observation_sha256"]
        );
        assert_eq!(view["ordinary_sections"], groups.len());
        assert_eq!(view["pure_sections_only"], true);
        for k in [
            "full_static_body_checked",
            "warning_logic_called",
            "dynamic_enrichment_checked",
            "full_pr_body_checked",
            "remote_stage",
            "executable",
        ] {
            assert_eq!(view[k], false);
        }
        let candidate = serde_json::to_value(
            complete_tree_candidate::inspect(
                serde_json::from_value(req["source_internal_checks"]["candidate_request"].clone())
                    .unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
        let rows = array(&view["rows"]);
        assert_eq!(rows.len(), array(&expected["rows"]).len());
        assert_eq!(rows.len(), array(&candidate["branches"]).len());
        for ((row, source_row), branch) in rows
            .iter()
            .zip(array(&expected["rows"]))
            .zip(array(&candidate["branches"]))
        {
            assert_eq!(row["source_branch"], source_row["source_branch"]);
            assert_eq!(row["source_branch"], branch["name"]);
            assert_eq!(row["member_count"], source_row["member_count"]);
            let count = usize::try_from(row["member_count"].as_u64().unwrap()).unwrap();
            if source_row["ordinary_group_represented"] == true {
                assert_eq!(row["status"], "observed_pure_sections_only");
                let mut observation = row["observation"].clone();
                let ordinals = observation
                    .as_object_mut()
                    .unwrap()
                    .remove("occurrence_ordinals")
                    .unwrap();
                let want: Vec<_> = array(&branch["member_indices"])
                    .iter()
                    .map(|i| {
                        candidate["flattened"][i.as_u64().unwrap() as usize]["occurrence_ordinal"]
                            .clone()
                    })
                    .collect();
                assert_eq!(array(&ordinals).len(), count);
                assert_eq!(ordinals, Value::Array(want));
                assert_eq!(
                    hash(&observation),
                    text(&source_row["observation_sha256"]),
                    "{project} {} {}",
                    c["scenario"],
                    row["source_branch"]
                );
                totals.0 += 1;
                totals.1 += count;
            } else {
                assert_eq!(row["status"], "held_unrepresented_source_pure_sections");
                assert!(row.get("observation").is_none());
                totals.2 += 1;
                totals.3 += count;
            }
        }
    }
    assert_eq!(totals, (69, 155, 10, 13));
}
