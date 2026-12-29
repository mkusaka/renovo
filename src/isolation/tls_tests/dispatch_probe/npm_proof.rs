//! Inspect the offline npm projection without authorizing a stale starting graph.
use crate::{
    Group, Update,
    lockfile::{
        batch::{self, Release},
        npm, shared,
    },
    providers,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(super) const LOCK: &str = "web/package-lock.json";
pub(super) const FILE: &str = "web/package.json";
const URL: &str = "https://registry.npmjs.org/demo/-/demo-1.1.0.tgz";

fn fixture() -> Value {
    // Only compressed bytes and SRI are shared with Yarn. The approved
    // registry origin is specific to npm and never comes from a worker.
    let data: Value =
        serde_json::from_str(include_str!("../../../../tests/support/yarn_archives.json")).unwrap();
    assert_eq!(data[0]["package"], "demo");
    assert_eq!(data[0]["old"]["version"], "1.0.0");
    assert_eq!(data[0]["new"]["version"], "1.1.0");
    data[0].clone()
}

fn lock(requirement: &str) -> Value {
    json!({
        "name":"fixture","version":"1.0.0","lockfileVersion":3,"requires":true,
        "packages":{"":{"name":"fixture","version":"1.0.0","dependencies":{"demo":requirement}},
        "node_modules/demo":{"version":"1.1.0","resolved":URL,"integrity":fixture()["new"]["integrity"]}}
    })
}

pub(super) fn prior() -> String {
    lock("1.0.0").to_string()
}

fn approved(update: &Update, manifest: &str, candidate: &str, bytes: &str) -> bool {
    let Ok(edited) = providers::edit(manifest, update) else {
        return false;
    };
    let request =
        serde_json::to_vec(&json!({"schema":1,"manifest":edited,"lock":candidate})).unwrap();
    if npm::read_report(request.as_slice())
        != Ok(json!({"schema":1,"records":1,"direct":1,"edges":0}))
        || serde_json::from_str::<Value>(candidate).ok() != Some(lock("1.1.0"))
    {
        return false;
    }
    let group = Group {
        name: "npm-evidence".into(),
        updates: vec![update.clone()],
    };
    let data = fixture();
    let trusted = [Release::Npm {
        file: FILE.into(),
        package: "demo".into(),
        version: "1.1.0".into(),
        resolved: URL.into(),
        integrity: data["new"]["integrity"].as_str().unwrap().into(),
    }];
    let archives = [shared::Archive {
        package: "demo".into(),
        tgz_base64: bytes.into(),
    }];
    shared::verify_archives(&group, &trusted, &archives).is_ok()
}

pub(super) fn inspect(update: &Update, manifest: &str, previous: &str, candidate: &str) {
    let data = fixture();
    assert!(approved(
        update,
        manifest,
        candidate,
        data["new"]["tgz_base64"].as_str().unwrap()
    ));
    assert!(!approved(
        update,
        manifest,
        candidate,
        data["old"]["tgz_base64"].as_str().unwrap()
    ));
    assert!(previous == prior());
    let group = Group {
        name: "npm-evidence".into(),
        updates: vec![update.clone()],
    };
    let trusted = [Release::Npm {
        file: FILE.into(),
        package: "demo".into(),
        version: "1.1.0".into(),
        resolved: URL.into(),
        integrity: data["new"]["integrity"].as_str().unwrap().into(),
    }];
    // Offline reconciliation pre-seeds the target. That is not the old
    // exact leaf required by a locked publication transaction.
    let mut originals = BTreeMap::from([
        (FILE.to_owned(), manifest.to_owned()),
        (LOCK.to_owned(), previous.to_owned()),
    ]);
    assert!(batch::resolver_inputs(&group, &originals, &trusted).is_err());
    let mut control = lock("1.0.0");
    control["packages"]["node_modules/demo"] = json!({
        "version":"1.0.0","resolved":"https://registry.npmjs.org/demo/-/demo-1.0.0.tgz",
        "integrity":data["old"]["integrity"]
    });
    originals.insert(LOCK.to_owned(), control.to_string());
    batch::resolver_inputs(&group, &originals, &trusted).unwrap();
}

#[test]
fn npm_worker_evidence_binds_graph_origin_archive_and_file() {
    let manifest = r#"{"name":"fixture","version":"1.0.0","dependencies":{"demo":"1.0.0"}}"#;
    let dep = providers::extract(FILE, manifest).unwrap().remove(0);
    let mut update = Update {
        dep,
        next: "1.1.0".into(),
    };
    let candidate = lock("1.1.0").to_string();
    inspect(&update, manifest, &prior(), &candidate);
    let data = fixture();
    let bytes = data["new"]["tgz_base64"].as_str().unwrap();
    for (field, value) in [
        ("resolved", data["new"]["resolved"].clone()),
        ("integrity", data["old"]["integrity"].clone()),
        ("version", json!("1.0.0")),
        ("hasInstallScript", json!(true)),
    ] {
        let mut bad = lock("1.1.0");
        bad["packages"]["node_modules/demo"][field] = value;
        assert!(!approved(&update, manifest, &bad.to_string(), bytes));
    }
    assert!(!approved(&update, manifest, &prior(), bytes));
    update.dep.file = "other/package.json".into();
    assert!(!approved(&update, manifest, &candidate, bytes));
}
