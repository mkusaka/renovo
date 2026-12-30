//! Structural evidence only. None of these hashes authenticate an archive.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use renovo::lockfile::go_sums::inspect;
use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

const MODULE: &str = "module example.invalid/project
go 1.25
toolchain go1.26.1
require example.invalid/alpha v1.0.0

require (
  example.invalid/Beta v1.0.1-0.20251230000001-0123456789ab // indirect
  example.invalid/gamma v2.1.0+incompatible
  example.invalid/delta v0.0.1
)
";

fn sums() -> String {
    let digest = STANDARD.encode([1u8; 32]);
    format!(
        "example.invalid/alpha v1.0.0 h1:{digest}
example.invalid/alpha v1.0.0/go.mod h1:{digest}
example.invalid/Beta v1.0.1-0.20251230000001-0123456789ab/go.mod h1:{digest}
example.invalid/gamma v2.1.0+incompatible h1:{digest}
example.invalid/delta v0.0.2 h1:{digest}
example.invalid/beta v1.0.1-0.20251230000001-0123456789ab h1:{digest}
"
    )
}

#[test]
fn tool_packages_share_exact_module_coverage_without_inventing_rows() {
    let sample = include_str!("../fixtures/go-tools-sums.json");
    let report = renovo::lockfile::go_sums::read_report(sample.as_bytes()).unwrap();
    assert_eq!(
        json!(report),
        json!({
            "schema":1,"requirements":2,"checksum_rows":4,"both":2,
            "go_mod_only":0,"zip_only":0,"missing":0,"complete":true
        })
    );
    let sample: Value = serde_json::from_str(sample).unwrap();
    let manifest = sample["manifest"].as_str().unwrap();
    let lock = sample["lock"].as_str().unwrap();
    let historical = lock.replace("v1.0.1", "v1.0.0");
    let partial = inspect(manifest, &historical).unwrap();
    assert_eq!(json!(partial)["complete"], false);
    assert_eq!(json!(partial)["missing"], 1);
    let comment = manifest.replace("/cmd/serve", "/cmd/serve // tool");
    assert_eq!(json!(inspect(&comment, lock).unwrap()), json!(report));
}

#[test]
fn ambiguous_tool_owners_or_module_redirects_hold_the_entire_inspection() {
    let sample: Value =
        serde_json::from_str(include_str!("../fixtures/go-tools-sums.json")).unwrap();
    let manifest = sample["manifest"].as_str().unwrap();
    let lock = sample["lock"].as_str().unwrap();
    for changed in [
        manifest.replace("go 1.24", "go 1.23"),
        manifest.replace("go 1.24", "go 2.0"),
        manifest.replace("go 1.24", "go 1.24\ntoolchain go2.0.0"),
        manifest.replace("runtime/cmd", "runtimeextra/cmd"),
        manifest.replace("runtime/cmd", "app/cmd"),
        manifest.replace("runtime/cmd", "Runtime/cmd"),
        manifest.replace("runtime/cmd", "runtime/../cmd"),
        manifest.replace("runtime/cmd", "runtime//cmd"),
        manifest.replace("runtime/cmd", "runtime/cmd extra"),
        manifest.replace("runtime/cmd", &format!("runtime/{}cmd", "x/".repeat(63))),
        format!("{manifest}tool example.invalid/runtime/nested\n"),
        format!("{manifest}tool (\n)\n"),
        format!("{manifest}tool (\n  example.invalid/runtime/missing\n"),
        format!("{manifest}replace example.invalid/runtime => ./runtime\n"),
        format!(
            "{manifest}replace (\n  example.invalid/runtime => example.invalid/fork v1.0.0\n)\n"
        ),
        format!("{manifest}exclude example.invalid/runtime v1.0.0\n"),
        format!("{manifest}exclude (\n  example.invalid/runtime v1.0.0\n)\n"),
    ] {
        assert!(inspect(&changed, lock).is_err());
    }
}

#[test]
fn coverage_is_exact_and_does_not_substitute_other_versions() {
    let observed = json!(inspect(MODULE, &sums()).unwrap());
    assert_eq!(
        observed,
        json!({"schema":1,"requirements":4,"both":1,"zip_only":1,
        "go_mod_only":1,"missing":1,"checksum_rows":6,"complete":false})
    );
    let missing = json!(inspect(MODULE, "").unwrap());
    assert_eq!(missing["missing"], 4);
    assert_eq!(missing["complete"], false);
    let one = MODULE.split_once("require (").unwrap().0;
    let complete = json!(inspect(one, &sums()).unwrap());
    assert_eq!(complete["complete"], true);
}

#[test]
fn unsupported_directives_and_malformed_or_duplicate_sum_rows_are_held() {
    for extra in [
        "require (",
        "require example.invalid/alpha v1.0.1",
        "require (\n)",
        "go 1.26",
        "toolchain go1.27.1",
        "replace example.invalid/alpha => ./alpha",
        "exclude example.invalid/alpha v1.0.0",
        "require ../relative v1.2.3",
        "require example.invalid/a v1.2.3+other",
        "require example.invalid/project v0.0.1",
    ] {
        assert!(
            inspect(&format!("{MODULE}{extra}"), &sums()).is_err(),
            "{extra}"
        );
    }
    assert!(inspect(&MODULE.replace("go1.26.1", "go1.24.1"), &sums()).is_err());
    let digest = STANDARD.encode([1u8; 32]);
    for extra in [
        format!("example.invalid/alpha v1.0.0 h1:{digest}"),
        format!("example.invalid/bad v1.0.0 h1:{digest} trailing"),
        format!("example.invalid/bad v1.0.0 h2:{digest}"),
        format!("example.invalid/bad v1.0.0/go.mod/go.mod h1:{digest}"),
        format!("example.invalid/bad v1.0.0 h1:{}F=", &digest[..42]),
        format!("example.invalid/bad v1.0.0 h1:{}", STANDARD.encode([7; 31])),
        "example.invalid/bad v1.0.0 h1:bad".into(),
    ] {
        assert!(inspect(MODULE, &format!("{}{extra}", sums())).is_err());
    }
}

#[test]
fn cli_never_discloses_module_identities_or_checksums() {
    for schema in [1, 2] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .arg("inspect-go-sums")
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let body = json!({"schema":schema,"manifest":MODULE,"lock":sums()});
        child
            .stdin
            .take()
            .unwrap()
            .write_all(body.to_string().as_bytes())
            .unwrap();
        let output = child.wait_with_output().unwrap();
        if schema == 1 {
            assert!(output.status.success() && output.stderr.is_empty());
            assert_eq!(
                serde_json::from_slice::<Value>(&output.stdout).unwrap(),
                json!(inspect(MODULE, &sums()).unwrap())
            );
        } else {
            assert!(!output.status.success() && output.stdout.is_empty());
            let message = String::from_utf8_lossy(&output.stderr);
            assert!(!message.contains("example.invalid") && !message.contains("h1:"));
        }
    }
}

#[test]
fn path_majors_bind_requirements_and_historical_sum_rows() {
    let digest = STANDARD.encode([4; 32]);
    let other = "module example.org/project\ngo 1.24\nrequire example.org/decoy v0.1.0\n";
    for (path, version, valid) in [
        ("example.org/demo", "v1.2.3", true),
        ("example.org/demo", "v2.1.0+incompatible", true),
        ("example.org/demo", "v2.1.0", false),
        ("example.org/demo/v2", "v2.1.0", true),
        ("example.org/demo/v2", "v1.2.3", false),
        ("example.org/demo/v2", "v3.0.0+incompatible", false),
        ("example.org/demo/v1", "v1.2.3", false),
        ("example.org/demo/v0", "v0.1.0", false),
        ("example.org/demo/v02", "v2.1.0", false),
        ("example.org/demo/v2.0", "v1.2.3", false),
        ("example.org/demo/v2/tools", "v1.2.3", true),
        ("example.org/demo/v2beta", "v1.2.3", true),
        ("example.org/demo.v2", "v1.2.3", true),
        ("gopkg.in/warnings.v0", "v0.1.2", true),
        ("gopkg.in/warnings.v0", "v1.0.0", false),
        (
            "gopkg.in/check.v1",
            "v0.0.0-20161208181325-20d25e280405",
            true,
        ),
        ("gopkg.in/check.v1", "v0.0.0", false),
        ("gopkg.in/yaml.v2-unstable", "v2.2.0", true),
        ("gopkg.in/yaml.v2", "v3.0.0", false),
        ("gopkg.in/yaml", "v1.0.0", false),
        ("gopkg.in/yaml.v01", "v1.0.0", false),
    ] {
        let manifest = format!("{other}require {path} {version}\n");
        assert_eq!(inspect(&manifest, "").is_ok(), valid, "{path} {version}");
        for suffix in ["", "/go.mod"] {
            let row = format!("{path} {version}{suffix} h1:{digest}\n");
            assert_eq!(
                inspect(other, &row).is_ok(),
                valid,
                "{path} {version}{suffix}"
            );
        }
    }
}

#[test]
fn incompatible_go_edits_never_escape_planning_or_manual_review() -> Result<(), String> {
    use renovo::{Update, planner, providers};
    use std::collections::BTreeMap;
    for (path, old, next, valid) in [
        ("example.org/demo", "v0.1.0", "v1.0.0", true),
        ("example.org/demo", "v1.1.0", "v2.0.0+incompatible", false),
        (
            "example.org/demo",
            "v2.1.0+incompatible",
            "v2.1.1+incompatible",
            true,
        ),
        ("example.org/demo", "v2.1.0+incompatible", "v2.1.1", false),
        ("example.org/demo/v2", "v2.0.0", "v2.1.0", true),
        ("example.org/demo/v2", "v1.0.0", "v1.0.1", false),
        ("gopkg.in/x.v0", "v0.1.0", "v1.0.0", false),
        ("gopkg.in/x.v1", "v1.0.0", "v1.0.1", true),
    ] {
        let body = format!("module example.org/project\ngo 1.24\nrequire {path} {old}\n");
        let deps = providers::extract("go.mod", &body)?;
        assert_eq!(deps.len(), 1);
        let releases = BTreeMap::from([(format!("go:{path}"), vec![next.to_owned()])]);
        let groups = planner::plan("{}", &deps, &releases)?;
        assert_eq!(groups.len(), usize::from(valid), "{path} {next}");
        let update = Update {
            dep: deps[0].clone(),
            next: next.into(),
        };
        let result = providers::edit(&body, &update);
        assert_eq!(result.is_ok(), valid, "{path} {next}");
        if valid {
            let expected = body.replace(old, next);
            assert_eq!(result?, expected);
            assert_eq!(providers::edit(&body, &groups[0].updates[0])?, expected);
        }
    }
    Ok(())
}

#[test]
fn incompatible_releases_do_not_hide_an_eligible_patch() -> Result<(), String> {
    use renovo::{planner, providers};
    use std::collections::BTreeMap;
    let manifest = "module example.org/app\ngo 1.25\nrequire gopkg.in/warnings.v0 v0.1.2\n";
    let deps = providers::extract("go.mod", manifest)?;
    let mut versions = ["v1.0.0", "v0.1.4+custom", "v0.1.3"]
        .repeat(16)
        .into_iter()
        .map(String::from)
        .collect::<Vec<_>>();
    for _ in 0..2 {
        let releases = BTreeMap::from([("go:gopkg.in/warnings.v0".into(), versions.clone())]);
        let groups = planner::plan("{separateMajorMinor:false}", &deps, &releases)?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].updates.len(), 1);
        assert_eq!(groups[0].updates[0].next, "v0.1.3");
        versions.reverse();
    }
    Ok(())
}
