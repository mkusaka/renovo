#[path = "support/leaf.rs"]
mod transaction;
use renovo::{lockfile::npm, publish};
use serde_json::{Value, json};
const LOCK: &str = "package-lock.json";
const MANIFEST: &str = "package.json";
fn sample() -> Value {
    serde_json::from_str(include_str!("support/npm_graph.json")).unwrap()
}
fn request() -> Value {
    sample()["request"].take()
}
fn check(req: &Value) -> Result<Value, &'static str> {
    publish::npm_update(
        &serde_json::to_vec(req).unwrap(),
        "weekly",
        &"a".repeat(40),
        false,
    )
}
fn inspect(files: &Value) -> Result<Value, &'static str> {
    let bytes =
        serde_json::to_vec(&json!({"schema":1,"manifest":files[MANIFEST],"lock":files[LOCK]}))
            .unwrap();
    npm::read_report(bytes.as_slice())
}
fn lock(files: &Value) -> Value {
    serde_json::from_str(files[LOCK].as_str().unwrap()).unwrap()
}
#[test]
fn two_changed_roots_share_the_same_transitive_graph_as_npm_cli() {
    let req = request();
    let next = check(&req).unwrap();
    assert_eq!(next, sample()["expected"]);
    for files in [&req["files"], &next] {
        assert_eq!(
            inspect(files).unwrap(),
            json!({"schema":1,"direct":2,"edges":3,"records":4})
        );
    }
    for name in ["node_modules/middle", "node_modules/foundation"] {
        assert_eq!(
            lock(&req["files"])["packages"][name],
            lock(&next)["packages"][name]
        );
    }
    let mut stale = req.clone();
    stale["files"] = next;
    assert!(check(&stale).is_err());
}
#[test]
fn npm_branch_has_no_worktree_changes_or_competing_locks() {
    transaction::commit(
        request(),
        sample()["expected"].take(),
        "verify-npm-update",
        "branch-npm-update",
    );
    transaction::reject(request(), "branch-npm-update", "npm-shrinkwrap.json");
    transaction::reject(request(), "branch-npm-update", "bun.lock");
}
#[test]
fn incoming_constraints_rechecked_even_when_selected_nodes_keep_identical_edges() {
    let mut req = request();
    let mut graph = lock(&req["files"]);
    graph["packages"]["node_modules/foundation"]["dependencies"] = json!({"alpha":"~1.0.0"});
    req["files"][LOCK] = graph.to_string().into();
    assert!(inspect(&req["files"]).is_ok());
    assert!(check(&req).is_err());
    graph["packages"]["node_modules/foundation"]["dependencies"]["alpha"] = "^1.0.0".into();
    req["files"][LOCK] = graph.to_string().into();
    assert!(check(&req).is_ok());
}
#[test]
fn malformed_origins_unreachable_nodes_and_unsupported_edges_block_the_graph() {
    for (pointer, value) in [
        ("/lockfileVersion", json!(2)),
        (
            "/packages/node_modules~1alpha/hasInstallScript",
            json!("yes"),
        ),
        (
            "/packages/node_modules~1middle/peerDependencies",
            json!({"alpha":"^2"}),
        ),
        ("/packages/node_modules~1middle/dependencies", json!({})),
        (
            "/packages/node_modules~1middle/dependencies",
            json!({"missing":"1.0.0"}),
        ),
        (
            "/packages/node_modules~1middle/dependencies",
            json!({"foundation":"1.0.1"}),
        ),
        (
            "/packages/node_modules~1foundation/resolved",
            json!("https://registry.npmjs.org/foundation/-/foundation-2.0.0.tgz"),
        ),
        (
            "/packages/node_modules~1widget/integrity",
            json!("sha512-invalid"),
        ),
        ("/packages//dependencies", json!({"alpha":"1.0.1"})),
    ] {
        let mut req = request();
        let mut graph = lock(&req["files"]);
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        graph.pointer_mut(parent).unwrap()[key] = value;
        req["files"][LOCK] = graph.to_string().into();
        assert!(inspect(&req["files"]).is_err(), "{pointer}");
        assert!(check(&req).is_err(), "{pointer}");
    }
}
#[test]
fn archive_binding_rejects_new_edges_partial_or_repeated_receipts() {
    let req = request();
    for (pointer, value) in [
        ("/trusted/0/old/script_free", json!(false)),
        ("/trusted/1/new/script_free", json!(false)),
        (
            "/trusted/0/new/tgz_base64",
            req["trusted"][0]["old"]["tgz_base64"].clone(),
        ),
        (
            "/trusted/1/old/tgz_base64",
            req["trusted"][0]["old"]["tgz_base64"].clone(),
        ),
        ("/trusted/0/new/node/dependencies/middle", json!("~1.0.0")),
        ("/trusted/0/new/node/license", json!("ISC")),
        ("/trusted/1", req["trusted"][0].clone()),
        ("/trusted", json!([req["trusted"][0]])),
        ("/group/updates/0/next", json!("1.1.0")),
        ("/group/updates/1/dep/manager", json!("bun")),
    ] {
        let mut bad = req.clone();
        *bad.pointer_mut(pointer).unwrap() = value;
        assert!(check(&bad).is_err(), "{pointer}");
    }
}

#[test]
fn closest_nested_install_shadows_ancestors_and_siblings_remain_independent() {
    let mut req = request();
    let mut graph = lock(&req["files"]);
    let records = &mut graph["packages"];
    let child = "node_modules/alpha/node_modules/middle";
    records[child] = records["node_modules/middle"].clone();
    records[child]["version"] = "2.0.0".into();
    records[child]["resolved"] = "https://registry.npmjs.org/middle/-/middle-2.0.0.tgz".into();
    req["files"][LOCK] = graph.to_string().into();
    assert!(inspect(&req["files"]).is_err());
    graph["packages"]["node_modules/alpha"]["dependencies"]["middle"] = "^2".into();
    req["files"][LOCK] = graph.to_string().into();
    let report = inspect(&req["files"]).unwrap();
    assert_eq!(report["nested"], 1);
    assert_eq!(report["records"], 5);
    assert_eq!(report["edges"], 4);
    assert!(check(&req).is_err());

    // A peer resolves beside the requester. Its own nested copy cannot satisfy it.
    let parent = &mut graph["packages"]["node_modules/alpha"];
    parent.as_object_mut().unwrap().remove("dependencies");
    parent["peerDependencies"] = json!({"middle":"^2"});
    req["files"][LOCK] = graph.to_string().into();
    assert!(inspect(&req["files"]).is_err());
}
#[test]
fn reachable_local_peer_shadows_a_valid_hoisted_copy_even_when_optional() {
    let mut files = request()["files"].take();
    let mut graph = lock(&files);
    let child = "node_modules/alpha/node_modules/middle";
    let local = "node_modules/alpha/node_modules/foundation";
    let owner = "node_modules/alpha";
    let records = &mut graph["packages"];
    records[child] = records["node_modules/middle"].clone();
    records[local] = records["node_modules/foundation"].clone();
    // Both foundations are reachable through ordinary dependencies.
    files[LOCK] = graph.to_string().into();
    assert_eq!(inspect(&files).unwrap()["nested"], 2);
    graph["packages"][owner]["peerDependencies"] = json!({"foundation":"^1"});
    files[LOCK] = graph.to_string().into();
    assert!(inspect(&files).is_err());
    graph["packages"][owner]["peerDependenciesMeta"] = json!({"foundation":{"optional":true}});
    files[LOCK] = graph.to_string().into();
    assert!(inspect(&files).is_err());
    graph["packages"].as_object_mut().unwrap().remove(local);
    files[LOCK] = graph.to_string().into();
    let report = inspect(&files).unwrap();
    assert_eq!(report["peer_edges"], 1);
    assert_eq!(report["nested"], 1);
}
#[test]
fn scoped_grandchildren_resolve_the_nearest_ancestor_sibling() {
    let mut req = request();
    let mut graph = lock(&req["files"]);
    let child = "node_modules/alpha/node_modules/@scope/child";
    let sibling = "node_modules/alpha/node_modules/foundation";
    let records = &mut graph["packages"];
    records[child] = records["node_modules/middle"].clone();
    records[child]["resolved"] = "https://registry.npmjs.org/@scope/child/-/child-1.0.0.tgz".into();
    records[child]["dependencies"]["foundation"] = "2.x".into();
    records[sibling] = records["node_modules/foundation"].clone();
    records[sibling]["version"] = "2.0.0".into();
    records[sibling]["resolved"] =
        "https://registry.npmjs.org/foundation/-/foundation-2.0.0.tgz".into();
    records["node_modules/alpha"]["dependencies"] = json!({"@scope/child":"1.0.0"});
    req["files"][LOCK] = graph.to_string().into();
    let report = inspect(&req["files"]).unwrap();
    assert_eq!(report["nested"], 2);
    assert_eq!(report["edges"], 4);
    graph["packages"].as_object_mut().unwrap().remove(sibling);
    req["files"][LOCK] = graph.to_string().into();
    assert!(inspect(&req["files"]).is_err());
}
#[test]
fn root_peer_metadata_must_agree_and_missing_peers_must_be_optional() {
    let original = request()["files"].take();
    let mut manifest: Value = serde_json::from_str(original[MANIFEST].as_str().unwrap()).unwrap();
    let mut data = lock(&original);
    let read = |manifest: &Value, data: &Value| {
        inspect(&json!({(MANIFEST):manifest.to_string(),(LOCK):data.to_string()}))
    };
    manifest["peerDependencies"] = json!({"middle":"^1","extra":"^2"});
    manifest["peerDependenciesMeta"] = json!({"extra":{"optional":true}});
    for field in ["peerDependencies", "peerDependenciesMeta"] {
        assert!(read(&manifest, &data).is_err());
        data["packages"][""][field] = manifest[field].clone();
    }
    assert_eq!(
        read(&manifest, &data).unwrap(),
        json!({"schema":1,"direct":3,"records":4,"edges":3,"peer_edges":1,"absent_optional":1})
    );
    for (field, invalid) in [
        ("peerDependenciesMeta", json!({"extra":{"optional":false}})),
        (
            "peerDependenciesMeta",
            json!({"extra":{"optional":true},"other":{"optional":true}}),
        ),
        (
            "peerDependenciesMeta",
            json!({"extra":{"optional":true,"unknown":true}}),
        ),
        ("peerDependencies", json!({"middle":"^2","extra":"^2"})),
        (
            "peerDependencies",
            json!({"middle":"^1","extra":"file:invalid"}),
        ),
        ("peerDependencies", json!({"alpha":"^1","extra":"^2"})),
    ] {
        let mut altered = manifest.clone();
        let mut lock = data.clone();
        altered[field] = invalid.clone();
        lock["packages"][""][field] = invalid;
        assert!(read(&altered, &lock).is_err());
    }
}

#[test]
fn root_optionals_may_be_absent_but_present_subtrees_must_resolve() {
    let mut files = request()["files"].take();
    let mut graph = lock(&files);
    let mut manifest: Value = serde_json::from_str(files[MANIFEST].as_str().unwrap()).unwrap();
    manifest["optionalDependencies"] = json!({"addon":"^1", "middle":"1.0.0"});
    graph["packages"][""]["optionalDependencies"] = manifest["optionalDependencies"].clone();
    files[MANIFEST] = manifest.to_string().into();
    files[LOCK] = graph.to_string().into();
    // The shared direct/transitive package is counted once as a record.
    assert_eq!(
        inspect(&files).unwrap(),
        json!({"schema":1,"records":4,"direct":3,"edges":3,"absent_optional":1})
    );

    let mut addon = graph["packages"]["node_modules/foundation"].clone();
    addon["resolved"] = "https://registry.npmjs.org/addon/-/addon-1.0.0.tgz".into();
    addon["optional"] = true.into();
    addon["optionalDependencies"] = json!({"sub":"^1"});
    graph["packages"]["node_modules/addon"] = addon;
    files[LOCK] = graph.to_string().into();
    assert_eq!(
        inspect(&files).unwrap(),
        json!({"schema":1,"records":5,"direct":4,"edges":3,"absent_optional":1})
    );

    let mut required = graph.clone();
    required["packages"]["node_modules/addon"]["dependencies"] = json!({"missing":"^2"});
    files[LOCK] = required.to_string().into();
    assert!(inspect(&files).is_err());
    let mut orphan = graph.clone();
    orphan["packages"]
        .as_object_mut()
        .unwrap()
        .remove("node_modules/addon");
    orphan["packages"]["node_modules/addon/node_modules/foundation"] =
        graph["packages"]["node_modules/foundation"].clone();
    files[LOCK] = orphan.to_string().into();
    assert!(inspect(&files).is_err());

    for optional in [
        json!({"addon":"^2"}),
        json!({"addon":"^1","alpha":"^1.0.0"}),
        json!({"addon":"^1","widget":"1.0.1"}),
        json!({"addon":"^1","missing":"^1 || bogus"}),
        Value::Null,
    ] {
        manifest["optionalDependencies"] = optional.clone();
        files[MANIFEST] = manifest.to_string().into();
        files[LOCK] = graph.to_string().into();
        assert!(inspect(&files).is_err());
        graph["packages"][""]["optionalDependencies"] = optional;
        files[LOCK] = graph.to_string().into();
        assert!(inspect(&files).is_err());
    }
}

#[test]
fn optional_only_root_still_requires_valid_edge_evidence() {
    let mut files = request()["files"].take();
    let mut graph = lock(&files);
    let mut root = json!({"name":"probe","version":"1.0.0","optionalDependencies":{"addon":"^1"}});
    graph["packages"] = json!({"":root});
    files[LOCK] = graph.to_string().into();
    files[MANIFEST] = root.to_string().into();
    assert_eq!(
        inspect(&files).unwrap(),
        json!({"schema":1,"records":0,"direct":0,"edges":0,"absent_optional":1})
    );
    for optional in [
        json!({}),
        json!({"addon":"workspace:*"}),
        json!({"addon":false}),
    ] {
        root["optionalDependencies"] = optional;
        graph["packages"][""] = root.clone();
        files[LOCK] = graph.to_string().into();
        files[MANIFEST] = root.to_string().into();
        assert!(inspect(&files).is_err());
    }
}

#[test]
fn optional_peers_are_checked_if_present_and_flags_never_authorize_edits() {
    let mut req = request();
    let mut graph = lock(&req["files"]);
    let node = &mut graph["packages"]["node_modules/foundation"];
    node["peerDependencies"] = json!({"alpha":"^1.0.0-beta.0 || >= 2.1.2 < 3","absent":"^4.1"});
    node["peerDependenciesMeta"] = json!({"absent":{"optional":true},"alpha":{"optional":true}});
    node["optionalDependencies"] = json!({"other":"~1.0"});
    node["hasInstallScript"] = true.into();
    req["files"][LOCK] = graph.to_string().into();
    let report = inspect(&req["files"]).unwrap();
    assert_eq!(report["peer_edges"], 1);
    assert_eq!(report["absent_optional"], 2);
    assert_eq!(report["install_script_flags"], 1);
    assert!(check(&req).is_err());
    for (name, range) in [
        ("alpha", "^2"),
        ("alpha", "^1 || bogus"),
        ("absent", "workspace:*"),
    ] {
        let mut altered = graph.clone();
        altered["packages"]["node_modules/foundation"]["peerDependencies"][name] = range.into();
        req["files"][LOCK] = altered.to_string().into();
        assert!(inspect(&req["files"]).is_err());
    }
    graph["packages"]["node_modules/foundation"]["peerDependenciesMeta"] = json!({});
    req["files"][LOCK] = graph.to_string().into();
    assert!(inspect(&req["files"]).is_err());
}
#[test]
fn audit_rejects_malformed_or_unreachable_nested_paths() {
    for bad in [
        "node_modules/alpha/node_modules/../nested",
        "node_modules/ghost/node_modules/middle",
        "node_modules/alpha/node_modules/missing",
    ] {
        let mut req = request();
        let mut graph = lock(&req["files"]);
        graph["packages"][bad] = graph["packages"]["node_modules/middle"].clone();
        req["files"][LOCK] = graph.to_string().into();
        assert!(inspect(&req["files"]).is_err());
    }
}

fn digests(files: &Value) -> Value {
    use sha2::{Digest, Sha256};
    let mut hashes = json!({});
    for key in [MANIFEST, LOCK] {
        hashes[key] = format!(
            "{:x}",
            Sha256::digest(files[key].as_str().unwrap().as_bytes())
        )
        .into();
    }
    hashes
}

fn nested_floor() -> (Value, Value) {
    let mut req = request();
    let mut graph = lock(&req["files"]);
    graph["packages"]["node_modules/alpha/node_modules/middle"] =
        graph["packages"]["node_modules/middle"].clone();
    graph["packages"]["node_modules/foundation"]["peerDependencies"] = json!({"widget":"^1.0.0"});
    req["files"][LOCK] = serde_json::to_string_pretty(&graph).unwrap().into();
    let mut expected = req["files"].clone();
    for field in [MANIFEST, LOCK] {
        expected[field] = expected[field]
            .as_str()
            .unwrap()
            .replacen("^1.0.0", "^1.0.1", 1)
            .into();
    }
    req["group"]["updates"].as_array_mut().unwrap().truncate(1);
    req["group"]["updates"][0]["next"] = "^1.0.1".into();
    req["trusted"] = json!([]);
    req["locked_only"] = json!({"before":digests(&req["files"]),"after":digests(&expected)});
    (req, expected)
}

#[test]
fn graph_reviews_require_named_objects_and_unique_nodes_in_both_modes() {
    let mut req = request();
    req["locked_only"] = Value::Null;
    assert_eq!(check(&req).unwrap(), sample()["expected"]);
    for side in ["old", "new"] {
        let mut bad = req.clone();
        let evidence = &req["trusted"][0][side];
        bad["trusted"][0][side] = json!([
            evidence["node"],
            evidence["script_free"],
            evidence["tgz_base64"]
        ]);
        assert!(check(&bad).is_err());
    }
    let pair = &req["trusted"][0];
    let mut positional = req.clone();
    positional["trusted"][0] = json!([pair["package"], pair["old"], pair["new"]]);
    assert!(check(&positional).is_err());

    let (locked, _) = nested_floor();
    let mut positional = locked.clone();
    let binding = &locked["locked_only"];
    positional["locked_only"] = json!([binding["before"], binding["after"]]);
    assert!(check(&positional).is_err());

    for review in [&req, &locked] {
        let mut bad = review.clone();
        bad["group"]["updates"][0]["dep"]["unexpected"] = true.into();
        assert!(check(&bad).is_err());
    }
    for (review, key, shadow) in [
        (&req, "node", r#""v\u0065rsion":"shadow""#),
        (&req, "files", r#""packag\u0065.json":"shadow""#),
        (&locked, "before", r#""packag\u0065.json":"shadow""#),
        (&locked, "after", r#""package-lock.js\u006fn":"shadow""#),
    ] {
        let source = review.to_string();
        let prefix = format!(r#""{key}":{{"#);
        let bad = source.replacen(&prefix, &format!("{prefix}{shadow},"), 1);
        assert_ne!(bad, source);
        assert!(publish::npm_update(bad.as_bytes(), "weekly", &"a".repeat(40), false).is_err());
    }
}

#[test]
fn locked_only_preserves_nested_nodes_and_creates_one_clean_branch() {
    let (req, expected) = nested_floor();
    assert_eq!(check(&req).unwrap(), expected);
    let mut before = lock(&req["files"]);
    before["packages"][""]["dependencies"]["alpha"] = "^1.0.1".into();
    assert_eq!(lock(&expected), before);
    transaction::commit(req, expected, "verify-npm-update", "branch-npm-update");
}
#[test]
fn approvals_bind_both_documents_and_forbid_mixed_modes() {
    let (req, _) = nested_floor();
    for field in ["before", "after"] {
        for key in [MANIFEST, LOCK] {
            let mut bad = req.clone();
            bad["locked_only"][field][key] = "0".repeat(64).into();
            assert!(check(&bad).is_err());
        }
    }
    for pointer in [
        "/revision",
        "/group/name",
        "/group/updates/0/dep/file",
        "/group/updates/0/dep/manager",
        "/group/updates/0/dep/current",
    ] {
        let mut bad = req.clone();
        *bad.pointer_mut(pointer).unwrap() = "stale".into();
        assert!(check(&bad).is_err());
    }
    let mut mixed = req.clone();
    mixed["trusted"] = request()["trusted"].take();
    assert!(check(&mixed).is_err());
    let mut unapproved = req.clone();
    unapproved.as_object_mut().unwrap().remove("locked_only");
    assert!(check(&unapproved).is_err());
    let mut stale = req.clone();
    stale["files"][LOCK] = format!("{}\n", stale["files"][LOCK].as_str().unwrap()).into();
    assert!(check(&stale).is_err());
}

#[test]
fn even_rebound_output_hashes_cannot_change_the_range_kind_or_reselect_a_version() {
    let (req, expected) = nested_floor();
    for target in ["^1.0.0", "~1.0.1", "1.0.1", "^1.0.2"] {
        let mut bad = req.clone();
        let mut output = expected.clone();
        for field in [MANIFEST, LOCK] {
            output[field] = output[field]
                .as_str()
                .unwrap()
                .replacen("^1.0.1", target, 1)
                .into();
        }
        bad["locked_only"]["after"] = digests(&output);
        bad["group"]["updates"][0]["next"] = target.into();
        assert!(check(&bad).is_err());
    }
}

#[test]
fn repeated_edges_do_not_hide_duplicate_declarations_or_optional_overlaps() {
    let mut files = request()["files"].take();
    let mut graph = lock(&files);
    let parent = &mut graph["packages"]["node_modules/foundation"];
    parent["optionalDependencies"] = json!({"missing":"1.0.0"});
    parent["peerDependencies"] = json!({"alpha":"1.0.1"});
    files[LOCK] = graph.to_string().into();
    let observed = inspect(&files).unwrap();
    assert_eq!(observed["edges"], 4);
    assert_eq!(observed["absent_optional"], 1);
    assert_eq!(observed["peer_edges"], 1);
    assert_eq!(observed["records"], 4);

    for section in ["dependencies", "optionalDependencies"] {
        let mut clash = graph.clone();
        clash["packages"]["node_modules/foundation"][section]["alpha"] = "1.0.1".into();
        files[LOCK] = clash.to_string().into();
        assert!(inspect(&files).is_err());
    }
    let parent = &mut graph["packages"]["node_modules/foundation"];
    parent["peerDependencies"]["missing"] = "1.0.0".into();
    parent["peerDependenciesMeta"] = json!({"missing":{"optional":true}});
    files[LOCK] = graph.to_string().into();
    assert!(inspect(&files).is_err());

    let original = request();
    let mut graph = lock(&original["files"]);
    let mut manifest: Value =
        serde_json::from_str(original["files"][MANIFEST].as_str().unwrap()).unwrap();
    manifest["devDependencies"]["alpha"] = "^1.0.0".into();
    graph["packages"][""]["devDependencies"] = manifest["devDependencies"].clone();
    files[MANIFEST] = manifest.to_string().into();
    files[LOCK] = graph.to_string().into();
    assert!(inspect(&files).is_err());
}

#[test]
fn maximum_depth_keeps_local_shadows_and_hoisted_peers_distinct() {
    let mut files = request()["files"].take();
    let mut graph = lock(&files);
    let records = &mut graph["packages"];
    let mut path = "node_modules/alpha".to_owned();
    let mut parent = String::new();
    for i in 1..=15 {
        let name = format!("layer-{i}");
        records[&path]["dependencies"][&name] = "^1.0.0".into();
        parent = path;
        path = format!("{parent}/node_modules/{name}");
        records[&path] = records["node_modules/foundation"].clone();
        records[&path]["resolved"] =
            format!("https://registry.npmjs.org/{name}/-/{name}-1.0.0.tgz").into();
    }
    records[&path]["peerDependencies"] = json!({"foundation":"^1.0.0","widget":"1.x"});
    let sibling = format!("{parent}/node_modules/foundation");
    records[&sibling] = records["node_modules/foundation"].clone();
    records[&sibling]["version"] = "2.0.0".into();
    records[&sibling]["resolved"] =
        "https://registry.npmjs.org/foundation/-/foundation-2.0.0.tgz".into();
    // Keep the sibling reachable independently, so the only conflict is
    // whether the leaf peer incorrectly resolves to the root installation.
    records[&parent]["dependencies"]["foundation"] = "^2".into();
    files[LOCK] = graph.to_string().into();
    assert!(inspect(&files).is_err());
    graph["packages"][&path]["peerDependencies"]["foundation"] = "^2".into();
    files[LOCK] = graph.to_string().into();
    let report = inspect(&files).unwrap();
    assert_eq!(report["nested"], 16);
    assert_eq!(report["peer_edges"], 2);
    graph["packages"][&path]["dependencies"] = json!({"foundation":"1.x"});
    graph["packages"][format!("{path}/node_modules/foundation")] =
        graph["packages"]["node_modules/foundation"].clone();
    graph["packages"][&path]["peerDependencies"] = json!({"widget":"1.x"});
    files[LOCK] = graph.to_string().into();
    assert!(inspect(&files).is_err());
}

fn optional_root(files: &mut Value, name: &str, spec: &str) {
    let mut manifest: Value = serde_json::from_str(files[MANIFEST].as_str().unwrap()).unwrap();
    let mut graph = lock(files);
    manifest["optionalDependencies"] = json!({(name):spec});
    graph["packages"][""]["optionalDependencies"] = manifest["optionalDependencies"].clone();
    files[MANIFEST] = manifest.to_string().into();
    files[LOCK] = graph.to_string().into();
}

#[test]
fn artifact_replay_requires_independent_production_ownership_of_optional_nodes() {
    let mut req = request();
    optional_root(&mut req["files"], "middle", "1.0.0");
    let mut expected = sample()["expected"].take();
    optional_root(&mut expected, "middle", "1.0.0");
    assert_eq!(check(&req).unwrap(), expected);

    for (name, spec) in [
        ("missing", "1.0.0"),
        ("middle", "^1.0.0"),
        ("middle", "1.0.1"),
        ("foundation", "1.0.1"),
        ("alpha", "1.0.1"),
        ("widget", "1.0.1"),
    ] {
        let mut bad = req.clone();
        optional_root(&mut bad["files"], name, spec);
        assert!(check(&bad).is_err(), "{name} {spec}");
    }
    for field in ["dev", "optional", "hasInstallScript"] {
        let mut bad = req.clone();
        let mut graph = lock(&req["files"]);
        graph["packages"]["node_modules/middle"][field] = true.into();
        bad["files"][LOCK] = graph.to_string().into();
        assert!(check(&bad).is_err(), "{field}");
    }
    let mut bad = req.clone();
    bad["trusted"][0]["new"]["script_free"] = false.into();
    assert!(check(&bad).is_err());
    let mut graph = lock(&req["files"]);
    graph["packages"]
        .as_object_mut()
        .unwrap()
        .remove("node_modules/middle");
    req["files"][LOCK] = graph.to_string().into();
    assert!(check(&req).is_err());
}

#[test]
fn optional_floor_held_by_a_production_chain_survives_verified_publication() {
    let mut req = request();
    optional_root(&mut req["files"], "foundation", "1.0.0");
    let mut expected = sample()["expected"].take();
    optional_root(&mut expected, "foundation", "1.0.0");
    assert_eq!(check(&req).unwrap(), expected);
    for name in ["middle", "foundation"] {
        let mut altered = req.clone();
        let mut graph = lock(&req["files"]);
        graph["packages"][format!("node_modules/{name}")]["dev"] = true.into();
        altered["files"][LOCK] = graph.to_string().into();
        assert!(check(&altered).is_err());
    }
    let mut stale = req.clone();
    stale["files"] = expected.clone();
    assert!(check(&stale).is_err());
    transaction::commit(req, expected, "verify-npm-update", "branch-npm-update");
}

#[test]
fn bound_floor_preserves_an_independently_owned_exact_optional_pin() {
    let mut req = request();
    optional_root(&mut req["files"], "foundation", "1.0.0");
    let mut expected = req["files"].clone();
    for key in [MANIFEST, LOCK] {
        expected[key] = expected[key]
            .as_str()
            .unwrap()
            .replacen("^1.0.0", "^1.0.1", 1)
            .into();
    }
    req["group"]["updates"].as_array_mut().unwrap().truncate(1);
    req["group"]["updates"][0]["next"] = "^1.0.1".into();
    req["trusted"] = json!([]);
    req["locked_only"] = json!({"before":digests(&req["files"]),"after":digests(&expected)});
    assert_eq!(check(&req).unwrap(), expected);
    let mut drift = expected.clone();
    optional_root(&mut drift, "foundation", "1.0.1");
    let mut rebound = req.clone();
    rebound["locked_only"]["after"] = digests(&drift);
    assert!(check(&rebound).is_err());
    let mut stale = req.clone();
    stale["files"] = expected.clone();
    assert!(check(&stale).is_err());
    transaction::commit(req, expected, "verify-npm-update", "branch-npm-update");
}
