use renovo::registry::julia_review::{Request, inspect};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const BASE: &str = "1111111111111111111111111111111111111111";
const ID: &str = "12345678-9abc-4000-8000-123456789abc";
const NOW: u64 = 1_798_761_600;
fn digest(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn seal(q: &mut Value) {
    for field in ["info", "versions"] {
        q[field]["sha256"] = json!(digest(q[field]["body"].as_str().unwrap()));
    }
    q["trusted"]["files_sha256"] = json!(digest(&q["files"].to_string()));
    let roster = ["info", "versions"].map(|f| {
        ["package", "endpoint", "status", "observed_at", "sha256"].map(|k| q[f][k].clone())
    });
    q["trusted"]["observations_sha256"] = json!(digest(&serde_json::to_string(&roster).unwrap()));
}
fn request(rows: Value) -> Value {
    let package = format!("Widget={ID}");
    let root = "https://juliaregistries.github.io/GeneralMetadata.jl/api/Widget";
    let mut q = json!({"schema":1,"base":BASE,"file":"Project.toml","files":{"Project.toml":format!("[deps]\nWidget=\"{ID}\"\n[compat]\nWidget=\"= 1.2.3\"\njulia=\"1.12\"\n"),"README.md":"untouched\n"},
 "info":{"base":BASE,"package":package,"endpoint":format!("{root}/info.json"),"status":200,"observed_at":NOW,"body":json!({"uuid":ID.to_uppercase(),"repo":"https://example.invalid/source","subdir":"src"}).to_string()},
 "versions":{"base":BASE,"package":package,"endpoint":format!("{root}/versions.json"),"status":200,"observed_at":NOW,"body":rows.to_string()},
 "trusted":{"base":BASE,"package":package,"now":NOW,"max_response_age_seconds":60,"minimum_release_age_seconds":90,"minimum_release_age_buffer_seconds":10,"timestamp_required":true,"ignore_deprecated":true}});
    seal(&mut q);
    q
}
fn run(q: Value) -> Result<Value, String> {
    let request: Request = serde_json::from_value(q).map_err(|e| e.to_string())?;
    serde_json::to_value(inspect(request)?).map_err(|e| e.to_string())
}
#[test]
fn exact_source_identity_deprecation_age_and_manifest_preservation() -> Result<(), String> {
    let q = request(
        json!({"1.2.3":{"registered":"2026-12-01T00:00:00Z"},"1.2.4":{"registered":"2026-12-31T23:58:20Z","yanked":"yes"},"1.2.5":{"registered":"2026-12-31T23:58:21Z"},"1.3.0":{"registered":"2026-12-31T23:58:20.000Z"},"2.0.0":{"registered":"2026-12-31T23:58:19Z"}}),
    );
    let r = run(q.clone())?;
    assert_eq!(r["package_name"], format!("Widget={ID}"));
    assert_eq!(r["current_value"], "= 1.2.3");
    assert_eq!(r["projection_complete"], true);
    assert_eq!(r["executable"], false);
    assert_eq!(r["artifact_complete"], false);
    assert_eq!(r["rows"][1]["status"], "deprecated");
    assert_eq!(r["rows"][2]["status"], "release_too_young");
    assert_eq!(r["rows"][3]["published_at"], NOW - 100);
    assert_eq!(r["candidates"].as_array().unwrap().len(), 2);
    for (i, v) in ["1.3.0", "2.0.0"].into_iter().enumerate() {
        let expected = q["files"]["Project.toml"]
            .as_str()
            .unwrap()
            .replace("= 1.2.3", &format!("= {v}"));
        assert_eq!(r["candidates"][i]["manifest"], expected);
        assert_eq!(r["candidates"][i]["manifest_sha256"], digest(&expected));
    }
    Ok(())
}
#[test]
fn missing_current_deprecated_state_and_stale_or_unknown_releases_are_separate()
-> Result<(), String> {
    let mut q = request(json!({"1.2.4":{"registered":"2026-12-31T23:58:20Z","yanked":"yes"}}));
    let r = run(q.clone())?;
    assert_eq!(r["current_release_present"], false);
    assert_eq!(r["candidates"].as_array().unwrap().len(), 1);
    q["info"]["observed_at"] = json!(NOW - 61);
    seal(&mut q);
    let r = run(q)?;
    assert_eq!(r["projection_complete"], false);
    assert_eq!(r["candidates"], json!([]));
    let q = request(json!({"1.2.3":{},"1.2.4":{}}));
    let r = run(q.clone())?;
    assert_eq!(r["projection_complete"], false);
    assert_eq!(r["rows"][1]["status"], "missing_timestamp");
    let mut q = q;
    q["trusted"]["timestamp_required"] = json!(false);
    let r = run(q)?;
    assert_eq!(r["projection_complete"], true);
    assert_eq!(r["candidates"].as_array().unwrap().len(), 1);
    Ok(())
}
#[test]
fn reviewed_uuid_and_complete_receipt_roster_hold_ambiguity_and_no_new_authority() {
    let original = request(json!({"1.2.3":{},"1.2.4":{"registered":"2026-12-31T23:58:20Z"}}));
    for name in [
        "Manifest-v1.12.toml",
        "app/JuliaProject.toml",
        "project.toml",
        "README.md.",
        "x/file",
        "X/other",
    ] {
        let mut q = original.clone();
        if name == "X/other" {
            q["files"]["x/file"] = json!("x");
        }
        if name == "x/file" {
            q["files"]["x"] = json!("x");
        }
        q["files"][name] = json!("x");
        seal(&mut q);
        assert!(run(q).is_err(), "{name}");
    }
    let mut q = original.clone();
    q["info"]["body"] = json!(json!({"uuid":"12345678-9abc-4000-8000-123456789abb"}).to_string());
    seal(&mut q);
    assert!(run(q).is_err());
    let mut q = original.clone();
    q["versions"]["endpoint"] = json!("https://example.invalid/versions.json");
    seal(&mut q);
    assert!(run(q).is_err());
    let mut q = original;
    q["trusted"]["observations_sha256"] = json!("false");
    assert!(run(q).is_err());
}
