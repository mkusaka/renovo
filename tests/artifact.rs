//! Requires trusted preloaded manager images. See docs/sandbox.md.
#[path = "support/clean_exec.rs"]
mod clean_exec;

use renovo::isolation::Job;
use renovo::sandbox::{Limits, generate_artifact};
use renovo::{Update, providers};

fn npm_fixture() -> (Job, &'static str, &'static str) {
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
    (job, manifest, previous)
}

#[test]
#[ignore = "requires rootless Podman and a locally provisioned RENOVO_NPM_IMAGE"]
fn npm_lockfile_uses_an_offline_private_workspace() {
    let image =
        std::env::var("RENOVO_NPM_IMAGE").expect("set RENOVO_NPM_IMAGE to a local image ID");
    let (job, manifest, previous) = npm_fixture();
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

    // With an already matching install version, offline npm can retain
    // a local tarball locator even after updating the root requirement.
    let local = previous.replace(
        r#""version":"1.1.0""#,
        r#""version":"1.1.0","resolved":"file:../demo.tgz""#,
    );
    assert_ne!(previous, local);
    let rejected = generate_artifact(
        &image,
        &job,
        manifest,
        Some(&local),
        Limits {
            memory_mib: 512,
            timeout_secs: 60,
        },
    );
    assert!(matches!(
        rejected,
        Err(renovo::sandbox::SandboxError::InvalidArtifact)
    ));
}

#[test]
#[ignore = "requires rootless Podman and RENOVO_NPM_IMAGE"]
fn npm_cannot_silently_drop_an_updated_optional_dependency() {
    use renovo::sandbox::SandboxError;

    let image = std::env::var("RENOVO_NPM_IMAGE").unwrap();
    let (job, manifest, previous) = npm_fixture();
    let optional = |s: &str| s.replace("dependencies", "optionalDependencies");
    let limits = Limits {
        memory_mib: 512,
        timeout_secs: 60,
    };
    let generate = |lock: &str| {
        generate_artifact(
            &image,
            &job,
            &optional(manifest),
            Some(&optional(lock)),
            limits,
        )
    };
    // npm can exit successfully with just the new root declaration if
    // the optional package is not available in its offline cache.
    let stale = previous.replace("1.1.0", "1.0.0");
    let rejected = generate(&stale);
    assert!(matches!(rejected, Err(SandboxError::InvalidArtifact)));
    let good = generate(previous).unwrap();
    let result: serde_json::Value = serde_json::from_str(&good.content).unwrap();
    let packages = &result["packages"];
    assert_eq!(packages[""]["optionalDependencies"]["demo"], "1.1.0");
    assert_eq!(packages["node_modules/demo"]["version"], "1.1.0");
}

#[test]
#[ignore = "requires rootless Podman, RENOVO_NPM_IMAGE and cgroup v2 memory.peak"]
fn grouped_npm_worker_measures_a_thousand_direct_edits() {
    use renovo::sandbox::{Cancellation, generate_artifact_memory};
    use serde_json::{Value, json};

    const COUNT: usize = 1024;
    const LIMIT: usize = 512 * 1024;
    let image = std::env::var("RENOVO_NPM_IMAGE").expect("missing npm image");
    let mut root = json!({"name":"fixture","version":"1.0.0","dependencies":{}});
    let mut packages = json!({});
    for index in 0..COUNT {
        let name = format!("leaf-{index:04}");
        root["dependencies"][&name] = json!("1.0.0");
        packages[format!("node_modules/{name}")] = json!({"version":"1.1.0"});
    }
    let manifest = root.to_string();
    packages[""] = root;
    let previous = json!({
        "name":"fixture","version":"1.0.0","lockfileVersion":3,
        "requires":true,"packages":packages
    })
    .to_string();
    let updates = providers::extract("web/package.json", &manifest)
        .unwrap()
        .into_iter()
        .rev()
        .map(|dep| Update {
            dep,
            next: "1.1.0".into(),
        })
        .collect();
    let job = Job {
        manager: "npm".into(),
        workspace: "web".into(),
        updates,
    };
    assert_eq!(job.updates.len(), COUNT);
    let signal = Cancellation::with_output_limit(LIMIT);
    let (artifact, sample) = generate_artifact_memory(
        &image,
        &job,
        &manifest,
        Some(&previous),
        Limits {
            memory_mib: 256,
            timeout_secs: 90,
        },
        &signal,
    )
    .expect("grouped npm worker failed");
    assert!(sample.peak_bytes > 0);
    assert_eq!(sample.maximum_bytes, 256 * 1024 * 1024);
    let trailer = format!(
        "\0RENOVO-MEMORY/1\n{}\n{}\n",
        sample.maximum_bytes, sample.peak_bytes
    );
    let bytes = artifact.content.len();
    let remaining = LIMIT - bytes - trailer.len();
    assert_eq!(signal.remaining_output_bytes(), Some(remaining));
    let lock: Value = serde_json::from_str(&artifact.content).unwrap();
    let nodes = lock["packages"].as_object().unwrap();
    let direct = nodes[""]["dependencies"].as_object().unwrap();
    assert_eq!(nodes.len(), COUNT + 1);
    assert_eq!(direct.len(), COUNT);
    for update in &job.updates {
        let name = &update.dep.name;
        let path = format!("node_modules/{name}");
        assert!(direct.get(name).is_some_and(|v| v == "1.1.0"));
        assert!(nodes.get(&path).is_some_and(|v| v["version"] == "1.1.0"));
    }
    let evidence = json!({
        "manager":"npm","direct_updates":COUNT,"lock_bytes":bytes,"worker":sample
    });
    eprintln!("Worker cgroup evidence: {evidence}");
}

#[cfg(target_os = "linux")]
fn await_cleanup(ledger: &renovo::sandbox::inspection::Ledger, count: usize) {
    use renovo::sandbox::inspection::Observation;
    use std::time::{Duration, Instant};

    let until = Instant::now() + Duration::from_secs(10);
    while !ledger.inspect().is_ok_and(|states| {
        states.len() == count && states.values().all(|s| matches!(s, Observation::Absent))
    }) {
        assert!(Instant::now() < until, "tracked worker remained after exit");
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires rootless Podman and RENOVO_NPM_IMAGE"]
fn npm_output_limit_cancels_the_batch_and_reaps_the_worker() {
    use renovo::sandbox::{
        Cancellation, SandboxError,
        inspection::{Ledger, generate_tracked_artifact, run_tracked_offline},
    };

    let image =
        std::env::var("RENOVO_NPM_IMAGE").unwrap_or_else(|_| panic!("missing npm probe image"));
    let (job, manifest, previous) = npm_fixture();
    let dir = private_dir();
    let ledger = Ledger::open(dir.path()).unwrap();
    let signal = Cancellation::with_output_limit(1);
    let generate = || {
        generate_tracked_artifact(
            &image,
            &job,
            manifest,
            Some(previous),
            Limits {
                memory_mib: 512,
                timeout_secs: 60,
            },
            &signal,
            |entry| ledger.record(entry),
        )
    };

    // Podman info alone exceeds one byte. A recorded launch demonstrates
    // that the metadata read did not spend the artifact allowance.
    assert!(matches!(generate(), Err(SandboxError::InvalidArtifact)));
    assert!(signal.is_cancelled());
    assert!(matches!(generate(), Err(SandboxError::Cancelled)));
    let records = ledger.entries().unwrap();
    assert_eq!(records.len(), 1, "expected exactly one launch");
    assert!(records.values().all(|value| value == &image));
    await_cleanup(&ledger, 1);

    // Restart with a fresh, independent batch at the minimum supported
    // cgroup limit. No package manager or artificial memory load needed.
    let fresh = Cancellation::with_output_limit(1);
    let check = r#"
set -eu
IFS= read -r limit < /sys/fs/cgroup/memory.max
IFS= read -r current < /sys/fs/cgroup/memory.current
test "$limit" = 67108864
test "$current" -gt 0
test ! -e workspace
test ! -e workspace/package.json
test ! -e workspace/package-lock.json
"#;
    run_tracked_offline(
        &image,
        &["/bin/sh", "-c", check],
        Limits {
            memory_mib: 64,
            timeout_secs: 30,
        },
        &fresh,
        |entry| ledger.record(entry),
    )
    .expect("fresh low-memory worker did not recover");
    assert!(signal.is_cancelled() && !fresh.is_cancelled());
    assert_eq!(fresh.remaining_output_bytes(), Some(1));
    await_cleanup(&ledger, 2);
    let recovered = ledger.entries().unwrap();
    assert_eq!(recovered.len(), 2);
    assert!(
        records
            .iter()
            .all(|(name, expected)| recovered.get(name) == Some(expected))
    );
    assert!(recovered.values().all(|value| value == &image));
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires rootless Podman, RENOVO_NPM_IMAGE and RENOVO_BUNDLER_IMAGE"]
fn npm_output_limit_cancels_a_running_bundler_worker() {
    use renovo::sandbox::{
        Cancellation, SandboxError,
        inspection::{Ledger, Observation, State, generate_tracked_artifact},
    };
    use std::{
        thread,
        time::{Duration, Instant},
    };

    let npm = std::env::var("RENOVO_NPM_IMAGE").expect("missing npm image");
    let ruby = std::env::var("RENOVO_BUNDLER_IMAGE").expect("missing Ruby image");
    assert!(npm != ruby);
    let directory = private_dir();
    let ledger = Ledger::open(directory.path()).unwrap();
    let signal = Cancellation::with_output_limit(1);
    let (job, manifest, previous) = npm_fixture();
    // Keep the real resolver alive until cancellation. Its deadline is
    // longer than both the observation window and the npm deadline.
    let gemfile = "source 'https://rubygems.org'\nsleep 180\ngem 'rake', '12.0.0'\n";
    let dep = providers::extract("web/Gemfile", gemfile)
        .unwrap()
        .remove(0);
    let sibling = Job {
        manager: "bundler".into(),
        workspace: "web".into(),
        updates: vec![Update {
            dep,
            next: "13.2.1".into(),
        }],
    };
    let run = |image: &str, job: &Job, source: &str, prior: Option<&str>, timeout_secs| {
        generate_tracked_artifact(
            image,
            job,
            source,
            prior,
            Limits {
                memory_mib: 512,
                timeout_secs,
            },
            &signal,
            |entry| ledger.record(entry),
        )
    };

    thread::scope(|scope| {
        let peer = scope.spawn(|| run(&ruby, &sibling, gemfile, None, 120));
        let until = Instant::now() + Duration::from_secs(30);
        let mut running = false;
        while !peer.is_finished() && Instant::now() < until {
            if ledger.inspect().is_ok_and(|states| {
                states.values().any(|state| {
                    matches!(
                        state,
                        Observation::Present {
                            state: State::Running,
                            ..
                        }
                    )
                })
            }) {
                running = true;
                break;
            }
            thread::sleep(Duration::from_millis(200));
        }
        let result = running.then(|| run(&npm, &job, manifest, Some(previous), 60));
        let cancelled = signal.is_cancelled();
        // Bound teardown even if the regression under test returns success.
        signal.cancel();
        let sibling_result = peer.join().unwrap();
        assert!(running, "did not observe a live Bundler container");
        assert!(matches!(result, Some(Err(SandboxError::InvalidArtifact))));
        assert!(cancelled);
        assert!(matches!(sibling_result, Err(SandboxError::Cancelled)));
    });
    let records = ledger.entries().unwrap();
    assert_eq!(records.len(), 2);
    for image in [&npm, &ruby] {
        assert!(records.values().any(|value| value == image));
    }
    await_cleanup(&ledger, 2);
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

    // A previous lock contains the target crate, but the declaration can
    // still have a different local name. Cargo emits the registry identity.
    let alias = manifest.replace(
        "demo = \"=1.0.0\"",
        "local = { package = 'demo', version = '=1.0.0' }",
    );
    let mut deps = providers::extract("app/Cargo.toml", &alias).unwrap();
    let job = Job {
        manager: "cargo".into(),
        workspace: "app".into(),
        updates: vec![Update {
            dep: deps.remove(0),
            next: "=1.1.0".into(),
        }],
    };
    let image = std::env::var("RENOVO_CARGO_IMAGE").unwrap();
    let replay = generate_artifact(
        &image,
        &job,
        &alias,
        Some(&content),
        Limits {
            memory_mib: 512,
            timeout_secs: 60,
        },
    )
    .unwrap();
    assert_eq!(replay.content, content);
}

#[test]
#[ignore = "requires rootless Podman, RENOVO_BUNDLER_IMAGE and RENOVO_RAKE_VERSION"]
fn bundler_lockfile_uses_installed_gem() {
    let version = std::env::var("RENOVO_RAKE_VERSION").expect("missing image Rake version");
    assert!(semver::Version::parse(&version).unwrap().major >= 13);
    // Require a harmless image or runtime marker in the control container.
    // The same Ruby predicate must be false inside the real resolver.
    const PRESENT: &str = "%w[RUBY_VERSION container HOSTNAME].any? { |key| ENV.key?(key) }";
    let image = std::env::var("RENOVO_BUNDLER_IMAGE").expect("missing Ruby image");
    renovo::sandbox::run_offline(
        &image,
        &["/usr/bin/env", "ruby", "-e", &format!("exit({PRESENT})")],
        Limits {
            memory_mib: 512,
            timeout_secs: 60,
        },
    )
    .expect("expected a non-secret environment marker in the Ruby control");
    let manifest = format!(
        "raise if {PRESENT}\nraise unless ENV['HOME'] == '/tmp'\nsource 'https://rubygems.org'\ngem 'rake', '12.0.0'\n"
    );
    let content = generate_new(
        "RENOVO_BUNDLER_IMAGE",
        "app/Gemfile",
        &manifest,
        &version,
        "app/Gemfile.lock",
    );
    let spec = format!("    rake ({version})");
    let edge = format!("  rake (= {version})");
    assert!(content.lines().any(|line| line == spec));
    assert!(content.lines().any(|line| line == edge));
    assert!(!content.contains("12.0.0"));
    // Audit the exact lock against inert declarations for the same gem.
    // The read-only inspector must never evaluate the environment probe.
    let inert = format!("source 'https://rubygems.org'\ngem 'rake', '{version}'\n");
    let verify = renovo::lockfile::bundler::graph::verify;
    assert!(verify(&inert, &content).is_ok());
    assert!(verify(&inert.replace(&version, "12.0.0"), &content).is_err());
    assert!(verify(&manifest, &content).is_err());
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires rootless Podman, RENOVO_BUNDLER_IMAGE and RENOVO_RAKE_VERSION"]
fn malformed_lock_after_resolver_success_is_reaped_before_retry() {
    use renovo::sandbox::{
        Cancellation, SandboxError,
        inspection::{Ledger, generate_tracked_artifact},
    };

    let image = std::env::var("RENOVO_BUNDLER_IMAGE").expect("missing Ruby image");
    let version = std::env::var("RENOVO_RAKE_VERSION").expect("missing image Rake version");
    let directory = private_dir();
    let ledger = Ledger::open(directory.path()).unwrap();
    let generate = |probe: &str, signal: &Cancellation| {
        let manifest = format!("source 'https://rubygems.org'\n{probe}\ngem 'rake', '12.0.0'\n");
        let dep = providers::extract("app/Gemfile", &manifest)
            .unwrap()
            .remove(0);
        let job = Job {
            manager: "bundler".into(),
            workspace: "app".into(),
            updates: vec![Update {
                dep,
                next: version.clone(),
            }],
        };
        generate_tracked_artifact(
            &image,
            &job,
            &manifest,
            None,
            Limits {
                memory_mib: 512,
                timeout_secs: 60,
            },
            signal,
            |entry| ledger.record(entry),
        )
    };
    let await_absent = |count| {
        let records = ledger.entries().unwrap();
        assert_eq!(records.len(), count);
        assert!(records.values().all(|value| value == &image));
        await_cleanup(&ledger, count);
    };

    // Replace only the disposable lock as Ruby exits successfully. Charging
    // the exact byte count distinguishes semantic rejection from a failed
    // command or an output limit cancellation.
    let malformed = "PLATFORMS\n  ruby\nDEPENDENCIES\n";
    let stale =
        "GEM\n  specs:\n    rake (12.0.0)\nPLATFORMS\n  ruby\nDEPENDENCIES\n  rake (= 12.0.0)\n";
    for (index, output) in [malformed, stale].into_iter().enumerate() {
        let signal = Cancellation::with_output_limit(1024);
        let probe = format!(
            "File.write('probe.marker', 'fixture')\n\
             at_exit {{ File.write('Gemfile.lock', '{output}') }}"
        );
        assert!(matches!(
            generate(&probe, &signal),
            Err(SandboxError::InvalidArtifact)
        ));
        let remaining = 1024 - output.len();
        assert_eq!(signal.remaining_output_bytes(), Some(remaining));
        assert!(!signal.is_cancelled());
        await_absent(index + 1);
    }

    let retry = generate(
        "raise if File.exist?('probe.marker')",
        &Cancellation::default(),
    )
    .unwrap();
    assert_eq!(retry.path, "app/Gemfile.lock");
    assert!(retry.content.contains(&format!("    rake ({version})")));
    await_absent(3);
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
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt;
        let uid = std::fs::metadata("/proc/self").unwrap().uid();
        let control = json!({"schema":1,"service_uid":uid,"runtime":{
            "schema":1,"workers":3,"capacity_mib":1024,"managers":managers}});
        let result = cli(
            "sandbox-check",
            Some(std::path::Path::new("--policy")),
            &serde_json::to_vec(&control).unwrap(),
        );
        assert!(
            result.status.success() && result.stderr.is_empty(),
            "deployment profile probe failed"
        );
        let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert!(report == json!({"schema":1,"offline":true,"profiles_checked":3}));
    }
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
    let output = cli("artifact-stats", None, &input);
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

    check_worker_memory(&input, &expected, 512, false);
    #[cfg(target_os = "linux")]
    check_tracked_batch(&input, &request, &result);

    if let Some(value) = std::env::var_os("RENOVO_TIGHT_BUDGET") {
        assert!(value == "1", "invalid tight-budget opt-in");
        let mut tight = request;
        tight["capacity_mib"] = json!(256);
        for profile in tight["managers"].as_object_mut().unwrap().values_mut() {
            profile["memory_mib"] = json!(128);
        }
        let input = serde_json::to_vec(&tight).unwrap();
        let mut stats = DispatchStats::default();
        let files = artifacts_measured(&input, &mut stats).expect("tight fixture failed");
        assert!(files == result, "tight profile changed generated artifacts");

        let mut tight_expected = expected;
        tight_expected["queued_mib"] = json!(384);
        tight_expected["peak_reserved_mib"] = json!(256);
        assert_eq!(serde_json::to_value(stats).unwrap(), tight_expected);
        check_worker_memory(&input, &tight_expected, 128, true);

        // Preserve the same three worker slots and image policies. Only
        // the memory budget should force serial execution and two stalls.
        tight["capacity_mib"] = json!(128);
        let serial = serde_json::to_vec(&tight).unwrap();
        let mut stats = DispatchStats::default();
        let files = artifacts_measured(&serial, &mut stats).expect("serial fixture failed");
        assert!(
            files == result,
            "serial execution changed generated artifacts"
        );
        tight_expected["peak_reserved_mib"] = json!(128);
        tight_expected["peak_outstanding_jobs"] = json!(1);
        tight_expected["budget_stalls"] = json!(2);
        assert_eq!(serde_json::to_value(stats).unwrap(), tight_expected);
        check_worker_memory(&serial, &tight_expected, 128, true);
    }
}

fn check_worker_memory(
    input: &[u8],
    expected: &serde_json::Value,
    maximum_mib: u64,
    required: bool,
) {
    use serde_json::{Value, json};
    let output = cli("artifact-memory", None, input);
    if !output.status.success() {
        assert!(!required, "required tight budget measurement failed");
        // Only a proven missing counter qualifies as unsupported. A launch
        // failure, unreadable existing control or malformed report must fail.
        let image = std::env::var("RENOVO_NPM_IMAGE").unwrap();
        let absent = renovo::sandbox::run_offline(
            &image,
            &[
                "/bin/sh",
                "-c",
                "test -f /sys/fs/cgroup/cgroup.controllers && test -r /sys/fs/cgroup/memory.max && test ! -e /sys/fs/cgroup/memory.peak",
            ],
            Limits {
                memory_mib: 512,
                timeout_secs: 30,
            },
        );
        assert!(
            absent.is_ok(),
            "memory measurement failed on a supported host"
        );
        assert!(output.stdout.is_empty() && output.stderr == b"renovo: artifact batch failed\n");
        eprintln!("Worker memory.peak absent. The requested report failed closed.");
        return;
    }
    assert!(output.stderr.is_empty());
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let samples = report["workers"].as_array().unwrap();
    assert_eq!(samples.len(), 3);
    let mut largest = 0;
    for sample in samples {
        let peak = sample["peak_bytes"].as_u64().unwrap();
        let limit = sample["maximum_bytes"].as_u64().unwrap();
        let configured = maximum_mib * 1024 * 1024;
        assert!(peak > 0 && peak >= largest && limit > 0 && limit <= configured);
        if required {
            assert_eq!(limit, configured, "unexpected effective memory limit");
        }
        assert!(*sample == json!({"maximum_bytes":limit,"peak_bytes":peak}));
        largest = peak;
    }
    assert!(
        report
            == json!({"schema":1,"largest_worker_peak_bytes":largest,"workers":samples,"stats":expected})
    );
    // Print only checked numeric summaries when run with --show-output.
    eprintln!("Worker cgroup evidence: {report}");
}

#[cfg(target_os = "linux")]
#[test]
fn sandbox_commands_reject_ambient_descriptors_before_reading_or_launching() {
    // No batch bytes are sent. Reaching the input parser would time out.
    let mut harness = std::process::Command::new("/usr/bin/python3");
    harness
        .env_clear()
        .args([
            "-I",
            "-S",
            "-c",
            r#"
import os, socket, subprocess, sys
owner, stream = socket.socketpair()
extra, other = socket.socketpair()
with owner, stream, extra, other, open("/dev/null", "rb") as file:
    for args in (
        ["artifacts"], ["artifact-memory"], ["artifact-stats"],
        ["tracked-artifacts", "unused"], ["sandbox-status", "unused"],
        ["resolve-locked", "weekly", "a"*40], ["sandbox-check", "sha256:" + "a"*64],
        ["sandbox-check", "--policy"],
    ):
        error = b"sandbox policy check failed" if args[-1] == "--policy" else b"sandbox launcher rejected"
        for fd in (extra.fileno(), file.fileno()):
            result = subprocess.run([sys.argv[1], *args], env=dict(os.environ),
                stdin=stream, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                pass_fds=(fd,), timeout=5)
            assert result.returncode == 1 and not result.stdout
            assert result.stderr == b"renovo: " + error + b"\n"
        # Wrong argument counts keep the existing CLI usage error.
        invalid = [sys.argv[1], args[0], "wrong", "arity", "unused"]
        result = subprocess.run(invalid, env=dict(os.environ), stdin=stream,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE, pass_fds=(extra.fileno(),), timeout=5)
        usage = (b"expected a launch directory" if args[0] in ("tracked-artifacts", "sandbox-status")
                 else b"usage: renovo COMMAND [ARGUMENTS] (see renovo --help)")
        assert result.returncode == 1 and not result.stdout
        assert result.stderr == b"renovo: " + usage + b"\n"
"#,
            ])
            .arg(env!("CARGO_BIN_EXE_renovo"));
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        harness.env("LLVM_PROFILE_FILE", profile);
    }
    assert!(harness.output().unwrap().status.success());
}

#[cfg(target_os = "linux")]
#[test]
fn invalid_deployment_policy_reports_no_operator_information() {
    let out = cli(
        "sandbox-check",
        Some(std::path::Path::new("--policy")),
        br#"{"schema":1,"service_uid":0,"runtime":{"marker":"private-marker"}}"#,
    );
    assert!(!out.status.success() && out.stdout.is_empty());
    assert!(out.stderr == b"renovo: sandbox policy check failed\n");
}

#[test]
fn rejected_memory_request_emits_no_partial_report() {
    let output = cli(
        "artifact-memory",
        None,
        br#"{"private-marker":"private-marker"}"#,
    );
    assert!(!output.status.success() && output.stdout.is_empty());
    assert!(output.stderr == b"renovo: invalid artifact batch\n");
}

fn cli(command: &str, directory: Option<&std::path::Path>, input: &[u8]) -> std::process::Output {
    use std::{io::Write, process::Stdio};
    let mut cmd = clean_exec::command();
    cmd.arg(command);
    if let Some(dir) = directory {
        cmd.arg(dir);
    }
    cmd.env_clear()
        .envs(std::env::var_os("LLVM_PROFILE_FILE").map(|file| ("LLVM_PROFILE_FILE", file)))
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
    let result = cli(
        "artifact-stats",
        None,
        br#"{"private-marker":"private-marker"}"#,
    );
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

#[cfg(target_os = "linux")]
fn private_dir() -> tempfile::TempDir {
    use std::{fs, os::unix::fs::PermissionsExt};
    let dir = tempfile::tempdir().unwrap_or_else(|_| panic!("unable to create private ledger"));
    fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700))
        .unwrap_or_else(|_| panic!("unable to restrict ledger access"));
    dir
}

#[cfg(target_os = "linux")]
fn status(dir: &std::path::Path) -> serde_json::Value {
    let out = cli("sandbox-status", Some(dir), b"");
    assert!(out.status.success(), "sandbox status failed");
    assert!(
        out.stderr.is_empty(),
        "unexpected sandbox status diagnostics"
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let fields = report.as_object().unwrap();
    assert_eq!(fields.len(), 6);
    for name in ["schema", "absent", "running", "paused", "exited", "other"] {
        assert!(report[name].is_u64(), "missing aggregate counter");
    }
    assert_eq!(report["schema"], 1);
    report
}

#[cfg(target_os = "linux")]
fn check_tracked_batch(
    input: &[u8],
    request: &serde_json::Value,
    expected: &std::collections::BTreeMap<String, String>,
) {
    use renovo::sandbox::inspection::Ledger;
    use std::{
        fs,
        os::unix::fs::MetadataExt,
        time::{Duration, Instant},
    };
    let dir = private_dir();
    let output = cli("tracked-artifacts", Some(dir.path()), input);
    assert!(output.status.success(), "tracked batch rejected");
    assert!(
        output.stderr.is_empty(),
        "unexpected tracked batch diagnostics"
    );
    let files: std::collections::BTreeMap<String, String> =
        serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        files == *expected,
        "tracked and untracked batch outputs differed"
    );
    // Reopen from a separate process boundary after the writer exits.
    // The strict reader checks all owner, link, permission and name rules.
    let ledger = Ledger::open(dir.path()).unwrap();
    let records = ledger.entries().unwrap();
    assert_eq!(records.len(), 3);
    let mut actual: Vec<_> = records.values().map(String::as_str).collect();
    let mut images: Vec<_> = request["managers"]
        .as_object()
        .unwrap()
        .values()
        .map(|policy| policy["image"].as_str().unwrap())
        .collect();
    actual.sort_unstable();
    images.sort_unstable();
    assert!(
        actual == images,
        "ledger did not cover exactly the approved images"
    );
    for (name, image) in &records {
        let file = dir.path().join(name);
        assert_eq!(fs::metadata(&file).unwrap().mode() & 0o7777, 0o600);
        assert!(
            fs::read_to_string(&file).unwrap() == format!("RENOVO/1 {name} {image}\n"),
            "unexpected private record fields"
        );
    }
    drop(ledger);

    // Podman can finish its --rm cleanup just after the attached client exits.
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let report = status(dir.path());
        if report
            == serde_json::json!({"schema":1,"absent":3,"running":0,"paused":0,"exited":0,"other":0})
        {
            break;
        }
        assert!(Instant::now() < until, "tracked containers still present");
        std::thread::sleep(Duration::from_millis(150));
    }
    let reuse = cli("tracked-artifacts", Some(dir.path()), input);
    assert!(
        !reuse.status.success(),
        "a second batch reused the existing ledger"
    );
    assert!(reuse.stdout.is_empty());
    let recovered = Ledger::open(dir.path()).unwrap().entries().unwrap();
    assert!(recovered == records, "inspection altered the launch ledger");
}

#[cfg(target_os = "linux")]
#[test]
fn empty_ledger_and_preflight_rejections_require_no_runtime() {
    use std::{fs, os::unix::fs::PermissionsExt};
    let dir = private_dir();
    let path = dir.path();
    assert!(
        status(path)
            == serde_json::json!({"schema":1,"absent":0,"running":0,"paused":0,"exited":0,"other":0})
    );
    let failure = cli(
        "tracked-artifacts",
        Some(path),
        br#"{"private-marker":"private-marker"}"#,
    );
    assert!(!failure.status.success());
    assert!(failure.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&failure.stderr).contains("private-marker"));
    assert!(fs::read_dir(path).unwrap().next().is_none());

    fs::set_permissions(path, fs::Permissions::from_mode(0o750)).unwrap();
    let denied = cli("sandbox-status", Some(path), b"");
    assert!(!denied.status.success());
    assert!(denied.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&denied.stderr).contains(path.to_str().unwrap()));
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    let marker = path.join("renovo-BBccddeeff00112233445566");
    fs::write(&marker, "private-marker").unwrap();
    fs::set_permissions(&marker, fs::Permissions::from_mode(0o600)).unwrap();
    let denied = cli("sandbox-status", Some(path), b"");
    assert!(!denied.status.success());
    assert!(denied.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&denied.stderr).contains("private-marker"));
    assert_eq!(fs::read_to_string(marker).unwrap(), "private-marker");
}

#[cfg(target_os = "linux")]
fn host_marker() -> tempfile::TempDir {
    use std::{fs, os::unix::fs::PermissionsExt};
    let private = tempfile::Builder::new()
        .prefix("renovo-fixture-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in("/tmp")
        .unwrap_or_else(|_| panic!("private probe setup failed"));
    let marker = private.path().join("probe");
    fs::write(&marker, "synthetic-only").unwrap();
    fs::set_permissions(&marker, fs::Permissions::from_mode(0o600)).unwrap();
    private
}

#[cfg(target_os = "linux")]
#[test]
fn only_the_private_fixture_is_needed_to_resolve_the_probe() {
    use renovo::isolation::scoped::local::{PrivateFiles, SecretStore};
    use std::time::{Duration, Instant};
    let private = host_marker();
    let mut store = PrivateFiles::open(private.path()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    assert!(
        store
            .resolve("probe", deadline)
            .is_ok_and(|m| m.as_str() == "synthetic-only")
    );
    assert!(store.resolve("unprovisioned", deadline).is_err());
}

#[cfg(target_os = "linux")]
fn isolated_processes(rows: &str) -> Option<[u32; 2]> {
    let mut processes = rows.lines().map(|row| {
        let mut columns = row.split_ascii_whitespace();
        let pid = columns.next()?.parse::<u32>().ok()?;
        (pid > 1 && columns.all(|mount| mount == "tmpfs")).then_some(pid)
    });
    let first = processes.next()??;
    let second = processes.next()??;
    (first != second && processes.next().is_none()).then_some([first, second])
}

#[cfg(target_os = "linux")]
#[test]
fn host_observation_requires_two_live_processes_and_no_host_mounts() {
    assert_eq!(isolated_processes("10 tmpfs\n11\n"), Some([10, 11]));
    for rows in [
        "10",
        "1\n11",
        "10\n0",
        "10\n10",
        "10\n11\n12",
        "10 bind\n11",
        "10\n11 tmpfs volume",
    ] {
        assert!(isolated_processes(rows).is_none());
    }
}

#[cfg(target_os = "linux")]
fn separate_worker_cgroups(broker: &str, first: &str, second: &str) -> bool {
    fn unified(input: &str) -> Option<&std::path::Path> {
        let mut rows = input
            .strip_suffix('\n')?
            .split('\n')
            .filter_map(|row| row.strip_prefix("0::"));
        let path = rows.next()?;
        let relative = path.strip_prefix('/')?;
        if rows.next().is_some()
            || path.ends_with(" (deleted)")
            || (!relative.is_empty()
                && relative
                    .split('/')
                    .any(|part| matches!(part, "" | "." | "..")))
        {
            return None;
        }
        Some(std::path::Path::new(path))
    }

    let [Some(host), Some(a), Some(b)] = [broker, first, second].map(unified) else {
        return false;
    };
    // A common delegated parent is fine. Neither job's controller limits
    // may cover the other worker or the supervisor itself.
    !a.starts_with(b) && !b.starts_with(a) && !host.starts_with(a) && !host.starts_with(b)
}

#[cfg(target_os = "linux")]
#[test]
fn host_requires_separate_live_worker_cgroup_subtrees() {
    let first = "0::/jobs/a\n";
    let second = "0::/jobs/ab\n";
    for host in ["0::/\n", "0::/jobs\n", "0::/broker\n"] {
        assert!(separate_worker_cgroups(host, first, second));
    }
    assert!(separate_worker_cgroups(
        "0::/system.slice/runner.service\n",
        "0::/user.slice/user-1001.slice/user@1001.service/user.slice/libpod-aaa.scope\n",
        "0::/user.slice/user-1001.slice/user@1001.service/user.slice/libpod-bbb.scope\n",
    ));
    for other in [
        first,
        "0::/\n",
        "0::/jobs\n",
        "0::/jobs/a/child\n",
        "0::/broker\n",
        "0::/jobs/a/../ab\n",
        "0::/jobs/b (deleted)\n",
        "0::/jobs/b\n0::/jobs/c\n",
        "0::/jobs/b",
        "1:memory:/jobs/b\n",
    ] {
        assert!(!separate_worker_cgroups("0::/broker/init\n", first, other));
        assert!(!separate_worker_cgroups("0::/broker/init\n", other, first));
    }
}

#[cfg(target_os = "linux")]
fn isolated_from_broker(ids: [&str; 2], broker: u32) -> bool {
    use std::{
        fs,
        os::unix::fs::MetadataExt,
        process::{Command, Stdio},
    };

    // Only the two image-checked full IDs from this disposable ledger.
    // Never request the complete container configuration or environment.
    let inspect = || {
        let mut command = Command::new("/usr/bin/timeout");
        command
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .current_dir("/")
            .args([
                "--kill-after=1s",
                "3s",
                "/usr/bin/podman",
                "container",
                "inspect",
                "--format",
                "{{.State.Pid}} {{range .Mounts}}{{.Type}} {{end}}",
            ])
            .args(ids)
            .stdin(Stdio::null())
            .stderr(Stdio::null());
        for key in ["HOME", "XDG_RUNTIME_DIR"] {
            if let Some(value) = std::env::var_os(key) {
                command.env(key, value);
            }
        }
        let output = command.output().ok()?;
        if !output.status.success() {
            return None;
        }
        isolated_processes(std::str::from_utf8(&output.stdout).ok()?)
    };
    let Some(pids) = inspect() else { return false };
    // Observe both jobs in the host namespace. Inside the private
    // namespaces both jobs can legitimately see the same root label.
    let Ok(host) = fs::read_to_string("/proc/self/cgroup") else {
        return false;
    };
    let [Some(first), Some(second)] = pids.map(|pid| {
        let uid = fs::metadata(format!("/proc/{pid}")).ok()?.uid();
        if uid == 0 || uid == broker {
            return None;
        }
        fs::read_to_string(format!("/proc/{pid}/cgroup")).ok()
    }) else {
        return false;
    };
    separate_worker_cgroups(&host, &first, &second) && inspect() == Some(pids)
}

// The resolver can use HOME outside its manifest workspace. Prove these
// directories stay private even after each tool has updated its own caches.
#[cfg(target_os = "linux")]
const PAIR_HOME: &str = r##"
case "$1" in
    npm) own="$HOME/.npmrc"; other="$HOME/.bundle/config" ;;
    bundler) own="$HOME/.bundle/config"; other="$HOME/.npmrc"; mkdir "$HOME/.bundle" ;;
    *) exit 1 ;;
esac
broker="$HOME/$5"
ceiling=$6
label="# isolated $1"
test ! -e "$own"
test ! -L "$own"
printf '%s\n' "$label" > "$own"
read_record() {
    IFS= read -r record
    extra=
    if IFS= read -r extra || test -n "$extra"; then exit 1; fi
}
positive() {
    case "$1" in ''|*[!0-9]*|0*) exit 1 ;; esac
}
check_home() {
    test -f "$own"
    test ! -L "$own"
    read_record < "$own"
    test "$record" = "$label"
    test ! -e "$other"
    test ! -L "$other"
    test ! -e "$broker"
    test ! -L "$broker"
    test ! -r "$broker/probe"
    read_record < "/sys/fs/cgroup/memory.max"
    positive "$record"
    test "$record" -le "$ceiling"
    read_record < "/sys/fs/cgroup/pids.max"
    positive "$record"
    test "$record" -le 64
    read_record < "/sys/fs/cgroup/cpu.max"
    case "$record" in *" "*) ;; *) exit 1 ;; esac
    quota=${record%% *}
    period=${record#* }
    positive "$quota"
    positive "$period"
    test "$quota" -le "$period"
    read_record < "/sys/fs/cgroup/memory.current"
    positive "$record"
    read_record < "/sys/fs/cgroup/pids.current"
    positive "$record"
}
check_home
"##;

#[cfg(target_os = "linux")]
#[test]
fn paired_home_probe_rechecks_files_and_limits_after_resolution() {
    use std::{fs, process::Command};

    let probe = |manager: &str, change: &str| {
        let home = tempfile::tempdir().unwrap();
        fs::write(home.path().join("memory.max"), "134217728\n").unwrap();
        fs::write(home.path().join("pids.max"), "64\n").unwrap();
        fs::write(home.path().join("cpu.max"), "10000 20000\n").unwrap();
        fs::write(home.path().join("memory.current"), "8192\n").unwrap();
        fs::write(home.path().join("pids.current"), "1\n").unwrap();
        let checks = PAIR_HOME.replace("/sys/fs/cgroup/", "$HOME/");
        let script = format!("set -eu\n{checks}\n{change}\nprintf ready\ncheck_home");
        let result = Command::new("/bin/sh")
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", home.path())
            .current_dir(home.path())
            .args([
                "-c",
                &script,
                "probe",
                manager,
                "",
                "",
                "",
                "broker",
                "134217728",
            ])
            .output()
            .unwrap();
        assert_eq!(result.stdout, b"ready");
        result.status.success()
    };
    for manager in ["npm", "bundler"] {
        assert!(probe(manager, ":"));
        for change in [
            r#"mkdir -p "$(dirname "$other")"; touch "$other""#,
            r#"printf '%s\n' replaced > "$own""#,
            r#"mkdir "$broker"; touch "$broker/probe""#,
            r#"ln -s missing "$broker""#,
            r#"echo 134217729 > "$HOME/memory.max""#,
            r#"echo max > "$HOME/memory.max""#,
            r#"echo 65 > "$HOME/pids.max""#,
            r#"printf 'appended' >> "$own""#,
            r#"echo 64 >> "$HOME/pids.max""#,
            r#"echo '10001 10000' > "$HOME/cpu.max""#,
            r#"echo 'max 10000' > "$HOME/cpu.max""#,
            r#"echo '1 1 1' > "$HOME/cpu.max""#,
            r#"printf '10000 20000' > "$HOME/cpu.max""#,
            r#"echo 0 > "$HOME/memory.current""#,
            r#"rm "$HOME/pids.current""#,
        ] {
            assert!(!probe(manager, change));
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires rootless Podman, RENOVO_NPM_IMAGE and RENOVO_BUNDLER_IMAGE"]
fn scoped_npm_and_bundler_workers_overlap_then_disappear() {
    use renovo::isolation::scoped::local::{PrivateFiles, SecretStore};
    use renovo::sandbox::{
        Cancellation, SandboxError,
        inspection::{Ledger, Observation, State, run_tracked_offline},
    };
    use std::{
        fs,
        os::unix::fs::MetadataExt,
        thread,
        time::{Duration, Instant},
    };

    // The probe supplies only fixed synthetic input. The two command strings
    // never receive each other's manifests. Real repository data must use the
    // stdin-only artifact bridge, which has its own generation tests above.
    const SETUP: &str = r#"
set -eu
umask 077
test "$(id -u)" = 65534
test "$(id -g)" = 65534
test "$HOME" = /tmp
test "$(pwd)" = /tmp
test -z "${NPM_TOKEN+x}${NODE_AUTH_TOKEN+x}${BUNDLE_RUBYGEMS__ORG+x}${DOCKER_AUTH_CONFIG+x}"
root=0
scratch=0
while read -r device point fs options tail; do
    case "$point,$fs,$options," in
        /,*,ro,*) root=1 ;;
        /tmp,tmpfs,rw,*) scratch=1 ;;
    esac
done < /proc/mounts
test "$root$scratch" = 11
loopback=0
while read -r iface tail; do
    case "$iface" in
        lo:) loopback=1 ;;
        *:) exit 1 ;;
    esac
done < /proc/net/dev
test "$loopback" = 1
test ! -e "/tmp/$5"
test ! -r "/tmp/$5/probe"
mkdir workspace
cd workspace
printf '%s' "$1" > owner
"#;
    const NPM: &str = r#"
printf '%s\n' '{"name":"npm-only","version":"1.0.0","scripts":{"postinstall":"touch unexpected"}}' > package.json
npm_config_cache=/tmp/npm-cache npm install --offline --package-lock-only --ignore-scripts --no-audit --no-fund --no-update-notifier
node -e 'if (require("./package-lock.json").packages[""].name !== "npm-only") process.exit(1)'
"#;
    const BUNDLER: &str = r#"
printf '%s\n' "source 'https://rubygems.org'" "gem 'rake', '>= 13'" > Gemfile
BUNDLE_APP_CONFIG=/tmp/bundle-config BUNDLE_USER_HOME=/tmp/bundle-home bundle lock --local
ruby -rrake -e 'abort unless File.readlines("Gemfile.lock", chomp: true).include?("    rake (#{Rake::VERSION})")'
"#;
    const VERIFY: &str = r#"
i=0
while test "$i" -lt 6; do
    check_home
    test "$(cat owner)" = "$1"
    test -f "$2"
    test ! -e "$3"
    test ! -e "$4"
    test ! -e unexpected
    sleep 1
    i=$((i+1))
done
"#;

    let npm =
        std::env::var("RENOVO_NPM_IMAGE").unwrap_or_else(|_| panic!("invalid npm image setting"));
    let ruby = std::env::var("RENOVO_BUNDLER_IMAGE")
        .unwrap_or_else(|_| panic!("invalid Bundler image setting"));
    assert!(npm != ruby, "expected two distinct pinned images");
    let dir = private_dir();
    let ledger = Ledger::open(dir.path()).unwrap();
    let broker = fs::metadata("/proc/self").unwrap().uid();
    assert!(broker != 0, "this test requires a rootless broker");
    let private = host_marker();
    let mut store = PrivateFiles::open(private.path()).unwrap();
    let mut check_host = || {
        assert!(
            store
                .resolve("probe", Instant::now() + Duration::from_secs(5))
                .is_ok_and(|marker| marker.as_str() == "synthetic-only")
        );
    };
    check_host();
    let basename = private.path().file_name().unwrap().to_str().unwrap();
    let run = |image: &str, script: &str, inputs: [&str; 4]| {
        let shell = [SETUP, PAIR_HOME, script, VERIFY].concat();
        let memory_mib = if inputs[0] == "npm" { 512 } else { 384 };
        let ceiling = (memory_mib * 1024_u32 * 1024).to_string();
        let mut args = vec!["/bin/sh", "-c", &shell, "probe"];
        args.extend(inputs);
        args.push(basename);
        args.push(&ceiling);
        run_tracked_offline(
            image,
            &args,
            Limits {
                memory_mib,
                timeout_secs: 90,
            },
            &Cancellation::default(),
            |record| {
                ledger.record(record)?;
                // Wait for both Podman preflights before either launch. Never
                // block forever on a barrier if the other image is unavailable.
                let until = Instant::now() + Duration::from_secs(15);
                while ledger.entries()?.len() != 2 {
                    if Instant::now() >= until {
                        return Err(SandboxError::TimedOut);
                    }
                    thread::sleep(Duration::from_millis(50));
                }
                Ok(())
            },
        )
    };
    thread::scope(|scope| {
        let first = scope.spawn(|| {
            run(
                &npm,
                NPM,
                ["npm", "package-lock.json", "Gemfile", "Gemfile.lock"],
            )
        });
        let second = scope.spawn(|| {
            run(
                &ruby,
                BUNDLER,
                [
                    "bundler",
                    "Gemfile.lock",
                    "package.json",
                    "package-lock.json",
                ],
            )
        });
        let until = Instant::now() + Duration::from_secs(60);
        let mut overlap = false;
        while !first.is_finished() && !second.is_finished() && Instant::now() < until {
            if ledger.entries().unwrap().len() == 2
                && ledger.inspect().is_ok_and(|states| {
                    let mut ids = states.values().filter_map(|state| match state {
                        Observation::Present { id, state: State::Running } => Some(id.as_str()),
                        _ => None,
                    });
                    states.len() == 2 && matches!((ids.next(), ids.next()), (Some(a), Some(b)) if isolated_from_broker([a,b], broker))
                })
            {
                check_host();
                overlap = true;
                break;
            }
            thread::sleep(Duration::from_millis(200));
        }
        let a = first.join().unwrap();
        let b = second.join().unwrap();
        assert_eq!(a, Ok(()), "npm workspace check failed");
        assert_eq!(b, Ok(()), "Bundler workspace check failed");
        assert!(
            overlap,
            "failed to confirm concurrent UID, cgroup and mount isolation"
        );
    });

    let records = ledger.entries().unwrap();
    assert_eq!(records.len(), 2);
    for image in [&npm, &ruby] {
        assert!(records.values().any(|value| value == image));
    }
    await_cleanup(&ledger, 2);
}

#[test]
#[ignore = "requires rootless Podman and RENOVO_BUNDLER_IMAGE"]
fn bundler_graph_matches_offline_rubygems_requirements() {
    use renovo::lockfile::bundler::graph::verify;

    // Only generated numeric selections reach Ruby. Neither a Gemfile nor
    // the lock text is evaluated by the reference process.
    let mut rows = Vec::new();
    for (literal, canonical) in [
        ("1.2.3", "= 1.2.3"),
        ("=1.2", "= 1.2"),
        ("!=1.2", "!= 1.2"),
        ("!= 1.2.3", "!= 1.2.3"),
        (">1.2", "> 1.2"),
        (">=1.2.3", ">= 1.2.3"),
        ("< 2", "< 2"),
        ("<=1.2", "<= 1.2"),
        ("~>1", "~> 1"),
        ("~> 1.2", "~> 1.2"),
        ("~>1.2.3", "~> 1.2.3"),
    ] {
        let header = "source 'https://rubygems.org'\nruby '3.2.1'\n";
        let manifest = format!("{header}gem 'app', '{literal}'\n");
        for selected in [
            "0.9.9", "1.0.0", "1.1.9", "1.2.0", "1.2.2", "1.2.3", "1.2.4", "1.3.0", "2.0.0",
        ] {
            let lock = format!(
                "GEM
  remote: https://rubygems.org/
  specs:
    app ({selected})

PLATFORMS
  ruby

DEPENDENCIES
  app ({canonical})

RUBY VERSION
   ruby 3.2.1p10

BUNDLED WITH
   2.3.0
"
            );
            let accepted = verify(&manifest, &lock).is_ok();
            rows.push((literal, canonical, selected, accepted));
        }
    }
    assert_eq!(rows.len(), 99);
    let input = serde_json::to_string(&rows).unwrap();
    let probe = r#"
require "json"
require "rubygems"
rows = JSON.parse(ARGV.fetch(0))
exit 1 unless rows.size == 99
rows.each do |literal, canonical, selected, accepted|
  req = Gem::Requirement.new(literal)
  exit 1 unless req.requirements.size == 1
  exit 1 unless req.requirements.first.join(" ") == canonical
  exit 1 unless req.satisfied_by?(Gem::Version.new(selected)) == accepted
end
"#;
    let image = std::env::var("RENOVO_BUNDLER_IMAGE").expect("missing Ruby image");
    renovo::sandbox::run_offline(
        &image,
        &["/usr/bin/env", "ruby", "-e", probe, &input],
        Limits {
            memory_mib: 512,
            timeout_secs: 60,
        },
    )
    .expect("RubyGems requirement comparison failed");
}

#[test]
#[ignore = "requires rootless Podman and the preloaded fixed RENOVO_BUNDLER_IMAGE"]
fn bundler_metadata_only_exact_pair_and_range_maintenance() {
    // Independent reference only: this uses the existing pinned Ruby image,
    // fabricates only inert archive metadata in a networkless read-only
    // container, and compares complete raw lock/hash constraints. A native
    // verifier hold remains a recorded difference, not a source success.
    let image = std::env::var("RENOVO_BUNDLER_IMAGE").expect("missing fixed Ruby image");
    let wrapper = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("scripts/bundler_leaf_private_reference.py");
    let run = std::process::Command::new("python3")
        .arg("-IB")
        .arg(wrapper)
        .args(["--image", &image, "--binary", env!("CARGO_BIN_EXE_renovo")])
        .output()
        .expect("Bundler source reference runner unavailable");
    if !run.status.success() {
        let parsed = (run.stdout.len() <= 4096)
            .then(|| serde_json::from_slice::<serde_json::Value>(&run.stdout).ok())
            .flatten();
        let clean = |value: &serde_json::Value, key: &str| {
            value[key]
                .as_str()
                .filter(|text| {
                    !text.is_empty()
                        && text.len() <= 64
                        && text.bytes().all(|byte| {
                            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_'
                        })
                })
                .map(str::to_owned)
        };
        let failure = parsed.as_ref().and_then(|value| {
            let stage = clean(value, "fixture_failure_stage")?;
            let reason = clean(value, "fixture_failure_reason")?;
            let status = value["fixture_failure_status"].as_u64().filter(|status| (1..=255).contains(status))?;
            let mut failure = serde_json::json!({"stage":stage,"reason":reason,"status":status});
            if let Some(version) = value["fixture_bundler_version"].as_str()
                && version.split('.').count() == 3
                && version.split('.').all(|part| !part.is_empty() && part.len() <= 4
                    && part.bytes().all(|byte| byte.is_ascii_digit()))
            {
                failure["bundler_version"] = serde_json::json!(version);
            }
            Some(failure)
        }).unwrap_or_else(|| serde_json::json!({
            "stage":"wrapper_unclassified", "reason":"no_bounded_marker", "status":run.status.code()
        }));
        println!(
            "Bundler ordinary evidence: {}",
            serde_json::json!({"failure":failure})
        );
        panic!("Bundler ordinary fixture failed");
    }
    assert!(run.stdout.len() < 512 * 1024);
    assert!(run.stderr.is_empty());
    let report = String::from_utf8(run.stdout).unwrap();
    let lines = report.lines().collect::<Vec<_>>();
    assert_eq!(lines.len(), 2);
    let fixed: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    let replay: serde_json::Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(fixed["isolation_preflight"], true);
    assert_eq!(fixed["network_requests"], 0);
    assert_eq!(fixed["installations"], 0);
    assert_eq!(fixed["package_builds"], 0);
    assert_eq!(fixed["scope"], "inert_synthetic_metadata_only");
    assert_eq!(fixed["archive_receipts"].as_array().unwrap().len(), 3);
    assert_eq!(fixed["native_sha256"].as_str().unwrap().len(), 64);
    for mode in ["paired", "maintenance"] {
        assert_eq!(replay[mode]["repeat_same"], true);
        for field in [
            "old_manifest_sha256",
            "new_manifest_sha256",
            "old_lock_sha256",
            "new_lock_sha256",
        ] {
            let hash = replay[mode][field].as_str().unwrap();
            assert_eq!(hash.len(), 64);
            assert!(
                hash.bytes()
                    .all(|byte| byte.is_ascii_digit() || matches!(byte, b'a'..=b'f'))
            );
        }
    }
    // Same isolated execution, bounded synthetic summary only. Keep this
    // prefix in the CI test output filter so exact observed per-mode
    // evidence can be recovered without an extra solver run.
    println!(
        "Bundler ordinary evidence: {}",
        serde_json::json!({"fixed":fixed,"modes":replay})
    );
}
