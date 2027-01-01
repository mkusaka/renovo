//! Root declarations only. The pinned common-current roster is a source
//! for observed package identity, not release history or newer versions.
use super::cli::sha;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

const ORIGINAL: &[u8] = include_bytes!("original_complete_tree_cases.json");
const SOURCES: &[u8] =
    include_bytes!("../../fixtures/best-practices-audit/public-npm-current-sources.reference.json");

pub struct Current {
    pub declared: String,
    pub observation: Value,
}

pub struct Original {
    pub profile: Value,
    pub currents: BTreeMap<(String, String), Current>,
    peers: BTreeSet<String>,
    engines: Value,
}

pub fn profiles() -> Vec<Original> {
    assert_eq!(
        sha(ORIGINAL),
        "4f72665824c4bf9e4e8e48d26111c7bf287465559c50997bb408dd764243b0f9"
    );
    assert_eq!(
        sha(SOURCES),
        "de1a578ebf268a2d1941b1701dd20c40969b04ae986e0ef56f7edc4c806a0231"
    );
    let fixed: Value = serde_json::from_slice(ORIGINAL).unwrap();
    let sources: Value = serde_json::from_slice(SOURCES).unwrap();
    let mut roster = BTreeSet::new();
    for row in sources["rows"].as_array().unwrap() {
        assert_eq!(row["status"], "observed");
        assert!(roster.insert((
            row["name"].as_str().unwrap(),
            row["version"].as_str().unwrap()
        )));
    }
    assert_eq!(roster.len(), 20);

    let mut result = Vec::new();
    for (project, expected) in [("eslint-plugin-with-tsc-error", 14), ("pi-speed-mode", 6)] {
        let snapshot = &fixed["projects"][project];
        let mut profile = snapshot["profile"].clone();
        profile["recommended_groups"] = fixed["recommended_groups"].clone();
        let manifest: Value = serde_json::from_str(profile["manifest"].as_str().unwrap()).unwrap();
        let common = &snapshot["cases"][0];
        assert_eq!(common["name"], "common_currents");
        assert_eq!(common["observed"]["basis"], profile["basis"]);
        let mut currents = BTreeMap::new();
        for row in common["observed"]["responses"].as_array().unwrap() {
            if row["key"]["datasource"] != "npm" {
                continue;
            }
            let name = row["key"]["package_name"].as_str().unwrap();
            let raw = &row["response"]["response"];
            let [only] = raw["raw_releases"].as_array().unwrap().as_slice() else {
                panic!("not an exact current: {name}")
            };
            let locked = only["version"].as_str().unwrap();
            assert_eq!(raw["latest"]["version"], locked);
            assert!(roster.remove(&(name, locked)));
            assert_eq!(row["source"]["status"], "observed");
            assert!(row["source"]["url"].is_string());
            let (section, declared) = if let Some(pin) = manifest["dependencies"][name].as_str() {
                ("dependencies", pin)
            } else if let Some(pin) = manifest["devDependencies"][name].as_str() {
                ("devDependencies", pin)
            } else {
                let (manager, pin) = manifest["packageManager"]
                    .as_str()
                    .unwrap()
                    .split_once('@')
                    .unwrap();
                assert_eq!((manager, pin), (name, locked));
                ("packageManager", pin)
            };
            let observation = json!({"dep_type":section,"dep_name":name,"current_version":locked,"source":row["source"]});
            let current = Current {
                declared: declared.to_owned(),
                observation,
            };
            assert!(
                currents
                    .insert((section.to_owned(), name.to_owned()), current)
                    .is_none()
            );
        }
        assert_eq!(currents.len(), expected);
        let peers = manifest["peerDependencies"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        let engines = if project == "pi-speed-mode" {
            json!(["node"])
        } else {
            json!([])
        };
        result.push(Original {
            profile,
            currents,
            peers,
            engines,
        });
    }
    assert!(roster.is_empty());
    result
}

impl Original {
    pub fn checked_rows<'a>(
        &'a self,
        report: &'a Value,
        key: &str,
        outside: &str,
    ) -> Vec<(&'a Current, &'a Value)> {
        assert_eq!(report["basis"], self.profile["basis"]);
        assert_eq!(report["origin"], "synthetic_finite");
        assert_eq!(report["old_lock_graph_checked"], true);
        assert_eq!(report["outside_engine_keys"], self.engines);
        for flag in [
            "artifact_complete",
            "executable",
            "full_config_supported",
            "full_repository_plan",
        ] {
            assert_eq!(report[flag], false, "{flag}");
        }
        let mut peers = self.peers.clone();
        let mut names = BTreeSet::new();
        let mut checked = Vec::new();
        for row in report["declarations"].as_array().unwrap() {
            let section = row[key]["dep_type"].as_str().unwrap();
            let name = row[key]["dep_name"].as_str().unwrap();
            if section == "peerDependencies" {
                assert!(peers.remove(name));
                assert_eq!(row["status"], outside);
                continue;
            }
            assert!(names.insert((section, name)));
            let original = &self.currents[&(section.to_owned(), name.to_owned())];
            assert_eq!(row["source_status"], "observed_present");
            assert_eq!(row["source_url"], original.observation["source"]["url"]);
            checked.push((original, row));
        }
        assert!(peers.is_empty());
        assert_eq!(checked.len(), self.currents.len());
        checked
    }
}
