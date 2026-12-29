//! Pinned Renovate collisions included in the opt-in projection equality corpus.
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
    let mut command = Command::new(env!("CARGO_BIN_EXE_renovo"));
    command.env_clear();
    if let Some(path) = std::env::var_os("LLVM_PROFILE_FILE") {
        command.env("LLVM_PROFILE_FILE", path);
    }
    let mut cmd = command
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
        let mut members = Vec::new();
        for job in jobs {
            for update in job["updates"].as_array().ok_or("missing updates")? {
                let dep = &update["dep"];
                assert_eq!(job["manager"], dep["manager"]);
                let name = dep["name"].as_str().ok_or("missing name")?;
                let lookup = format!(
                    "{}:{name}",
                    dep["datasource"].as_str().ok_or("missing datasource")?
                );
                assert_eq!(request["releases"][lookup][0], update["next"]);
                members.push(name.to_owned());
            }
        }
        if members.iter().any(|n| n == "@glimmer/component") && key == "template" {
            assert_eq!(jobs.len(), 2);
        }
        members.sort();
        let label = group["name"].as_str().ok_or("missing label")?;
        assert!(local.insert(label.to_owned(), members).is_none());
    }
    let partitions = |groups: &Partition| {
        let mut names = groups.values().cloned().collect::<Vec<_>>();
        names.sort();
        names
    };
    assert_eq!(upstream.values().map(Vec::len).sum::<usize>(), 9);
    assert_eq!(partitions(&upstream), partitions(&local));
    Ok((case["selectors"].clone(), upstream, local))
}

#[test]
fn explicit_slug_recovers_the_inferred_branch_with_one_label() -> Result<()> {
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
    assert_eq!(
        local["Clipped [jest-monorepo] (major)"],
        ["@types/jest", "ts-jest"]
    );
    assert_eq!(local.len(), 8);
    Ok(())
}

#[test]
fn inherited_slug_uses_the_raw_template_without_joining_manager_jobs() -> Result<()> {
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
    assert_eq!(
        local["manager-updatetype"],
        ["@glimmer/component", "symfony/console"]
    );
    assert_eq!(local["npm minor"], ["remark-parse"]);
    assert_eq!(local["composer minor"], ["symfony/flex"]);
    assert_eq!(local.len(), 7);
    Ok(())
}

#[test]
fn explicit_aliases_are_opt_in_and_hold_together_before_thresholds() -> Result<()> {
    use renovo::{planner::plan_with_sources, providers};
    let mut deps = providers::extract(
        "package.json",
        r#"{"dependencies":{"a":"1.0.0","b":"1.0.0"}}"#,
    )?;
    let releases = BTreeMap::from([
        ("npm:a".into(), vec!["1.1.0".into()]),
        ("npm:b".into(), vec!["1.1.0".into()]),
    ]);
    let sources = BTreeMap::from([("npm:a".into(), None), ("npm:b".into(), None)]);
    let check = |preset: bool, minimum: u64, deps: &[_], releases: &BTreeMap<_, _>| {
        let mut options = json!({"minimumGroupSize":minimum, "packageRules":[
          {"matchPackageNames":["a"],"groupName":"Local","groupSlug":"test-tools"},
          {"matchPackageNames":["b"],"groupName":"Test Tools"}
        ]});
        if preset {
            options["extends"] = json!(["renovo:recommendedGroups"]);
        }
        plan_with_sources(
            &[&options.to_string()],
            &BTreeMap::new(),
            deps,
            releases,
            None,
            Some(&sources),
        )
    };
    assert_eq!(check(false, 1, &deps, &releases)?.0.len(), 2);
    let (groups, warnings) = check(true, 2, &deps, &releases)?;
    assert!(warnings.is_empty());
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].name, "Local [test-tools]");
    assert_eq!(groups[0].updates.len(), 2);
    deps.reverse();
    assert_eq!(groups, check(true, 2, &deps, &releases)?.0);
    for missing in ["npm:a", "npm:b"] {
        let mut incomplete = releases.clone();
        incomplete.remove(missing);
        let (groups, warnings) = check(true, 1, &deps, &incomplete)?;
        assert_eq!(warnings.len(), 1);
        assert!(groups.is_empty());
    }
    Ok(())
}
