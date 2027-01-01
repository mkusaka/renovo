//! Exact release-day and LTS metadata for a supplied Node distribution
//! index. This is not an HTTP client or the name-only inventory endpoint.
use super::gradle::reviewed_utc_epoch;
use crate::unique_json::Unique;
use serde_json::Value;

const BAD: &str = "unsupported Node distribution index";
const MAX_INDEX_BYTES: usize = 512 * 1024;

pub(crate) struct Release {
    pub(crate) version: String,
    pub(crate) published: Option<u64>,
    pub(crate) stable: bool,
}

fn day(value: &Value, now: u64) -> Result<Option<u64>, &'static str> {
    // Node's index uses UTC calendar days. Do not guess the zone or
    // convert a timestamp with greater precision into a calendar day.
    let day = value.as_str().ok_or(BAD)?;
    if day.len() != 10
        || !day.bytes().enumerate().all(|(i, b)| match i {
            4 | 7 => b == b'-',
            _ => b.is_ascii_digit(),
        })
    {
        return Err(BAD);
    }
    let year = day[..4].parse().map_err(|_| BAD)?;
    let month = day[5..7].parse().map_err(|_| BAD)?;
    let date = day[8..].parse().map_err(|_| BAD)?;
    let seconds = reviewed_utc_epoch([year, month, date, 0, 0, 0]).ok_or(BAD)?;
    // Same strict time window as asTimestamp, in whole UTC seconds.
    Ok((seconds > 946_684_800 && seconds < now.saturating_add(86_400)).then_some(seconds))
}

/// Preserve source order while keeping absent dates explicit. A finite
/// projection must not silently truncate the supplied index.
pub(crate) fn decode(body: &str, now: u64, limit: usize) -> Result<Vec<Release>, &'static str> {
    if body.len() > MAX_INDEX_BYTES {
        return Err(BAD);
    }
    let Unique(data) = serde_json::from_str::<Unique<true>>(body).map_err(|_| BAD)?;
    let rows = data.as_array().ok_or(BAD)?;
    if rows.is_empty() || rows.len() > limit {
        return Err(BAD);
    }
    rows.iter()
        .map(|r| {
            let version = r.get("version").and_then(Value::as_str).ok_or(BAD)?;
            let stable = match r.get("lts") {
                Some(Value::String(_)) => true,
                Some(Value::Bool(false)) => false,
                _ => return Err(BAD),
            };
            Ok(Release {
                version: version.to_owned(),
                published: r.get("date").map(|v| day(v, now)).transpose()?.flatten(),
                stable,
            })
        })
        .collect()
}
