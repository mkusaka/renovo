//! Synthetic grants and HTTPS upstream. Only the positive path needs Podman.
use super::local_registry;
use crate::{
    Update,
    isolation::scoped::local::{PrivateFiles, Source, run_with_test_ca},
    providers,
    sandbox::inspection::{Ledger, Observation},
};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Unavailable,
    FirstUnavailable,
    Success,
    NpmConflict,
}

fn exercise(npm: &str, bundler: &str, rake: &str, cargo: Option<&str>, outcome: Outcome) {
    assert!(npm != bundler);
    semver::Version::parse(rake).unwrap();
    let server = local_registry();
    let root = tempfile::tempdir().unwrap();
    let directory = |name: &str| {
        let path = root.path().join(name);
        fs::create_dir(&path).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    };
    let write = |path: std::path::PathBuf, bytes: &[u8]| {
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .unwrap()
            .write_all(bytes)
            .unwrap();
    };
    let grants = directory("grants");
    let tokens = directory("tokens");
    let state = directory("used");
    let launches = directory("launches");

    let rev = "a".repeat(40);
    let issue = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let mut routes = Vec::new();
    let mut updates = Vec::new();
    let mut files = json!({});
    let mut managers = json!({});
    // The same workspace and identical npm/crate package names force the
    // broker to distinguish manager, datasource and per-route credentials.
    let mut sources = vec![
        (
            "web/package.json",
            if outcome == Outcome::NpmConflict {
                // npm rejects a conflicting direct-dependency override offline.
                r#"{"name":"fixture","version":"1.0.0","dependencies":{"demo":"1.0.0"},"overrides":{"demo":"2.0.0"}}"#
            } else {
                r#"{"name":"fixture","version":"1.0.0","dependencies":{"demo":"1.0.0"}}"#
            },
            if outcome == Outcome::Unavailable {
                "9.9.9"
            } else {
                "1.1.0"
            },
            npm,
            "job-npm".to_owned(),
        ),
        (
            "web/Gemfile",
            "source 'https://rubygems.org'\ngem 'rake', '12.0.0'\n",
            if outcome == Outcome::FirstUnavailable {
                "13.2.2"
            } else {
                rake
            },
            bundler,
            format!("job-rake-{rake}"),
        ),
    ];
    if let Some(image) = cargo {
        assert!(image != npm && image != bundler);
        sources.push((
            "web/Cargo.toml",
            "[package]\nname='probe'\nversion='0.1.0'\nedition='2024'\n[dependencies]\ndemo='=1.0.0'\n",
            "=1.1.0",
            image,
            "job-cargo".to_owned(),
        ));
    }
    let jobs = sources.len();
    for (file, manifest, next, image, endpoint) in sources {
        let dep = providers::extract(file, manifest).unwrap().remove(0);
        let handle = format!("only-{}", dep.manager);
        write(
            tokens.join(&handle),
            format!("synthetic-{endpoint}").as_bytes(),
        );
        routes.push(json!({"workspace":"web","manager":dep.manager,"datasource":dep.datasource,
            "package":dep.name,"endpoint":format!("https://127.0.0.1:{}/scoped/{endpoint}",server.port),"handle":handle}));
        managers[&dep.manager] = json!({"image":image,"memory_mib":512,"timeout_secs":90});
        files[file] = manifest.into();
        updates.push(Update {
            dep,
            next: next.into(),
        });
    }
    files["web/package-lock.json"] = json!({
        "name":"fixture","version":"1.0.0","lockfileVersion":3,"requires":true,
        "packages":{"":{"name":"fixture","version":"1.0.0","dependencies":{"demo":"1.0.0"}},
        "node_modules/demo":{"version":"1.1.0"}}
    })
    .to_string()
    .into();
    let input = serde_json::to_vec(&json!({
        "schema":1,"workers":jobs,"capacity_mib":1024,"managers":managers,
        "group":{"name":"weekly","updates":updates},"files":files
    }))
    .unwrap();
    let policy=serde_json::to_vec(&json!({
        "schema":2,"batch_sha256":format!("{:x}",Sha256::digest(&input)),
        "issued_at":issue,"expires_at":issue+60,"repository":"owner/repo","revision":rev,"routes":routes
    })).unwrap();
    let grant = grants.join("batch");
    write(grant.clone(), &policy);
    let ca = server.dir.path().join("cert.pem");
    if matches!(outcome, Outcome::Unavailable | Outcome::FirstUnavailable) {
        if outcome == Outcome::FirstUnavailable {
            // Bundler comes first. A subsequent read of the absent npm
            // credential would produce a distinct metadata admission error.
            fs::remove_file(tokens.join("only-npm")).unwrap();
        }
        let ledger = Ledger::open(&launches).unwrap();
        let mut source = Source::load(
            File::open(grant).unwrap(),
            Sha256::digest(&policy).into(),
            &state,
        )
        .unwrap();
        source.test_ca = Some(ca);
        let mut store = PrivateFiles::open(&tokens).unwrap();
        let mut stats = crate::dispatch::DispatchStats {
            queued_jobs: 42,
            ..Default::default()
        };
        let result = source.tracked_artifacts_measured(
            "owner/repo",
            &rev,
            &input,
            &mut store,
            &ledger,
            &mut stats,
        );
        assert_eq!(stats, crate::dispatch::DispatchStats::default());
        assert_eq!(fs::read_dir(&state).unwrap().count(), 1);
        assert!(matches!(result, Err("target version unavailable")));
        assert!(ledger.entries().unwrap().is_empty());
        return;
    }
    let output = directory("results");
    let mut request = serde_json::to_vec(&json!({
        "schema":1, "repository":"owner/repo", "revision":rev,
        "policy_sha256":format!("{:x}",Sha256::digest(&policy)),
        "policy":grant,"state":state,"secrets":tokens,"launches":launches,"output":output
    }))
    .unwrap();
    request.push(b'\n');
    request.extend(input);
    let summary = run_with_test_ca(&request[..], ca);
    assert_eq!(summary.success(), outcome == Outcome::Success);
    let ledger = Ledger::open(&launches).unwrap();
    let records = ledger.entries().unwrap();
    assert_eq!(fs::read_dir(&state).unwrap().count(), 1);
    let images = [npm, bundler].into_iter().chain(cargo);
    let recorded: std::collections::BTreeSet<_> = records.values().map(String::as_str).collect();
    assert_eq!(recorded.len(), records.len());
    assert!(recorded.contains(npm));
    assert!(recorded.is_subset(&images.collect()));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(15);
    while ledger
        .inspect()
        .unwrap()
        .values()
        .any(|state| *state != Observation::Absent)
    {
        assert!(
            std::time::Instant::now() < deadline,
            "offline worker still present"
        );
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    let report = serde_json::to_value(summary).unwrap();
    let mut stats = json!({"queued_jobs":jobs,"queued_mib":jobs*512,"pending_jobs":0,"pending_mib":0,
        "peak_reserved_mib":1024,"peak_outstanding_jobs":2,"budget_stalls":jobs-2,
        "accepted_jobs":jobs,"reserved_at_exit_mib":0});
    if outcome == Outcome::NpmConflict {
        // npm is the third admission in manager order. At least one earlier
        // worker succeeded, and the other may finish before cancellation.
        let accepted = report["stats"]["accepted_jobs"].as_u64().unwrap();
        assert!((1..=2).contains(&accepted));
        // Cancellation can reach the other admitted worker before it
        // finishes host checks and records its prelaunch identity.
        assert!(records.len() > accepted as usize);
        stats["accepted_jobs"] = accepted.into();
        assert!(report == json!({"schema":1,"success":false,"artifacts":null,"stats":stats}));
        assert!(fs::read_dir(output).unwrap().next().is_none());
        return;
    }
    assert_eq!(records.len(), jobs);
    let artifacts: std::collections::BTreeMap<String, String> =
        serde_json::from_reader(File::open(output.join("artifacts.json")).unwrap()).unwrap();
    assert!(
        report
            == json!({"schema":1,"success":true,"artifacts":{"schema":1,"files":jobs,
        "bytes":artifacts.values().map(String::len).sum::<usize>()},"stats":stats})
    );
    assert_eq!(artifacts.len(), jobs);
    if cargo.is_some() {
        let lock = toml_edit::ImDocument::parse(&artifacts["web/Cargo.lock"]).unwrap();
        let packages = lock["package"].as_array_of_tables().unwrap();
        assert_eq!(packages.len(), 2);
        assert!(
            packages
                .iter()
                .any(|p| p["name"].as_str() == Some("demo")
                    && p["version"].as_str() == Some("1.1.0"))
        );
        assert!(!artifacts["web/Cargo.lock"].contains("rake"));
        assert!(!artifacts["web/package-lock.json"].contains("probe"));
    }
    let node: serde_json::Value =
        serde_json::from_str(&artifacts["web/package-lock.json"]).unwrap();
    assert!(node["packages"][""]["dependencies"]["demo"] == "1.1.0");
    assert!(node["packages"]["node_modules/demo"]["version"] == "1.1.0");
    let ruby = &artifacts["web/Gemfile.lock"];
    assert!(ruby.contains(&format!("rake ({rake})")) && !ruby.contains("12.0.0"));
    assert!(!ruby.contains("demo") && !artifacts["web/package-lock.json"].contains("rake"));
    assert!(
        artifacts
            .values()
            .all(|artifact| !artifact.contains("synthetic-job-") && !artifact.contains("only-"))
    );
}

#[test]
#[ignore = "requires loopback TLS, curl, openssl and python3"]
fn loopback_metadata_auth_and_redirect_denial_stops_unlisted_target_before_dispatch() {
    let cargo = format!("sha256:{}", "c".repeat(64));
    exercise(
        &format!("sha256:{}", "a".repeat(64)),
        &format!("sha256:{}", "b".repeat(64)),
        "13.2.1",
        None,
        Outcome::FirstUnavailable,
    );
    for image in [None, Some(cargo.as_str())] {
        exercise(
            &format!("sha256:{}", "a".repeat(64)),
            &format!("sha256:{}", "b".repeat(64)),
            "13.2.1",
            image,
            Outcome::Unavailable,
        );
    }
}

#[test]
#[ignore = "requires local TLS and provisioned rootless npm and Bundler images"]
fn pinned_registry_then_offline_workers() {
    exercise(
        &std::env::var("RENOVO_NPM_IMAGE").unwrap(),
        &std::env::var("RENOVO_BUNDLER_IMAGE").unwrap(),
        &std::env::var("RENOVO_RAKE_VERSION").unwrap(),
        None,
        Outcome::Success,
    );
}

fn provisioned_triple(outcome: Outcome) {
    exercise(
        &std::env::var("RENOVO_NPM_IMAGE").unwrap(),
        &std::env::var("RENOVO_BUNDLER_IMAGE").unwrap(),
        &std::env::var("RENOVO_RAKE_VERSION").unwrap(),
        Some(&std::env::var("RENOVO_CARGO_IMAGE").unwrap()),
        outcome,
    );
}

#[test]
#[ignore = "requires loopback TLS and three provisioned rootless images"]
fn pinned_registry_then_offline_workers_charge_three_images_under_two_reservations() {
    provisioned_triple(Outcome::Success);
}

#[test]
#[ignore = "requires loopback TLS and three provisioned rootless images"]
fn pinned_registry_then_offline_workers_discard_partial_success_on_late_failure() {
    provisioned_triple(Outcome::NpmConflict);
}
