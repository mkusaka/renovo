//! Reviewed numeric manager profiles do not broaden source or lock authority.
use renovo::{planner::plan_with_files, providers, publish};
use std::collections::BTreeMap;

type Files = BTreeMap<String, String>;

fn plan(
    mode: &str,
    files: &Files,
    lookup: &str,
    releases: &[&str],
) -> Result<Vec<renovo::Group>, String> {
    let deps = files
        .keys()
        .flat_map(|file| providers::extract_in_snapshot(file, files).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(deps.len(), 1);
    let config = format!("{{versioning:'{mode}'}}");
    let (groups, warnings) = plan_with_files(
        &[config.as_str()],
        &BTreeMap::new(),
        &deps,
        &BTreeMap::from([(
            lookup.to_owned(),
            releases.iter().map(|x| (*x).to_owned()).collect(),
        )]),
        None,
        None,
        Some(files),
    )?;
    assert!(warnings.is_empty());
    Ok(groups)
}

#[test]
fn observed_numeric_manager_candidates_reconstruct_their_exact_original_manifests()
-> Result<(), String> {
    for (mode, path, body, lookup) in [
        (
            "composer",
            "composer.json",
            r#"{"require":{"org/widget":"1.2.3"}}"#,
            "packagist:org/widget",
        ),
        (
            "bazel-module",
            "MODULE.bazel",
            "bazel_dep(name = \"widget\", version = \"1.2.3\")\n",
            "bazel:widget",
        ),
        (
            "devbox",
            "devbox.json",
            r#"{"packages":["widget@1.2.3"]}"#,
            "devbox:widget",
        ),
    ] {
        let files = Files::from([(path.to_owned(), body.to_owned())]);
        let mut values = Vec::new();
        for group in plan(mode, &files, lookup, &["1.2.4", "1.3.0", "2.0.0"])? {
            let [update] = group.updates.as_slice() else {
                panic!("unexpected group")
            };
            assert_eq!(
                publish::reconstruct(&group, &files)?[path],
                body.replace("1.2.3", &update.next)
            );
            values.push(update.next.clone());
        }
        values.sort();
        assert_eq!(values, ["1.3.0", "2.0.0"], "{mode}");
    }
    Ok(())
}

#[test]
fn composer_caret_uses_approved_release_and_upstream_floor_not_a_fake_artifact_identity()
-> Result<(), String> {
    let file = "composer.json";
    let body = r#"{"require":{"org/widget":"^0.2.3"}}"#;
    let files = Files::from([(file.to_owned(), body.to_owned())]);
    let groups = plan(
        "composer",
        &files,
        "packagist:org/widget",
        &["0.2.3", "0.2.4", "0.3.1", "1.2.3"],
    )?;
    let mut actual = Vec::new();
    for group in groups {
        let [update] = group.updates.as_slice() else {
            panic!("unexpected group")
        };
        assert_eq!(
            publish::reconstruct(&group, &files)?[file],
            body.replace("^0.2.3", &update.next)
        );
        actual.push(update.next.clone());
    }
    actual.sort();
    assert_eq!(actual, ["^0.3.0", "^1.0.0"]);
    assert!(plan("composer", &files, "packagist:org/widget", &["1.2.3"]).is_err());
    Ok(())
}

#[test]
fn source_boundaries_do_not_assume_php_repositories_or_devbox_tool_defaults() {
    for body in [
        r#"{"require":{"org/widget":"1.2.3","php":"^8.1"}}"#,
        r#"{"repositories":[],"require":{"org/widget":"1.2.3"}}"#,
        r#"{"require":{"org/widget":"1.2.3","org/extra":">1.2"}}"#,
    ] {
        let files = Files::from([("composer.json".into(), body.into())]);
        assert!(plan("composer", &files, "packagist:org/widget", &["2.0.0"]).is_err());
    }
    let composer = Files::from([
        (
            "composer.json".into(),
            r#"{"require":{"org/widget":"1.2.3"}}"#.into(),
        ),
        ("composer.lock".into(), "{}".into()),
    ]);
    assert!(plan("composer", &composer, "packagist:org/widget", &["2.0.0"]).is_err());

    let mut bazel = Files::from([
        (
            "proj/MODULE.bazel".into(),
            "bazel_dep(name = \"widget\", version = \"1.2.3\")\n".into(),
        ),
        (
            "other/.bazelrc".into(),
            "common --registry=https://other.example.invalid".into(),
        ),
    ]);
    assert!(plan("bazel-module", &bazel, "bazel:widget", &["2.0.0"]).is_ok());
    bazel.insert(
        "proj/.bazelrc".into(),
        "common --registry=https://other.example.invalid".into(),
    );
    assert!(plan("bazel-module", &bazel, "bazel:widget", &["2.0.0"]).is_err());

    let files = Files::from([(
        "devbox.json".into(),
        r#"{"packages":["nodejs@22.1.0"]}"#.into(),
    )]);
    assert!(plan("devbox", &files, "devbox:nodejs", &["24.0.0"]).is_err());
}
