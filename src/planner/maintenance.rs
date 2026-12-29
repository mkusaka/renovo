//! Inspect only the repository-level lock file maintenance window.
//! This has no link to lock creation, publication, approval or scheduling jobs.
mod targets;
use super::{Schedule, document, time::Zone};
use serde::Serialize;
use serde_json::Value;
pub use targets::{Inventory, Targets, inspect_targets};

const INVALID: &str = "unsupported maintenance configuration";

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Window {
    Disabled,
    OutsideWindow,
    InsideWindow,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
pub struct Report {
    pub maintenance_window: Window,
    pub other_root_fields: usize,
}

fn parents(value: Option<Value>) -> Result<Vec<String>, &'static str> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let names: Vec<String> = serde_json::from_value(value).map_err(|_| INVALID)?;
    if names.len() > 128 {
        return Err(INVALID);
    }
    Ok(names)
}

// The two public configurations include package rules unrelated to the
// maintenance window. Reject nested overrides and uninspected rule presets.
fn unrelated_rules(value: &Value) -> bool {
    value.as_array().is_some_and(|rules| {
        rules.len() <= 4096
            && rules.iter().all(|rule| {
                rule.as_object().is_some_and(|map| {
                    map.keys().all(|k| {
                        matches!(
                            k.as_str(),
                            "description"
                                | "matchManagers"
                                | "matchDepTypes"
                                | "matchUpdateTypes"
                                | "matchDatasources"
                                | "groupName"
                                | "minimumReleaseAge"
                                | "automerge"
                                | "automergeType"
                        )
                    })
                })
            })
    })
}

/// Read the configured window at a trusted Unix timestamp. A positive result
/// says nothing about a repository's lock files, quotas or permission to act.
pub fn inspect(source: &str, now: u64) -> Result<Report, &'static str> {
    if source.len() > 1024 * 1024 {
        return Err(INVALID);
    }
    let Value::Object(mut root) = document::parse(source).map_err(|_| INVALID)? else {
        return Err(INVALID);
    };
    let mut enabled = false;
    let weekly = "* 0-3 * * 1";
    let monthly = "* 0-3 1 * *";
    let mut inherited = None;
    for name in parents(root.remove("extends"))? {
        match name.as_str() {
            "config:best-practices" | ":maintainLockFilesWeekly" => {
                enabled = true;
                inherited = Some(weekly);
            }
            ":maintainLockFilesMonthly" => {
                enabled = true;
                inherited = Some(monthly);
            }
            ":maintainLockFilesDisabled" => enabled = false,
            "group:allNonMajor" | "group:definitelyTyped" => {}
            _ => return Err(INVALID),
        }
    }
    let zone: Zone = match root.remove("timezone") {
        Some(v) => serde_json::from_value(v).map_err(|_| INVALID)?,
        None => Zone::Utc,
    };
    let mut options = match root.remove("lockFileMaintenance") {
        Some(Value::Object(options)) => options,
        None => Default::default(),
        _ => return Err(INVALID),
    };
    // Root presets are resolved before the nested object. Their schedule
    // is already explicit when nested presets supply the remaining defaults.
    let mut fallback = weekly;
    for name in parents(options.remove("extends"))? {
        fallback = match name.as_str() {
            "schedule:weekly" => weekly,
            "schedule:monthly" => monthly,
            _ => return Err(INVALID),
        };
    }
    if let Some(v) = options.remove("enabled") {
        enabled = v.as_bool().ok_or(INVALID)?;
    }
    let raw = options
        .remove("schedule")
        .unwrap_or_else(|| Value::from(inherited.unwrap_or(fallback)));
    let window: Schedule = serde_json::from_value(raw).map_err(|_| INVALID)?;
    if !options.is_empty() {
        return Err(INVALID);
    }
    for (key, value) in &root {
        match key.as_str() {
            "packageRules" if unrelated_rules(value) => {}
            "$schema"
            | "minimumReleaseAge"
            | "automerge"
            | "platformAutomerge"
            | "customManagers"
            | "rangeStrategy"
            | "prConcurrentLimit"
            | "prHourlyLimit"
            | "commitBodyTable"
            | "dependencyDashboard"
            | "postUpdateOptions" => {}
            _ => return Err(INVALID),
        }
    }
    let clock = zone.clock(now)?;
    let maintenance_window = if !enabled {
        Window::Disabled
    } else if window.permits(Some(clock)).map_err(|_| INVALID)? {
        Window::InsideWindow
    } else {
        Window::OutsideWindow
    };
    Ok(Report {
        maintenance_window,
        other_root_fields: root.len(),
    })
}
