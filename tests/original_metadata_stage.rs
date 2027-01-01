//! Raw timestamps run before stable candidate filtering. These are the
//! fixed lookup scenarios in scripts/original_metadata_stage_oracle.py,
//! not assertions about a live registry or present-day abandonment.
#[path = "support/ordinary_review_cli.rs"]
mod cli;
#[path = "support/original_current_profiles.rs"]
mod original;
use original::Current;
use serde_json::{Value, json};

const NOW: u64 = 1_798_761_600_000;
const YEAR: u64 = 31_557_600_000;
const OLD: u64 = NOW - YEAR - 1;
const RECENT: u64 = NOW - 10_000;
const EPOCH: u64 = 946_684_800_000;
const TOMORROW: u64 = NOW + 86_400_000;
const NEWER: &str = "another_raw_timestamp_newer";
const MISSING: &str = "highest_timestamp_invalid_or_missing";

// Expected timestamps and skip decisions from the fixed source comparison.
const SCENARIOS: [(&str, Option<u64>, Option<&str>); 12] = [
    ("threshold_equal", Some(NOW - YEAR), None),
    ("threshold_older_one", Some(OLD), None),
    ("threshold_younger_one", Some(NOW - YEAR + 1), None),
    ("lower_newer", None, Some(NEWER)),
    ("invalid_label_newer", None, Some(NEWER)),
    ("provided_old_fallback", Some(OLD - 100), Some(NEWER)),
    (
        "deprecated_highest_provided_recent",
        Some(RECENT),
        Some("highest_deprecated"),
    ),
    ("duplicate_first_old", None, Some(NEWER)),
    ("duplicate_first_recent", Some(RECENT), None),
    ("invalid_old_boundary", Some(OLD), Some(MISSING)),
    ("invalid_future_boundary", None, Some(MISSING)),
    ("raw_highest_beyond_stable_candidates", Some(RECENT), None),
];

fn sample(current: &Current, scenario: &str) -> Value {
    let mut observed = current.observation.clone();
    let version = observed["current_version"].as_str().unwrap();
    let release = |v: &str, t: u64| json!({"version":v,"timestamp_ms":t,"deprecated":false});
    let mut provided = None;
    let rows = match scenario {
        "threshold_equal" => vec![release(version, NOW - YEAR)],
        "threshold_older_one" => vec![release(version, OLD)],
        "threshold_younger_one" => vec![release(version, NOW - YEAR + 1)],
        "provided_old_fallback" | "lower_newer" | "invalid_label_newer" => {
            if scenario == "provided_old_fallback" {
                provided = Some(OLD - 100);
            }
            let other = if scenario == "invalid_label_newer" {
                "invalid-version"
            } else {
                "0.0.0"
            };
            vec![release(other, RECENT), release(version, OLD)]
        }
        "deprecated_highest_provided_recent" => {
            provided = Some(RECENT);
            vec![json!({"version":version,"timestamp_ms":OLD,"deprecated":true})]
        }
        "duplicate_first_old" => vec![release(version, OLD), release(version, RECENT)],
        "duplicate_first_recent" => vec![release(version, RECENT), release(version, OLD)],
        "invalid_old_boundary" => {
            provided = Some(OLD);
            vec![release(version, EPOCH)]
        }
        "invalid_future_boundary" => vec![release(version, TOMORROW)],
        "raw_highest_beyond_stable_candidates" => {
            let major = version.split('.').next().unwrap().parse::<u64>().unwrap() + 1;
            let suffix = if observed["dep_name"] == "@types/node" {
                ""
            } else {
                "-alpha.1"
            };
            vec![
                release(version, OLD),
                release(&format!("{major}.0.0{suffix}"), RECENT),
            ]
        }
        _ => unreachable!(),
    };
    observed["provided_most_recent_ms"] = json!(provided);
    observed["raw_releases"] = Value::Array(rows);
    observed
}

fn verify_identity(original: &Current, row: &Value) -> Option<u64> {
    let obs = &original.observation;
    let name = obs["dep_name"].as_str().unwrap();
    assert_eq!(
        row["key"]["dependency"],
        json!({
            "manager":"npm","datasource":"npm","file":"package.json",
            "name":name,"current":original.declared
        })
    );
    assert_eq!(row["actual_current_version"], obs["current_version"]);
    assert_eq!(row["status"], "finite_raw_metadata_complete");
    let threshold = (!name.starts_with("@types/")).then_some(YEAR);
    let versioning = if name == "@types/node" { "node" } else { "npm" };
    for policy in ["pre_lookup_policy", "post_source_policy"] {
        assert_eq!(row[policy]["supported"], true);
        assert_eq!(row[policy]["versioning"], versioning);
        assert_eq!(row[policy]["abandonment_threshold_ms"], json!(threshold));
    }
    threshold
}

fn verify_order(scenario: &str, input: &Value, decision: &Value) {
    let rows = input["raw_releases"].as_array().unwrap();
    let index = usize::from(matches!(
        scenario,
        "lower_newer"
            | "invalid_label_newer"
            | "provided_old_fallback"
            | "raw_highest_beyond_stable_candidates"
    ));
    let newest = rows
        .iter()
        .filter_map(|r| r["timestamp_ms"].as_u64())
        .filter(|&t| EPOCH < t && t < TOMORROW)
        .max();
    assert_eq!(decision["raw_release_count"], rows.len());
    assert_eq!(decision["raw_highest_index"], index);
    assert_eq!(decision["raw_highest_version"], rows[index]["version"]);
    assert_eq!(decision["greatest_valid_raw_timestamp_ms"], json!(newest));
    assert_eq!(
        decision["supplied_most_recent_ms"],
        input["provided_most_recent_ms"]
    );
}

#[test]
fn two_original_profiles_reproduce_the_fixed_raw_timestamp_and_abandonment_table() {
    let mut totals = [0; 5];
    for project in original::profiles() {
        for (scenario, timestamp, skip) in SCENARIOS {
            let declarations: Vec<_> = project
                .currents
                .values()
                .map(|v| sample(v, scenario))
                .collect();
            let request = json!({
                "schema":1,"profile":project.profile,
                "observed":{"basis":project.profile["basis"],"origin":"synthetic_finite",
                    "now_ms":NOW,"declarations":declarations}
            });
            let result = cli::inspect("inspect-best-practices-metadata-stage", &request);
            assert_eq!(result["scope"], "original_npm_raw_metadata_stage");
            assert_eq!(result["now_ms"], NOW);
            assert_eq!(result["finite_raw_metadata_scope_complete"], true);
            for field in [
                "actual_release_history_verified",
                "registry_availability_verified",
                "candidate_selection_verified",
                "dashboard_write",
            ] {
                assert_eq!(result[field], false, "{field}");
            }

            for (original, row) in
                project.checked_rows(&result, "key", "outside_original_metadata_scope")
            {
                let age = verify_identity(original, row);
                let input = sample(original, scenario);
                let decision = &row["decision"];
                verify_order(scenario, &input, decision);
                let origin = if skip.is_none() {
                    "derived_highest_release"
                } else if timestamp.is_some() {
                    "provided_retained"
                } else {
                    "missing"
                };
                let abandoned = age
                    .zip(timestamp)
                    .map(|(duration, latest)| latest + duration < NOW);
                assert_eq!(decision["timestamp_origin"], origin, "{scenario}");
                assert_eq!(decision["derivation_skip"], json!(skip), "{scenario}");
                assert_eq!(decision["most_recent_ms"], json!(timestamp), "{scenario}");
                assert_eq!(decision["is_abandoned"], json!(abandoned), "{scenario}");
                assert_eq!(decision["future_timestamp"], false);
                assert_eq!(decision["executable"], false);
                totals[0] += 1;
                totals[1] += usize::from(timestamp.is_some());
                totals[match abandoned {
                    Some(true) => 2,
                    Some(false) => 3,
                    None => 4,
                }] += 1;
            }
        }
    }
    assert_eq!(totals, [240, 160, 51, 85, 104]);
}
