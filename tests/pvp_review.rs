//! Positive fixed-source Hackage/PVP projections, not a Cabal resolver.
#[path = "support/ordinary_review_cli.rs"]
mod cli;

use cli::{inspect, sha};
use serde_json::{Value, json};

const SOURCE: &[u8] = include_bytes!("../fixtures/pvp-cabal-source-observations.json");
const FILE: &str = "sample.cabal";
const NOW: u64 = 1_798_761_600;
const BASE: &str = "1111111111111111111111111111111111111111";
const DEFAULT: &str = ">=1.2 && <1.3";

// Inputs from scripts/pvp_cabal_reference.py. Only these 18 of 30
// profiles have one bounded requirement and auto/widen semantics.
// Preserve the original distinction between unpreferred and deprecated.
fn sample(index: usize) -> (&'static str, Value) {
    let full = || {
        json!({
            "1.2":"normal","1.2.0":"normal","1.2.1":"normal","1.2.1.1":"normal",
            "1.2.9":"normal","1.3.0":"normal","1.10.0":"normal","2.0.0.0":"normal"
        })
    };
    match index {
        0 | 21 => (DEFAULT, full()),
        1 => ("<1.3 && >=1.2", full()),
        2 => (">=1.2&&<1.3", full()),
        3 => (">=1.2.0 && <1.3", full()),
        4 => (">=1.2 && <1.2.5", full()),
        5 => (DEFAULT, json!({"1.3.0":"normal","1.10.0":"normal"})),
        6 => (DEFAULT, json!({"1.0.0":"normal","1.1.1":"normal"})),
        7 => (DEFAULT, json!({})),
        8 | 9 => (
            DEFAULT,
            json!({
                "1.2.2": if index == 8 { "normal" } else { "deprecated" },
                "1.3.0":"deprecated","1.4.0":"unpreferred"
            }),
        ),
        10 => (DEFAULT, json!({"1.2.2":"normal","1.3.0":"deprecated"})),
        22 | 23 => (
            DEFAULT,
            json!({"1.2.1":"normal","1.2.9":"deprecated","1.3.1":"normal"}),
        ),
        24 => (">=1.1 && <1.2", json!({"1.1.0":"normal","1.10.0":"normal"})),
        25 => (
            ">=1.2.3 && <1.2.3.1",
            json!({"1.2.3":"normal","1.2.3.1":"normal","1.2.3.2":"normal"}),
        ),
        26 => (">=1.2 && <1.2.0", json!({"1.2":"normal","1.2.0":"normal"})),
        27 => (
            ">=1.2 && <2.0",
            json!({"1.2.1":"normal","1.3.0":"unpreferred"}),
        ),
        _ => unreachable!("not a reviewed single constraint"),
    }
}

fn request(index: usize, constraint: &str, catalog: &Value) -> Value {
    let manifest = format!(
        "cabal-version: 3.0\nname: sample\nversion: 0.1.0.0\nlibrary\n  build-depends: widget {constraint}\n"
    );
    let files = json!({"README.md":"unchanged\n",(FILE):manifest});
    let body = catalog.to_string();
    json!({
        "schema":1,"base":BASE,"file":FILE,"files":files,
        "metadata":{"base":BASE,"package":"widget","status":200,"observed_at":NOW,
            "endpoint":"https://hackage.haskell.org/package/widget.json",
            "body":body,"sha256":sha(&body)},
        "trusted":{"base":BASE,"package":"widget","observed_at":NOW,"now":NOW,
            "max_response_age_seconds":60,"minimum_release_age_seconds":0,
            "minimum_release_age_buffer_seconds":0,"timestamp_required":false,
            "files_sha256":sha(files.to_string()),"metadata_sha256":sha(&body),
            "range_strategy":if index == 21 {"widen"} else {"auto"},
            "ignore_deprecated":!matches!(index,10|23)}
    })
}

fn review(q: &Value) -> Value {
    let result = inspect("inspect-hackage-pvp", q);
    assert_eq!(result["files_sha256"], q["trusted"]["files_sha256"]);
    assert_eq!(result["metadata_sha256"], q["metadata"]["sha256"]);
    for field in [
        "executable",
        "artifact_complete",
        "full_config_supported",
        "release_timestamps_available",
    ] {
        assert_eq!(result[field], false, "{field}");
    }
    result
}

#[test]
fn literal_versions_and_widened_bounds_match_the_observed_lookup() {
    assert_eq!(
        sha(SOURCE),
        "82114ad528198aaa494758b2cadc2fd5684aa16b729414781be3847962ba684a"
    );
    let source: Value = serde_json::from_slice(SOURCE).unwrap();
    let reports = source["reports"].as_array().unwrap();
    assert_eq!(reports.len(), 30);
    let mut counts = (0, 0, 0);
    for i in (0..=10).chain(21..=27) {
        let [expected] = reports[i].as_array().unwrap().as_slice() else {
            panic!("sample {i}")
        };
        let (constraint, catalog) = sample(i);
        let q = request(i, constraint, &catalog);
        let r = review(&q);
        let status = match i {
            5 | 6 => "no_satisfying_current",
            7 => "empty_catalog",
            _ => "reviewed",
        };
        assert_eq!(r["projection_complete"], true);
        assert_eq!(r["outcome"], status);
        assert_eq!(r["package"], expected["dep"][1]);
        assert_eq!(r["current_value"], expected["dep"][2]);
        assert_eq!(r["current_version"], expected["current"]);
        assert_eq!(r["range_strategy"], expected["range"]);
        let rows = r["rows"].as_array().unwrap();
        assert_eq!(rows.len(), expected["releases"].as_array().unwrap().len());
        for row in rows {
            let v = row["version"].as_str().unwrap();
            assert_eq!(row["registry_status"], catalog[v]);
            assert_eq!(row["selected_current"], expected["current"] == v);
            assert!(expected["releases"].as_array().unwrap().contains(&json!([
                v,
                row["deprecated"],
                row["changelog"]
            ])));
        }
        let updates = expected["updates"].as_array().unwrap();
        let candidates = r["candidates"].as_array().unwrap();
        assert_eq!(candidates.len(), updates.len());
        for u in updates {
            let c = candidates.iter().find(|c| c["version"] == u[0]).unwrap();
            assert_eq!(c["new_value"], u[1]);
            assert_eq!(c["update_type"], u[2]);
            assert_eq!(u[3], false);
            let edited = q["files"][FILE]
                .as_str()
                .unwrap()
                .replace(constraint, u[1].as_str().unwrap());
            assert_eq!(c["manifest"], edited);
            assert_eq!(c["manifest_sha256"], sha(&edited));
        }
        counts.0 += 1;
        counts.1 += rows.len();
        counts.2 += candidates.len();
    }
    assert_eq!(counts, (18, 75, 15));
}

#[test]
fn response_freshness_and_missing_release_dates_are_distinct() {
    let (floor, catalog) = sample(0);
    let mut q = request(0, floor, &catalog);
    q["trusted"]["observed_at"] = json!(NOW - 61);
    q["metadata"]["observed_at"] = json!(NOW - 61);
    let old = review(&q);
    assert_eq!(old["outcome"], "stale_observation");
    assert_eq!(old["response_fresh"], false);
    assert_eq!(old["projection_complete"], false);
    assert_eq!(old["candidates"], json!([]));

    let mut q = request(0, floor, &catalog);
    q["trusted"]["minimum_release_age_seconds"] = json!(100);
    q["trusted"]["timestamp_required"] = json!(true);
    let held = review(&q);
    assert_eq!(held["outcome"], "missing_release_timestamps");
    assert_eq!(held["response_fresh"], true);
    assert_eq!(held["projection_complete"], false);
    assert_eq!(held["candidates"], json!([]));

    q["trusted"]["timestamp_required"] = json!(false);
    let optional = review(&q);
    assert_eq!(optional["projection_complete"], true);
    let [update] = optional["candidates"].as_array().unwrap().as_slice() else {
        panic!("expected the widened upper bound")
    };
    assert_eq!(update["new_value"], ">=1.2 && <2.1");
    let widened = review(&request(0, ">=1.2 && <2.1", &catalog));
    assert_eq!(widened["current_version"], "2.0.0.0");
    assert_eq!(widened["candidates"], json!([]));
}
