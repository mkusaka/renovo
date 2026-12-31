use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

const BASE: &str = "5555555555555555555555555555555555555555";
const NOW: u64 = 1_798_711_200;
fn sha(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn seal(r: &mut Value) {
    let o = &mut r["observation"];
    o["sha256"] = json!(sha(o["body"].as_str().unwrap()));
    let identity = json!([
        o["base"],
        o["serialized_filter"],
        o["operation"],
        o["observed_at"],
        o["sha256"]
    ]);
    r["trusted"]["observation_sha256"] = json!(sha(&identity.to_string()));
}
fn fixture() -> Value {
    let f = r#"{"addonName":"fixture-addon","kubernetesVersion":"1.30","region":"us-east-1"}"#;
    let rows=["v1.2.3-eksbuild.1","v1.2.3-eksbuild.10","v1.2.4-eksbuild.2","v1.3.0-eksbuild.1","v2.0.0-eksbuild.1"]
        .into_iter().map(|v|json!({"addonVersion":v,"compatibilities":[{"clusterVersion":"1.30","defaultVersion":true}]})).collect::<Vec<_>>();
    let body = json!({"addons":[{"addonName":"fixture-addon","addonVersions":rows}]}).to_string();
    let mut r = json!({"schema":1,"base":BASE,"current_value":"v1.2.3-eksbuild.1","serialized_filter":f,
        "observation":{"base":BASE,"serialized_filter":f,"operation":"DescribeAddonVersions","observed_at":NOW-50,"body":body},
        "trusted":{"base":BASE,"current_value":"v1.2.3-eksbuild.1","serialized_filter":f,"now":NOW,"max_response_age_seconds":50,
            "minimum_release_age_seconds":0,"minimum_release_age_buffer_seconds":0,"timestamp_required":false,
            "separate_major_minor":true,"separate_minor_patch":true}});
    seal(&mut r);
    r
}
fn run(r: &Value) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .arg("inspect-eks-addon-scope")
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
        .write_all(r.to_string().as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}
fn report(r: &Value) -> Value {
    let out = run(r);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stderr.is_empty());
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    for k in [
        "full_config_supported",
        "manifest_verified",
        "actual_cluster_verified",
        "artifact_complete",
        "executable",
    ] {
        assert_eq!(v[k], false);
    }
    v
}
fn denied(r: &Value) {
    let out = run(r);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(out.stderr, b"renovo: invalid reviewed EKS addon metadata\n");
}
fn edit_body(r: &mut Value, mutate: impl FnOnce(&mut Value)) {
    let mut body: Value = serde_json::from_str(r["observation"]["body"].as_str().unwrap()).unwrap();
    mutate(&mut body);
    r["observation"]["body"] = json!(body.to_string());
    seal(r);
}
#[test]
fn exact_scoped_release_buckets_and_source_literal() {
    let r = fixture();
    let out = report(&r);
    assert_eq!(out["projection_complete"], true);
    assert_eq!(
        out["candidates"],
        json!([
        {"selected_version":"v1.2.4-eksbuild.2","new_value":"v1.2.4-eksbuild.2","update_type":"patch"},
        {"selected_version":"v1.3.0-eksbuild.1","new_value":"v1.3.0-eksbuild.1","update_type":"minor"},
        {"selected_version":"v2.0.0-eksbuild.1","new_value":"v2.0.0-eksbuild.1","update_type":"major"}])
    );
    let mut no_v = r.clone();
    no_v["current_value"] = json!("1.2.3-eksbuild.1");
    no_v["trusted"]["current_value"] = no_v["current_value"].clone();
    let out = report(&no_v);
    assert_eq!(out["lookup_current"], "v1.2.3-eksbuild.1");
    assert_eq!(out["literal_release_present"], false);
    assert_eq!(out["candidates"][0]["new_value"], "1.2.4-eksbuild.2");
}
#[test]
fn truncation_alias_cluster_and_age_never_grant_candidate() {
    let base = fixture();
    let mut x = base.clone();
    edit_body(&mut x, |v| v["nextToken"] = json!("inert"));
    denied(&x);
    let mut x = base.clone();
    edit_body(&mut x, |v| {
        v["addons"][0]["addonName"] = json!("foreign-addon")
    });
    denied(&x);
    let mut x = base.clone();
    edit_body(&mut x, |v| {
        v["addons"][0]["addonVersions"][1]["addonVersion"] = json!("1.2.3-eksbuild.1")
    });
    denied(&x);
    let mut x = base.clone();
    edit_body(&mut x, |v| {
        v["addons"][0]["addonVersions"][1]["compatibilities"][0]["clusterVersion"] = json!("1.31")
    });
    let out = report(&x);
    assert_eq!(out["cluster_scope_consistent"], false);
    assert_eq!(out["projection_complete"], false);
    assert_eq!(out["candidates"], json!([]));
    let mut x = base.clone();
    x["trusted"]["minimum_release_age_seconds"] = json!(1);
    let out = report(&x);
    assert_eq!(out["projection_complete"], false);
    assert_eq!(out["candidates"], json!([]));
    let mut x = base;
    x["trusted"]["max_response_age_seconds"] = json!(49);
    let out = report(&x);
    assert_eq!(out["response_fresh"], false);
    assert_eq!(out["candidates"], json!([]));
}
