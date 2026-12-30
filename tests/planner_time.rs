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
fn kind_windows_filter_before_unsplit_version_selection() -> Result<(), String> {
    let dep = Dependency {
        manager: "npm".into(),
        datasource: "npm".into(),
        file: "package.json".into(),
        name: "foo".into(),
        current: "1.0.0".into(),
    };
    let releases = BTreeMap::from([(
        "npm:foo".into(),
        ["2.0.0", "1.0.1", "1.1.0"].map(String::from).to_vec(),
    )]);
    let config = "{separateMajorMinor:false,schedule:'* 3 * * *',patch:{schedule:'* 0 * * *'},minor:{schedule:['* 1 * * *']},major:{schedule:['* 2 * * *']}}";
    for (hour, target) in [(0, "1.0.1"), (1, "1.1.0"), (2, "2.0.0"), (3, "")] {
        let (groups, warnings) = plan_at(
            &[config],
            &BTreeMap::new(),
            std::slice::from_ref(&dep),
            &releases,
            Some(&clock(hour * 3600)),
        )?;
        assert!(warnings.is_empty());
        if target.is_empty() {
            assert!(groups.is_empty());
        } else {
            assert_eq!(groups.len(), 1);
            assert_eq!(groups[0].updates.len(), 1);
            assert_eq!(groups[0].updates[0].next, target);
        }
    }
    assert!(example("{minor:{schedule:'* 0 * * *'}}", None).is_err());
    assert_eq!(example("{minor:{schedule:[]}}", None)?.0.len(), 1);
    assert_eq!(example("{minor:{schedule:'* 1 * * *'},packageRules:[{matchUpdateTypes:['minor'],schedule:[]}]}", None)?.0.len(), 1);
    for invalid in [
        "{minor:{schedule:[true]}}",
        "{major:{schedule:null}}",
        "{digest:{schedule:[]}}",
        "{patch:{schedule:'invalid'}}",
    ] {
        assert!(example(invalid, Some(&clock(0))).is_err());
    }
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
fn croner_last_weekday_aliases_keep_list_and_range_boundaries() -> Result<(), String> {
    // February 2024 ends on Thursday. Its last Friday precedes the final
    // Monday, so a weekday range cannot be treated as one calendar week.
    let february = 1_706_745_600;
    for (expr, expected) in [
        ("* 1 * * FRIL", &[23_u64][..]),
        ("* 1 * * 5l", &[23]),
        ("* 1 * * Fri#l", &[23]),
        ("* 1 * * 0L,7L", &[25]),
        ("* 1 * * MON-FRIL", &[23, 26, 27, 28, 29]),
        ("* 1 * * MON-FRI/2L", &[23, 26, 28]),
        ("* 1 * * 1-5/2#3", &[16, 19, 21]),
        ("* 1 * * */2#L", &[24, 25, 27, 29]),
        ("* 1 * * MON#1,FRIL", &[5, 23]),
        ("* 1 1,l * *", &[1, 29]),
    ] {
        let config = format!("{{schedule:'{expr}'}}");
        let mut days = Vec::new();
        for day in 1..=29 {
            let instant = february + (day - 1) * 86400 + 7199;
            if !example(&config, Some(&clock(instant)))?.0.is_empty() {
                days.push(day);
            }
        }
        assert_eq!(days, expected, "{expr}");
    }
    for expr in ["L", "*L", "5LL", "5#1L", "1-5/8L", "1/2#L", "FRI#L#L"] {
        let config = format!("{{schedule:'* 1 * * {expr}'}}");
        assert!(example(&config, Some(&clock(february))).is_err(), "{expr}");
    }
    Ok(())
}

#[test]
fn nearest_weekdays_stay_inside_the_month_and_obey_weekday_filters() -> Result<(), String> {
    // Offsets from January 1, 2024 in a leap year.
    let january = 1_704_067_200;
    for (start, length, days, weekday, expected) in [
        (31, 29, "LW", "*", &[29_u64][..]),
        (31, 29, "31W", "*", &[]),
        (60, 31, "31W", "*", &[29]),
        (60, 31, "1W,15W,L", "*", &[1, 15, 31]),
        (152, 30, "1W", "*", &[3]),
        (152, 30, "1W", "MON", &[3]),
        (152, 30, "1W", "SAT", &[]),
        (152, 30, "2w", "*", &[3]),
        (152, 30, "1W,15W,LW", "*", &[3, 14, 28]),
        (213, 31, "lw", "*", &[30]),
        (244, 30, "1W,15W", "*", &[2, 16]),
    ] {
        let config = format!("{{schedule:'* 1 {days} * {weekday}'}}");
        let mut selected = Vec::new();
        for day in 1..=length {
            let now = january + (start + day - 1) * 86400 + 3600;
            if !example(&config, Some(&clock(now)))?.0.is_empty() {
                selected.push(day);
            }
        }
        assert_eq!(selected.as_slice(), expected, "{config} at offset {start}");
    }
    for field in ["W", "0W", "32W", "1-5W", "*/2W", "1WW", "W15", "1W-5W"] {
        let config = format!("{{schedule:'* 1 {field} * *'}}");
        assert!(example(&config, Some(&clock(january))).is_err(), "{field}");
    }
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
fn text_windows_combine_with_cron_and_rule_overrides() -> Result<(), String> {
    // The textual monthly alias ends at 05:00, one hour after schedule:monthly.
    let january = 1_704_067_200_u64;
    let open = |config: &str, offset: u64| {
        example(config, Some(&clock(january + offset))).map(|(groups, _)| !groups.is_empty())
    };
    let combined = "{schedule:['monthly','* 18 * * MON']}";
    assert!(open(combined, 5 * 3600 - 1)?);
    assert!(!open(combined, 5 * 3600)?);
    assert!(open(combined, 18 * 3600)?);
    assert!(!open("{extends:['schedule:monthly']}", 4 * 3600)?);
    let scoped = "{schedule:'every weekend',packageRules:[{matchManagers:['npm'],schedule:'after 10pm and before 5am every weekday'}]}";
    assert!(open(scoped, 22 * 3600)?);
    assert!(!open(scoped, 5 * 86400)?);
    assert!(example(scoped, None).is_err());
    assert!(open("{schedule:['monthly','before 4:30am']}", 0).is_err());
    Ok(())
}

#[test]
fn unsupported_clock_inputs_fail_closed() {
    for config in [
        "{schedule:'0 1 * * *'}",
        "{schedule:'* 24 * * *'}",
        "{schedule:'* */0 * * *'}",
        "{schedule:'* */25 * * *'}",
        "{schedule:'* * */32 * *'}",
        "{schedule:'* * * */13 *'}",
        "{schedule:'* * * * */8'}",
        "{timezone:'Unknown/Zone'}",
        "{minimumReleaseAge:'-1 day'}",
        "{minimumReleaseAge:'18446744073709551615 weeks'}",
    ] {
        assert!(example(config, Some(&clock(0))).is_err());
    }
}

#[test]
fn weekday_lists_keep_the_day_selector_on_both_sides_of_midnight() -> Result<(), String> {
    // Pinned migrateConfig + isScheduledNow, Monday through Sunday.
    let jan = 1_704_067_200;
    for (expr, mask, start, end) in [
        ("on friday and saturday", 96, 0, 24),
        ("on Friday,Saturday", 96, 0, 24),
        ("on Mon, Wed, Fri", 42, 0, 24),
        ("on Mondays, Wednesdays and Fridays", 42, 0, 24),
        ("on Fri, Sat before 5am", 96, 0, 5),
        ("on monday through friday before 5am", 62, 0, 5),
        ("on Friday before 05:00 and after 22:00", 32, 22, 5),
        ("on fri after 10pm and before 5am", 32, 22, 5),
        ("every weekday after 10pm and before 5am", 62, 22, 5),
        ("every weekend before 5am", 65, 0, 5),
        ("after 10pm and before 5am on Mon-Fri", 62, 22, 5),
        ("on Mon-Fri after 10pm", 62, 22, 24),
        (
            "after 22:00 and before 05:00 on Monday through Friday",
            62,
            22,
            5,
        ),
        ("before 05:00 and after 21:00 on Fri to Sat", 96, 21, 5),
        ("after 09:00pm on sun through thu", 31, 21, 24),
        ("after 9pm on Fridays and Saturdays", 96, 21, 24),
        ("on monday and wednesday and friday", 42, 0, 24),
        (
            "before 5am and after 10pm on Friday and Saturday",
            96,
            22,
            5,
        ),
        (
            "after 10pm and before 5am on friday and saturday",
            96,
            22,
            5,
        ),
        (
            "after 10pm and before 5am on sunday and monday and tuesday and wednesday and thursday and friday and saturday",
            127,
            22,
            5,
        ),
    ] {
        let cfg = format!("{{schedule:'{expr}'}}");
        for day in 0..7 {
            for second in [0, 17999, 18000, 75599, 75600, 79199, 79200, 86399] {
                let hour = second / 3600;
                let open = if start > end {
                    hour >= start || hour < end
                } else {
                    hour >= start && hour < end
                };
                let expected = mask & (1 << ((day + 1) % 7)) != 0 && open;
                assert_eq!(
                    !example(&cfg, Some(&clock(jan + day * 86400 + second)))?
                        .0
                        .is_empty(),
                    expected,
                    "{expr} {day} {second}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn month_intervals_restart_in_january_and_do_not_imply_a_first_day() -> Result<(), String> {
    let mut now = 1_704_067_200;
    for (month, days) in [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31, 31]
        .into_iter()
        .enumerate()
    {
        for step in 2..=12 {
            let selected = (month % 12) % step == 0;
            let whole = format!("{{schedule:'every {step} months'}}");
            let first = format!(
                "{{schedule:'before 4am every {step} months on the first day of the month'}}"
            );
            for offset in [0, 14399, 14400, 86400, days * 86400 - 1] {
                let time = clock(now + offset);
                assert_eq!(!example(&whole, Some(&time))?.0.is_empty(), selected);
                assert_eq!(
                    !example(&first, Some(&time))?.0.is_empty(),
                    selected && offset < 14400
                );
            }
        }
        now += days * 86400;
    }
    Ok(())
}

#[test]
fn exact_weekday_times_use_the_local_second() -> Result<(), String> {
    // Friday, January 5, 2024 at 05:00:00 UTC.
    let friday = 1_704_067_200 + 4 * 86400 + 5 * 3600;
    for text in [
        "at 5am on friday",
        "at 5am every friday",
        "on fri at 5am",
        "at 05:00 every weekday",
    ] {
        let cfg = format!("{{schedule:'{text}'}}");
        assert!(example(&cfg, None).is_err());
        for instant in [
            friday - 1,
            friday,
            friday + 1,
            friday + 3599,
            friday + 86400,
        ] {
            let permitted = !example(&cfg, Some(&clock(instant)))?.0.is_empty();
            assert_eq!(permitted, instant == friday, "{text} {instant}");
        }
    }
    let tokyo = "{timezone:'Asia/Tokyo',schedule:'on fri at 5am'}";
    let shifted = friday - 9 * 3600;
    assert!(!example(tokyo, Some(&clock(shifted)))?.0.is_empty());
    assert!(example(tokyo, Some(&clock(shifted + 1)))?.0.is_empty());
    let cron = "{schedule:'* 5 * * FRI'}";
    assert!(!example(cron, Some(&clock(friday + 3599)))?.0.is_empty());
    Ok(())
}

#[test]
fn exact_monthly_times_retain_day_and_month_constraints() -> Result<(), String> {
    let quarterly = "{schedule:'at 1am every 3 months on the first day of the month'}";
    let january = 1_704_067_200 + 3600;
    for days in [0, 1, 31, 60, 91, 92] {
        let instant = january + days * 86400;
        let permitted = !example(quarterly, Some(&clock(instant)))?.0.is_empty();
        assert_eq!(permitted, matches!(days, 0 | 91));
        assert!(example(quarterly, Some(&clock(instant + 1)))?.0.is_empty());
    }
    let leap = "{schedule:'at 1am on the 29th day of the month'}";
    let february = january + 59 * 86400;
    assert!(!example(leap, Some(&clock(february)))?.0.is_empty());
    assert!(example(leap, Some(&clock(february + 1)))?.0.is_empty());
    Ok(())
}

#[test]
fn malformed_month_or_day_lists_fail_closed() {
    for expr in [
        "on",
        "on friday and",
        "on monday tuesday",
        "on mon,",
        "on mon,,wed",
        "on mon, wed, and fri",
        "on mon, and fri",
        "on ,fri",
        "on mon,tue,wed,thu,fri,sat,sun,mon",
        "on fri-sun",
        "on mon-fri-sat",
        "on mon,wed-fri",
        "on mon-fri after 4:30am",
        "on mon before 4am ignored",
        "on fri before 4am and before 5am",
        "on fri at 5:30am",
        "on fri at 5am extra",
        "at 5am",
        "at 5am every day",
        "at 25:00 on monday",
        "on the last day of the month",
        "on friday or sunday",
        "every friday and saturday",
        "on weeknights and sunday",
        "on friday and saturday extra",
        "every 0 months",
        "every +3 months",
        "every 03 months",
        "every 13 months",
        "every 3 months on the first day",
        "every 3 months on monday",
        "after 10pm and before 5am on sunday and monday and tuesday and wednesday and thursday and friday and saturday extra",
    ] {
        assert!(
            example(
                &format!("{{schedule:['every weekday','{expr}']}}"),
                Some(&clock(0))
            )
            .is_err(),
            "{expr}"
        );
    }
}

#[test]
fn fixed_zone_time_is_local_but_release_age_is_elapsed() -> Result<(), String> {
    // 2024-02-29 15:00 UTC is Friday March 1 at midnight in Etc/GMT-9.
    let midnight = 1_709_218_800;
    let config =
        "{extends:[':timezone(Etc/GMT-9)'],schedule:'* 0 1 MAR FRI',minimumReleaseAge:'1 hour'}";
    let mut ctx = clock(midnight);
    let releases = ctx
        .published
        .get_mut("npm:foo")
        .expect("fixture timestamps");
    releases.insert("1.1.0".into(), midnight - 3600);
    releases.insert("1.2.0".into(), midnight - 3599);
    assert_eq!(example(config, Some(&ctx))?.0[0].updates[0].next, "1.1.0");
    ctx.now += 1;
    assert_eq!(example(config, Some(&ctx))?.0[0].updates[0].next, "1.2.0");
    ctx.now += 3599;
    assert!(example(config, Some(&ctx))?.0.is_empty());
    let override_zone =
        "{extends:[':timezone(Etc/GMT-9)'],timezone:'Etc/GMT+5',schedule:'* 10 L FEB THU'}";
    assert_eq!(example(override_zone, Some(&clock(midnight)))?.0.len(), 1);
    assert!(example(override_zone, None).is_err());
    Ok(())
}

#[test]
fn fixed_zone_wraps_calendar_in_both_directions_without_losing_epoch_hours() -> Result<(), String> {
    for (epoch, zone, schedule) in [
        (0, "Etc/GMT+12", "* 12 31 DEC WED"),
        (0, "Etc/GMT-14", "* 14 1 JAN THU"),
        (u64::MAX, "Etc/GMT-14", "* 21 9 NOV THU"),
        (u64::MAX, "Etc/GMT+12", "* 19 8 NOV WED"),
        (1704067200, "Etc/GMT+1", "after 10pm on sunday"),
        (1704067200, "Etc/GMT-1", "before 2am on monday"),
    ] {
        let config = format!("{{timezone:'{zone}',schedule:'{schedule}'}}");
        assert_eq!(
            example(&config, Some(&clock(epoch)))?.0.len(),
            1,
            "{zone} {epoch}"
        );
    }
    Ok(())
}

#[test]
fn inspectors_and_planners_agree_on_canonical_fixed_zone_names() {
    use renovo::planner::inspect::{Report, inspect};
    for name in [
        "UTC",
        "Etc/UTC",
        "Etc/GMT",
        "Etc/GMT0",
        "Etc/GMT-0",
        "Etc/GMT+0",
        "Etc/GMT-14",
        "Etc/GMT+12",
    ] {
        for cfg in [
            format!("{{timezone:'{name}'}}"),
            format!("{{extends:[':timezone({name})']}}"),
        ] {
            assert_eq!(inspect(&cfg), Report::default());
            assert!(example(&cfg, None).is_ok());
        }
    }
    for name in [
        "Etc/GMT+13",
        "Etc/GMT-15",
        "Etc/GMT--1",
        "Etc/GMT+01",
        "Etc/GMT+",
        "Etc/GMT+5:30",
        "GMT-5",
        "Asia/tokyo",
        "Etc/GMT-0 ",
    ] {
        for cfg in [
            format!("{{timezone:'{name}'}}"),
            format!("{{extends:[':timezone({name})']}}"),
        ] {
            assert_ne!(inspect(&cfg), Report::default());
            assert!(example(&cfg, Some(&clock(0))).is_err());
        }
    }
}

#[test]
fn regional_calendar_handles_skipped_and_repeated_hours() -> Result<(), String> {
    let open = |window: &str, now| {
        let cfg = format!("{{timezone:'America/New_York',schedule:'{window}'}}");
        example(&cfg, Some(&clock(now))).map(|(groups, _)| !groups.is_empty())
    };
    // 01:59:59 EST advances to 03:00:00 EDT. There is no local 02:00.
    let spring = 1_710_054_000;
    assert!(open("* 1 * * SUN", spring - 1)?);
    assert!(open("* 3 * * SUN", spring)?);
    for now in [spring - 1, spring, spring + 3599] {
        assert!(!open("* 2 * * SUN", now)?);
        assert!(!open(
            "after 02:00 and before 03:00 on Sunday to Monday",
            now
        )?);
    }
    // 01:59:59 EDT falls back to 01:00:00 EST. Both instants are valid.
    let fall = 1_730_613_600;
    for now in [fall - 3600, fall - 1, fall, fall + 3599] {
        assert!(open("after 1am and before 2am on sunday", now)?);
        assert!(open(
            "after 01:00 and before 02:00 on sun through tue",
            now
        )?);
    }
    assert!(!open("* 1 * * SUN", fall + 3600)?);
    for now in [fall - 3601, fall + 3600] {
        assert!(!open(
            "after 01:00 and before 02:00 on sun through tue",
            now
        )?);
    }
    // One real second passes even when the clock rolls back by an hour.
    let config = "{extends:[':timezone(America/New_York)'],schedule:'* 1 * * SUN',minimumReleaseAge:'1 hour'}";
    let mut ctx = clock(fall - 1);
    for timestamp in ctx.published.values_mut().flat_map(|m| m.values_mut()) {
        *timestamp = fall - 3600;
    }
    assert!(example(config, Some(&ctx))?.0.is_empty());
    ctx.now = fall;
    assert_eq!(example(config, Some(&ctx))?.0.len(), 1);
    Ok(())
}

#[test]
fn regional_names_are_locked_and_out_of_range_instants_do_not_fall_back() -> Result<(), String> {
    use renovo::planner::inspect::{Report, inspect};
    assert_eq!(tzdb_data::VERSION, "2026f");
    let mut count = 0;
    for name in tzdb_data::TZ_NAMES {
        if !matches!(
            name.split('/').next(),
            Some(
                "Africa"
                    | "America"
                    | "Antarctica"
                    | "Arctic"
                    | "Asia"
                    | "Atlantic"
                    | "Australia"
                    | "Europe"
                    | "Indian"
                    | "Pacific"
            )
        ) {
            continue;
        }
        let cfg = format!("{{timezone:'{name}',schedule:'* * * * *'}}");
        assert_eq!(inspect(&cfg), Report::default(), "{name}");
        for now in [0, 4_102_444_799] {
            assert_eq!(example(&cfg, Some(&clock(now)))?.0.len(), 1, "{name}");
        }
        count += 1;
    }
    assert_eq!(count, 489);
    let cfg = "{timezone:'Asia/Tokyo', schedule:'* * * * *'}";
    for now in [4_102_444_800, u64::MAX] {
        assert!(example(cfg, Some(&clock(now))).is_err());
    }
    for name in [
        "US/Eastern",
        "Europe/Bogus",
        "america/New_York",
        "Asia/../UTC",
        "localtime",
        "Asia/Tokyo ",
    ] {
        assert!(example(&format!("{{timezone:'{name}'}}"), Some(&clock(0))).is_err());
    }
    Ok(())
}

#[test]
fn fractional_offsets_can_cross_midnight_between_utc_hours() -> Result<(), String> {
    // Midnight in Nepal is 18:15 UTC on the preceding day.
    let next = 1_709_251_200 - 20700;
    let cfg = "{extends:[':timezone(Asia/Kathmandu)'],schedule:'* 0 1 MAR FRI'}";
    for (now, expected) in [(next - 1, 0), (next, 1), (next + 3599, 1), (next + 3600, 0)] {
        assert_eq!(example(cfg, Some(&clock(now)))?.0.len(), expected);
    }
    Ok(())
}

#[test]
fn weekday_abbreviations_only_apply_to_on_lists() -> Result<(), String> {
    let monday = 1_704_067_200;
    for (days, selected) in [
        ("mon and Friday", &[0, 4][..]),
        ("tue and THURS", &[1, 3]),
        ("tues", &[1]),
        ("Wed and Fri", &[2, 4]),
        ("thu and thur", &[3]),
        ("Sat and SUN", &[5, 6]),
    ] {
        let cfg = format!("{{schedule:'on {days}'}}");
        for day in 0..7 {
            let now = clock(monday + day * 86400);
            assert_eq!(
                !example(&cfg, Some(&now))?.0.is_empty(),
                selected.contains(&day),
                "{days} day {day}"
            );
        }
    }
    for invalid in ["on mons", "on weds", "on fri and", "every mon"] {
        assert!(example(&format!("{{schedule:'{invalid}'}}"), Some(&clock(monday))).is_err());
    }
    Ok(())
}

#[test]
fn ordinal_day_lists_respect_calendar_dates_and_hour_boundaries() -> Result<(), String> {
    let january = 1_704_067_200;
    let leap_day = 1_709_164_800;
    let open = |days: &str, now| {
        let cfg = format!("{{schedule:'before 4am on the {days} day of the month'}}");
        example(&cfg, Some(&clock(now))).map(|(groups, _)| !groups.is_empty())
    };
    let ordinals = [
        "1st", "2nd", "3rd", "4th", "5th", "6th", "7th", "8th", "9th", "10th", "11th", "12th",
        "13th", "14th", "15th", "16th", "17th", "18th", "19th", "20th", "21st", "22nd", "23rd",
        "24th", "25th", "26th", "27th", "28th", "29th", "30th", "31st",
    ];
    for (offset, ordinal) in (0..).zip(ordinals) {
        let now = january + offset * 86400;
        assert!(open(ordinal, now)?);
        assert!(!open(ordinal, now - 86400)?);
    }
    assert!(open("29th", leap_day)?);
    assert!(!open("31st", leap_day)?);
    for day in [january, january + 14 * 86400] {
        assert!(open("1st and 15th", day + 14399)?);
        assert!(!open("1st and 15th", day + 14400)?);
    }
    for invalid in [
        "01st",
        "0th",
        "11st",
        "12nd",
        "13rd",
        "32nd",
        "1st and",
        "1st and 15th extra",
    ] {
        assert!(open(invalid, january).is_err());
    }
    Ok(())
}
