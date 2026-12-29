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
        for span in [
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
        ] {
            if remaining < span {
                break;
            }
            remaining -= span;
            month += 1;
        }
        Self {
            hour: ((now / 3600) % 24) as u32,
            day: remaining + 1,
            month,
            weekday: ((days + 4) % 7) as u32,
        }
    }
}

fn field(text: &str, min: u32, max: u32) -> Option<u32> {
    let mut bits = 0;
    for entry in text.split(',') {
        let (range, step) = if let Some((base, n)) = entry.split_once('/') {
            let increment = n.parse::<u32>().ok()?;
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
            (start.parse().ok()?, end.parse().ok()?)
        } else {
            let n = range.parse().ok()?;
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

struct Window {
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
        let mut days = field(weekday, 0, 7)?;
        if days & (1 << 7) != 0 {
            days |= 1;
        }
        Some(Self {
            hour: field(hour, 0, 23)?,
            day: field(day, 1, 31)?,
            month: field(month, 1, 12)?,
            weekday: days,
        })
    }

    fn covers(&self, clock: Clock) -> bool {
        self.hour & (1 << clock.hour) != 0
            && self.day & (1 << clock.day) != 0
            && self.month & (1 << clock.month) != 0
            && self.weekday & (1 << clock.weekday) != 0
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
