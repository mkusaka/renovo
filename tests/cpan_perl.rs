//! Fixed ordinary source Perl module decimal and dotted version selection.
use renovo::{Update, planner, providers, publish};
use serde_json::Value;
use std::collections::BTreeMap;

#[test]
fn fixed_perl_module_versioning_source_lifecycle() -> Result<(), String> {
    let fixture: Value = serde_json::from_str(include_str!("../fixtures/cpan-perl.reference.json"))
        .map_err(|e| e.to_string())?;
    let path = fixture["file"].as_str().ok_or("fixture file")?;
    let inputs = fixture["inputs"].as_array().ok_or("fixture inputs")?;
    let observed = fixture["source"]["rows"].as_array().ok_or("source rows")?;
    let cfg = r#"{"packageRules":[{"matchManagers":["cpanfile"],"matchDatasources":["cpan"],"versioning":"perl","rangeStrategy":"replace"}]}"#;
    assert_eq!(inputs.len(), 8);
    assert_eq!(observed.len(), 8);
    for (case, row) in inputs.iter().zip(observed) {
        assert_eq!(case["label"], row["label"]);
        let before = case["content"].as_str().ok_or("fixture content")?;
        let deps = providers::extract(path, before)?;
        assert_eq!(deps.len(), 1);
        assert_eq!(deps[0].name, case["name"].as_str().ok_or("fixture name")?);
        assert_eq!(
            deps[0].current,
            case["current"].as_str().ok_or("fixture current")?
        );
        let files = BTreeMap::from([(path.to_owned(), before.to_owned())]);
        let releases = BTreeMap::from([(
            format!("cpan:{}", deps[0].name),
            case["releases"]
                .as_array()
                .ok_or("release catalog")?
                .iter()
                .map(|raw| raw.as_str().map(str::to_owned).ok_or("fixture release"))
                .collect::<Result<Vec<_>, _>>()?,
        )]);
        let planned = planner::plan_with_files(
            &[cfg],
            &BTreeMap::new(),
            &deps,
            &releases,
            None,
            None,
            Some(&files),
        );
        if case["held"] == Value::Bool(true) {
            assert!(planned.is_err());
            continue;
        }
        let (groups, warnings) = planned?;
        assert!(warnings.is_empty());
        let target = case["target"].as_str().ok_or("fixture target")?;
        let after = row["after"].as_str().ok_or("source bytes")?;
        if target != deps[0].current {
            assert_eq!(groups.len(), 1);
            assert_eq!(groups[0].updates.len(), 1);
            assert_eq!(groups[0].updates[0].next, target);
            assert_eq!(publish::reconstruct(&groups[0], &files)?[path], after);
        } else {
            assert!(groups.is_empty());
            assert_eq!(after, before);
        }
        let fresh = providers::extract(path, after)?;
        assert_eq!(fresh.len(), 1);
        assert_eq!(fresh[0].current, target);
        let fresh_files = BTreeMap::from([(path.to_owned(), after.to_owned())]);
        let (again, warnings) = planner::plan_with_files(
            &[cfg],
            &BTreeMap::new(),
            &fresh,
            &releases,
            None,
            None,
            Some(&fresh_files),
        )?;
        assert!(again.is_empty() && warnings.is_empty());
        if semver::Version::parse(&deps[0].current).is_err() {
            let (legacy, warnings) = planner::plan_with_files(
                &["{}"],
                &BTreeMap::new(),
                &deps,
                &releases,
                None,
                None,
                Some(&files),
            )?;
            assert!(legacy.is_empty());
            assert_eq!(
                warnings,
                [format!(
                    "cpan:{}: unsupported current version",
                    deps[0].name
                )]
            );
            assert!(
                providers::edit(
                    before,
                    &Update {
                        dep: deps[0].clone(),
                        next: target.to_owned()
                    }
                )
                .is_err()
            );
        }
    }
    Ok(())
}
