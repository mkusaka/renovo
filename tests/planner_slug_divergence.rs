//! Pinned Renovate collisions deliberately excluded from the equality corpus.
//! The capture stores applyPackageRules titles/slugs and branchifyUpgrades
//! membership for the same synthetic candidates as scripts/presets_oracle.py.
//! Replay each options object after the upstream group:recommended preset.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    io::Write,
    process::{Command, Stdio},
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Partition = BTreeMap<String, Vec<String>>;

fn replay(key: &str) -> Result<(Value, Partition, Partition)> {
    let snapshot = include_bytes!("../fixtures/presets/recommended.snapshot.json");
    let reference: Value = serde_json::from_str(include_str!(
        "../fixtures/presets/recommended.reference.json"
    ))?;
    let capture: Value = serde_json::from_str(include_str!("fixtures/preset_collisions.json"))?;
    assert_eq!(capture["revision"], reference["revision"]);
    assert_eq!(
        capture["snapshot_sha256"],
        format!("{:x}", Sha256::digest(snapshot))
    );
    let case = &capture["cases"][key];
    let upstream: Partition = serde_json::from_value(case["branches"].clone())?;
    let mut request: Value = serde_json::from_slice(snapshot)?;
    let mut options = case["options"].clone();
    options["extends"] = json!(["renovo:recommendedGroups"]);
    request["config"] = Value::String(options.to_string());
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_renovo"))
        .env_clear()
        .arg("plan")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    cmd.stdin
        .take()
        .ok_or("stdin")?
        .write_all(&serde_json::to_vec(&request)?)?;
    let out = cmd.wait_with_output()?;
    assert!(out.status.success() && out.stderr.is_empty());
    let result: Value = serde_json::from_slice(&out.stdout)?;
    assert_eq!(result["warnings"], json!([]));
    let mut local = Partition::new();
    for group in result["groups"].as_array().ok_or("missing groups")? {
        let jobs = group["jobs"].as_array().ok_or("missing jobs")?;
        // Both local partitions have one manager per group in this fixture.
        assert_eq!(jobs.len(), 1);
        let mut members = Vec::new();
        for update in jobs[0]["updates"].as_array().ok_or("missing updates")? {
            let dep = &update["dep"];
            assert_eq!(jobs[0]["manager"], dep["manager"]);
            let name = dep["name"].as_str().ok_or("missing name")?;
            let lookup = format!(
                "{}:{name}",
                dep["datasource"].as_str().ok_or("missing datasource")?
            );
            assert_eq!(request["releases"][lookup][0], update["next"]);
            members.push(name.to_owned());
        }
        members.sort();
        let label = group["name"].as_str().ok_or("missing label")?;
        assert!(local.insert(label.to_owned(), members).is_none());
    }
    let flatten = |groups: &Partition| {
        let mut names = groups.values().flatten().cloned().collect::<Vec<_>>();
        names.sort();
        names
    };
    assert_eq!(flatten(&upstream).len(), 9);
    assert_eq!(flatten(&upstream), flatten(&local));
    Ok((case["selectors"].clone(), upstream, local))
}

#[test]
fn an_explicit_slug_does_not_adopt_an_unrelated_title() -> Result<()> {
    let (selectors, upstream, local) = replay("explicit")?;
    assert_eq!(
        selectors["npm:@types/jest"],
        json!(["Clipped", "jest-monorepo"])
    );
    assert_eq!(selectors["npm:ts-jest"], json!(["jest monorepo", null]));
    assert_eq!(
        upstream["renovate/major-jest-monorepo"],
        ["@types/jest", "ts-jest"]
    );
    // Merging these groups would make a request by either label ambiguous.
    assert_eq!(local["Clipped [jest-monorepo] (major)"], ["@types/jest"]);
    assert_eq!(local["jest monorepo (major)"], ["ts-jest"]);
    assert_eq!(local.len(), 9);
    Ok(())
}

#[test]
fn render_manager_before_selecting_the_group_identity() -> Result<()> {
    let (selectors, upstream, local) = replay("template")?;
    for key in ["npm:@glimmer/component", "packagist:symfony/console"] {
        assert_eq!(
            selectors[key],
            json!(["{{manager}} {{updateType}}", "manager-updatetype"])
        );
    }
    assert_eq!(
        upstream["renovate/manager-updatetype"],
        ["@glimmer/component", "symfony/console"]
    );
    // A slug derived from the unrendered template defeats the manager selector.
    assert_eq!(local["npm minor"], ["@glimmer/component", "remark-parse"]);
    assert_eq!(local["composer minor"], ["symfony/console", "symfony/flex"]);
    assert_eq!(local.len(), 6);
    Ok(())
}
