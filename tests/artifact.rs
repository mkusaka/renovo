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

#[test]
#[ignore = "requires the three preloaded offline tool images"]
fn real_mixed_batch_stays_within_two_worker_reservations() {
    use renovo::dispatch::{DispatchStats, artifacts_measured};
    use serde_json::json;
    let rake = std::env::var("RENOVO_RAKE_VERSION").unwrap();
    let mut managers = json!({});
    let mut files = json!({});
    let mut updates = Vec::new();
    let sources = [
        (
            "npm",
            "web/package.json",
            r#"{"name":"fixture","version":"1.0.0","dependencies":{"demo":"1.0.0"},"scripts":{"postinstall":"exit 1"}}"#,
            "1.1.0",
        ),
        (
            "cargo",
            "app/Cargo.toml",
            "[package]\nname='probe'\nversion='0.1.0'\nedition='2024'\n[dependencies]\ndemo='=1.0.0'\n",
            "=1.1.0",
        ),
        (
            "bundler",
            "api/Gemfile",
            "source 'https://rubygems.org'\ngem 'rake', '12.0.0'\n",
            &rake,
        ),
    ];
    for (manager, file, content, next) in sources {
        let variable = format!("RENOVO_{}_IMAGE", manager.to_ascii_uppercase());
        let image = std::env::var(variable).unwrap();
        managers[manager] = json!({"image":image,"memory_mib":512,"timeout_secs":90});
        files[file] = content.into();
        let dep = providers::extract(file, content).unwrap().remove(0);
        updates.push(Update {
            dep,
            next: next.into(),
        });
    }
    files["web/package-lock.json"] =
        json!({"name":"fixture","version":"1.0.0","lockfileVersion":3,"requires":true,
        "packages":{"":{"name":"fixture","version":"1.0.0","dependencies":{"demo":"1.0.0"}},
            "node_modules/demo":{"version":"1.1.0"}}})
        .to_string()
        .into();
    let request = json!({"schema":1,"workers":3,"capacity_mib":1024,"managers":managers,
        "group":{"name":"weekly","updates":updates},"files":files});
    let input = serde_json::to_vec(&request).unwrap();
    let mut stats = DispatchStats::default();
    let result = artifacts_measured(&input, &mut stats).unwrap();
    assert_eq!(result.len(), 3);
    assert!(result["api/Gemfile.lock"].contains(&format!("rake ({rake})")));
    assert!(result["app/Cargo.lock"].contains("1.1.0"));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&result["web/package-lock.json"]).unwrap()["packages"]
            [""]["dependencies"]["demo"],
        "1.1.0"
    );
    // Reservation accounting only. Three 512 MiB jobs queue 1536 MiB.
    // Two fit in the 1024 MiB budget. With a third worker slot free, the
    // FIFO head stalls once until a completed permit returns. This remains
    // deterministic whichever of the first two workers finishes earlier.
    let expected = json!({
        "queued_jobs":3,"queued_mib":1536,
        "pending_jobs":0,"pending_mib":0,
        "peak_reserved_mib":1024,"peak_outstanding_jobs":2,
        "budget_stalls":1,"accepted_jobs":3,"reserved_at_exit_mib":0
    });
    assert_eq!(serde_json::to_value(stats).unwrap(), expected);

    // Run a separate CLI batch. Strict schema equality also excludes file
    // paths, image IDs, group names, generated locks and diagnostic text.
    let output = measure_cli(&input);
    assert!(
        output.status.success(),
        "measurement CLI rejected the mixed batch"
    );
    assert!(
        output.stderr.is_empty(),
        "unexpected measurement diagnostics"
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        report == json!({"schema":1,"success":true,"stats":expected}),
        "unexpected aggregate measurement report"
    );
}

fn measure_cli(input: &[u8]) -> std::process::Output {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_renovo"));
    cmd.arg("artifact-stats")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for key in ["HOME", "XDG_RUNTIME_DIR"] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    let mut child = cmd.spawn().unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn rejected_measurement_emits_only_aggregate_counters() {
    let result = measure_cli(br#"{"private-marker":"private-marker"}"#);
    assert!(!result.status.success());
    for data in [&result.stdout, &result.stderr] {
        assert!(!String::from_utf8_lossy(data).contains("private-marker"));
    }
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    let expected = serde_json::json!({
        "schema":1,"success":false,"stats":renovo::dispatch::DispatchStats::default()
    });
    assert!(report == expected, "unexpected rejected measurement report");
}
