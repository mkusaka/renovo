use renovo::{Update, planner, providers};
use std::collections::BTreeMap;
const CONFIG: &str = "{versioning:'docker',separateMajorMinor:false}";

#[test]
fn exact_observed_spelling_survives_extended_numeric_ordering() -> Result<(), String> {
    for (old, new) in [
        ("01", "02"),
        ("01.2", "01.03"),
        ("2.01", "02.06"),
        ("2.4", "02.06"),
        ("01.02.03", "01.02.04"),
        ("1.2.3.4", "1.2.3.5"),
        ("v1.2.3.009-slim", "v1.2.3.010-slim"),
    ] {
        let text = format!("FROM org/image:{old} AS demo\nFROM org/image:{old}\n");
        let deps = providers::extract("Dockerfile", &text)?;
        assert_eq!(deps.len(), 1);
        let versions = vec![old.to_owned(), new.to_owned()];
        let releases = BTreeMap::from([("docker:org/image".into(), versions)]);
        let groups = planner::plan(CONFIG, &deps, &releases)?;
        let [group] = groups.as_slice() else {
            return Err("expected one group".into());
        };
        let update = &group.updates[0];
        assert_eq!(update.next, new);
        let patched = providers::edit(&text, update)?;
        assert_eq!(patched, text.replace(old, new));
        assert!(
            planner::plan(
                CONFIG,
                &providers::extract("Dockerfile", &patched)?,
                &releases
            )?
            .is_empty()
        );
    }
    Ok(())
}

#[test]
fn fourth_component_requires_exact_compatibility_and_uses_patch_policy() -> Result<(), String> {
    let input = "FROM org/image:1.2.3.9-prod\n";
    let deps = providers::extract("Dockerfile", input)?;
    let key = String::from("docker:org/image");
    let invalid = [
        "1.2.3.09-prod",
        "1.2.3.8-prod",
        "1.2.3.12",
        "1.2.3.12-Prod",
        "v1.2.3.12-prod",
        "1.2.3.12-prod@sha256:bad",
        "2.0.0-prod",
        "2.0.0.0.0-prod",
        "1.2.3.18446744073709551616-prod",
    ];
    for candidate in invalid {
        assert!(
            providers::edit(
                input,
                &Update {
                    dep: deps[0].clone(),
                    next: candidate.into()
                }
            )
            .is_err()
        );
    }
    let mut list = invalid.map(String::from).to_vec();
    list.extend(["1.2.3.11-prod", "1.2.3.10-prod", "1.2.3.011-prod"].map(String::from));
    for _ in 0..2 {
        let releases = BTreeMap::from([(key.clone(), list.clone())]);
        let groups = planner::plan(CONFIG, &deps, &releases)?;
        assert_eq!(groups[0].updates[0].next, "1.2.3.11-prod");
        assert!(
            planner::plan(
                "{versioning:'docker',patch:{enabled:false}}",
                &deps,
                &releases
            )?
            .is_empty()
        );
        for cfg in ["{}", "{versioning:'loose'}"] {
            let (groups, warnings) = planner::plan_with_diagnostics(cfg, &deps, &releases)?;
            assert!(groups.is_empty() && !warnings.is_empty());
        }
        assert!(
            planner::plan(
                "{versioning:'docker',allowedVersions:'<2'}",
                &deps,
                &releases
            )
            .is_err()
        );
        assert!(
            planner::plan(
                "{versioning:'docker',packageRules:[{matchCurrentVersion:'<2',groupName:'x'}]}",
                &deps,
                &releases
            )
            .is_err()
        );
        list.reverse();
    }
    Ok(())
}
