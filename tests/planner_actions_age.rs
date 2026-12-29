//! GitHub tag metadata must preserve the source label spelling.
use renovo::{
    planner::{TimeContext, plan_with_files},
    providers,
};
use std::collections::BTreeMap;
const NOW: u64 = 1_700_000_000;
const RULE: &str =
    r#"{groupName:'recent',packageRules:[{matchCurrentAge:'>= 1 day',groupName:'old'}]}"#;

#[test]
fn action_timestamp_and_release_labels_must_share_the_manifest_spelling() -> Result<(), String> {
    let check = |current: &str, next: &str, stamp: &str| -> Result<String, String> {
        let file = ".github/workflows/run.yml";
        let body =
            format!("jobs:\n  build:\n    steps:\n      - uses: example/tool/check@{current}\n");
        let deps = providers::extract(file, &body)?;
        assert_eq!(deps.len(), 1);
        let key = "github-tags:example/tool";
        let releases = BTreeMap::from([(key.into(), vec![next.into()])]);
        let files = BTreeMap::from([(file.into(), body.clone())]);
        let time = TimeContext {
            now: NOW,
            published: BTreeMap::from([(
                key.into(),
                BTreeMap::from([(stamp.into(), NOW - 86400)]),
            )]),
        };
        let (groups, warnings) = plan_with_files(
            &[RULE],
            &BTreeMap::new(),
            &deps,
            &releases,
            Some(&time),
            None,
            Some(&files),
        )?;
        assert!(warnings.is_empty());
        assert_eq!(groups.len(), 1);
        assert_eq!(
            renovo::publish::reconstruct(&groups[0], &files)?[file],
            body.replace(current, next)
        );
        Ok(groups[0].name.clone())
    };
    for (current, next) in [("v1.2.3", "v1.3.0"), ("1.2.3", "1.3.0")] {
        assert_eq!(check(current, next, current)?, "old");
        assert_eq!(check(current, next, next)?, "recent");
    }
    for alias in [
        "1.2.3",
        "V1.2.3",
        "v1.2.3+other",
        "v1.2",
        "v1",
        "v1.2.3-rc.1",
    ] {
        assert!(check("v1.2.3", "v1.3.0", alias).is_err());
        assert!(check("v1.2.3", alias, "v1.2.3").is_err());
    }
    assert!(check("v1", "v2.0.0", "v1.0.0").is_err());
    Ok(())
}
