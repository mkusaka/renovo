use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::process::{Command, Output, Stdio};

const BASE: &str = "2222222222222222222222222222222222222222";
const NOW: u64 = 1_798_711_200;
const REGISTRY: &str = "https://conan.invalid/fixture/";
const PACKAGE: &str = "widget/1.2.3@alice/stable";
fn sha(raw: &str) -> String {
    format!("{:x}", Sha256::digest(raw.as_bytes()))
}
fn seal(req: &mut Value) {
    req["observation"]["sha256"] = json!(sha(req["observation"]["body"].as_str().unwrap()));
    let o = &req["observation"];
    let roster = json!([
        o["base"],
        o["package_name"],
        o["registry"],
        o["endpoint"],
        o["accept"],
        o["status"],
        o["observed_at"],
        o["sha256"]
    ]);
    req["trusted"]["observation_sha256"] = json!(sha(&roster.to_string()));
    req["trusted"]["files_sha256"] = json!(sha(&req["files"].to_string()));
}
fn fixture() -> Value {
    let mut req = json!({"schema":1,"base":BASE,"file":"conanfile.txt",
        "files":{"conanfile.txt":"# keep\r\n[requires]\r\n  widget/1.2.3@alice/stable  \r\n","README.md":"inert\n"},
        "observation":{"base":BASE,"package_name":PACKAGE,"registry":REGISTRY,"endpoint":format!("{REGISTRY}v2/conans/search?q=widget"),"accept":null,"status":200,"observed_at":NOW-50,"body":json!({"results":["widget/1.2.3@alice/stable","widget/1.3.0@alice/stable","widget/2.0.0@alice/stable","widget/99.0.0@alice/testing","widget/502.0.0@alice/stable"]}).to_string()},
        "trusted":{"base":BASE,"file":"conanfile.txt","package_name":PACKAGE,"registry":REGISTRY,"now":NOW,"max_response_age_seconds":50,"minimum_release_age_seconds":0,"minimum_release_age_buffer_seconds":90,"timestamp_required":false}});
    seal(&mut req);
    req
}
fn run(req: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg("inspect-conan-registry")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(req.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}
fn report(req: &Value) -> Value {
    let out = run(req);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    for k in ["full_config_supported", "artifact_complete", "executable"] {
        assert_eq!(r[k], false);
    }
    r
}
fn held(req: &Value) {
    let out = run(req);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        out.stderr,
        b"renovo: invalid reviewed Conan registry metadata\n"
    );
}
#[test]
fn exact_private_channel_receipt_and_manifest_preserve_literal_bytes() {
    let base = fixture();
    let r = report(&base);
    assert_eq!(r["package_name"], PACKAGE);
    assert_eq!(r["cache_key"], format!("getReleases:{REGISTRY}:{PACKAGE}"));
    assert_eq!(r["user_channel"], "alice/stable");
    assert_eq!(r["ignored_other_channels"], 1);
    assert_eq!(r["projection_complete"], true);
    assert_eq!(r["response_fresh"], true);
    assert_eq!(r["current_release_present"], true);
    assert_eq!(r["rows"][3]["status"], "major_increment_limit");
    let candidates = r["candidates"].as_array().unwrap();
    assert_eq!(candidates.len(), 2);
    for (c, version) in candidates.iter().zip(["1.3.0", "2.0.0"]) {
        assert_eq!(c["version"], version);
        assert_eq!(
            c["manifest"],
            base["files"]["conanfile.txt"]
                .as_str()
                .unwrap()
                .replace("1.2.3", version)
        );
        assert_eq!(c["manifest_sha256"], sha(c["manifest"].as_str().unwrap()));
    }
    let mut missing = base.clone();
    missing["observation"]["body"] = json!(r#"{"results":["widget/2.0.0@alice/stable"]}"#);
    seal(&mut missing);
    let r = report(&missing);
    assert_eq!(r["projection_complete"], false);
    assert_eq!(r["rows"][0]["status"], "missing_current_release");
    assert_eq!(r["candidates"], json!([]));
    let mut age = base.clone();
    age["trusted"]["minimum_release_age_seconds"] = json!(1);
    let r = report(&age);
    assert_eq!(r["effective_minimum_release_age_seconds"], 91);
    assert_eq!(r["projection_complete"], false);
    assert_eq!(r["rows"][1]["status"], "missing_timestamp");
    assert_eq!(r["candidates"], json!([]));
    let mut stale = base;
    stale["trusted"]["max_response_age_seconds"] = json!(49);
    let r = report(&stale);
    assert_eq!(r["response_fresh"], false);
    assert_eq!(r["rows"][0]["status"], "stale_observation");
    assert_eq!(r["candidates"], json!([]));
}
#[test]
fn canonical_center_and_private_rosters_reject_misdirected_or_hidden_inputs() {
    let base = fixture();
    for key in [
        "conan.lock",
        "nested/conanfile.py",
        "Conanfile.txt",
        "nested/remotes.json",
        "Readme.md",
    ] {
        let mut req = base.clone();
        req["files"][key] = json!("inert");
        seal(&mut req);
        held(&req);
    }
    for raw in [
        r#"{"results":["other/2.0.0@alice/stable"]}"#,
        r#"{"results":["widget/2.0.0"]}"#,
        r#"{"results":["widget/2.0.0@alice/stable","widget/2.0.0@alice/stable"]}"#,
        r#"{"results":["widget/2.0.0@alice/stable"],"results":["widget/3.0.0@alice/stable"]}"#,
    ] {
        let mut req = base.clone();
        req["observation"]["body"] = json!(raw);
        seal(&mut req);
        held(&req);
    }
    let mut wrong = base.clone();
    wrong["observation"]["endpoint"] = json!("https://other.invalid/v2/conans/search?q=widget");
    seal(&mut wrong);
    held(&wrong);
    let mut center = base;
    center["files"]["conanfile.txt"] = json!("[requires]\nwidget/1.2.3\n");
    let registry = "https://center2.conan.io";
    center["trusted"]["registry"] = json!(registry);
    center["trusted"]["package_name"] = json!("widget/1.2.3@_/_");
    center["observation"]["registry"] = json!(registry);
    center["observation"]["package_name"] = json!("widget/1.2.3@_/_");
    center["observation"]["endpoint"] = json!(
        "https://api.github.com/repos/conan-io/conan-center-index/contents/recipes/widget/config.yml"
    );
    center["observation"]["accept"] = json!("application/vnd.github.v3.raw");
    center["observation"]["body"] =
        json!("versions:\n  \"1.2.3\":\n    folder: all\n  \"2.0.0\":\n    folder: all\n");
    seal(&mut center);
    let r = report(&center);
    assert_eq!(r["response_format"], "center_yaml");
    assert_eq!(r["candidates"][0]["manifest"], "[requires]\nwidget/2.0.0\n");
    center["observation"]["body"] =
        json!("versions:\n  1.2.3:\n    folder: all\n  1.2.3:\n    folder: all\n");
    seal(&mut center);
    held(&center);
}
