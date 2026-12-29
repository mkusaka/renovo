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
            json!(true),
        ),
        (
            "/packages/node_modules~1middle/peerDependencies",
            json!({"alpha":"*"}),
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
