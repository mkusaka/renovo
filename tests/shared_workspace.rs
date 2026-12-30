use renovo::{
    Group, Update,
    lockfile::{
        batch::{self, Release},
        shared::{self, Review},
    },
    providers, publish,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Files = BTreeMap<String, String>;

struct Fixture {
    root: String,
    members: BTreeSet<String>,
    snapshot: Files,
    candidates: Files,
    trusted: Vec<Release>,
    group: Group,
}

fn fixture(prefix: &str) -> Fixture {
    let root = format!("{prefix}package.json");
    let lock = format!("{prefix}package-lock.json");
    let mut snapshot = Files::from([
        (
            root.clone(),
            include_str!("../fixtures/npm-workspace/before/package.json").into(),
        ),
        (
            lock.clone(),
            include_str!("../fixtures/npm-workspace/before/package-lock.json").into(),
        ),
    ]);
    let candidates = Files::from([(
        lock,
        include_str!("../fixtures/npm-workspace/after/package-lock.json").into(),
    )]);
    let mut trusted = Vec::new();
    let mut members = BTreeSet::new();
    let mut updates = Vec::new();
    for (dir, original) in [
        (
            "web",
            include_str!("../fixtures/npm-workspace/before/web/package.json"),
        ),
        (
            "api",
            include_str!("../fixtures/npm-workspace/before/api/package.json"),
        ),
    ] {
        let file = format!("{prefix}{dir}/package.json");
        snapshot.insert(file.clone(), original.into());
        members.insert(file.clone());
        let dep = providers::extract(&file, original).unwrap().remove(0);
        updates.push(Update {
            dep,
            next: "1.1.1".into(),
        });
        let mut grant: Value =
            serde_json::from_str(include_str!("../fixtures/npm/release.json")).unwrap();
        grant["file"] = file.into();
        trusted.push(serde_json::from_value(grant).unwrap());
    }
    Fixture {
        root,
        members,
        snapshot,
        candidates,
        trusted,
        group: Group {
            name: "reviewed".into(),
            updates,
        },
    }
}

impl Fixture {
    fn check(&self) -> Result<(), String> {
        let revision = "a".repeat(40);
        let edits = publish::reconstruct(&self.group, &self.snapshot)?;
        let manifests =
            publish::validate(&self.group, &self.snapshot, &edits, &revision, &revision)?;
        shared::validate(
            &Review {
                root: &self.root,
                members: &self.members,
                snapshot: &self.snapshot,
                revision: &revision,
            },
            &self.group,
            &self.candidates,
            &self.trusted,
            &manifests,
        )
    }
}

fn change(text: &mut String, edit: impl FnOnce(&mut Value)) {
    let mut parsed: Value = serde_json::from_str(text).unwrap();
    edit(&mut parsed);
    *text = parsed.to_string();
}

#[test]
fn admits_real_shared_leaf_only_through_opt_in_validation() {
    for prefix in ["", "backend/"] {
        let f = fixture(prefix);
        f.check().unwrap();
        let revision = "a".repeat(40);
        let edits = publish::reconstruct(&f.group, &f.snapshot).unwrap();
        let manifests =
            publish::validate(&f.group, &f.snapshot, &edits, &revision, &revision).unwrap();
        assert_eq!(
            edits[&format!("{prefix}web/package.json")],
            include_str!("../fixtures/npm-workspace/after/web/package.json")
        );
        assert!(
            batch::validate(
                &f.group,
                &f.snapshot,
                &f.candidates,
                &f.trusted,
                &manifests,
                &revision
            )
            .is_err()
        );
        let stale = "b".repeat(40);
        assert!(
            shared::validate(
                &Review {
                    root: &f.root,
                    members: &f.members,
                    snapshot: &f.snapshot,
                    revision: &stale
                },
                &f.group,
                &f.candidates,
                &f.trusted,
                &manifests
            )
            .is_err()
        );
    }
}

#[test]
fn detects_missing_review_members_implicit_paths_and_competing_locks() {
    let mut f = fixture("");
    f.members.remove("web/package.json");
    assert!(f.check().is_err());
    for path in [
        "other/package.json",
        "api/package-lock.json",
        "yarn.lock",
        "npm-shrinkwrap.json",
    ] {
        let mut f = fixture("");
        f.snapshot.insert(path.into(), "{}".into());
        assert!(f.check().is_err());
    }
    for declaration in [
        json!(["*", "api"]),
        json!(["{web,api}"]),
        json!(["web", "web"]),
        json!(["../web", "api"]),
        json!(["./web", "api"]),
        json!({"packages":["web","api"]}),
    ] {
        let mut f = fixture("");
        change(f.snapshot.get_mut("package.json").unwrap(), |root| {
            root["workspaces"] = declaration
        });
        assert!(f.check().is_err());
    }
    let mut f = fixture("");
    f.candidates
        .insert("web/package-lock.json".into(), "{}".into());
    assert!(f.check().is_err());
}

#[test]
fn explicit_packages_object_must_match_both_locks_and_all_members() {
    for prefix in ["", "backend/"] {
        for (paths, accepted) in [
            (json!({"packages":["web","api"]}), true),
            (json!({"packages":["web"]}), false),
            (json!({"packages":["web","api"],"nohoist":[]}), false),
            (json!({"workspaces":["web","api"]}), false),
            (json!({"packages":["*","api"]}), false),
            (json!({"packages":["web","web"]}), false),
        ] {
            let mut f = fixture(prefix);
            let lock = format!("{prefix}package-lock.json");
            change(f.snapshot.get_mut(&f.root).unwrap(), |root| {
                root["workspaces"] = paths.clone()
            });
            change(f.snapshot.get_mut(&lock).unwrap(), |base| {
                base["packages"][""]["workspaces"] = paths.clone()
            });
            // A resolver cannot convert an object declaration back to a list.
            assert!(f.check().is_err());
            change(f.candidates.get_mut(&lock).unwrap(), |next| {
                next["packages"][""]["workspaces"] = paths
            });
            assert_eq!(f.check().is_ok(), accepted);
        }
    }
}

#[test]
fn requires_consensus_across_every_user_and_receipt() {
    let mut f = fixture("");
    f.group.updates.pop();
    f.trusted.pop();
    assert!(f.check().is_err());
    let mut f = fixture("");
    f.trusted[0] = f.trusted[1].clone();
    assert!(f.check().is_err());
    for (key, value) in [
        ("version", "1.1.2"),
        ("resolved", "https://example.invalid/a.tgz"),
        ("integrity", &format!("sha512-{}==", "A".repeat(86))),
    ] {
        let mut f = fixture("");
        let mut grant = serde_json::to_value(&f.trusted[1]).unwrap();
        grant[key] = value.into();
        f.trusted[1] = serde_json::from_value(grant).unwrap();
        assert!(f.check().is_err());
    }
}

#[test]
fn rejects_hidden_edges_links_extra_nodes_and_unrelated_changes() {
    for (key, field, value) in [
        (
            "node_modules/picocolors",
            "dependencies",
            json!({"other":"1.0.0"}),
        ),
        ("node_modules/picocolors", "hasInstallScript", json!(true)),
        ("node_modules/picocolors", "dev", json!(true)),
        ("node_modules/picocolors", "license", json!({})),
        ("node_modules/api", "resolved", json!("web")),
        ("node_modules/api", "link", json!(false)),
        ("node_modules/extra", "version", json!("1.0.0")),
        ("api/node_modules/picocolors", "version", json!("1.1.1")),
        ("api", "peerDependencies", json!({"picocolors":"1.1.0"})),
    ] {
        let mut f = fixture("");
        for files in [&mut f.snapshot, &mut f.candidates] {
            change(files.get_mut("package-lock.json").unwrap(), |lock| {
                lock["packages"][key][field] = value.clone()
            });
        }
        assert!(f.check().is_err());
    }
    let mut f = fixture("");
    change(f.candidates.get_mut("package-lock.json").unwrap(), |lock| {
        lock["packages"]["node_modules/picocolors"]["license"] = "changed".into()
    });
    assert!(f.check().is_err());
    let mut f = fixture("");
    let lock = f.candidates.get_mut("package-lock.json").unwrap();
    *lock = lock.replacen('{', "{\"version\":\"0.1.0\",", 1);
    assert!(f.check().is_err());
}

#[test]
fn root_is_also_a_user_of_a_shared_dev_dependency() {
    let mut f = fixture("");
    change(f.snapshot.get_mut("package.json").unwrap(), |root| {
        root["devDependencies"] = json!({"picocolors":"1.1.0"})
    });
    for (files, v) in [(&mut f.snapshot, "1.1.0"), (&mut f.candidates, "1.1.1")] {
        change(files.get_mut("package-lock.json").unwrap(), |lock| {
            lock["packages"][""]["devDependencies"] = json!({"picocolors":v})
        });
    }
    assert!(f.check().is_err());
    let dep = providers::extract("package.json", &f.snapshot["package.json"])
        .unwrap()
        .remove(0);
    f.group.updates.push(Update {
        dep,
        next: "1.1.1".into(),
    });
    let mut grant = serde_json::to_value(&f.trusted[0]).unwrap();
    grant["file"] = "package.json".into();
    f.trusted.push(serde_json::from_value(grant).unwrap());
    f.check().unwrap();
}

fn root_link(prefix: &str, section: &str, name: &str, version: &str) -> Fixture {
    let mut f = fixture(prefix);
    let edge = json!({ (name): version });
    change(f.snapshot.get_mut(&f.root).unwrap(), |root| {
        root[section] = edge.clone();
    });
    for files in [&mut f.snapshot, &mut f.candidates] {
        change(
            files
                .get_mut(&format!("{prefix}package-lock.json"))
                .unwrap(),
            |lock| {
                lock["packages"][""][section] = edge.clone();
            },
        );
    }
    f
}

#[test]
fn exact_root_to_member_dependency_preserves_leaf_consensus_and_link() {
    for prefix in ["", "backend/"] {
        let mut f = root_link(prefix, "dependencies", "api", "0.1.0");
        f.check().unwrap();
        f.group.updates.pop();
        f.trusted.pop();
        assert!(f.check().is_err());
    }
    for (section, name, version) in [
        ("devDependencies", "api", "0.1.2"),
        ("dependencies", "api", "0.1.1"),
        ("dependencies", "api", "^0.1.1"),
        ("dependencies", "api", "^0.1"),
        ("dependencies", "api", "workspace:*"),
        ("dependencies", "api", "file:api"),
        ("dependencies", "workspace-probe", "0.1.0"),
    ] {
        assert!(root_link("", section, name, version).check().is_err());
    }
    let mut f = root_link("", "dependencies", "api", "0.1.0");
    change(f.candidates.get_mut("package-lock.json").unwrap(), |lock| {
        lock["packages"][""]["dependencies"]["api"] = "0.1.1".into();
    });
    assert!(f.check().is_err());
}

#[test]
fn exact_local_edges_never_grant_registry_authority() {
    let mut f = root_link("", "dependencies", "api", "0.1.0");
    let dep = providers::extract("package.json", &f.snapshot["package.json"])
        .unwrap()
        .remove(0);
    f.group.updates.push(Update {
        dep,
        next: "0.1.1".into(),
    });
    f.trusted.push(Release::Npm {
        file: f.root.clone(),
        package: "api".into(),
        version: "0.1.1".into(),
        resolved: "https://registry.npmjs.org/api/-/api-0.1.1.tgz".into(),
        integrity: format!("sha512-{}==", "A".repeat(86)),
    });
    assert!(f.check().is_err());
}

#[test]
fn root_link_versions_must_fit_npm_safe_integers() {
    for (version, accepted) in [
        ("9007199254740991.0.0", true),
        ("9007199254740992.0.0", false),
    ] {
        let mut f = root_link("", "dependencies", "api", version);
        change(f.snapshot.get_mut("api/package.json").unwrap(), |api| {
            api["version"] = version.into();
        });
        for files in [&mut f.snapshot, &mut f.candidates] {
            change(files.get_mut("package-lock.json").unwrap(), |lock| {
                lock["packages"]["api"]["version"] = version.into();
            });
        }
        assert_eq!(f.check().is_ok(), accepted);
    }
}

fn sibling(f: &mut Fixture, from: &str, section: &str, to: &str, version: &str) {
    change(
        f.snapshot.get_mut(&format!("{from}/package.json")).unwrap(),
        |user| {
            user[section][to] = version.into();
        },
    );
    for files in [&mut f.snapshot, &mut f.candidates] {
        change(files.get_mut("package-lock.json").unwrap(), |lock| {
            lock["packages"][from][section][to] = version.into();
        });
    }
}

#[test]
fn member_links_are_exact_in_either_order_and_never_rewritten() {
    for (from, to) in [("api", "web"), ("web", "api")] {
        let mut f = root_link("", "dependencies", "api", "0.1.0");
        sibling(&mut f, from, "dependencies", to, "0.1.0");
        f.check().unwrap();
        change(f.candidates.get_mut("package-lock.json").unwrap(), |lock| {
            lock["packages"][from]["dependencies"][to] = "0.1.1".into();
        });
        assert!(f.check().is_err());
    }
}

#[test]
fn unchanged_caret_links_require_the_installed_member_as_the_floor() {
    for section in ["dependencies", "devDependencies"] {
        let mut f = root_link("", section, "api", "^0.1.0");
        sibling(&mut f, "api", section, "web", "^0.1.0");
        f.check().unwrap();
        change(f.candidates.get_mut("package-lock.json").unwrap(), |doc| {
            doc["packages"]["api"][section]["web"] = "0.1.0".into()
        });
        assert!(f.check().is_err());
    }
    let mut f = root_link("", "dependencies", "api", "^0.1.0");
    change(f.snapshot.get_mut("api/package.json").unwrap(), |api| {
        api["version"] = "0.1.1".into()
    });
    for files in [&mut f.snapshot, &mut f.candidates] {
        change(files.get_mut("package-lock.json").unwrap(), |lock| {
            lock["packages"]["api"]["version"] = "0.1.1".into()
        });
    }
    // SemVer-compatible, but the declared lower bound is not identical.
    assert!(f.check().is_err());
    let mut f = fixture("");
    sibling(&mut f, "web", "dependencies", "api", "^0.1.0");
    sibling(&mut f, "api", "devDependencies", "web", "^0.1.0");
    assert!(f.check().is_err());
    let mut f = fixture("");
    sibling(&mut f, "api", "dependencies", "picocolors", "^1.1.0");
    assert!(f.check().is_err());
}

#[test]
fn changed_or_ambiguous_member_links_cannot_be_approved() {
    for (section, to, version) in [
        ("dependencies", "web", "0.1.1"),
        ("dependencies", "web", "^0.1.1"),
        ("dependencies", "web", "~0.1.0"),
        ("dependencies", "web", "file:../web"),
        ("devDependencies", "web", "0.1.1"),
        ("dependencies", "api", "0.1.0"),
        ("dependencies", "workspace-probe", "0.1.0"),
    ] {
        let mut f = fixture("");
        sibling(&mut f, "api", section, to, version);
        assert!(f.check().is_err());
    }
    let mut f = fixture("");
    sibling(&mut f, "api", "dependencies", "web", "0.1.0");
    sibling(&mut f, "web", "dependencies", "api", "0.1.0");
    assert!(f.check().is_err());
    let mut f = fixture("");
    sibling(&mut f, "api", "dependencies", "web", "0.1.0");
    change(
        f.snapshot.get_mut("web/package.json").unwrap(),
        |manifest| {
            manifest["version"] = "0.1.1".into();
        },
    );
    assert!(f.check().is_err());
}

#[test]
fn shared_consumers_and_chains_preserve_every_link_but_cycles_hold() {
    for second in ["api", "web"] {
        let mut f = fixture("");
        f.members.insert("ui/package.json".into());
        f.snapshot.insert(
            "ui/package.json".into(),
            json!({"name":"ui","version":"0.1.0","private":true}).to_string(),
        );
        change(f.snapshot.get_mut("package.json").unwrap(), |manifest| {
            manifest["workspaces"] = json!(["web", "api", "ui"]);
        });
        for files in [&mut f.snapshot, &mut f.candidates] {
            change(files.get_mut("package-lock.json").unwrap(), |lock| {
                let packages = &mut lock["packages"];
                packages[""]["workspaces"] = json!(["web", "api", "ui"]);
                packages["ui"] = json!({"version":"0.1.0"});
                packages["node_modules/ui"] = json!({"link":true,"resolved":"ui"});
            });
        }
        sibling(&mut f, "web", "dependencies", "api", "0.1.0");
        sibling(&mut f, "ui", "devDependencies", second, "0.1.0");
        f.check().unwrap();
        let lock = f.candidates["package-lock.json"].clone();
        change(f.candidates.get_mut("package-lock.json").unwrap(), |doc| {
            doc["packages"]["ui"]["devDependencies"][second] = "0.1.1".into();
        });
        assert!(f.check().is_err());
        f.candidates.insert("package-lock.json".into(), lock);
        sibling(&mut f, "api", "dependencies", "ui", "0.1.0");
        assert!(f.check().is_err());
    }
}

#[test]
fn complete_member_dag_uses_the_last_bit_and_rejects_a_back_edge() {
    let mut f = fixture("");
    let mut names = vec!["api".to_owned()];
    names.extend((1..127).map(|i| format!("m{i:03}")));
    names.push("web".into());
    let mut nodes = BTreeMap::new();
    for (i, name) in names.iter().enumerate().take(127) {
        let path = format!("{name}/package.json");
        let mut deps = json!({});
        for target in &names[i + 1..] {
            deps[target] = "0.1.0".into();
        }
        if name == "api" {
            change(f.snapshot.get_mut(&path).unwrap(), |doc| {
                doc["devDependencies"] = deps.clone()
            });
        } else {
            f.members.insert(path.clone());
            f.snapshot.insert(
                path,
                json!({"name":name,"version":"0.1.0","private":true,"devDependencies":deps})
                    .to_string(),
            );
        }
        nodes.insert(name, deps);
    }
    change(f.snapshot.get_mut("package.json").unwrap(), |manifest| {
        manifest["workspaces"] = json!(names);
    });
    for files in [&mut f.snapshot, &mut f.candidates] {
        change(files.get_mut("package-lock.json").unwrap(), |lock| {
            let packages = &mut lock["packages"];
            packages[""]["workspaces"] = json!(names);
            for (&name, deps) in &nodes {
                packages[name]["version"] = "0.1.0".into();
                packages[name]["devDependencies"] = deps.clone();
                packages[format!("node_modules/{name}")] = json!({"link":true,"resolved":name});
            }
        });
    }
    f.check().unwrap();
    sibling(&mut f, "web", "dependencies", "api", "0.1.0");
    assert!(f.check().is_err());
}

#[test]
fn development_links_preserve_their_own_roles_and_production_leaf_flags() {
    for (root, local) in [
        ("devDependencies", "dependencies"),
        ("dependencies", "devDependencies"),
        ("devDependencies", "devDependencies"),
    ] {
        let mut f = root_link("", root, "api", "0.1.0");
        sibling(&mut f, "api", local, "web", "0.1.0");
        f.check().unwrap();
        let lock = "package-lock.json";
        let original = f.candidates[lock].clone();
        change(f.candidates.get_mut(lock).unwrap(), |candidate| {
            let node = &mut candidate["packages"]["api"];
            let role = if local == "dependencies" {
                "devDependencies"
            } else {
                "dependencies"
            };
            node[local].as_object_mut().unwrap().remove("web");
            node[role]["web"] = "0.1.0".into();
        });
        assert!(f.check().is_err());
        f.candidates.insert(lock.into(), original);
        change(f.candidates.get_mut(lock).unwrap(), |candidate| {
            candidate["packages"]["node_modules/picocolors"]["dev"] = true.into();
        });
        assert!(f.check().is_err());
    }
}

#[test]
fn development_links_cannot_duplicate_an_edge_or_hide_a_cycle() {
    for (user, target) in [("api", "web"), ("web", "api")] {
        let mut f = fixture("");
        sibling(&mut f, "api", "dependencies", "web", "0.1.0");
        sibling(&mut f, user, "devDependencies", target, "0.1.0");
        assert!(f.check().is_err());
    }
    let mut f = root_link("", "dependencies", "api", "0.1.0");
    change(f.snapshot.get_mut("package.json").unwrap(), |root| {
        root["devDependencies"] = json!({"api":"0.1.0"});
    });
    for files in [&mut f.snapshot, &mut f.candidates] {
        change(files.get_mut("package-lock.json").unwrap(), |lock| {
            lock["packages"][""]["devDependencies"] = json!({"api":"0.1.0"});
        });
    }
    assert!(f.check().is_err());
}
