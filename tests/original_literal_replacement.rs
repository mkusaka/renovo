//! The standalone npm replacement inventory and in-memory manifest preview.
//! These use the raw profiles from scripts/public_replacements_oracle.py and
//! the fourteen inert inputs from scripts/npm_replacement_preview_oracle.py.
#[path = "support/ordinary_review_cli.rs"]
mod cli;

use serde_json::{Value, json};

const FIXED: &[u8] = include_bytes!("support/original_complete_tree_cases.json");
const BASE: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const DEFAULT: &str = r#"{"extends": ["config:best-practices"]}"#;
const BUMP: &str = r#"{"extends": ["config:best-practices"], "rangeStrategy": "bump"}"#;
const ALIAS: &str = r#"{"extends": ["config:best-practices"], "replacementApproach": "alias"}"#;

// The two pinned public presets have the same literal npm catalog even
// though their resolved grouping and range policies differ.
fn inputs() -> (Value, String) {
    assert_eq!(
        cli::sha(FIXED),
        "4f72665824c4bf9e4e8e48d26111c7bf287465559c50997bb408dd764243b0f9"
    );
    let fixed: Value = serde_json::from_slice(FIXED).unwrap();
    let catalogs: Vec<_> = fixed["projects"]
        .as_object()
        .unwrap()
        .values()
        .map(|project| {
            let rules: Vec<Value> =
                serde_json::from_str(project["profile"]["rules"].as_str().unwrap()).unwrap();
            let rows: Vec<_> = rules
                .iter()
                .filter(|r| {
                    r["matchDatasources"] == json!(["npm"]) && r["replacementName"].is_string()
                })
                .map(|r| {
                    json!({"current": r["matchCurrentVersion"], "names":r["matchPackageNames"],
                           "replacement":r["replacementName"],"version":r["replacementVersion"]})
                })
                .collect();
            assert_eq!(rows.len(), 136);
            json!({"rules": rows, "schema": 1}).to_string()
        })
        .collect();
    assert_eq!(catalogs.len(), 2);
    assert_eq!(catalogs[0], catalogs[1]);
    assert_eq!(
        cli::sha(&catalogs[0]),
        "fb3828838bd89e61fa3e318bda8322a0fbe60e3fa2622529488987640ea1eee8"
    );
    (fixed, catalogs[0].clone())
}

fn request(catalog: &str, config: &str, manifest: &str, observations: &[Value]) -> Value {
    json!({"schema":1,"base":BASE,"catalog":catalog,
        "profile":{"base":BASE,"config":config,"config_sha256":cli::sha(config),
                  "manifest":manifest,"manifest_sha256":cli::sha(manifest)},
        "observed":{"base":BASE,"declarations":observations}})
}

fn check_inventory(q: &Value, expected: &[Value]) {
    let r = cli::inspect("inspect-best-practices-replacements", q);
    assert_eq!(
        r,
        json!({"schema":1,"expected_base":BASE,"full_config_supported":false,
        "checked":expected.len(),"catalog_rules":136,"unmatchable_catalog_names":1,
        "decisions":expected,"executable":false})
    );
}

#[test]
fn stable_floors_from_both_original_manifests_have_no_literal_rename() {
    // This command takes declared floors, not the separately checked lock
    // observations in original_replacement_stage. Exclude wildcard peers.
    let (fixed, catalog) = inputs();
    for (name, count) in [("eslint-plugin-with-tsc-error", 14), ("pi-speed-mode", 5)] {
        let p = &fixed["projects"][name]["profile"];
        let manifest = p["manifest"].as_str().unwrap();
        let m: Value = serde_json::from_str(manifest).unwrap();
        let mut rows = Vec::new();
        for section in [
            "dependencies",
            "devDependencies",
            "optionalDependencies",
            "peerDependencies",
        ] {
            let Some(entries) = m[section].as_object() else {
                continue;
            };
            for (dep, raw) in entries {
                let current = raw.as_str().unwrap();
                if current == "*" {
                    assert_eq!(section, "peerDependencies");
                    continue;
                }
                let floor = current.trim_start_matches(['^', '~']);
                assert!(semver::Version::parse(floor).is_ok());
                rows.push(json!({"dep_type":section,"dep_name":dep,"package_name":dep,
                    "current":current,"current_version":floor}));
            }
        }
        assert_eq!(rows.len(), count);
        let q = request(&catalog, p["config"].as_str().unwrap(), manifest, &rows);
        check_inventory(
            &q,
            &vec![
                json!({"status":"no_pinned_replacement","ordinary_held":false,
            "replacement":null});
                count
            ],
        );
    }
}

#[derive(Clone, Copy)]
enum Expected {
    Preview(&'static str),
    Hold(&'static str),
}
use Expected::{Hold, Preview};

struct Example {
    id: &'static str,
    section: &'static str,
    name: &'static str,
    declared: &'static str,
    observed: &'static str,
    config: &'static str,
    expected: Expected,
}

const RUNTIME: Example = Example {
    id: "runtime-inrange",
    section: "dependencies",
    name: "faker",
    declared: "^5.0.0",
    observed: "5.4.0",
    config: DEFAULT,
    expected: Preview("^5.0.0"),
};
const MATERIAL: Example = Example {
    id: "dev-pin",
    section: "devDependencies",
    name: "@material-ui/core",
    declared: "^4.12.0",
    observed: "4.12.4",
    expected: Preview("^5.0.0"),
    ..RUNTIME
};
const EXISTING_ALIAS: Example = Example {
    id: "existing-alias-replace",
    name: "local-faker",
    declared: "npm:faker@^5.0.0",
    expected: Hold("held_existing_alias"),
    ..RUNTIME
};

const EXAMPLES: [Example; 14] = [
    RUNTIME,
    Example {
        id: "runtime-outside-tilde",
        declared: "~5.6.0",
        observed: "5.6.1",
        expected: Preview("~5.5.0"),
        ..RUNTIME
    },
    Example {
        id: "root-bump",
        config: BUMP,
        expected: Preview("^5.5.3"),
        ..RUNTIME
    },
    MATERIAL,
    Example {
        id: "alias-approach",
        config: ALIAS,
        ..RUNTIME
    },
    EXISTING_ALIAS,
    Example {
        id: "existing-alias-alias",
        config: ALIAS,
        ..EXISTING_ALIAS
    },
    Example {
        id: "self-alias",
        name: "faker",
        ..EXISTING_ALIAS
    },
    Example {
        id: "destination-collision",
        expected: Hold("held_collision"),
        ..RUNTIME
    },
    Example {
        id: "versionless",
        name: "framer-motion",
        declared: "^11.11.12",
        observed: "11.12.0",
        expected: Hold("held_missing_version"),
        ..RUNTIME
    },
    Example {
        id: "exact-selector-range",
        name: "xlsx",
        declared: "^0.18.0",
        observed: "0.18.8",
        expected: Preview("^0.20.3"),
        ..RUNTIME
    },
    Example {
        id: "peer-widen",
        section: "peerDependencies",
        expected: Hold("held_unsupported_range"),
        ..MATERIAL
    },
    Example {
        id: "metadata",
        expected: Hold("held_unsupported_manifest"),
        ..RUNTIME
    },
    Example {
        id: "crlf",
        config: BUMP,
        expected: Preview("^5.5.3"),
        ..RUNTIME
    },
];

impl Example {
    fn manifest(&self, name: &str, requirement: &str) -> String {
        // Match the reference's two-space indentation and property order.
        // The lint field is literal text and is never evaluated.
        let mut text = format!(
            "{{\n  \"name\": \"project\",\n  \"{}\": {{\n    \"{name}\": \"{requirement}\"",
            self.section
        );
        if self.id == "destination-collision" {
            text.push_str(",\n    \"@faker-js/faker\": \"1.0.0\"");
        }
        text.push_str("\n  },\n  \"scripts\": {\n    \"lint\": \"check\"\n  }");
        if self.id == "metadata" {
            text.push_str(",\n  \"dependenciesMeta\": {\n    \"faker\": {\n      \"built\": false\n    }\n  }");
        }
        text.push_str("\n}\n");
        if self.id == "crlf" {
            text.replace('\n', "\r\n")
        } else {
            text
        }
    }

    fn check(&self, catalog: &str) {
        let (package, current) = if let Some(alias) = self.declared.strip_prefix("npm:") {
            alias.rsplit_once('@').unwrap()
        } else {
            (self.name, self.declared)
        };
        let (rule, destination, version) = match package {
            "faker" => (21, "@faker-js/faker", Some("5.5.3")),
            "framer-motion" => (76, "motion", None),
            "@material-ui/core" => (84, "@mui/material", Some("5.0.0")),
            // The literal rule selects 0.18.5 in the declared range, even
            // though the separate observed release is 0.18.8.
            "xlsx" => (134, "@e965/xlsx", Some("0.20.3")),
            _ => unreachable!(),
        };
        let manifest = self.manifest(self.name, self.declared);
        let q = request(
            catalog,
            self.config,
            &manifest,
            &[json!({"dep_type":self.section,
            "dep_name":self.name,"package_name":package,"current":current,"current_version":self.observed})],
        );
        let status = if version.is_none() {
            "replacement_version_unspecified"
        } else {
            "replacement_conflict"
        };
        check_inventory(
            &q,
            &[json!({"status":status,"ordinary_held":true,
            "replacement":{"name":destination,"version":version,"matched_rules":[rule]}})],
        );

        let (outcome, candidate) = match self.expected {
            Preview(declared) => {
                let (approach, text) = if self.config == ALIAS {
                    (
                        "alias",
                        self.manifest(self.name, "npm:@faker-js/faker@^5.0.0"),
                    )
                } else {
                    ("replace", self.manifest(destination, declared))
                };
                (
                    "preview",
                    json!({"replacement_name":destination,"replacement_version":version.unwrap(),
                    "approach":approach,"declared_value":declared,"manifest":text,
                    "manifest_sha256":cli::sha(&text)}),
                )
            }
            Hold(reason) => (reason, Value::Null),
        };
        let actual = cli::inspect("preview-best-practices-replacement-manifest", &q);
        assert_eq!(
            actual,
            json!({"schema":1,"full_config_supported":false,"expected_base":BASE,
            "original_manifest_sha256":cli::sha(&manifest),"outcome":outcome,"ordinary_held":true,
            "candidate":candidate,"artifact_complete":false,"executable":false}),
            "{}",
            self.id
        );
    }
}

#[test]
fn versioned_replacements_match_the_literal_candidate_bytes() {
    let (_, catalog) = inputs();
    let mut checked = 0;
    for example in EXAMPLES {
        if matches!(example.expected, Preview(_)) {
            example.check(&catalog);
            checked += 1;
        }
    }
    assert_eq!(checked, 7);
}

#[test]
fn ordinary_unsupported_replacements_have_no_candidate_manifest() {
    let (_, catalog) = inputs();
    let mut checked = 0;
    for example in EXAMPLES {
        if matches!(example.expected, Hold(_)) {
            example.check(&catalog);
            checked += 1;
        }
    }
    assert_eq!(checked, 7);
}
