//! Gradle's version feed includes channels and deprecation metadata that the
//! name-only planning projection must not silently erase.
mod calendar;
mod condition;
pub mod review;
use super::validate_name;
use condition::{Flags, Projection, classify};
use serde_json::Value;
use std::collections::BTreeMap;

// Reuse the independently verified Gregorian conversion for canonical UTC
// Maven HTTP timestamps without changing the proof input source.
pub(super) fn reviewed_utc_epoch(fields: [u64; 6]) -> Option<u64> {
    let [year, month, day, hour, minute, second] = fields;
    calendar::epoch(calendar::Calendar {
        year,
        month,
        day,
        hour,
        minute,
        second,
        offset_hour: 0,
        offset_minute: 0,
        positive_offset: true,
    })
}

fn flag(row: &Value, name: &str) -> Result<bool, String> {
    match row.get(name) {
        None => Ok(false),
        Some(value) => value.as_bool().ok_or("invalid Gradle release flag".into()),
    }
}

/// Return the deterministic planning names only when channel filtering and
/// duplicate reconciliation preserve all relevant selection metadata.
/// A surviving broken release is not a yanked release: the pinned planner
/// treats it as deprecated and may select it, depending on the current
/// release and ignoreDeprecated. A name-only response cannot carry that
/// distinction, so return no partial planning response in this case.
pub(super) fn planning_names(data: &Value) -> Result<Vec<String>, String> {
    let mut seen = BTreeMap::new();
    for row in data.as_array().ok_or("expected a Gradle release list")? {
        let name = row
            .get("version")
            .and_then(Value::as_str)
            .ok_or("missing Gradle release name")?;
        validate_name(name)?;
        let flags = Flags {
            snapshot: flag(row, "snapshot")?,
            nightly: flag(row, "nightly")?,
            broken: flag(row, "broken")?,
        };
        // The old generic decoder supported yanked. A true value here has
        // no defined Gradle policy meaning; don't silently drop or admit it.
        if flag(row, "yanked")? {
            return Err("unsupported Gradle yanked flag".into());
        }
        if seen.insert(name, flags).is_some_and(|old| old != flags) {
            return Err("inconsistent Gradle release flags".into());
        }
    }
    let mut names = Vec::new();
    for (name, flags) in seen {
        match classify(flags) {
            Projection::Excluded => {}
            Projection::Eligible => names.push(name.to_owned()),
            Projection::RequiresDeprecationContext => {
                return Err("Gradle broken release requires deprecation context".into());
            }
        }
    }
    Ok(names)
}
