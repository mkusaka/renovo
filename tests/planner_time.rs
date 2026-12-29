use renovo::{
    Dependency, Group,
    planner::{TimeContext, plan_at},
};
use std::collections::BTreeMap;

fn example(config: &str, clock: Option<&TimeContext>) -> Result<(Vec<Group>, Vec<String>), String> {
    let dep = Dependency {
        manager: "npm".into(),
        datasource: "npm".into(),
        file: "package.json".into(),
        name: "foo".into(),
        current: "1.0.0".into(),
    };
    let releases = BTreeMap::from([("npm:foo".into(), vec!["1.1.0".into(), "1.2.0".into()])]);
    plan_at(&[config], &BTreeMap::new(), &[dep], &releases, clock)
}

fn clock(now: u64) -> TimeContext {
    TimeContext {
        now,
        published: BTreeMap::from([(
            "npm:foo".into(),
            BTreeMap::from([("1.1.0".into(), 0), ("1.2.0".into(), 3600)]),
        )]),
    }
}

#[test]
fn threshold_is_inclusive_and_skips_younger_releases() -> Result<(), String> {
    let config = "{minimumReleaseAge:'1 day'}";
    assert!(example(config, None).is_err());
    assert!(example(config, Some(&clock(86399)))?.0.is_empty());
    assert_eq!(
        example(config, Some(&clock(86400)))?.0[0].updates[0].next,
        "1.1.0"
    );
    assert_eq!(
        example(config, Some(&clock(90000)))?.0[0].updates[0].next,
        "1.2.0"
    );
    Ok(())
}

#[test]
fn missing_publication_time_blocks_plan_and_warns() -> Result<(), String> {
    let mut ctx = clock(90000);
    ctx.published.clear();
    let (groups, warnings) = example("{minimumReleaseAge:'2 hours'}", Some(&ctx))?;
    assert!(groups.is_empty());
    assert_eq!(warnings, ["npm:foo: missing release timestamp"]);
    Ok(())
}

#[test]
fn utc_schedule_or_windows_ranges_and_leap_day() -> Result<(), String> {
    let config = "{schedule:['* 1-5/2 29 2 1-5','* 19 * * 0,7'],timezone:'UTC'}";
    // 2024-02-29 00:00 UTC, a Thursday.
    let leap = 1_709_164_800;
    assert!(example(config, None).is_err());
    for hour in 0..7 {
        let (groups, _) = example(config, Some(&clock(leap + hour * 3600)))?;
        assert_eq!(!groups.is_empty(), matches!(hour, 1 | 3 | 5));
    }
    // The following Sunday.
    assert_eq!(
        example(config, Some(&clock(leap + 3 * 86400 + 19 * 3600)))?
            .0
            .len(),
        1
    );
    Ok(())
}

#[test]
fn rule_specific_window_and_age_override() -> Result<(), String> {
    let config = "{minimumReleaseAge:'1 week',schedule:'* 7 * * *',packageRules:[{matchPackageNames:['foo'],schedule:'* 0 * * *',minimumReleaseAge:'1 hour'}]}";
    assert_eq!(example(config, Some(&clock(86400)))?.0.len(), 1);
    assert!(example(config, Some(&clock(7 * 3600)))?.0.is_empty());
    Ok(())
}

#[test]
fn unsupported_clock_inputs_fail_closed() {
    for config in [
        "{schedule:'0 1 * * *'}",
        "{schedule:'* 24 * * *'}",
        "{schedule:'* */0 * * *'}",
        "{timezone:'Unknown/Zone'}",
        "{minimumReleaseAge:'-1 day'}",
        "{minimumReleaseAge:'18446744073709551615 weeks'}",
    ] {
        assert!(example(config, Some(&clock(0))).is_err());
    }
}
