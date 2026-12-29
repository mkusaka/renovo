//! Audit the closed lookup policy against real extraction without network access.
use renovo::{
    Dependency,
    isolation::{Denied, lookup},
    providers,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn dependencies() -> Vec<Dependency> {
    let matrix: Value =
        serde_json::from_str(include_str!("../fixtures/provider-matrix.json")).unwrap();
    let mut dependencies = Vec::new();
    let mut read = |file: &str, text: &str| {
        let mut extracted = providers::extract(file, text).unwrap();
        assert_eq!(extracted.len(), 1, "expected one pin in {file}");
        dependencies.append(&mut extracted);
    };
    for (file, content) in matrix["files"].as_object().unwrap() {
        read(file, content.as_str().unwrap());
    }
    read(
        "requirements.yml",
        "roles:\n  - name: org.role\n    version: 1.2.3\n",
    );
    read(
        ".github/workflows/build.yml",
        "jobs:\n  build:\n    container: org/image:1.2.3\n",
    );
    read(
        ".github/workflows/test.yml",
        "jobs:\n  test:\n    runs-on: ubuntu-22.04\n",
    );
    read("deno.json", r#"{"imports":{"widget":"npm:widget@1.2.3"}}"#);
    read(
        "example.tf",
        r#"terraform {
  required_providers {
    aws = {
      source = "hashicorp/aws"
      version = "1.2.3"
    }
  }
}
"#,
    );
    read(".circleci/config.yml", "orbs:\n  demo: example/orb@1.2.3\n");
    read(
        "project.toml",
        "[[io.buildpacks.group]]\nid='example/pack'\nversion='1.2.3'\n",
    );
    read("Project.toml", "[compat]\njulia='1.2.3'\n");
    read("go.mod", "go 1.24\ntoolchain go1.25.1\n");
    for tool in ["node", "python", "ruby", "bun", "terraform", "rust", "go"] {
        read(".tool-versions", &format!("{tool} 1.2.3\n"));
        read(".prototools", &format!("{tool} = '1.2.3'\n"));
        read(".mise.toml", &format!("[tools]\n{tool} = '1.2.3'\n"));
    }
    dependencies
}

fn request(dep: &Dependency) -> Value {
    let workspace = dep.file.rsplit_once('/').map_or(".", |(dir, _)| dir);
    let scope = json!({
        "repository":"example/sample",
        "workspace":workspace,
        "manager":dep.manager,
        "datasource":dep.datasource,
        "package":dep.name
    });
    json!({"job":scope,"grant":{"scope":scope,"endpoint":"https://registry.example.invalid/releases","mode":"public","ttl_seconds":30}})
}

fn check(message: &Value) -> Result<(), Denied> {
    lookup::check(serde_json::to_vec(message).unwrap().as_slice())
}

#[test]
fn compiled_routes_equal_the_extracted_matrix_and_secondary_routes() {
    let deps = dependencies();
    let expected: BTreeSet<_> = deps
        .iter()
        .map(|dep| (dep.manager.as_str(), dep.datasource.as_str()))
        .collect();
    assert_eq!(lookup::PAIRS, expected.into_iter().collect::<Vec<_>>());
}

#[test]
fn every_lookup_checks_all_five_scope_fields_even_for_public_reads() {
    for dep in dependencies() {
        let mut message = request(&dep);
        assert_eq!(
            check(&message),
            Ok(()),
            "{} {}",
            dep.manager,
            dep.datasource
        );
        for field in [
            "repository",
            "workspace",
            "manager",
            "datasource",
            "package",
        ] {
            let old = message["job"][field].take();
            message["job"][field] = "different-scope".into();
            assert_eq!(check(&message), Err(Denied::OutsideJob));
            message["job"][field] = old;
        }
        message["grant"]["mode"] = "bearer".into();
        message["bearer"] = "synthetic-local-value".into();
        assert_eq!(check(&message), Ok(()));
        message["grant"]["scope"]["package"] = "different-package".into();
        assert_eq!(check(&message), Err(Denied::OutsideJob));
    }
}

#[test]
fn matching_unapproved_combinations_remain_denied() {
    let mut message = request(&dependencies()[0]);
    for (manager, source) in [
        ("npm", "docker"),
        ("bundler", "npm"),
        ("github-actions", "npm"),
        ("custom", "npm"),
        ("cargo", "unknown"),
        ("", ""),
    ] {
        for key in ["manager", "datasource"] {
            let value = if key == "manager" { manager } else { source };
            message["job"][key] = value.into();
            message["grant"]["scope"][key] = value.into();
        }
        assert_eq!(check(&message), Err(Denied::OutsideJob));
    }
}

#[test]
#[ignore = "requires direct public HTTPS access to registry.npmjs.org"]
fn live_public_picocolors_metadata() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let scope = json!({
        "repository":"example/sample","workspace":".","manager":"npm",
        "datasource":"npm","package":"picocolors"
    });
    let message = json!({"job":scope,"grant":{
        "scope":scope,"mode":"public","ttl_seconds":30,
        "endpoint":"https://registry.npmjs.org/picocolors"
    }});
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .arg("lookup")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("lookup CLI unavailable");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(&message).unwrap())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "public package metadata lookup failed"
    );
    let result: std::collections::BTreeMap<String, Vec<String>> =
        serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result.len(), 1);
    let releases = &result["npm:picocolors"];
    assert!(releases.iter().any(|version| version == "1.1.1"));
    assert!(releases.windows(2).all(|pair| pair[0] < pair[1]));
}

#[cfg(unix)]
#[test]
#[ignore = "public npm read through a one-shot supervisor channel"]
fn live_public_picocolors_metadata_separate_worker() {
    use std::{
        io::Write,
        os::{fd::OwnedFd, unix::net::UnixStream},
        process::{Command, Stdio},
    };
    let scope = json!({"repository":"example/sample","workspace":".","manager":"npm","datasource":"npm","package":"picocolors"});
    let grant = json!({"job":scope,"grant":{"scope":scope,"mode":"public","ttl_seconds":30,
        "endpoint":"https://registry.npmjs.org/picocolors"}});
    let (broker, reader) = UnixStream::pair().unwrap();
    let mut gateway = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .arg("lookup-channel")
        .stdin(Stdio::piped())
        .stdout(Stdio::from(OwnedFd::from(broker)))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let worker = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .arg("read-channel")
        .stdin(Stdio::from(OwnedFd::from(reader)))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    gateway
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(&grant).unwrap())
        .unwrap();
    let status = gateway.wait().unwrap();
    let output = worker.wait_with_output().unwrap();
    assert!(status.success() && output.status.success());
    let versions: Vec<String> = serde_json::from_slice(&output.stdout).unwrap();
    assert!(versions.iter().any(|version| version == "1.1.1"));
}

#[cfg(unix)]
#[test]
#[ignore = "public npm read with trusted process supervision"]
fn live_public_picocolors_metadata_supervised_pair() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let scope = json!({"repository":"example/sample","workspace":".","manager":"npm",
                       "datasource":"npm","package":"picocolors"});
    let grant = json!({"job":scope,"grant":{"scope":scope,"mode":"public","ttl_seconds":30,
                       "endpoint":"https://registry.npmjs.org/picocolors"}});
    let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .arg("lookup-paired")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(&grant).unwrap())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty());
    let versions: Vec<String> = serde_json::from_slice(&out.stdout).unwrap();
    assert!(versions.iter().any(|version| version == "1.1.1"));
    assert!(versions.windows(2).all(|pair| pair[0] < pair[1]));
}
