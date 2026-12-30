use renovo::{
    Group, Update,
    lockfile::batch::{Release, paths, validate},
    providers, publish,
};
use serde_json::json;
use std::collections::BTreeMap;

type Files = BTreeMap<String, String>;
struct Fixture {
    group: Group,
    snapshot: Files,
    candidates: Files,
    trusted: Vec<Release>,
    patch: publish::VerifiedPatch,
    revision: String,
}

fn fixture() -> Fixture {
    let digest = format!("sha512-{}==", "A".repeat(86));
    let npm = |v: &str| {
        json!({"lockfileVersion":3,"packages":{
        "":{"dependencies":{"demo":v}},
        "node_modules/demo":{"version":v,"integrity":digest,"resolved":format!("https://example.invalid/demo-{v}.tgz")}
    }}).to_string()
    };
    let cargo = |v: &str| {
        format!(
            "version = 4
[[package]]
name = \"app\"
version = \"0.1.0\"
dependencies = [\"demo\"]
[[package]]
name = \"demo\"
version = \"{v}\"
source = \"registry+https://github.com/rust-lang/crates.io-index\"
checksum = \"{}\"
",
            "a".repeat(64)
        )
    };
    let snapshot = Files::from([
        (
            "web/package.json".into(),
            r#"{"dependencies":{"demo":"1.0.0"}}"#.into(),
        ),
        ("web/package-lock.json".into(), npm("1.0.0")),
        (
            "Cargo.toml".into(),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\n[dependencies]\ndemo = \"=1.0.0\"\n"
                .into(),
        ),
        ("Cargo.lock".into(), cargo("1.0.0")),
    ]);
    let candidates = Files::from([
        ("web/package-lock.json".into(), npm("1.2.0")),
        ("Cargo.lock".into(), cargo("1.2.0")),
    ]);
    let trusted = serde_json::from_value(json!([
        {"manager":"cargo","file":"Cargo.toml","package":"demo","version":"1.2.0","checksum":"a".repeat(64)},
        {"manager":"npm","file":"web/package.json","package":"demo","version":"1.2.0","resolved":"https://example.invalid/demo-1.2.0.tgz","integrity":digest}
    ])).unwrap();
    let updates = [("web/package.json", "1.2.0"), ("Cargo.toml", "=1.2.0")]
        .into_iter()
        .map(|(file, next)| Update {
            dep: providers::extract(file, &snapshot[file]).unwrap().remove(0),
            next: next.into(),
        })
        .collect();
    let group = Group {
        name: "cross-manager".into(),
        updates,
    };
    let revision = "a".repeat(40);
    let edits = publish::reconstruct(&group, &snapshot).unwrap();
    let patch = publish::validate(&group, &snapshot, &edits, &revision, &revision).unwrap();
    Fixture {
        group,
        snapshot,
        candidates,
        trusted,
        patch,
        revision,
    }
}

impl Fixture {
    fn check(&self) -> Result<renovo::lockfile::batch::VerifiedLocks<'_>, String> {
        validate(
            &self.group,
            &self.snapshot,
            &self.candidates,
            &self.trusted,
            &self.patch,
            &self.revision,
        )
    }
}

#[test]
fn binds_both_managers_and_borrows_the_exact_patch() {
    let f = fixture();
    assert_eq!(
        paths(&f.group).unwrap(),
        ["Cargo.lock", "web/package-lock.json"]
    );
    let verified = f.check().unwrap();
    assert!(std::ptr::eq(verified.manifests(), &f.patch));
    assert_eq!(verified.files(), &f.candidates);
    assert_eq!(verified.revision(), f.revision);
}

#[test]
fn rejects_stale_snapshots_and_cross_group_patch_substitution() {
    let mut f = fixture();
    f.revision = "b".repeat(40);
    assert!(f.check().is_err());
    let mut f = fixture();
    f.snapshot.get_mut("web/package.json").unwrap().push(' ');
    assert!(f.check().is_err());
    let mut f = fixture();
    let mut other = f.group.clone();
    other.updates[0].next = "1.3.0".into();
    let edits = publish::reconstruct(&other, &f.snapshot).unwrap();
    f.patch = publish::validate(&other, &f.snapshot, &edits, &f.revision, &f.revision).unwrap();
    assert!(f.check().is_err());
}

#[test]
fn rejects_missing_extra_or_changed_locks() {
    let mut f = fixture();
    f.snapshot.remove("Cargo.lock");
    assert!(f.check().is_err());
    let mut f = fixture();
    f.candidates.remove("web/package-lock.json");
    assert!(f.check().is_err());
    let mut f = fixture();
    f.candidates
        .insert("extra/Cargo.lock".into(), String::new());
    assert!(f.check().is_err());
    let mut f = fixture();
    f.candidates.get_mut("Cargo.lock").unwrap().push(' ');
    assert!(f.check().is_err());
}

#[test]
fn rejects_misbound_duplicate_or_missing_grants() {
    let mut f = fixture();
    f.trusted.pop();
    assert!(f.check().is_err());
    let mut f = fixture();
    f.trusted[1] = f.trusted[0].clone();
    assert!(f.check().is_err());
    for (key, value) in [
        ("file", "other/Cargo.toml"),
        ("version", "1.3.0"),
        ("manager", "bundler"),
        ("package", "other"),
    ] {
        let mut f = fixture();
        let mut grant = serde_json::to_value(&f.trusted[0]).unwrap();
        grant[key] = value.into();
        f.trusted[0] = serde_json::from_value(grant).unwrap();
        assert!(f.check().is_err());
    }
}

#[test]
fn rejects_unsupported_or_untrusted_paths_before_capture() {
    let mut f = fixture();
    f.group.updates[0].dep.file = "../package.json".into();
    assert!(paths(&f.group).is_err());
    f.group.updates[0].dep.file = "package.json".into();
    f.group.updates[0].dep.manager = "custom".into();
    assert!(paths(&f.group).is_err());
}

#[test]
fn rejects_otherwise_valid_batch_when_a_parent_owns_the_lock() {
    let mut f = fixture();
    assert!(f.check().is_ok());
    f.snapshot
        .insert("package.json".into(), r#"{"workspaces":["web"]}"#.into());
    assert!(matches!(
        f.check(),
        Err(reason) if reason == "shared or incomplete workspace locks are unsupported"
    ));
}

#[test]
fn resolver_rejects_cross_manager_locks_and_misbound_grants_before_dispatch() {
    use renovo::lockfile::batch::resolver_inputs;
    let check = |f: &Fixture| resolver_inputs(&f.group, &f.snapshot, &f.trusted);
    assert!(check(&fixture()).is_ok());
    for (path, other) in [
        ("Cargo.lock", "web/package-lock.json"),
        ("web/package-lock.json", "Cargo.lock"),
    ] {
        let mut f = fixture();
        f.snapshot.insert(path.into(), f.snapshot[other].clone());
        assert!(check(&f).is_err());
        f.snapshot.insert(path.into(), String::new());
        assert!(check(&f).is_err());
        f.snapshot.remove(path);
        assert!(check(&f).is_err());
    }
    let mut f = fixture();
    f.group.updates[0].dep.datasource = "rubygems".into();
    assert!(check(&f).is_err());
    for (field, value) in [
        ("file", "sibling/Cargo.toml"),
        ("manager", "bundler"),
        ("version", "1.0.1"),
    ] {
        let mut f = fixture();
        let mut grant = serde_json::to_value(&f.trusted[0]).unwrap();
        grant[field] = value.into();
        f.trusted[0] = serde_json::from_value(grant).unwrap();
        assert!(check(&f).is_err());
    }
}

#[test]
fn resolver_checks_whole_prior_graph_and_receipt_provenance_before_dispatch() {
    use renovo::lockfile::batch::resolver_inputs;
    let reject = |f: Fixture| {
        assert!(resolver_inputs(&f.group, &f.snapshot, &f.trusted).is_err());
        assert!(f.check().is_err());
    };
    for (file, before, after) in [
        ("Cargo.lock", "1.0.0", "0.9.0"),
        ("Cargo.lock", "github.com", "example.invalid"),
        (
            "Cargo.lock",
            "dependencies = [\"demo\"]",
            "dependencies = []",
        ),
        ("Cargo.lock", "checksum = \"a", "checksum = \"z"),
        ("web/package-lock.json", "1.0.0", "0.9.0"),
        (
            "web/package-lock.json",
            "node_modules/demo",
            "node_modules/wrong",
        ),
        (
            "web/package-lock.json",
            "\"resolved\":",
            "\"hasInstallScript\":true,\"resolved\":",
        ),
    ] {
        let mut f = fixture();
        let source = f.snapshot.get_mut(file).unwrap();
        assert!(source.contains(before));
        *source = source.replace(before, after);
        reject(f);
    }
    for (i, key, value) in [
        (0, "checksum", "not-a-digest"),
        (1, "integrity", "sha512-bad"),
        (1, "resolved", "http://example.invalid/demo.tgz"),
        (
            1,
            "resolved",
            "https://example.invalid/demo.tgz?token=sample",
        ),
    ] {
        let mut f = fixture();
        let mut grant = serde_json::to_value(&f.trusted[i]).unwrap();
        grant[key] = value.into();
        f.trusted[i] = serde_json::from_value(grant).unwrap();
        reject(f);
    }
}

#[test]
fn owned_batch_transfers_all_verified_manifest_and_lock_buffers() {
    let f = fixture();
    let expected = publish::with_locks(&f.check().unwrap()).unwrap();
    let buffers: Vec<_> = f
        .patch
        .files()
        .iter()
        .chain(&f.candidates)
        .map(|(path, body)| (path.clone(), body.as_ptr()))
        .collect();
    let result = publish::validate_owned_locks(
        &f.group,
        &f.snapshot,
        f.candidates,
        &f.trusted,
        f.patch,
        &f.revision,
        None,
    )
    .unwrap();
    assert_eq!(result.revision(), expected.revision());
    assert_eq!(result.files(), expected.files());
    for (path, ptr) in buffers {
        assert_eq!(ptr, result.files()[&path].as_ptr());
    }
}

#[test]
fn owned_batch_rejects_substitution_and_missing_archive_evidence() {
    for archived in [false, true] {
        let mut f = fixture();
        if !archived {
            f.candidates
                .insert("Cargo.lock".into(), f.snapshot["Cargo.lock"].clone());
        }
        assert!(
            publish::validate_owned_locks(
                &f.group,
                &f.snapshot,
                f.candidates,
                &f.trusted,
                f.patch,
                &f.revision,
                archived.then_some(&[]),
            )
            .is_err()
        );
    }
}
