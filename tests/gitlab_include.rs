//! Static GitLab project includes, checked independently of CI image jobs.
use renovo::providers;

#[path = "support/provider_fixture.rs"]
mod provider_fixture;

#[test]
fn mapping_and_list_apply_repository_rules_and_keep_comments() -> Result<(), String> {
    provider_fixture::verify(
        include_str!("../fixtures/gitlab-include-profile.json"),
        "gitlab",
        2,
        2,
    )
}

#[test]
fn mapping_requires_one_project_pin_and_literal_file() -> Result<(), String> {
    let path = ".gitlab-ci.yml";
    let src = "include:\r\n  file: '/ci/test.yml'\r\n  ref: 'v1.2.3' # retain\r\n  project: group/team/tools\r\n";
    let deps = providers::extract(path, src)?;
    let [dep] = deps.as_slice() else {
        return Err("expected one include".into());
    };
    assert_eq!(dep.manager, "gitlabci-include");
    assert_eq!(dep.datasource, "gitlab-tags");
    assert_eq!(dep.name, "group/team/tools");
    let update = renovo::Update {
        dep: dep.clone(),
        next: "v1.2.4".into(),
    };
    assert_eq!(
        providers::edit(src, &update)?,
        src.replace("v1.2.3", "v1.2.4")
    );
    for changed in [
        src.replace("/ci/test.yml", "../external.yml"),
        src.replace("'/ci/test.yml'", "[a.yml, b.yml]"),
        src.replace("group/team/tools", "$CI_PROJECT_PATH"),
        src.replace("v1.2.3", "main"),
        src.replace("ref: ", "ref:"),
        src.replace(" # retain", "#part"),
        src.replace("  ref:", "    ref:"),
        src.replace("  file:", "  remote:"),
        format!("{src}  file: /other.yml\n"),
        format!("{src}  rules:\n    - when: never\n"),
        format!("{src}  - project: other/tools\n"),
    ] {
        assert!(providers::extract(path, &changed)?.is_empty(), "{changed}");
        assert!(providers::edit(&changed, &update).is_err());
    }
    for extra in ["  project: other/repo", "  ref: v2.0.0", "include:"] {
        assert!(providers::extract(path, &format!("{src}{extra}\n")).is_err());
    }
    let second = src.replace("group/team/tools", "other/team/tools");
    assert_eq!(
        providers::extract(path, &format!("{src}---\n{second}"))?.len(),
        2
    );
    Ok(())
}

#[test]
fn fixed_coerced_repository_include_source_lifecycle() -> Result<(), String> {
    use renovo::{planner, publish};
    use serde_json::Value;
    use std::collections::BTreeMap;

    let fixture: Value =
        serde_json::from_str(include_str!("../fixtures/gitlab-coerced.reference.json"))
            .map_err(|e| e.to_string())?;
    let path = fixture["file"].as_str().ok_or("fixture file")?;
    let inputs = fixture["inputs"].as_array().ok_or("fixture inputs")?;
    let observed = fixture["source"]["rows"].as_array().ok_or("source rows")?;
    let cfg = r#"{"packageRules":[{"matchManagers":["gitlabci-include"],"matchDatasources":["gitlab-tags"],"versioning":"semver-coerced","rangeStrategy":"replace"}]}"#;
    assert_eq!(inputs.len(), 8);
    assert_eq!(observed.len(), 8);
    for (case, row) in inputs.iter().zip(observed) {
        assert_eq!(case["label"], row["label"]);
        let before = case["content"].as_str().ok_or("fixture content")?;
        let deps = providers::extract(path, before)?;
        assert_eq!(deps.len(), 1);
        assert_eq!(
            deps[0].name,
            fixture["name"].as_str().ok_or("fixture name")?
        );
        assert_eq!(
            deps[0].current,
            case["current"].as_str().ok_or("fixture current")?
        );
        let files = BTreeMap::from([(path.to_owned(), before.to_owned())]);
        let releases = BTreeMap::from([(
            format!("gitlab-tags:{}", deps[0].name),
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
        // Newly extracted noncanonical labels remain held by the old default.
        if semver::Version::parse(
            deps[0]
                .current
                .strip_prefix('v')
                .unwrap_or(&deps[0].current),
        )
        .is_err()
        {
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
                    "gitlab-tags:{}: unsupported current version",
                    deps[0].name
                )]
            );
            assert!(
                providers::edit(
                    before,
                    &renovo::Update {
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
