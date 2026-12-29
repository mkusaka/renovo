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

fn exercise(npm: &str, bundler: &str, rake: &str, available: bool) {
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
    for (file, manifest, next, image, endpoint) in [
        (
            "web/package.json",
            r#"{"name":"fixture","version":"1.0.0","dependencies":{"demo":"1.0.0"}}"#,
            if available { "1.1.0" } else { "9.9.9" },
            npm,
            "job-npm".to_owned(),
        ),
        (
            "web/Gemfile",
            "source 'https://rubygems.org'\ngem 'rake', '12.0.0'\n",
            rake,
            bundler,
            format!("job-rake-{rake}"),
        ),
    ] {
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
        "schema":1,"workers":2,"capacity_mib":1024,"managers":managers,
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
    if !available {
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
    assert!(summary.success());
    let ledger = Ledger::open(&launches).unwrap();
    let records = ledger.entries().unwrap();
    assert_eq!(fs::read_dir(&state).unwrap().count(), 1);
    let artifacts: std::collections::BTreeMap<String, String> =
        serde_json::from_reader(File::open(output.join("artifacts.json")).unwrap()).unwrap();
    assert!(
        serde_json::to_value(summary).unwrap()
            == json!({"schema":1,"success":true,"artifacts":{"schema":1,"files":2,"bytes":artifacts.values().map(String::len).sum::<usize>()},
            "stats":{"queued_jobs":2,"queued_mib":1024,"pending_jobs":0,"pending_mib":0,
                "peak_reserved_mib":1024,"peak_outstanding_jobs":2,"budget_stalls":0,"accepted_jobs":2,"reserved_at_exit_mib":0}})
    );
    assert_eq!(records.len(), 2);
    for image in [npm, bundler] {
        assert!(records.values().any(|id| id == image));
    }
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
    assert_eq!(artifacts.len(), 2);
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
    exercise(
        &format!("sha256:{}", "a".repeat(64)),
        &format!("sha256:{}", "b".repeat(64)),
        "13.2.1",
        false,
    );
}

#[test]
#[ignore = "requires local TLS and provisioned rootless npm and Bundler images"]
fn pinned_registry_then_offline_workers() {
    exercise(
        &std::env::var("RENOVO_NPM_IMAGE").unwrap(),
        &std::env::var("RENOVO_BUNDLER_IMAGE").unwrap(),
        &std::env::var("RENOVO_RAKE_VERSION").unwrap(),
        true,
    );
}
