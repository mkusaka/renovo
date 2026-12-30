//! GitHub action URLs use the same reviewed package catalog as bare tags.
use renovo::{planner, providers, publish};
use std::collections::BTreeMap;

const FILE: &str = ".github/workflows/runtime.yml";
const SOURCE: &str = "\
jobs:
  build:
    steps:
      - uses: https://github.com/actions/setup-node@v4.4.0
        with:
          node-version: '23.7.0'
";

#[test]
fn github_url_binds_action_and_tool_to_separate_catalogs() -> Result<(), String> {
    let deps = providers::extract(FILE, SOURCE)?;
    assert_eq!(deps.len(), 2);
    assert_eq!(deps[0].name, "actions/setup-node");
    assert_eq!(deps[1].name, "actions/node-versions");
    let action = "github-tags:actions/setup-node";
    let releases = BTreeMap::from([
        (action.into(), vec!["v4.4.1".into()]),
        (
            "github-releases:actions/node-versions".into(),
            vec!["23.8.0-1".into()],
        ),
    ]);
    let config = "{versioning:'loose',groupName:'tools',separateMajorMinor:false}";
    let groups = planner::plan(config, &deps, &releases)?;
    assert_eq!(groups.len(), 1);
    let files = BTreeMap::from([(FILE.into(), SOURCE.into())]);
    let edited = publish::reconstruct(&groups[0], &files)?;
    let expected = SOURCE
        .replace("v4.4.0", "v4.4.1")
        .replace("23.7.0", "23.8.0");
    assert_eq!(edited[FILE], expected);
    let after = providers::extract(FILE, &expected)?;
    assert_eq!(after.len(), 2);
    assert!(planner::plan(config, &after, &releases)?.is_empty());
    Ok(())
}

#[test]
fn only_canonical_github_https_paths_bind_to_github_metadata() -> Result<(), String> {
    for prefix in [
        "http://github.com/",
        "https://github.com.example.org/",
        "https://github.com:443/",
        "https://example.org/github.com/",
        "https://code.forgejo.org/",
        "https://github.com//",
        "https://github.com/org/repo/../",
    ] {
        let input = SOURCE.replace("https://github.com/", prefix);
        assert!(providers::extract(FILE, &input)?.is_empty());
    }
    let pinned = SOURCE.replace("v4.4.0", &"a".repeat(40));
    assert!(providers::extract(FILE, &pinned)?.is_empty());
    Ok(())
}
