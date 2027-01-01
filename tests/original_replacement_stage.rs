//! The original declarations do not match any pinned literal replacement.
//! Keep their evidence separate from two fixed positive rename examples.
#[path = "support/ordinary_review_cli.rs"]
mod cli;
#[path = "support/original_current_profiles.rs"]
mod original;
use serde_json::{Value, json};

fn report(profile: &Value, declarations: Vec<Value>) -> Value {
    let request = json!({
        "schema":1,"profile":profile,"observed":{"basis":profile["basis"],
        "origin":"synthetic_finite","now":1_798_761_600,"declarations":declarations}
    });
    let report = cli::inspect("inspect-best-practices-replacement-stage", &request);
    assert_eq!(report["scope"], "pinned_literal_replacement_stage");
    assert_eq!(report["basis"], profile["basis"]);
    assert_eq!(
        report["literal_replacement_catalog_sha256"],
        "fb3828838bd89e61fa3e318bda8322a0fbe60e3fa2622529488987640ea1eee8"
    );
    for key in [
        "old_lock_graph_checked",
        "finite_pinned_rule_scope_complete",
        "finite_source_literal_proposal_scope_complete",
    ] {
        assert_eq!(report[key], true, "{key}");
    }
    for key in [
        "ordinary_selection_verified",
        "actual_datasource_replacement_metadata_verified",
        "full_repository_plan",
        "artifact_complete",
        "executable",
    ] {
        assert_eq!(report[key], false, "{key}");
    }
    report
}

#[test]
fn the_twenty_original_exact_currents_have_no_literal_replacement() {
    let mut checked = 0;
    for project in original::profiles() {
        let declarations = project
            .currents
            .values()
            .map(|entry| entry.observation.clone())
            .collect();
        let r = report(&project.profile, declarations);
        for (current, row) in project.checked_rows(&r, "entry", "outside_ordinary_current_scope") {
            assert_eq!(
                row["entry"]["package_name"],
                current.observation["dep_name"]
            );
            assert_eq!(row["entry"]["current"], current.declared);
            assert_eq!(
                row["actual_locked_version"],
                current.observation["current_version"]
            );
            assert_eq!(row["status"], "no_pinned_replacement");
            assert_eq!(row["possible_literal_full_rule_indices"], json!([]));
            assert_eq!(row["replacement"], Value::Null);
            checked += 1;
        }
    }
    assert_eq!(checked, 20);
}

// The two ESLint controls in scripts/replacement_scope_oracle.py, with
// the exact inert text used by scripts/replacement_stage_native_oracle.py.
// Neither the original repository nor an on-disk lock is changed.
const VERSIONED: &str = r#"{"name": "synthetic-review", "version": "1.0.0", "dependencies": {"faker": "^5.0.0", "widget": "^1.0.0"}}"#;
const VERSIONED_LOCK: &str = r#"# synthetic replacement identity review
# yarn lockfile v1

faker@^5.0.0:
  version "5.0.0"
  resolved "https://registry.yarnpkg.com/faker/-/faker-5.0.0.tgz#1111111111111111111111111111111111111111"
  integrity sha512-AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8gISIjJCUmJygpKissLS4vMDEyMzQ1Njc4OTo7PD0+Pw==

widget@^1.0.0:
  version "1.0.0"
  resolved "https://registry.yarnpkg.com/widget/-/widget-1.0.0.tgz#1111111111111111111111111111111111111111"
  integrity sha512-AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8gISIjJCUmJygpKissLS4vMDEyMzQ1Njc4OTo7PD0+Pw==

"#;
const VERSIONLESS: &str = r#"{"name": "synthetic-review", "version": "1.0.0", "dependencies": {"framer-motion": "^11.11.12"}}"#;
const VERSIONLESS_LOCK: &str = r#"# synthetic replacement identity review
# yarn lockfile v1

framer-motion@^11.11.12:
  version "11.11.12"
  resolved "https://registry.yarnpkg.com/framer-motion/-/framer-motion-11.11.12.tgz#1111111111111111111111111111111111111111"
  integrity sha512-AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8gISIjJCUmJygpKissLS4vMDEyMzQ1Njc4OTo7PD0+Pw==

"#;

#[test]
fn an_explicit_version_and_a_name_only_rename_keep_different_declarations() {
    let mut profile = original::profiles()
        .into_iter()
        .find(|p| p.profile["basis"]["lock_path"] == "yarn.lock")
        .unwrap()
        .profile;
    for (manifest, lock, name, target, version, value) in [
        (
            VERSIONED,
            VERSIONED_LOCK,
            "faker",
            "@faker-js/faker",
            Some("5.5.3"),
            "^5.5.3",
        ),
        (
            VERSIONLESS,
            VERSIONLESS_LOCK,
            "framer-motion",
            "motion",
            None,
            "^11.11.12",
        ),
    ] {
        profile["manifest"] = manifest.into();
        profile["lock"] = lock.into();
        profile["basis"]["manifest_sha256"] = cli::sha(manifest).into();
        profile["basis"]["lock_sha256"] = cli::sha(lock).into();
        let package: Value = serde_json::from_str(manifest).unwrap();
        let dependencies = package["dependencies"].as_object().unwrap();
        let declarations = dependencies
            .iter()
            .map(|(dep, declared)| {
                json!({
                    "dep_type":"dependencies","dep_name":dep,
                    "current_version":declared.as_str().unwrap().strip_prefix('^').unwrap(),
                    "source":{"status":"observed","url":null}
                })
            })
            .collect();
        let result = report(&profile, declarations);
        let rows = result["declarations"].as_array().unwrap();
        assert_eq!(rows.len(), dependencies.len());
        let mut seen = 0;
        for row in rows {
            if row["entry"]["dep_name"] != name {
                assert_eq!(row["entry"]["dep_name"], "widget");
                assert_eq!(row["status"], "no_pinned_replacement");
                continue;
            }
            seen += 1;
            assert_eq!(row["entry"]["current"], dependencies[name]);
            assert_eq!(row["status"], "pinned_replacement_reviewed");
            let projection = &row["replacement"];
            assert_eq!(projection["selection"]["name"], target);
            assert_eq!(projection["selection"]["version"], json!(version));
            assert_eq!(projection["declared_value"], value);
            assert_eq!(projection["source_approach"], "replace");
            assert_eq!(projection["source_lookup_proposal"], true);
            assert_eq!(projection["source_visible_after_destination_check"], true);
            assert_eq!(
                projection["bounded_source_branch_name"],
                format!("renovate/{name}-replacement")
            );
            assert_eq!(projection["executable"], false);
        }
        assert_eq!(seen, 1);
    }
}
