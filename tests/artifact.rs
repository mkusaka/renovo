//! Requires trusted preloaded manager images. See docs/sandbox.md.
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

fn generate_new(
    image_variable: &str,
    file: &str,
    manifest: &str,
    next: &str,
    expected_path: &str,
) -> String {
    let image = std::env::var(image_variable).expect("missing provisioned image ID");
    let dep = providers::extract(file, manifest).unwrap().remove(0);
    let job = Job {
        manager: dep.manager.clone(),
        workspace: "app".into(),
        updates: vec![Update {
            dep,
            next: next.into(),
        }],
    };
    let artifact = generate_artifact(
        &image,
        &job,
        manifest,
        None,
        Limits {
            memory_mib: 512,
            timeout_secs: 60,
        },
    )
    .unwrap();
    assert_eq!(artifact.path, expected_path);
    artifact.content
}

#[test]
#[ignore = "requires rootless Podman and RENOVO_CARGO_IMAGE with a synthetic directory source"]
fn cargo_lockfile_uses_local_source() {
    let manifest = r#"[package]
name = "probe"
version = "0.1.0"
edition = "2024"

[dependencies]
demo = "=1.0.0"
"#;
    let content = generate_new(
        "RENOVO_CARGO_IMAGE",
        "app/Cargo.toml",
        manifest,
        "=1.1.0",
        "app/Cargo.lock",
    );
    let lock = toml_edit::ImDocument::parse(&content).unwrap();
    assert_eq!(lock["version"].as_integer(), Some(4));
    let packages = lock["package"].as_array_of_tables().unwrap();
    assert_eq!(packages.len(), 2);
    let demo = packages
        .iter()
        .find(|entry| entry["name"].as_str() == Some("demo"))
        .unwrap();
    assert_eq!(demo["version"].as_str(), Some("1.1.0"));
    assert_eq!(demo["checksum"].as_str().unwrap(), format!("{:064}", 1));
    let probe = packages
        .iter()
        .find(|entry| entry["name"].as_str() == Some("probe"))
        .unwrap();
    assert_eq!(
        probe["dependencies"]
            .as_array()
            .unwrap()
            .get(0)
            .unwrap()
            .as_str(),
        Some("demo")
    );
}

#[test]
#[ignore = "requires rootless Podman, RENOVO_BUNDLER_IMAGE and RENOVO_RAKE_VERSION"]
fn bundler_lockfile_uses_installed_gem() {
    let version = std::env::var("RENOVO_RAKE_VERSION").expect("missing image Rake version");
    assert!(semver::Version::parse(&version).unwrap().major >= 13);
    let content = generate_new(
        "RENOVO_BUNDLER_IMAGE",
        "app/Gemfile",
        "source 'https://rubygems.org'\ngem 'rake', '12.0.0'\n",
        &version,
        "app/Gemfile.lock",
    );
    let spec = format!("    rake ({version})");
    let edge = format!("  rake (= {version})");
    assert!(content.lines().any(|line| line == spec));
    assert!(content.lines().any(|line| line == edge));
    assert!(!content.contains("12.0.0"));
}
