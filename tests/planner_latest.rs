//! Compare candidates within a declaration before naming its winning branch.
use renovo::{
    planner::{TimeContext, plan_at},
    providers,
};
use std::collections::BTreeMap;

const COMBINED: &str = r#"{
    separateMajorMinor:false, separateMultipleMajor:true,
    separateMultipleMinor:true, separateMinorPatch:true,
    groupName:'{{updateType}}', groupSlug:'for-{{updateType}}'
}"#;

fn observed(extra: &str, versions: &[&str], now: u64) -> Result<Vec<String>, String> {
    let deps = providers::extract("package.json", r#"{"dependencies":{"tool":"1.0.0"}}"#)?;
    let releases = BTreeMap::from([(
        "npm:tool".into(),
        versions.iter().map(|v| (*v).to_owned()).collect(),
    )]);
    let time = TimeContext {
        now,
        published: BTreeMap::new(),
    };
    let (groups, warnings) = plan_at(
        &[COMBINED, extra],
        &BTreeMap::new(),
        &deps,
        &releases,
        Some(&time),
    )?;
    assert!(warnings.is_empty());
    let mut results = Vec::new();
    for group in groups {
        assert_eq!(group.updates.len(), 1);
        results.push(format!("{} => {}", group.name, group.updates[0].next));
    }
    Ok(results)
}

#[test]
fn latest_bucket_uses_the_winners_identity_and_schedule() -> Result<(), String> {
    let versions = ["1.2.0", "2.0.0", "1.1.0", "1.0.1"];
    let schedule = "{packageRules:[{matchUpdateTypes:'major',schedule:['* 1 * * *']}]}";
    let major = ["major [for-major] => 2.0.0"];
    let minor = ["minor [for-minor] 1.2.x => 1.2.0"];
    assert_eq!(observed("{}", &versions, 0)?, major);
    assert_eq!(observed(schedule, &versions, 0)?, minor);
    assert_eq!(observed(schedule, &versions, 3600)?, major);
    assert_eq!(observed("{major:{enabled:false}}", &versions, 0)?, minor);
    let patch = "{major:{enabled:false},minor:{enabled:false}}";
    assert_eq!(
        observed(patch, &versions, 0)?,
        ["patch [for-patch] (patch) => 1.0.1"]
    );
    Ok(())
}

#[test]
fn mixed_policies_and_split_mode_keep_independent_series() -> Result<(), String> {
    let versions = ["1.0.1", "1.1.0", "1.2.0", "2.0.0", "3.0.0"];
    for config in [
        "{separateMajorMinor:true}",
        "{packageRules:[{matchUpdateTypes:'major',separateMajorMinor:true}]}",
    ] {
        assert_eq!(
            observed(config, &versions, 0)?,
            [
                "major [for-major] (major) 2.x => 2.0.0",
                "major [for-major] (major) 3.x => 3.0.0",
                "minor [for-minor] 1.1.x => 1.1.0",
                "minor [for-minor] 1.2.x => 1.2.0",
                "patch [for-patch] (patch) => 1.0.1",
            ]
        );
    }
    Ok(())
}

#[test]
fn cached_maxima_use_the_same_single_bucket() -> Result<(), String> {
    let versions = ["1.0.1", "1.1.0", "1.2.0", "2.0.0"];
    let combined = "{separateMultipleMajor:false,separateMultipleMinor:false}";
    let expected = ["major [for-major] => 2.0.0"];
    assert_eq!(observed(combined, &versions, 0)?, expected);
    assert_eq!(observed(combined, &versions.repeat(10), 0)?, expected);
    Ok(())
}
