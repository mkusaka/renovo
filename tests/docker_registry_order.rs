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
        r#"{"tags":[],"results":[]}"#,
        r#"{"tags":null,"results":[]}"#,
        r#"{"name":"other","tags":["1.3"]}"#,
        r#"{"tags":["bad\nvalue","1.3"]}"#,
        r#"{"results":[{"name":"1.3"},{}]}"#,
    ] {
        assert!(registry::planning_releases_for("docker", IMAGE, raw.as_bytes()).is_err());
    }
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
