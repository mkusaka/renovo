//! Both synthetic archive pairs have empty metadata and no dependencies.
use renovo::lockfile::bun::{leaf, verify};
use serde_json::{Value, json};
#[path = "support/leaf.rs"]
mod transaction;

fn pairs() -> Value {
    let mut pairs: Value =
        serde_json::from_str(include_str!("support/yarn_archives.json")).unwrap();
    for pair in pairs.as_array_mut().unwrap() {
        let name = pair["package"].as_str().unwrap().to_owned();
        let base = name.rsplit('/').next().unwrap();
        for side in ["old", "new"] {
            let version = pair[side]["version"].as_str().unwrap();
            pair[side]["resolved"] =
                format!("https://registry.npmjs.org/{name}/-/{base}-{version}.tgz").into();
        }
    }
    pairs
}

fn files(first: &str, second: &str) -> Value {
    let trusted = pairs();
    let a = &trusted[0][first];
    let b = &trusted[1][second];
    let av = a["version"].as_str().unwrap();
    let bv = b["version"].as_str().unwrap();
    let manifest = format!(
        r#"{{"name":"fixture","packageManager":"bun@1.4.0","dependencies":{{"demo":"{av}"}},"devDependencies":{{"@org/two":"{bv}"}}}}"#
    );
    let lock = format!(
        r#"{{
  "lockfileVersion": 2,
  "configVersion": 1,
  "workspaces": {{
    "": {{
      "name": "fixture",
      "dependencies": {{
        "demo": "{av}",
      }},
      "devDependencies": {{
        "@org/two": "{bv}",
      }},
    }},
  }},
  "packages": {{
    "@org/two": ["@org/two@{bv}", "", {{}}, {}],

    "demo": ["demo@{av}", "", {{}}, {}],
  }},
}}
"#,
        b["integrity"], a["integrity"]
    );
    json!({"package.json":manifest,"bun.lock":lock})
}

fn request(count: usize) -> Value {
    let receipts = pairs();
    let trusted = &receipts.as_array().unwrap()[..count];
    let updates:Vec<_>=trusted.iter().map(|p|json!({"dep":{"name":p["package"],"manager":"bun","datasource":"npm","file":"package.json","current":"1.0.0"},"next":"1.1.0"})).collect();
    json!({"revision":"a".repeat(40),"group":{"name":"weekly","updates":updates},"files":files("old","old"),"trusted":trusted})
}

fn propose(input: &Value) -> Result<Value, String> {
    let trusted: Vec<leaf::Pair> = serde_json::from_value(input["trusted"].clone()).unwrap();
    let group = serde_json::from_value(input["group"].clone()).unwrap();
    let snapshot = serde_json::from_value(input["files"].clone()).unwrap();
    leaf::propose(&group, &snapshot, &trusted).map(|p| serde_json::to_value(p).unwrap())
}

#[test]
fn exact_replacements_preserve_non_target_and_refuse_stale_replay() {
    assert_eq!(propose(&request(1)).unwrap(), files("new", "old"));
    let mut both = request(2);
    both["trusted"].as_array_mut().unwrap().reverse();
    let after = propose(&both).unwrap();
    assert_eq!(after, files("new", "new"));
    both["files"] = after;
    assert!(propose(&both).is_err());
}

#[test]
fn incoming_edges_and_target_metadata_cannot_be_inferred() {
    let mut input = request(1);
    let lock = input["files"]["bun.lock"].as_str().unwrap().to_owned();
    for text in [
        lock.replacen("{}", r#"{"dependencies":{"demo":"^1.0.0"}}"#, 1),
        lock.replacen("{}", r#"{"optionalDependencies":{"demo":"1.0.0"}}"#, 1),
        lock.replacen("{}", r#"{"peerDependencies":{"demo":"*"}}"#, 1),
        lock.replace("{}", r#"{"hasInstallScript":true}"#),
        lock.replace("{}", r#"{"bin":{"tool":"./bin"}}"#),
        lock.replace("{}", r#"{"cpu":"x64"}"#),
        lock.replace("{}", r#"{"dependencies":{"@org/two":"1.0.0"}}"#),
        lock.replace("        \"demo\":", "      \"demo\":"),
        lock.replace('\n', "\r\n"),
    ] {
        verify(input["files"]["package.json"].as_str().unwrap(), &text).unwrap();
        input["files"]["bun.lock"] = text.into();
        assert!(propose(&input).is_err());
    }
}

#[test]
fn all_approvals_and_default_npm_origin_are_mandatory() {
    for (path, wrong) in [
        (
            "/trusted/0/new/resolved",
            json!("https://registry.npmjs.org/demo/-/demo-1.1.1.tgz"),
        ),
        (
            "/trusted/0/old/resolved",
            json!("https://example.invalid/demo/-/demo-1.0.0.tgz"),
        ),
        ("/trusted/1/new/script_free_leaf", json!(false)),
        ("/trusted/0/new/tgz_base64", json!("H4sIAAA")),
        ("/trusted/0/old/tgz_base64", json!("H4sIAAA")),
        ("/group/updates/0/dep/manager", json!("npm")),
        ("/group/updates/0/dep/current", json!("^1.0.0")),
    ] {
        let mut input = request(2);
        *input.pointer_mut(path).unwrap() = wrong;
        assert!(propose(&input).is_err());
    }
    let mut partial = request(2);
    partial["trusted"].as_array_mut().unwrap().pop();
    assert!(propose(&partial).is_err());
}

#[test]
fn cli_branch_is_atomic_and_repeatable() {
    transaction::commit(request(2), files("new", "new"), "verify-bun", "branch-bun");
}

#[test]
fn cli_rejects_untrusted_inputs_and_competing_modes() {
    for config in ["bunfig.toml", "bun.lockb", "yarn.lock"] {
        transaction::reject(request(2), "branch-bun", config);
    }
}

#[path = "support/ordinary_single_leaf.rs"]
mod ordinary_single_leaf;

#[test]
fn ordinary_single_leaf_keeps_the_scoped_dev_sibling_in_both_git_formats() {
    ordinary_single_leaf::commit(request(1), &files("new", "old"), "verify-bun", "branch-bun");
}
