//! Pure schedule and release-age filters. No host clock or host zone database.
use serde::{Deserialize, Deserializer, de::Error};
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimeContext {
    /// Unix seconds from a trusted scheduler or a recorded snapshot.
    pub now: u64,
    /// Keys are datasource:name then the exact raw release label.
    #[serde(default, deserialize_with = "crate::unique_json::unique_times")]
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
        let text = String::deserialize(d)?;
        let duration = text.trim();
        let unit = duration.trim_start_matches(|c: char| c.is_ascii_digit());
        let count = &duration[..duration.len() - unit.len()];
        let scale = match unit.trim_start() {
            "s" | "second" | "seconds" => 1,
            "m" | "mins" | "minute" | "minutes" => 60,
            "h" | "hr" | "hour" | "hours" => 3600,
            "d" | "day" | "days" => 86400,
            "w" | "week" | "weeks" => 604800,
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

/// IANA Etc/GMT names follow the POSIX sign convention. For example,
/// Etc/GMT+5 is five hours west of UTC. Regional offsets are resolved at
/// the trusted instant using only the locked IANA database.
#[derive(Clone, Copy, Default)]
pub(super) enum Zone {
    #[default]
    Utc,
    Fixed(i8),
    Region(&'static str),
}

impl<'de> Deserialize<'de> for Zone {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Self::parse(&String::deserialize(d)?)
            .ok_or_else(|| D::Error::custom("unsupported timezone"))
    }
}

impl Zone {
    pub fn parse(value: &str) -> Option<Self> {
        if matches!(value, "UTC" | "Etc/UTC" | "Etc/GMT" | "Etc/GMT0") {
            return Some(Self::Utc);
        }
        if matches!(
            value.split_once('/')?.0,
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
        ) {
            if !value.is_ascii() || value.len() > 64 {
                return None;
            }
            let name = tzdb_data::normalize_name(value.as_bytes())?;
            return (name == value).then_some(Self::Region(name));
        }
        let (hours, sign, limit) = if let Some(n) = value.strip_prefix("Etc/GMT+") {
            (n, -1, 12)
        } else {
            (value.strip_prefix("Etc/GMT-")?, 1, 14)
        };
        if hours.len() > 2
            || (hours.len() > 1 && hours.starts_with('0'))
            || !hours.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let n: i8 = hours.parse().ok()?;
        (n <= limit).then_some(Self::Fixed(sign * n))
    }

    pub fn clock(self, now: u64) -> Result<Clock, &'static str> {
        let offset = match self {
            Self::Utc => return Ok(Clock::utc(now)),
            Self::Fixed(hours) => i64::from(hours) * 3600,
            Self::Region(name) => {
                // No reverse conversion from potentially nonexistent or
                // ambiguous wall times. Each instant has exactly one offset.
                if now >= 4_102_444_800 {
                    return Err("regional schedules require an instant before 2100");
                }
                let zone = tzdb_data::find_tz(name.as_bytes()).ok_or("unavailable timezone")?;
                let local = zone
                    .find_local_time_type(now as i64)
                    .map_err(|_| "unavailable timezone transition")?;
                i64::from(local.ut_offset())
            }
        };
        // Move into the second Gregorian cycle before shifting. Calendar
        // and weekday repeat every 400 years, including across the epoch.
        const CYCLE: u64 = 146097 * 86400;
        let local = (now % CYCLE + CYCLE)
            .checked_add_signed(offset)
            .ok_or("invalid timezone offset")?;
        Ok(Clock::utc(local))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Clock {
    hour: u8,
    hour_start: bool,
    day: u32,
    month_days: u32,
    month: u32,
    weekday: u32,
}

impl Clock {
    // Invert W for this local day. A Monday can be the nearest weekday
    // for Sunday, and also Saturday when the month starts on Saturday.
    // Friday is symmetric at the end of a month. Never cross a boundary.
    fn nearest_weekdays(self) -> u32 {
        if matches!(self.weekday, 0 | 6) {
            return 0;
        }
        let mut mask = 1_u32 << self.day;
        if self.weekday == 1 && self.day > 1 {
            mask |= 1 << (self.day - 1);
            if self.day == 3 {
                mask |= 1 << 1;
            }
        } else if self.weekday == 5 && self.day < self.month_days {
            mask |= 1 << (self.day + 1);
            if self.day + 2 == self.month_days {
                mask |= 1 << self.month_days;
            }
        }
        // Bit zero represents LW, the nearest weekday to the last day.
        mask | ((mask >> self.month_days) & 1)
    }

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
            hour: ((now / 3600) % 24) as u8,
            hour_start: now.is_multiple_of(3600),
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
    // Croner bounds steps by the field's cardinality. The two Sunday
    // labels (0 and 7) count only once.
    let max_step = if max == 7 { 7 } else { max - min + 1 };
    for entry in text.split(',') {
        let (range, step) = if let Some((base, n)) = entry.split_once('/') {
            let increment = number(n, 0, &[])?;
            if increment == 0 || increment > max_step || !(base == "*" || base.contains('-')) {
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

// Bits 1 through 5 mark numbered occurrences. The final occurrence can
// also be the fourth or fifth, so keep its flag independent.
const LAST: u8 = 1 << 6;

fn occurrences(text: &str) -> Option<[u8; 7]> {
    let mut result = [0; 7];
    for entry in text.split(',') {
        // Croner accepts both FRI#L and FRIL, including numeric weekdays
        // and ranges. Parse the suffix on each list element separately.
        let ordinal = entry
            .split_once('#')
            .or_else(|| entry.strip_suffix(['L', 'l']).map(|days| (days, "L")));
        let (days, mask) = if let Some((days, n)) = ordinal {
            if days == "*" {
                return None;
            }
            let mask = match n {
                "L" | "l" => LAST,
                "1" | "2" | "3" | "4" | "5" => 1 << n.parse::<u8>().ok()?,
                _ => return None,
            };
            (days, mask)
        } else {
            (entry, u8::MAX)
        };
        let bits = field(days, 0, 7, &WEEKDAYS)?;
        for index in 0..=7 {
            if bits & (1 << index) != 0 {
                result[index % 7] |= mask;
            }
        }
    }
    Some(result)
}

struct Window {
    occurrence: [u8; 7],
    exact_time: bool,
    hour: u32,
    day: u32,
    nearest: u32,
    month: u32,
    weekday: u32,
}

fn short_hour(word: &str) -> Option<u32> {
    let (digits, meridiem) = if let Some(text) = word.strip_suffix("pm") {
        (text.strip_suffix(":00").unwrap_or(text), Some(12))
    } else if let Some(text) = word.strip_suffix("am") {
        (text.strip_suffix(":00").unwrap_or(text), Some(0))
    } else {
        (word.strip_suffix(":00")?, None)
    };
    if digits.len() > 2 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hour: u32 = digits.parse().ok()?;
    match meridiem {
        Some(offset) if (1..=12).contains(&hour) => Some(offset + hour % 12),
        None if hour < 24 => Some(hour),
        _ => None,
    }
}

fn weekday(day: &str) -> Option<u32> {
    let names = [
        "sunday",
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
    ];
    let index = names.iter().position(|n| n.eq_ignore_ascii_case(day))?;
    Some(1 << index)
}

fn named_day(day: &str) -> Option<u32> {
    if let Some(index) = WEEKDAYS.iter().position(|s| s.eq_ignore_ascii_case(day)) {
        Some(1 << index)
    } else if day.eq_ignore_ascii_case("tues") {
        Some(1 << 2)
    } else if day.eq_ignore_ascii_case("thur") || day.eq_ignore_ascii_case("thurs") {
        Some(1 << 4)
    } else {
        weekday(day.strip_suffix(['s', 'S']).unwrap_or(day))
    }
}

fn weekday_list(words: &[&str]) -> Option<u32> {
    // Commas may have a following space. Never accept an empty list item,
    // a missing separator, or a partial parse that loses a day restriction.
    let mut words = words.iter().copied();
    let mut count = 0;
    let mut mask = 0;
    loop {
        let word = words.next()?;
        let token = word.strip_suffix(',').unwrap_or(word);
        for day in token.split(',') {
            count += 1;
            if count > 7 {
                return None;
            }
            mask |= named_day(day)?;
        }
        if word.ends_with(',') {
            continue;
        }
        match words.next() {
            Some("and") => {}
            None => return Some(mask),
            _ => return None,
        }
    }
}

fn weekdays(words: &[&str]) -> Option<u32> {
    let (first, last) = match words {
        ["every", "weekday"] | ["on", "every", "weekday"] => return Some(0b011_1110),
        ["every", "weekend"] => return Some(0b100_0001),
        ["on", first, "to" | "through", last] => (*first, *last),
        ["on", span] if span.contains('-') => span.split_once('-')?,
        ["on", days @ ..] => return weekday_list(days),
        _ => return None,
    };
    // Later numbers Sunday first. A descending range does not describe
    // an overnight interval or a wrap into next week.
    let start = named_day(first)?;
    let end = named_day(last)?;
    (start <= end).then(|| (end << 1) - start)
}

fn ordinal_day(word: &str) -> Option<u32> {
    let suffix = word.trim_start_matches(|c: char| c.is_ascii_digit());
    let digits = word.strip_suffix(suffix)?;
    if digits.starts_with('0') || digits.len() > 2 {
        return None;
    }
    let day: u32 = digits.parse().ok()?;
    let expected = match day {
        1 | 21 | 31 => "st",
        2 | 22 => "nd",
        3 | 23 => "rd",
        4..=30 => "th",
        _ => return None,
    };
    (suffix == expected).then_some(1 << day)
}

impl Window {
    /// Compile a bounded subset of Renovate's migrated Later expressions into
    /// the same masks as cron. Nothing is parsed on the per-release path.
    fn text(words: &[&str]) -> Option<Self> {
        let mut exact_time = false;
        let (start, end, days) = match words {
            ["at", hour, rest @ ..] | [rest @ .., "at", hour]
                if words.starts_with(&["at"]) || weekdays(rest).is_some() =>
            {
                exact_time = true;
                let start = short_hour(hour)?;
                (start, start + 1, rest)
            }
            ["monthly"] | ["every", "month"] => (0, 5, words),
            ["after", a, "and", "before", b, rest @ ..]
            | ["before", b, "and", "after", a, rest @ ..] => (short_hour(a)?, short_hour(b)?, rest),
            ["before", b, rest @ ..] => (0, short_hour(b)?, rest),
            ["after", a, rest @ ..] => (short_hour(a)?, 24, rest),
            [rest @ .., "after", a, "and", "before", b]
            | [rest @ .., "before", b, "and", "after", a]
                if weekdays(rest).is_some() =>
            {
                (short_hour(a)?, short_hour(b)?, rest)
            }
            [rest @ .., "before", b] if weekdays(rest).is_some() => (0, short_hour(b)?, rest),
            [rest @ .., "after", a] if weekdays(rest).is_some() => (short_hour(a)?, 24, rest),
            [] => return None,
            _ => (0, 24, words),
        };
        let mut window = Self {
            occurrence: [u8::MAX; 7],
            exact_time,
            day: u32::MAX,
            nearest: 0,
            month: u32::MAX,
            weekday: u32::MAX,
            // ScheduleMigration splits a crossing window into two windows
            // with identical day selectors, not a shift to the following day.
            hour: if start > end {
                (u32::MAX << start) | ((1 << end) - 1)
            } else {
                (u32::MAX << start) & ((1 << end) - 1)
            },
        };
        match days {
            // A standalone "at" time does not pass Renovate's validation.
            // Its migration also drops a trailing "every day".
            [] | ["every", "day"] if exact_time => return None,
            [] => {}
            ["every", "day"] if days.len() < words.len() => {}
            ["monthly"] | ["every", "month"] if days.len() == words.len() => window.day = 1 << 1,
            ["on", "the", "first", "day", "of", "the", "month"] => window.day = 1 << 1,
            ["on", "the", ordinal, "day", "of", "the", "month"] => {
                window.day = ordinal_day(ordinal)?;
            }
            [
                "on",
                "the",
                first,
                "and",
                second,
                "day",
                "of",
                "the",
                "month",
            ] => {
                window.day = ordinal_day(first)? | ordinal_day(second)?;
            }
            ["every", step, "months", rest @ ..] => {
                // Later restarts its month sequence in January of each year.
                let step = number(step, 0, &[])
                    .filter(|n| (2..=12).contains(n) && !step.starts_with('0'))?;
                window.month = (1..=12)
                    .step_by(step as usize)
                    .fold(0, |bits, n| bits | (1 << n));
                match rest {
                    [] => {}
                    ["on", "the", "first", "day", "of", "the", "month"] => window.day = 1 << 1,
                    _ => return None,
                }
            }
            ["every", day]
                if !day.bytes().any(|b| b.is_ascii_uppercase()) && weekday(day).is_some() =>
            {
                window.weekday = weekday(day)?
            }
            _ => window.weekday = weekdays(days)?,
        }
        Some(window)
    }

    fn compile(text: &str) -> Option<Self> {
        if !text.trim_start().starts_with('*') {
            // A two-bound window and seven weekdays use at most 19 words.
            // Reject overflow before evaluating a possibly valid prefix.
            let mut words = [""; 19];
            let mut count = 0;
            for (index, word) in text.split(' ').enumerate() {
                *words.get_mut(index)? = word;
                count = index + 1;
            }
            return Self::text(&words[..count]);
        }
        let mut parts = text.split_whitespace();
        if parts.next()? != "*" {
            return None;
        }
        let hour = parts.next()?;
        let day = parts.next()?;
        let month = parts.next()?;
        let weekday = parts.next()?;
        if parts.next().is_some() {
            return None;
        }
        // Bit zero is unused by numeric days and denotes the final day.
        let mut month_days = 0;
        let mut nearest = 0;
        for entry in day.split(',') {
            if let Some(base) = entry.strip_suffix(['W', 'w']) {
                nearest |= if base.eq_ignore_ascii_case("L") {
                    1
                } else {
                    let n = number(base, 0, &[]).filter(|n| (1..=31).contains(n))?;
                    1 << n
                };
                continue;
            }
            month_days |= if entry.eq_ignore_ascii_case("L") {
                1
            } else {
                field(entry, 1, 31, &[])?
            };
        }
        Some(Self {
            occurrence: occurrences(weekday)?,
            exact_time: false,
            hour: field(hour, 0, 23, &[])?,
            day: month_days,
            nearest,
            month: field(month, 1, 12, &MONTHS)?,
            weekday: u32::MAX,
        })
    }

    fn covers(&self, clock: Clock) -> bool {
        let mask = self.occurrence[clock.weekday as usize];
        self.hour & (1 << clock.hour) != 0
            && (!self.exact_time || clock.hour_start)
            && (self.day & (1 << clock.day) != 0
                || self.day & 1 != 0 && clock.day == clock.month_days
                || self.nearest != 0 && self.nearest & clock.nearest_weekdays() != 0)
            && self.month & (1 << clock.month) != 0
            && self.weekday & (1 << clock.weekday) != 0
            && (mask & (1 << clock.day.div_ceil(7)) != 0
                || mask & LAST != 0 && clock.day + 7 > clock.month_days)
    }
}

pub(super) struct Schedule(Vec<Window>);
impl Schedule {
    pub fn unrestricted(&self) -> bool {
        self.0.is_empty()
    }

    pub fn permits(&self, clock: Option<Clock>) -> Result<bool, String> {
        if self.unrestricted() {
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
                    .ok_or_else(|| D::Error::custom("unsupported schedule expression"))?,
            );
        }
        Ok(Self(compiled))
    }
}

#[cfg(test)]
mod tests {
    use super::{Clock, Schedule, Window};

    #[test]
    fn complete_schedule_must_fit_before_compilation() {
        let longest = concat!(
            "after 10pm and before 5am on sunday and monday and tuesday ",
            "and wednesday and thursday and friday and saturday"
        );
        assert!(Window::compile(longest).is_some());
        assert!(Window::compile(&format!("{longest} extra")).is_none());
        assert!(Window::compile("* 1 * * MON 2").is_none());
        assert!(Window::compile("* 1 * *").is_none());
        assert!(Window::compile("* 1\t*  * MON").is_some());
    }

    #[test]
    fn pinned_text_windows_match_the_first_week_of_2024() {
        // Renovate migrateConfig then isScheduledNow with Luxon Settings.now
        // fixed to the first and last second of each UTC hour, Monday-Sunday.
        let week = 1_704_067_200;
        for (text, weekdays, hours) in [
            ("monthly", 2, 0x1f),
            ("every month", 2, 0x1f),
            ("on the first day of the month", 2, 0xffffff),
            ("before 4am on mondays", 2, 0xf),
            ("before 4am every friday", 32, 0xf),
            ("before 5am every weekend", 65, 0x1f),
            ("after 10pm on every weekday", 62, 0xc00000),
            ("after 9am and before 5pm every weekday", 62, 0x01fe00),
            ("after 10pm and before 5am every weekday", 62, 0xc0001f),
            ("before 5am and after 10pm every weekday", 62, 0xc0001f),
            ("after 10:00pm and before 5:00am", 127, 0xc0001f),
            ("after 11pm every day", 127, 0x800000),
            (
                "after 22:00 and before 05:00 on Monday through Friday",
                62,
                0xc0001f,
            ),
            ("after 9:00 and before 11:00 on monday", 2, 0x600),
            ("after 17:00 on Monday through Friday", 62, 0xfe0000),
            ("after 09:00pm on sun to thu", 31, 0xe00000),
            ("before 05am on Fri through Sat", 96, 0x1f),
            ("on wednesday through wednesday", 8, 0xffffff),
            ("before 00:00", 127, 0),
            ("after 00:00", 127, 0xffffff),
            ("after 12am", 127, 0xffffff),
            ("before 12am", 127, 0),
            ("before 12pm", 127, 0xfff),
            ("after 12pm", 127, 0xfff000),
        ] {
            let window = Window::compile(text).expect("captured text schedule");
            for hour in 0..168 {
                let expected =
                    weekdays & (1 << ((hour / 24 + 1) % 7)) != 0 && hours & (1 << (hour % 24)) != 0;
                for second in [0, 3599] {
                    let now = Clock::utc(week + hour * 3600 + second);
                    assert_eq!(window.covers(now), expected, "{text} hour {hour}");
                }
            }
        }
    }

    #[test]
    fn text_schedules_do_not_accept_unsupported_suffixes_or_partial_hours() {
        for text in [
            "",
            "before 13pm",
            "after 0am",
            "before 4:30am",
            "before 24:00",
            "before 17",
            "before 23:59",
            "before 005:00",
            "after 00:00am",
            "after +9:00",
            "before 09:00:00pm",
            "on friday through monday",
            "on mon to sun",
            "on monday to friday and saturday",
            "on monday through",
            "before +3am",
            "after 10pm and before 5am on the first day of the month extra",
            "on weekends",
            "after 10pm on weekdays",
            "before 5am or after 6pm",
            "before 4am monthly",
            "every day",
            "every friday and saturday",
        ] {
            assert!(Window::compile(text).is_none(), "{text}");
        }
    }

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
            ("* 1 L,2 * *", vec![2, 29]),
            ("* 1 1,15,L * MON-FRI", vec![1, 15, 29]),
            ("* 1 * * SUN,TUE#1", vec![4, 6, 11, 18, 25]),
            ("* 1 * * MON#1,FRI#L", vec![5, 23]),
            ("* 1 * * MON#1,MON#3", vec![5, 19]),
            ("* 1 * * MON-FRI#1", vec![1, 2, 5, 6, 7]),
            ("* 1 * * 0#1,7#L", vec![4, 25]),
            ("* 1 * * MON#1,MON", vec![5, 12, 19, 26]),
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
    fn nearest_weekday_matches_forward_selection_in_all_month_shapes() {
        for month_days in 28..=31 {
            for first in 0..7 {
                // Move each requested date to its nearest working day,
                // independently of the reverse lookup used by the planner.
                let weekday = |day: u32| (first + day - 1) % 7;
                let mut targets = [0_u32; 32];
                for day in 1..=month_days {
                    let selected = match weekday(day) {
                        0 if day == month_days => day - 2,
                        0 => day + 1,
                        6 if day == 1 => 3,
                        6 => day - 1,
                        _ => day,
                    };
                    let mask = &mut targets[selected as usize];
                    *mask |= 1 << day;
                    if day == month_days {
                        *mask |= 1;
                    }
                }
                for day in 1..=month_days {
                    let clock = Clock {
                        day,
                        month_days,
                        weekday: weekday(day),
                        ..Clock::utc(0)
                    };
                    assert_eq!(clock.nearest_weekdays(), targets[day as usize]);
                }
            }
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
            "* 1 * * SUN,TUE#1,",
            "* 1 * * MON,#1",
            "* 1 * * MON#L,WED#6",
            "* 1 * * *#L",
            "* 1 * 13 MON",
            "* 1 * XXX MON",
            "* 1 * FEB BAD",
            "* 1 L,0 * *",
            "* 1 2,L, * *",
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

    #[test]
    fn pinned_compact_release_durations() {
        // Exact second conversions from Renovate calculateMinimumReleaseAgeMs.
        for (duration, seconds) in [
            ("7days", 604800),
            ("7d", 604800),
            ("7day", 604800),
            ("1second", 1),
            ("120s", 120),
            ("2hours", 7200),
            ("2h", 7200),
            ("24hr", 86400),
            ("3minutes", 180),
            ("5m", 300),
            ("5mins", 300),
            ("4weeks", 2419200),
            ("1w", 604800),
        ] {
            let value = serde_json::json!(duration);
            assert_eq!(
                serde_json::from_value::<super::Age>(value).unwrap().0,
                seconds
            );
        }
        for invalid in ["2wk", "1.5d", "1d2h", "1 hour 30 minutes", "1", "-7days"] {
            assert!(serde_json::from_value::<super::Age>(serde_json::json!(invalid)).is_err());
        }
    }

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
