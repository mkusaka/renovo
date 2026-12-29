//! Supplied catalogs only. No live discovery or claims about current availability.
use renovo::{Update, planner, providers, publish, registry};
use serde_json::{Value, json};
use std::collections::BTreeMap;

const FILE: &str = ".github/workflows/build.yml";

#[test]
fn hosted_runner_labels_keep_family_and_literal_precision() -> Result<(), String> {
    let fixture: Value =
        serde_json::from_str(include_str!("../fixtures/github-runners.json")).unwrap();
    assert_eq!(fixture["file"], FILE);
    let text = fixture["workflow"].as_str().unwrap();
    let deps = providers::extract(FILE, text)?;
    assert_eq!(deps.len(), 3);
    let mut releases = BTreeMap::new();
    for page in fixture["catalogs"].as_array().unwrap() {
        let name = page["name"].as_str().unwrap();
        let versions = registry::releases_for("github-runners", name, page.to_string().as_bytes())?;
        assert_eq!(versions.len(), 2);
        releases.insert(format!("github-runners:{name}"), versions);
    }
    let config = "{groupName:'hosted'}";
    let (groups, warnings) = planner::plan_with_diagnostics(config, &deps, &releases)?;
    assert!(warnings.is_empty());
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].updates.len(), 3);
    let after = publish::reconstruct(
        &groups[0],
        &BTreeMap::from([(FILE.to_string(), text.to_string())]),
    )?;
    assert_eq!(
        after[FILE],
        text.replace("22.04", "24.04")
            .replace("2022", "2025")
            .replace("macos-14", "macos-15")
    );
    let rescanned = providers::extract(FILE, &after[FILE])?;
    assert!(planner::plan(config, &rescanned, &releases)?.is_empty());
    Ok(())
}

#[test]
fn dates_compare_as_year_and_month_even_with_long_histories() -> Result<(), String> {
    let text = "jobs:\r\n  test:\r\n    runs-on: ubuntu-22.04\r\n";
    let deps = providers::extract(FILE, text)?;
    assert_eq!(deps.len(), 1);
    let mut candidates: Vec<_> = (0..36).map(|i| format!("{}.0.0", i + 30)).collect();
    candidates
        .extend(["22.10", "22.04", "22.11", "24.4", "v24.04", "26.04-beta"].map(String::from));
    let releases = BTreeMap::from([("github-runners:ubuntu".into(), candidates)]);
    let groups = planner::plan("{}", &deps, &releases)?;
    assert_eq!(groups.len(), 1);
    let update = &groups[0].updates[0];
    assert_eq!(update.next, "22.10");
    assert_eq!(
        providers::edit(text, update)?,
        text.replace("22.04", "22.10")
    );
    Ok(())
}

#[test]
fn dynamic_ambiguous_and_non_runner_literals_cannot_be_rewritten() -> Result<(), String> {
    for value in [
        "ubuntu-latest",
        "ubuntu-22.4",
        "ubuntu-22.05",
        "macos-15-intel",
        "windows-2022-large",
        "self-hosted-2022",
        "macos-04",
        "[ubuntu-22.04]",
        "${{ matrix.os }}",
        "'windows-2022\"",
    ] {
        let text = format!("jobs:\n  test:\n    runs-on: {value}\n");
        assert!(providers::extract(FILE, &text)?.is_empty(), "{value}");
    }
    let steps = "jobs:\n  test:\n    steps:\n      - run: |\n          runs-on: ubuntu-22.04\n";
    assert!(providers::extract(FILE, steps)?.is_empty());
    let text = "jobs:\n  test:\n    runs-on: ubuntu-22.04\n";
    let dep = providers::extract(FILE, text)?.remove(0);
    for next in [
        "22.04",
        "20.04",
        "24.4",
        "24.05",
        "2025",
        "macos-15",
        "24.04\n    run: echo",
    ] {
        assert!(
            providers::edit(
                text,
                &Update {
                    dep: dep.clone(),
                    next: next.into()
                }
            )
            .is_err(),
            "{next}"
        );
    }
    let ambiguous = format!("{text}  other:\n    runs-on: ubuntu-20.04\n");
    assert!(
        providers::edit(
            &ambiguous,
            &Update {
                dep,
                next: "24.04".into()
            }
        )
        .is_err()
    );
    for bad in [
        json!({"version":"24.04","isStable":"true"}),
        json!({"version":"24.04","isStable":false,"isDeprecated":0}),
    ] {
        let page = json!({"name":"ubuntu","releases":[bad]});
        assert!(
            registry::releases_for("github-runners", "ubuntu", page.to_string().as_bytes())
                .is_err()
        );
    }
    Ok(())
}

#[test]
fn one_update_covers_all_identical_job_pins_and_no_shell_text() -> Result<(), String> {
    let body = "jobs:\n  unit:\n    runs-on: ubuntu-22.04\n    steps:\n      - run: |\n          runs-on: ubuntu-22.04\n  check:\n    runs-on: 'ubuntu-22.04' # keep\n";
    let deps = providers::extract(FILE, body)?;
    assert_eq!(deps.len(), 1);
    let groups = planner::plan(
        "{}",
        &deps,
        &BTreeMap::from([("github-runners:ubuntu".into(), vec!["24.04".into()])]),
    )?;
    assert_eq!(groups[0].updates.len(), 1);
    let update = &groups[0].updates[0];
    let after = providers::edit(body, update)?;
    assert_eq!(
        after,
        body.replace("    runs-on: 'ubuntu-22.04'", "    runs-on: 'ubuntu-24.04'")
            .replacen("ubuntu-22.04", "ubuntu-24.04", 1)
    );
    assert!(providers::edit(&after, update).is_err());
    let mut forged = update.clone();
    forged.dep.file = "deploy.yml".into();
    assert!(providers::edit(body, &forged).is_err());
    for bad in [
        body.replace("  check:", "  unit:"),
        body.replace("  check:\n", ""),
        body.replace("'ubuntu-22.04'", "'ubuntu-20.04'"),
    ] {
        assert!(providers::extract(FILE, &bad).is_err());
        assert!(providers::edit(&bad, update).is_err());
    }
    Ok(())
}
