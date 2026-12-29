//! Requires a trusted preloaded image with Node.js, npm, sh, cat and mkdir.
use renovo::isolation::Job;
use renovo::sandbox::{Limits, generate_artifact};
use renovo::{Update, providers};

#[test]
#[ignore = "requires rootless Podman and a locally provisioned RENOVO_NPM_IMAGE"]
fn npm_lockfile_uses_an_offline_private_workspace() {
    let image =
        std::env::var("RENOVO_NPM_IMAGE").expect("set RENOVO_NPM_IMAGE to a local image ID");
    let manifest = r#"{
        "name":"fixture","version":"1.0.0","dependencies":{"demo":"1.0.0"},
        "scripts":{"postinstall":"exit 1"}
    }"#;
    let previous = r#"{
        "name":"fixture","version":"1.0.0","lockfileVersion":3,"requires":true,
        "packages":{
          "":{"name":"fixture","version":"1.0.0","dependencies":{"demo":"1.0.0"}},
          "node_modules/demo":{"version":"1.1.0"}
        }
    }"#;
    let dep = providers::extract("web/package.json", manifest)
        .unwrap()
        .remove(0);
    let job = Job {
        manager: "npm".into(),
        workspace: "web".into(),
        updates: vec![Update {
            dep,
            next: "1.1.0".into(),
        }],
    };
    let artifact = generate_artifact(
        &image,
        &job,
        manifest,
        Some(previous),
        Limits {
            memory_mib: 512,
            timeout_secs: 60,
        },
    )
    .unwrap();
    assert_eq!(artifact.path, "web/package-lock.json");
    let result: serde_json::Value = serde_json::from_str(&artifact.content).unwrap();
    assert_eq!(result["packages"][""]["dependencies"]["demo"], "1.1.0");
    assert_eq!(result["packages"]["node_modules/demo"]["version"], "1.1.0");
}
