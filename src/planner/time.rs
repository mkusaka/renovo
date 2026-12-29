//! Pure release-age and UTC cron filters. The planner never reads the host clock.
use serde::{Deserialize, Deserializer, de::Error};
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimeContext {
    /// Unix seconds from a trusted scheduler or a recorded snapshot.
    pub now: u64,
    /// Keys are datasource:name then the exact raw release label.
    #[serde(default)]
    pub published: BTreeMap<String, BTreeMap<String, u64>>,
}

#[derive(Clone, Copy, Default)]
pub(super) struct Age(pub u64);

// Missing fields inherit. An explicitly null rule or kind clears the value.
pub(super) fn age_override<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Age>, D::Error> {
    Ok(Some(Option::<Age>::deserialize(d)?.unwrap_or_default()))
}

impl<'de> Deserialize<'de> for Age {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        let parts: Vec<_> = s.split_whitespace().collect();
        let [count, unit] = parts.as_slice() else {
            return Err(D::Error::custom("expected a duration"));
        };
        let scale = match *unit {
            "second" | "seconds" => 1,
            "minute" | "minutes" => 60,
            "hour" | "hours" => 3600,
            "day" | "days" => 86400,
            "week" | "weeks" => 604800,
            _ => return Err(D::Error::custom("invalid duration unit")),
        };
        count
            .parse::<u64>()
            .ok()
            .and_then(|n| n.checked_mul(scale))
            .map(Self)
            .ok_or_else(|| D::Error::custom("invalid duration"))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Clock {
    hour: u32,
    day: u32,
    month_days: u32,
    month: u32,
    weekday: u32,
}

impl Clock {
    pub fn utc(now: u64) -> Self {
        let days = now / 86400;
        // The proleptic Gregorian calendar repeats after 400 years.
        let mut remaining = (days % 146097) as u32;
        let mut year = 1970_u32;
        let leap =
            |y: u32| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
        loop {
            let span = if leap(year) { 366 } else { 365 };
            if remaining < span {
                break;
            }
            remaining -= span;
            year += 1;
        }
        let mut month = 1;
        let spans = [
            31,
            if leap(year) { 29 } else { 28 },
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ];
        for span in spans {
            if remaining < span {
                break;
            }
            remaining -= span;
            month += 1;
        }
        Self {
            hour: ((now / 3600) % 24) as u32,
            day: remaining + 1,
            month_days: spans[month as usize - 1],
            month,
            weekday: ((days + 4) % 7) as u32,
        }
    }
}

const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];
const WEEKDAYS: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];

fn number(text: &str, min: u32, names: &[&str]) -> Option<u32> {
    if text.bytes().all(|b| b.is_ascii_digit()) {
        return text.parse().ok();
    }
    names
        .iter()
        .position(|name| name.eq_ignore_ascii_case(text))
        .map(|i| min + i as u32)
}

fn field(text: &str, min: u32, max: u32, names: &[&str]) -> Option<u32> {
    let mut bits = 0;
    for entry in text.split(',') {
        let (range, step) = if let Some((base, n)) = entry.split_once('/') {
            let increment = number(n, 0, &[])?;
            if increment == 0 || increment > max + 1 || !(base == "*" || base.contains('-')) {
                return None;
            }
            (base, increment)
        } else {
            (entry, 1)
        };
        let (first, last) = if range == "*" {
            (min, max)
        } else if let Some((start, end)) = range.split_once('-') {
            let first = number(start, min, names)?;
            let last = if max == 7 && first > 0 && end.eq_ignore_ascii_case("SUN") {
                7
            } else {
                number(end, min, names)?
            };
            (first, last)
        } else {
            let n = number(range, min, names)?;
            (n, n)
        };
        if first < min || last > max || first > last {
            return None;
        }
        for n in (first..=last).step_by(step as usize) {
            bits |= 1u32 << n;
        }
    }
    Some(bits)
}

#[derive(Clone, Copy)]
enum Occurrence {
    Any,
    Nth(u32),
    Last,
}

struct Window {
    occurrence: Occurrence,
    hour: u32,
    day: u32,
    month: u32,
    weekday: u32,
}

impl Window {
    fn compile(text: &str) -> Option<Self> {
        let parts: Vec<_> = text.split_whitespace().collect();
        let ["*", hour, day, month, weekday] = parts.as_slice() else {
            return None;
        };
        let (weekday, occurrence) = if let Some((name, n)) = weekday.split_once('#') {
            // Qualify a single weekday only. Lists have per-entry ordinals.
            number(name, 0, &WEEKDAYS)?;
            let ordinal = match n {
                "L" => Occurrence::Last,
                "1" | "2" | "3" | "4" | "5" => Occurrence::Nth(n.parse().ok()?),
                _ => return None,
            };
            (name, ordinal)
        } else {
            (*weekday, Occurrence::Any)
        };
        let mut days = field(weekday, 0, 7, &WEEKDAYS)?;
        if days & (1 << 7) != 0 {
            days |= 1;
        }
        Some(Self {
            occurrence,
            hour: field(hour, 0, 23, &[])?,
            // Bit zero is unused by numeric days and denotes the final day.
            day: if *day == "L" {
                1
            } else {
                field(day, 1, 31, &[])?
            },
            month: field(month, 1, 12, &MONTHS)?,
            weekday: days,
        })
    }

    fn covers(&self, clock: Clock) -> bool {
        self.hour & (1 << clock.hour) != 0
            && (self.day & (1 << clock.day) != 0 || self.day == 1 && clock.day == clock.month_days)
            && self.month & (1 << clock.month) != 0
            && self.weekday & (1 << clock.weekday) != 0
            && match self.occurrence {
                Occurrence::Any => true,
                Occurrence::Nth(n) => clock.day.div_ceil(7) == n,
                Occurrence::Last => clock.day + 7 > clock.month_days,
            }
    }
}

pub(super) struct Schedule(Vec<Window>);
impl Schedule {
    pub fn permits(&self, clock: Option<Clock>) -> Result<bool, String> {
        if self.0.is_empty() {
            return Ok(true);
        }
        let clock = clock.ok_or("schedule requires a trusted time context")?;
        Ok(self.0.iter().any(|window| window.covers(clock)))
    }
}

impl<'de> Deserialize<'de> for Schedule {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Input {
            Single(String),
            List(Vec<String>),
        }
        let windows = match Input::deserialize(d)? {
            Input::Single(s) => vec![s],
            Input::List(items) => items,
        };
        if matches!(windows.as_slice(), [only] if only == "at any time") {
            return Ok(Self(Vec::new()));
        }
        let mut compiled = Vec::new();
        for text in windows {
            compiled.push(
                Window::compile(&text)
                    .ok_or_else(|| D::Error::custom("unsupported cron expression"))?,
            );
        }
        Ok(Self(compiled))
    }
}

#[cfg(test)]
mod tests {
    use super::{Clock, Schedule, Window};

    #[test]
    fn pinned_cron_matches_february_2024() {
        // Renovate cronMatches at 01:59:59 UTC on each date of leap February.
        let start = 1_706_745_600 + 7199;
        for (expr, expected) in [
            ("* 1 1-7 FEB MON", vec![5]),
            ("* 1 1-7 feb mon", vec![5]),
            (
                "* 1 * JAN-MAR MON-FRI",
                vec![
                    1, 2, 5, 6, 7, 8, 9, 12, 13, 14, 15, 16, 19, 20, 21, 22, 23, 26, 27, 28, 29,
                ],
            ),
            ("* 1 * JAN,MAR MON,WED", vec![]),
            ("* 1 L * *", vec![29]),
            ("* 1 * * MON#1", vec![5]),
            ("* 1 * * 1#5", vec![]),
            ("* 1 * * FRI#L", vec![23]),
            ("* 1 * * SUN", vec![4, 11, 18, 25]),
            ("* 1 * * MON-SUN", (1..=29).collect()),
            (
                "* 1 * * SUN-SAT/2",
                vec![
                    1, 3, 4, 6, 8, 10, 11, 13, 15, 17, 18, 20, 22, 24, 25, 27, 29,
                ],
            ),
            ("* 1 L JAN-FEB MON-FRI", vec![29]),
        ] {
            let window = Window::compile(expr).expect("valid captured cron");
            let actual: Vec<_> = (1..=29)
                .filter(|day| window.covers(Clock::utc(start + (day - 1) * 86400)))
                .collect();
            assert_eq!(actual, expected, "{expr}");
            assert!(!window.covers(Clock::utc(start + 1)));
        }
    }

    #[test]
    fn final_day_and_weekday_use_calendar_month_length() {
        let last = Window::compile("* * L * *").expect("last day");
        for midnight in [
            1_677_628_800, // March 2023
            1_709_251_200, // March 2024
            1_714_521_600, // May 2024
            1_735_689_600, // January 2025
        ] {
            assert!(last.covers(Clock::utc(midnight - 1)));
            assert!(!last.covers(Clock::utc(midnight)));
            assert!(!last.covers(Clock::utc(midnight - 86401)));
        }
    }

    #[test]
    fn invalid_ordinals_and_unknown_aliases_fail_closed() {
        for expr in [
            "* 1 * * MON#0",
            "* 1 * * THU#6",
            "* 1 * * SUN,TUE#1",
            "* 1 * * *#L",
            "* 1 * 13 MON",
            "* 1 * XXX MON",
            "* 1 * FEB BAD",
            "* 1 L,2 * *",
            "* 1 * * 8#L",
        ] {
            assert!(Window::compile(expr).is_none(), "{expr}");
        }
        let unrestricted: Schedule =
            serde_json::from_str(r#""at any time""#).expect("unrestricted");
        assert!(unrestricted.permits(None).expect("no time needed"));
        assert!(serde_json::from_str::<Schedule>(r#"["at any time","bad"]"#).is_err());
    }
}

#[cfg(test)]
mod age_tests {
    use super::TimeContext;
    use crate::{Dependency, planner::plan_at};
    use std::collections::BTreeMap;

    fn eligible(layers: &[&str], release: &str, elapsed: u64) -> Result<bool, String> {
        let dep = Dependency {
            manager: "cargo".into(),
            datasource: "crate".into(),
            file: "Cargo.toml".into(),
            name: "example".into(),
            current: "=1.0.0".into(),
        };
        let catalog = BTreeMap::from([("crate:example".into(), vec![release.into()])]);
        let time = TimeContext {
            now: elapsed + 10,
            published: BTreeMap::from([(
                "crate:example".into(),
                BTreeMap::from([(release.into(), 10)]),
            )]),
        };
        let (groups, warnings) = plan_at(layers, &BTreeMap::new(), &[dep], &catalog, Some(&time))?;
        assert!(warnings.is_empty());
        Ok(!groups.is_empty())
    }

    #[test]
    fn pinned_update_type_and_rule_thresholds() -> Result<(), String> {
        // Captured via resolveUpdateTypeConfig and calculateMinimumReleaseAgeMs.
        let base = "{minimumReleaseAge:'1 day',minimumReleaseAgeBuffer:'2 hours',minimumReleaseAgeBehaviour:'timestamp-required'}";
        for (overrides, thresholds) in [
            ("{}", [93600, 93600, 93600]),
            ("{minimumReleaseAgeBuffer:null}", [86400, 86400, 86400]),
            ("{minimumReleaseAge:'0 seconds'}", [0, 0, 0]),
            ("{minimumReleaseAge:null}", [0, 0, 0]),
            (
                r#"{
                major:{minimumReleaseAge:'2 days'},
                minor:{minimumReleaseAgeBuffer:null},
                patch:{minimumReleaseAge:null},
                packageRules:[{matchDatasources:['crate'],matchUpdateTypes:['major'],minimumReleaseAgeBuffer:'5 minutes'}]
            }"#,
                [173100, 86400, 0],
            ),
            (
                r#"{packageRules:[
                {matchPackageNames:['example'],minimumReleaseAge:'3 days'},
                {matchUpdateTypes:['minor'],minimumReleaseAge:null},
                {matchUpdateTypes:['patch'],minimumReleaseAgeBuffer:null}
            ]}"#,
                [266400, 0, 259200],
            ),
        ] {
            for (release, threshold) in ["2.0.0", "1.1.0", "1.0.1"].into_iter().zip(thresholds) {
                let layers = [base, overrides];
                if threshold > 0 {
                    assert!(!eligible(&layers, release, threshold - 1)?);
                }
                assert!(eligible(&layers, release, threshold)?);
            }
        }
        Ok(())
    }

    #[test]
    fn buffer_is_explicit_and_never_weakens_timestamp_policy() -> Result<(), String> {
        let base = "{minimumReleaseAge:'1 day'}";
        let buffer = "{minimumReleaseAgeBuffer:'30 minutes'}";
        assert!(eligible(&[base], "1.1.0", 86400)?);
        assert!(eligible(&[buffer], "1.1.0", 0)?);
        assert!(!eligible(&[base, buffer], "1.1.0", 88199)?);
        assert!(eligible(&[base, buffer], "1.1.0", 88200)?);
        for invalid in [
            "{minimumReleaseAgeBehaviour:'timestamp-optional'}",
            "{minor:{minimumReleaseAgeBehaviour:'invalid'}}",
            "{minimumReleaseAgeBuffer:'-1 second'}",
            "{minimumReleaseAgeBuffer:'18446744073709551615 seconds'}",
            "{packageRules:[{matchManagers:['cargo'], minimumReleaseAgeBuffer:true}]}",
        ] {
            assert!(eligible(&[base, invalid], "1.1.0", 86400).is_err());
        }
        Ok(())
    }
}
