//! Direct production safety and independent Gregorian conversion specification.
#![forbid(unsafe_code)]

#[path = "../src/registry/gradle/calendar.rs"]
mod calendar;

use calendar::{Calendar, epoch};

const MAX_EPOCH: u64 = 253_402_351_199; // 9999-12-31T23:59:59 plus 14 hours

fn basic_valid(c: Calendar) -> bool {
    (1970..=9999).contains(&c.year)
        && (1..=12).contains(&c.month)
        && (1..=31).contains(&c.day)
        && c.hour < 24
        && c.minute < 60
        && c.second < 60
        && c.offset_hour <= 14
        && c.offset_minute < 60
        && (c.offset_hour < 14 || c.offset_minute == 0)
}

fn independent_epoch(c: Calendar) -> Option<u64> {
    if !basic_valid(c) {
        return None;
    }
    let year = u128::from(c.year);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let length = match c.month {
        2 => 28 + u64::from(leap),
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if c.day > length {
        return None;
    }
    // Non-leap cumulative month lengths, rather than the implementation's
    // monthly slice sum. Count leap years since the epoch independently.
    let cumulative = [0u128, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    fn leaps(through: u128) -> u128 {
        through / 4 - through / 100 + through / 400
    }
    let days = (year - 1970) * 365 + leaps(year - 1) - leaps(1969)
        + cumulative[(c.month - 1) as usize]
        + u128::from(leap && c.month > 2)
        + u128::from(c.day - 1);
    let local = days * 86_400
        + u128::from(c.hour) * 3_600
        + u128::from(c.minute) * 60
        + u128::from(c.second);
    let offset = u128::from(c.offset_hour) * 3_600 + u128::from(c.offset_minute) * 60;
    let utc = if c.positive_offset {
        local.checked_sub(offset)?
    } else {
        local + offset
    };
    u64::try_from(utc).ok()
}

fn check_safety(c: Calendar) {
    let actual = epoch(c);
    if !basic_valid(c) {
        assert_eq!(actual, None);
    }
    if let Some(value) = actual {
        assert!(value <= MAX_EPOCH);
    }
}

fn check_conversion(c: Calendar) {
    check_safety(c);
    assert_eq!(epoch(c), independent_epoch(c));
}

#[cfg(kani)]
fn arbitrary_calendar() -> Calendar {
    Calendar {
        year: kani::any(),
        month: kani::any(),
        day: kani::any(),
        hour: kani::any(),
        minute: kani::any(),
        second: kani::any(),
        offset_hour: kani::any(),
        offset_minute: kani::any(),
        positive_offset: kani::any(),
    }
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(13)]
fn gradle_calendar_safety() {
    check_safety(arbitrary_calendar());
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(13)]
fn gradle_calendar_conversion() {
    check_conversion(arbitrary_calendar());
}

// Domain partition: full-width safety already verifies invalid basic
// fields return None; every basic-valid field fits the widths below.
// First compare the independent Gregorian date at midnight UTC, then
// prove the independent signed clock/offset adjustment of that date.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(13)]
fn gradle_calendar_date_equivalence() {
    let c = Calendar {
        year: u64::from(kani::any::<u16>()),
        month: u64::from(kani::any::<u8>()),
        day: u64::from(kani::any::<u8>()),
        hour: 0,
        minute: 0,
        second: 0,
        offset_hour: 0,
        offset_minute: 0,
        positive_offset: true,
    };
    assert_eq!(epoch(c), independent_epoch(c));
}

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(13)]
fn gradle_calendar_offset_equivalence() {
    let c = Calendar {
        year: u64::from(kani::any::<u16>()),
        month: u64::from(kani::any::<u8>()),
        day: u64::from(kani::any::<u8>()),
        hour: u64::from(kani::any::<u8>()),
        minute: u64::from(kani::any::<u8>()),
        second: u64::from(kani::any::<u8>()),
        offset_hour: u64::from(kani::any::<u8>()),
        offset_minute: u64::from(kani::any::<u8>()),
        positive_offset: kani::any(),
    };
    let actual = epoch(c);
    if !basic_valid(c) {
        assert_eq!(actual, None);
        return;
    }
    let midnight = epoch(Calendar {
        hour: 0,
        minute: 0,
        second: 0,
        offset_hour: 0,
        offset_minute: 0,
        positive_offset: true,
        ..c
    });
    let expected = midnight.and_then(|day| {
        let local = u128::from(day)
            + u128::from(c.hour) * 3_600
            + u128::from(c.minute) * 60
            + u128::from(c.second);
        let offset = u128::from(c.offset_hour) * 3_600
            + u128::from(c.offset_minute) * 60;
        let utc = if c.positive_offset {
            local.checked_sub(offset)?
        } else {
            local + offset
        };
        u64::try_from(utc).ok()
    });
    assert_eq!(actual, expected);
}

#[test]
fn concrete_gradle_calendar_conversion() {
    for year in [0, 1969, 1970, 1999, 2000, 2100, 2400, 9999, 10000, u64::MAX] {
        for month in [0, 1, 2, 3, 4, 6, 12, 13, u64::MAX] {
            for day in [0, 1, 28, 29, 30, 31, 32, u64::MAX] {
                for (hour, minute, second) in [
                    (0, 0, 0),
                    (23, 59, 59),
                    (24, 0, 0),
                    (0, 60, 0),
                    (0, 0, 60),
                    (u64::MAX, 0, 0),
                ] {
                    for (offset_hour, offset_minute) in [
                        (0, 0),
                        (1, 30),
                        (13, 59),
                        (14, 0),
                        (14, 1),
                        (15, 0),
                        (0, 60),
                        (u64::MAX, 0),
                    ] {
                        for positive_offset in [false, true] {
                            check_conversion(Calendar {
                                year,
                                month,
                                day,
                                hour,
                                minute,
                                second,
                                offset_hour,
                                offset_minute,
                                positive_offset,
                            });
                        }
                    }
                }
            }
        }
    }
}

// Complete finite Gregorian midnight domain within the basic-valid
// year/month/day bounds. Invalid per-month days are included; the
// separate full-width Kani safety harness covers out-of-range fields.
#[test]
fn exhaustive_gradle_midnight_dates() {
    let mut count = 0u64;
    let mut valid = 0u64;
    let mut next_midnight = 0u64;
    for year in 1970..=9999 {
        for month in 1..=12 {
            for day in 1..=31 {
                let calendar = Calendar {
                    year,
                    month,
                    day,
                    hour: 0,
                    minute: 0,
                    second: 0,
                    offset_hour: 0,
                    offset_minute: 0,
                    positive_offset: true,
                };
                let actual = epoch(calendar);
                assert_eq!(actual, independent_epoch(calendar));
                count += 1;
                if let Some(timestamp) = actual {
                    assert_eq!(timestamp, next_midnight);
                    valid += 1;
                    next_midnight += 86_400;
                }
            }
        }
    }
    assert_eq!(count, 2_987_160);
    assert_eq!(valid, 2_932_897);
    assert_eq!(next_midnight, 253_402_300_800);
}
