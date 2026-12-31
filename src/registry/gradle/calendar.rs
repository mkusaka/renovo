//! Pure checked Gregorian conversion for the reviewed Gradle timestamp format.
fn leap(year: u64) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}

fn before_year(year: u64) -> u64 {
    let prior = year - 1;
    prior * 365 + prior / 4 - prior / 100 + prior / 400
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Calendar {
    pub(super) year: u64,
    pub(super) month: u64,
    pub(super) day: u64,
    pub(super) hour: u64,
    pub(super) minute: u64,
    pub(super) second: u64,
    pub(super) offset_hour: u64,
    pub(super) offset_minute: u64,
    pub(super) positive_offset: bool,
}
pub(super) fn epoch(calendar: Calendar) -> Option<u64> {
    let Calendar {
        year,
        month,
        day,
        hour,
        minute,
        second,
        offset_hour,
        offset_minute,
        positive_offset,
    } = calendar;
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || hour > 23
        || minute > 59
        || second > 59
        || offset_hour > 14
        || offset_minute > 59
        || (offset_hour == 14 && offset_minute != 0)
    {
        return None;
    }
    let months = [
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
    let index = usize::try_from(month - 1).ok()?;
    if day == 0 || day > months[index] {
        return None;
    }
    let days =
        before_year(year) - before_year(1970) + months[..index].iter().sum::<u64>() + day - 1;
    // Every intermediate is bounded by year 9999 and offset 14 hours.
    let local = days * 86400 + hour * 3600 + minute * 60 + second;
    let offset = offset_hour * 3600 + offset_minute * 60;
    if positive_offset {
        local.checked_sub(offset)
    } else {
        local.checked_add(offset)
    }
}
