//! Inventory sorting must not change Docker planning ties.
use renovo::{planner, providers, registry};
use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, Stdio};

const CONFIG: &str = "{versioning:'docker',separateMajorMinor:false}";
const IMAGE: &str = "org/image";

#[test]
fn ordered_registry_and_hub_ties_survive_replanning() -> Result<(), String> {
    let text = "FROM org/image:1.2\n";
    let deps = providers::extract("Dockerfile", text)?;
    let rows = [
        (r#"{"tags":["1.3","v1.3","1.3"]}"#, ["v1.3", "1.3"]),
        (r#"{"tags":["v1.3","1.3","v1.3"]}"#, ["1.3", "v1.3"]),
        (
            r#"{"results":[{"name":"v1.3"},{"name":"1.3"}]}"#,
            ["v1.3", "1.3"],
        ),
        (
            r#"{"tags":[{"name":"v1.3"},{"name":"1.3"}],"has_additional":false}"#,
            ["v1.3", "1.3"],
        ),
    ];
    for (page, expected) in rows {
        let body = page.as_bytes();
        let inventory = registry::releases_for("docker", IMAGE, body)?;
        assert_eq!(inventory, ["1.3", "v1.3"]);
        let tags = registry::planning_releases_for("docker", IMAGE, body)?;
        assert_eq!(tags, expected);
        let releases = BTreeMap::from([("docker:org/image".into(), tags)]);
        let groups = planner::plan(CONFIG, &deps, &releases)?;
        let update = &groups[0].updates[0];
        assert_eq!(update.next, expected[1]);
        let patch = providers::edit(text, update)?;
        let updated = providers::extract("Dockerfile", &patch)?;
        assert!(planner::plan(CONFIG, &updated, &releases)?.is_empty());
    }
    Ok(())
}

#[test]
fn ambiguous_or_invalid_registry_pages_fail_before_output() {
    for raw in [
        r#"{"tags":["1.2"],"t\u0061gs":["1.3"]}"#,
        r#"{"name":"other","name":"org/image","tags":["1.3"]}"#,
        r#"{"results":[{"name":"wrong","n\u0061me":"1.3"}]}"#,
        r#"{"tags":[{"name":"wrong","name":"1.3"}],"has_additional":false}"#,
        r#"{"tags":[],"results":[]}"#,
        r#"{"tags":null,"results":[]}"#,
        r#"{"name":"other","tags":["1.3"]}"#,
        r#"{"tags":["bad\nvalue","1.3"]}"#,
        r#"{"results":[{"name":"1.3"},{}]}"#,
        r#"{"tags":[{"name":"1.3"}]}"#,
        r#"{"tags":[{"name":"1.3"}],"has_additional":1}"#,
        r#"{"tags":[{"name":"1.3"},"1.4"],"has_additional":false}"#,
        r#"{"tags":[{"name":"1.3"},{}],"has_additional":true}"#,
        r#"{"results":[{"name":"1.3"}],"has_additional":true}"#,
        r#"{"name":"other","tags":[{"name":"1.3"}],"has_additional":false}"#,
    ] {
        assert!(registry::planning_releases_for("docker", IMAGE, raw.as_bytes()).is_err());
        assert!(registry::releases_for("docker", IMAGE, raw.as_bytes()).is_err());
    }
}

#[test]
fn quay_redis_pages_preserve_the_pinned_datasource_example() -> Result<(), String> {
    let package = "bitnami/redis";
    let first = br#"{"tags":[{"name":"5.0.12"}],"has_additional":true}"#;
    let last = br#"{"tags":[],"has_additional":false}"#;
    let mut tags = registry::planning_releases_for("docker", package, first)?;
    tags.extend(registry::planning_releases_for("docker", package, last)?);
    assert_eq!(tags, ["5.0.12"]);
    let source = "FROM quay.io/bitnami/redis:5.0.11";
    let deps = providers::extract("Dockerfile", source)?;
    let releases = BTreeMap::from([("docker:quay.io/bitnami/redis".into(), tags)]);
    let groups = planner::plan(CONFIG, &deps, &releases)?;
    let patched = providers::edit(source, &groups[0].updates[0])?;
    assert_eq!(patched, "FROM quay.io/bitnami/redis:5.0.12");
    Ok(())
}

#[test]
fn planning_cli_preserves_order_while_inventory_cli_sorts() {
    for (command, expected) in [
        ("releases-for", ["1.3", "v1.3"]),
        ("releases-for-plan", ["v1.3", "1.3"]),
    ] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_renovo"))
            .env_clear()
            .args([command, "docker", IMAGE])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(br#"{"name":"org/image","tags":["v1.3","1.3"]}"#)
            .unwrap();
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        let actual: Vec<String> = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(actual, expected);
    }
}

#[test]
fn long_lists_do_not_reuse_semver_maxima_or_leak_across_orderings() -> Result<(), String> {
    let source = "FROM org/image:1.2\n";
    let deps = providers::extract("Dockerfile", source)?;
    let mut tags: Vec<_> = (0..40).map(|n| format!("1.{}", 10 + n)).collect();
    tags.extend(["v2.03", "2.3"].map(String::from));
    let mut releases = BTreeMap::from([("docker:org/image".into(), tags)]);
    for expected in ["2.3", "v2.03", "2.3"] {
        let groups = planner::plan(CONFIG, &deps, &releases)?;
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].updates[0].next, expected);
        releases.get_mut("docker:org/image").unwrap().reverse();
    }
    Ok(())
}
